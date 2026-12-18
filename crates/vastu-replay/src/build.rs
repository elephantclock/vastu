use super::{CameraPath, Easing, Effect, Interval, ReplayError, Timeline, Track};
use crate::{
    openings::{BEFORE, CUTTER},
    orbit::{Orbit, corners},
};
use glam::DVec3;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};
use vastu_build::{Event, EventKind};
use vastu_mesh::{Aabb, Node, Scene};

/// Inputs for deterministic replay planning.
#[derive(Clone, Debug)]
pub struct TimelineOptions {
    /// Replay duration, from 10 to 20 seconds inclusive.
    pub seconds: f64,
    /// World seed used for the initial orbit angle and scatter timing.
    pub seed: u64,
    /// Named camera for a push-in. The default is an orbit around the world.
    pub camera: Option<String>,
}

impl Default for TimelineOptions {
    fn default() -> Self {
        Self {
            seconds: 15.,
            seed: 0,
            camera: None,
        }
    }
}

/// A build event was ignored or a scene placement had no usable milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// Machine-readable warning identifier.
    pub code: &'static str,
    /// Node referred to by the event or the scene.
    pub node: String,
    /// Logical event position, when applicable.
    pub seq: Option<usize>,
    /// Cause of the warning.
    pub message: &'static str,
    /// How to restore a matching build log.
    pub fix: &'static str,
}

#[derive(Deserialize)]
struct Record {
    seq: usize,
    node: String,
    #[serde(flatten)]
    kind: RecordKind,
}

// The build crate exposes its event types with Serialize only.
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum RecordKind {
    Started,
    MeshReady { triangles: usize },
    CutApplied { cutter: String },
    ScatterBatch { count: usize },
    Finished,
}

/// Read the compiler's JSONL protocol into the build crate's typed events.
pub fn read_events(path: impl AsRef<Path>) -> Result<Vec<Event>, ReplayError> {
    let path = path.as_ref();
    let error = |line, message| ReplayError::EventLog {
        path: path.into(),
        line,
        message,
    };
    let file = File::open(path).map_err(|e| error(1, e.to_string()))?;
    BufReader::new(file)
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let line = line.map_err(|e| error(i + 1, e.to_string()))?;
            let event: Record =
                serde_json::from_str(&line).map_err(|e| error(i + 1, e.to_string()))?;
            let kind = match event.kind {
                RecordKind::Started => EventKind::Started,
                RecordKind::MeshReady { triangles } => EventKind::MeshReady { triangles },
                RecordKind::CutApplied { cutter } => EventKind::CutApplied { cutter },
                RecordKind::ScatterBatch { count } => EventKind::ScatterBatch { count },
                RecordKind::Finished => EventKind::Finished,
            };
            Ok(Event {
                seq: event.seq,
                node: event.node,
                kind,
            })
        })
        .collect()
}

/// Map logical build milestones to the six animation phases.
///
/// The scene may include the replay geometry produced by with_openings.
pub fn timeline(
    events: &[Event],
    scene: &Scene,
    opts: &TimelineOptions,
) -> Result<Timeline, ReplayError> {
    if !(10. ..=20.).contains(&opts.seconds) {
        return Err(ReplayError::Invalid(
            "duration (choose 10 to 20 seconds)".into(),
        ));
    }
    let seconds = opts.seconds;
    let mut log = Milestones::from_events(events, scene)?;
    let mut warnings = std::mem::take(&mut log.warnings);
    let (world_bounds, subject_bounds) = framing_bounds(scene, &log);
    let camera = camera_path(scene, opts, subject_bounds)?;
    let mut tracks = Vec::new();
    let mut structures = Vec::new();
    let mut scatter = Vec::new();
    let mut cuts = Vec::new();
    let mut terrain = None;
    let mut water = None;
    for node in &scene.nodes {
        if node.id.starts_with(BEFORE) || node.id.starts_with(CUTTER) || node.instances.is_empty() {
            continue;
        }
        match log.owner(&node.id) {
            Some(_) if is_heightfield(node, scene) => terrain = Some(node),
            Some(("terrain", _)) if node.id == "water" => water = Some(node),
            Some((owner, index)) if log.scatter.contains_key(owner) => scatter.push((index, node)),
            Some((owner, index)) => {
                let bounds = scene.meshes[&node.mesh].bounds();
                let base = node
                    .instances
                    .iter()
                    .map(|transform| {
                        transform.cols[3][2]
                            + (0..3)
                                .map(|axis| {
                                    let z = transform.cols[axis][2];
                                    (z * bounds.min[axis]).min(z * bounds.max[axis])
                                })
                                .sum::<f64>()
                    })
                    .min_by(f64::total_cmp)
                    .unwrap_or(0.);
                structures.push((base, index, node, owner));
            }
            None => warnings.push(warning(
                "W-REPLAY-002",
                &node.id,
                None,
                "scene node has no mesh or scatter milestone; keeping it visible",
            )),
        }
    }
    structures.sort_by(|(a, seq_a, node_a, _), (b, seq_b, node_b, _)| {
        a.total_cmp(b)
            .then((seq_a, &node_a.id).cmp(&(seq_b, &node_b.id)))
    });
    scatter.sort_by_key(|(seq, node)| (*seq, node.id.as_str()));

    // Redistribute the time for phases that have no geometry in this build.
    let weights = [
        if terrain.is_some() { 19. } else { 0. },
        if water.is_some() { 10. } else { 0. },
        if structures.is_empty() { 0. } else { 28. },
        if log.cuts.is_empty() { 0. } else { 14. },
        if scatter.is_empty() { 0. } else { 17. },
        9.,
    ];
    let scale = seconds * 0.97 / weights.iter().sum::<f64>();
    let mut start = 0.;
    let [land, river, build, opening, grow, light] = weights.map(|weight| {
        let phase = interval(start, start + weight * scale);
        start = phase.end;
        phase
    });
    if let Some(node) = terrain {
        tracks.push(track(node, land, Effect::Terrain));
    }
    if let Some(node) = water {
        let surface = scene.meshes[&node.mesh].bounds();
        let bed = terrain.map_or(surface.min[2], |n| scene.meshes[&n.mesh].bounds().min[2]);
        tracks.push(track(
            node,
            river,
            Effect::River {
                depth: (surface.max[2] - bed).max(0.25),
            },
        ));
    }
    let mut cut_groups: Vec<_> = log.cuts.iter().collect();
    cut_groups.sort_by_key(|(id, events)| (events[0].0, id.as_str()));
    let cut_intervals: BTreeMap<_, _> = cut_groups
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (id.as_str(), stagger(opening, i, cut_groups.len())))
        .collect();
    let ids: BTreeSet<_> = scene.nodes.iter().map(|node| node.id.as_str()).collect();
    let count = structures.len();
    for (i, (_, _, node, owner)) in structures.into_iter().enumerate() {
        let extrude = stagger(build, i, count);
        let before = format!("{BEFORE}{}", node.id);
        if let Some(animation) = cut_intervals.get(owner)
            && ids.contains(before.as_str())
        {
            let at = animation.start.midpoint(animation.end);
            tracks.push(Track {
                node: before,
                interval: extrude,
                effect: Effect::BeforeCut { at },
            });
            cuts.push(track(node, *animation, Effect::AfterCut { at }));
        } else {
            tracks.push(track(node, extrude, Effect::Structure));
        }
    }
    for (owner, applied) in cut_groups {
        let animation = cut_intervals[owner.as_str()];
        for (seq, cutter) in applied {
            let id = format!("{CUTTER}{cutter}");
            if ids.contains(id.as_str()) {
                cuts.push(Track {
                    node: id,
                    interval: animation,
                    effect: Effect::Cutter,
                });
            } else {
                warnings.push(warning(
                    "W-REPLAY-003",
                    cutter,
                    Some(*seq),
                    "cut event has no replay cutter geometry",
                ));
            }
        }
    }
    cuts.sort_by(|a, b| a.interval.start.total_cmp(&b.interval.start));
    tracks.extend(cuts);

    let count = scatter.len();
    for (i, (_, node)) in scatter.into_iter().enumerate() {
        let stage = stagger(grow, i, count);
        let offset = seed_phase(opts.seed, &node.id);
        let intervals = (0..node.instances.len())
            .map(|instance| {
                let rank = (instance as f64 / node.instances.len() as f64 + offset).fract();
                let start = stage.start + rank * 0.52 * (stage.end - stage.start);
                interval(start, start + 0.48 * (stage.end - stage.start))
            })
            .collect();
        tracks.push(track(node, stage, Effect::Trees(intervals)));
    }
    warnings.sort_by_key(|w| w.seq.unwrap_or(usize::MAX));
    Ok(Timeline {
        duration: seconds,
        tracks,
        light,
        camera,
        world_bounds,
        warnings,
    })
}

fn is_heightfield(node: &Node, scene: &Scene) -> bool {
    // The builder's terrain chunk uses these three slots even if a given
    // triangle does not use all of them. A user structure can also be named terrain.
    node.id == "terrain"
        && scene.meshes[&node.mesh].material_slots
            == ["terrain_sand", "terrain_grass", "terrain_dry"]
}

fn interval(start: f64, end: f64) -> Interval {
    Interval {
        start,
        end,
        easing: Easing::Smoothstep,
    }
}

fn stagger(phase: Interval, index: usize, count: usize) -> Interval {
    if count == 1 {
        return phase;
    }
    let duration = phase.end - phase.start;
    let start = phase.start + index as f64 / (count - 1) as f64 * 0.55 * duration;
    interval(start, start + 0.45 * duration)
}

fn track(node: &Node, interval: Interval, effect: Effect) -> Track {
    Track {
        node: node.id.clone(),
        interval,
        effect,
    }
}

fn seed_phase(seed: u64, id: &str) -> f64 {
    let bytes = [seed.to_le_bytes().as_slice(), id.as_bytes()].concat();
    let hex = vastu_core::content_hash(&bytes);
    f64::from(u32::from_str_radix(&hex[..8], 16).expect("BLAKE3 hex digest")) / 4294967296.
}

fn framing_bounds(scene: &Scene, log: &Milestones) -> (Aabb, Aabb) {
    let mut world = Aabb::EMPTY;
    let mut subject = Aabb::EMPTY;
    for node in &scene.nodes {
        if node.id.starts_with(BEFORE) || node.id.starts_with(CUTTER) {
            continue;
        }
        let mesh = &scene.meshes[&node.mesh];
        let bounds = mesh.bounds();
        if bounds.is_empty() {
            continue;
        }
        let water = mesh.material_slots == ["water"]
            || (node.id == "water" && log.owner("water").is_some_and(|(id, _)| id == "terrain"));
        let background = water || is_heightfield(node, scene);
        for placement in &node.instances {
            for point in corners(bounds) {
                let point = placement.apply_point(point);
                world.expand(point);
                if !background {
                    subject.expand(point);
                }
            }
        }
    }
    (world, if subject.is_empty() { world } else { subject })
}

fn camera_path(
    scene: &Scene,
    opts: &TimelineOptions,
    bounds: Aabb,
) -> Result<CameraPath, ReplayError> {
    let extent = DVec3::from(bounds.size());
    if bounds.is_empty() || !extent.is_finite() || extent.max_element() <= 0. {
        return Err(ReplayError::Invalid(
            "world needs finite geometry bounds".into(),
        ));
    }
    if let Some(id) = &opts.camera {
        let camera = scene
            .cameras
            .iter()
            .find(|camera| &camera.id == id)
            .ok_or_else(|| ReplayError::Invalid(format!("camera '{id}' is missing")))?;
        return Ok(CameraPath::PushIn(camera.clone()));
    }
    Ok(CameraPath::Orbit(Orbit::new(
        bounds,
        scene.cameras.first(),
        seed_phase(opts.seed, "replay-orbit"),
    )))
}

fn warning(code: &'static str, node: &str, seq: Option<usize>, message: &'static str) -> Warning {
    Warning {
        code,
        node: node.into(),
        seq,
        message,
        fix: "Rebuild from the current world and replay its matching event log.",
    }
}

#[derive(Default)]
struct Milestones {
    meshes: BTreeMap<String, usize>,
    scatter: BTreeMap<String, usize>,
    cuts: BTreeMap<String, Vec<(usize, String)>>,
    warnings: Vec<Warning>,
}

impl Milestones {
    fn from_events(events: &[Event], scene: &Scene) -> Result<Self, ReplayError> {
        let mut log = Self::default();
        let mut events: Vec<_> = events.iter().collect();
        events.sort_by_key(|e| e.seq);
        if events.windows(2).any(|pair| pair[0].seq == pair[1].seq) {
            return Err(ReplayError::Invalid(
                "event log contains duplicate sequence numbers".into(),
            ));
        }
        let mut owners = BTreeSet::new();
        for node in &scene.nodes {
            if !scene.meshes.contains_key(&node.mesh) {
                return Err(ReplayError::Invalid(format!(
                    "node '{}' is missing its mesh",
                    node.id
                )));
            }
            if node.id.starts_with(BEFORE) || node.id.starts_with(CUTTER) {
                continue;
            }
            if let Some((root, _)) = node.id.split_once('/') {
                owners.insert(root);
            }
            owners.insert(node.id.as_str());
        }
        let mut known = owners.clone();
        for id in &owners {
            for (at, _) in id.match_indices('_') {
                let parent = &id[..at];
                if repetition(&id[at..]) {
                    known.insert(parent);
                }
            }
        }
        known.extend(scene.cameras.iter().map(|camera| camera.id.as_str()));
        known.extend(scene.meshes.keys().map(String::as_str));
        known.extend(["look", "materials"]);
        let mut warned = BTreeSet::new();
        for e in events {
            let node = e.node.as_str();
            if !known.contains(node) {
                if warned.insert(node) {
                    log.warnings.push(warning(
                        "W-REPLAY-001",
                        node,
                        Some(e.seq),
                        "event references an unknown node; skipping its events",
                    ));
                }
                continue;
            }
            match &e.kind {
                EventKind::MeshReady { .. } => {
                    log.meshes.entry(e.node.clone()).or_insert(e.seq);
                }
                EventKind::ScatterBatch { count } => {
                    if scene
                        .nodes
                        .iter()
                        .find(|n| n.id == e.node)
                        .is_some_and(|n| n.instances.len() != *count)
                    {
                        log.warnings.push(warning(
                            "W-REPLAY-004",
                            node,
                            Some(e.seq),
                            "scatter count differs from the scene; using scene placements",
                        ));
                    }
                    log.scatter.entry(e.node.clone()).or_insert(e.seq);
                }
                EventKind::CutApplied { cutter } if owners.contains(node) => {
                    log.cuts
                        .entry(e.node.clone())
                        .or_default()
                        .push((e.seq, cutter.clone()));
                }
                _ => {}
            }
        }
        Ok(log)
    }

    fn owner(&self, id: &str) -> Option<(&str, usize)> {
        let root = id.split('/').next().unwrap_or(id);
        self.scatter
            .get_key_value(id)
            .or_else(|| self.meshes.get_key_value(root))
            .or_else(|| {
                root.match_indices('_').rev().find_map(|(at, _)| {
                    repetition(&root[at..])
                        .then(|| self.meshes.get_key_value(&root[..at]))
                        .flatten()
                })
            })
            .or_else(|| {
                (id == "water")
                    .then(|| self.meshes.get_key_value("terrain"))
                    .flatten()
            })
            .map(|(key, &index)| (key.as_str(), index))
    }
}

fn repetition(suffix: &str) -> bool {
    let rest = suffix
        .strip_prefix("_a")
        .and_then(|s| {
            let n = s.bytes().take_while(u8::is_ascii_digit).count();
            (n > 0).then(|| &s[n..])
        })
        .unwrap_or(suffix);
    matches!(rest, "" | "_mx" | "_my" | "_mxy")
}
