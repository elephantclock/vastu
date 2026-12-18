use super::*;
use crate::openings::{BEFORE, CUTTER};
use std::{fs, path::PathBuf};
use vastu_build::{BuildOptions, Event, EventKind, build, plan};
use vastu_mesh::{Mesh, Node, Scene, Transform};
use vastu_render::{RenderError, RenderOptions, SequenceRenderer};
use vastu_viewer::{Error as ViewerError, ShareOptions, share_replay_html};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("vastu-replay-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn event(seq: usize, node: &str, kind: EventKind) -> Event {
    Event {
        seq,
        node: node.into(),
        kind,
    }
}

fn ready(seq: usize, node: &str) -> Event {
    event(seq, node, EventKind::MeshReady { triangles: 12 })
}

fn scene(ids: &[&str]) -> Scene {
    let mesh = vastu_geom::boxed([2., 2., 3.], [0.; 3], 0.).unwrap();
    Scene {
        name: "replay-test".into(),
        meshes: [("box".into(), mesh)].into(),
        nodes: ids
            .iter()
            .enumerate()
            .map(|(i, &id)| Node {
                id: id.into(),
                mesh: "box".into(),
                instances: vec![Transform::translation([i as f64 * 3., 0., 0.])],
            })
            .collect(),
        cameras: vec![Camera {
            id: "front".into(),
            position: [6., -8., 4.],
            target: [0., 0., 1.5],
            vertical_fov_deg: 50.,
        }],
        ..Scene::default()
    }
}

#[test]
fn timeline_is_seeded_and_orders_all_phases() {
    let uncut = format!("{BEFORE}hall");
    let cutter = format!("{CUTTER}hall/openings/arch/south");
    let mut scene = scene(&["row", "hall", "water", "terrain", &uncut, &cutter]);
    scene.nodes[0].instances = vec![Transform::IDENTITY, Transform::translation([7., 0., 0.])];
    let mut terrain = scene.meshes["box"].clone();
    terrain.material_slots = ["terrain_sand", "terrain_grass", "terrain_dry"]
        .map(String::from)
        .into();
    scene.meshes.insert("terrain".into(), terrain);
    scene.nodes[3].mesh = "terrain".into();
    let mut events = vec![
        event(0, "row", EventKind::ScatterBatch { count: 2 }),
        ready(2, "terrain"),
        ready(1, "hall"),
        event(
            3,
            "hall",
            EventKind::CutApplied {
                cutter: "hall/openings/arch/south".into(),
            },
        ),
        event(4, "look", EventKind::Finished),
        event(5, "front", EventKind::Started),
    ];
    let options = TimelineOptions {
        seed: 42,
        ..Default::default()
    };
    let first = timeline(&events, &scene, &options).unwrap();
    events.reverse();
    assert_eq!(first, timeline(&events, &scene, &options).unwrap());
    assert!(first.warnings().is_empty());
    assert_eq!(first.duration(), 15.);
    let tracks = first.tracks();
    assert_eq!(
        tracks.iter().map(|t| t.node.as_str()).collect::<Vec<_>>(),
        ["terrain", "water", &uncut, "hall", &cutter, "row"]
    );
    assert!(
        tracks
            .windows(2)
            .all(|pair| pair[0].interval == pair[1].interval
                || pair[0].interval.end <= pair[1].interval.start)
    );
    let Effect::Trees(tree_intervals) = &tracks[5].effect else {
        panic!("expected growth");
    };
    assert_ne!(tree_intervals[0].start, tree_intervals[1].start);
    assert!(
        tree_intervals
            .iter()
            .all(|t| t.start >= tracks[5].interval.start && t.end <= tracks[5].interval.end)
    );
    let start = first.sample(0., &scene.look).unwrap();
    assert_eq!(start.reveals["terrain"], Reveal::Vertical(0.));
    assert_eq!(start.reveals["water"], Reveal::Hidden);
    assert_eq!(start.look.fog_density, 0.);
    assert!(start.look.sun_direction[2] < scene.look.sun_direction[2]);
    assert!(start.camera != first.sample(first.duration(), &scene.look).unwrap().camera);
    let midpoint = tracks[3].interval.start.midpoint(tracks[3].interval.end);
    let before = first.sample(midpoint - 0.01, &scene.look).unwrap();
    let after = first.sample(midpoint, &scene.look).unwrap();
    assert_eq!(before.reveals["hall"], Reveal::Hidden);
    assert!(!before.reveals.contains_key(&uncut));
    assert!(!after.reveals.contains_key("hall"));
    assert_eq!(after.reveals[&uncut], Reveal::Hidden);
    assert!(!after.reveals.contains_key(&cutter));
    let end = first.sample(99., &scene.look).unwrap();
    assert_eq!(end.look, scene.look);
    assert_eq!(end.reveals[&cutter], Reveal::Hidden);
    assert!(!end.reveals.contains_key("row"));
    let second_seed = timeline(&events, &scene, &TimelineOptions { seed: 9, ..options }).unwrap();
    assert_ne!(
        first.sample(0., &scene.look).unwrap().camera,
        second_seed.sample(0., &scene.look).unwrap().camera
    );
}

#[test]
fn unknown_events_are_skipped_and_have_a_fix() {
    let scene = scene(&["hall"]);
    let events = [
        event(0, "removed", EventKind::Started),
        ready(1, "hall"),
        ready(2, "removed"),
    ];
    let replay = timeline(&events, &scene, &TimelineOptions::default()).unwrap();
    assert_eq!(
        replay
            .tracks()
            .iter()
            .map(|t| t.node.as_str())
            .collect::<Vec<_>>(),
        ["hall"]
    );
    let [warning] = replay.warnings() else {
        panic!("expected one warning");
    };
    assert_eq!(warning.code, "W-REPLAY-001");
    assert_eq!(warning.node, "removed");
    assert_eq!(warning.seq, Some(0));
    assert!(!warning.fix.is_empty());
}

#[test]
fn named_camera_pushes_in_and_invalid_inputs_are_typed() {
    let scene = scene(&["hall"]);
    let events = [ready(0, "hall")];
    let opts = TimelineOptions {
        seconds: 10.,
        camera: Some("front".into()),
        ..Default::default()
    };
    let replay = timeline(&events, &scene, &opts).unwrap();
    let first = replay.sample(-1., &scene.look).unwrap().camera;
    let last = replay.sample(10., &scene.look).unwrap().camera;
    assert_eq!(first, scene.cameras[0]);
    assert_eq!(first.target, last.target);
    let initial = DVec3::from(first.position).distance(first.target.into());
    let final_distance = DVec3::from(last.position).distance(last.target.into());
    assert!((final_distance / initial - 0.9).abs() < 1e-12);
    assert!(matches!(
        replay.sample(f64::NAN, &scene.look),
        Err(ReplayError::Invalid(_))
    ));
    for bad in [
        TimelineOptions {
            camera: Some("missing".into()),
            ..opts.clone()
        },
        TimelineOptions {
            seconds: 21.,
            ..opts.clone()
        },
    ] {
        assert!(matches!(
            timeline(&events, &scene, &bad),
            Err(ReplayError::Invalid(_))
        ));
    }
    assert_eq!(
        Interval {
            start: 2.,
            end: 4.,
            easing: Easing::Linear
        }
        .progress(2.5),
        0.25
    );
}

const OPENING_WORLD: &str = "
world.name = 'replay-openings'
[[structure]]
id = 'hall'
kind = 'box'
size = [8, 6, 5]
openings = [{id = 'door', kind = 'rect', face = 'south', width = 2, z0 = 0.5, spring = 3, depth = [-1, 1]}]
array = {count = 2, spacing = 12}
";

#[test]
fn round_trip_build_log_and_reconstruct_repeated_openings() {
    let scratch = Scratch::new("events");
    let model = vastu_schema::validate("world.toml", OPENING_WORLD).unwrap();
    let output = build(
        plan(&model, &scratch.0),
        BuildOptions {
            jobs: 1,
            ..Default::default()
        },
    );
    assert!(output.report.ok, "{:?}", output.report.diagnostics);
    let log = scratch.0.join(".vastu/out/events.jsonl");
    assert_eq!(read_events(&log).unwrap(), output.events);
    let cut_mesh: Mesh = output.scene.meshes["hall"].clone();
    let augmented = with_openings(output.scene, &output.events, &model).unwrap();
    assert_eq!(augmented.meshes["hall"], cut_mesh);
    assert_ne!(augmented.meshes["__replay/before/hall"], cut_mesh);
    assert!(augmented.meshes.contains_key("__replay/before/hall_a1"));
    assert!(
        augmented
            .meshes
            .contains_key("__replay/cutter/hall_a1/openings/door/south")
    );
    let timeline = timeline(&output.events, &augmented, &TimelineOptions::default()).unwrap();
    assert!(timeline.warnings().is_empty(), "{:?}", timeline.warnings());
    assert_eq!(
        timeline
            .tracks()
            .iter()
            .filter(|t| matches!(t.effect, Effect::AfterCut { .. }))
            .count(),
        2
    );
    fs::write(
        &log,
        "{\"seq\":0,\"node\":\"hall\",\"event\":\"started\"}\ninvalid\n",
    )
    .unwrap();
    assert!(matches!(
        read_events(&log),
        Err(ReplayError::EventLog { line: 2, .. })
    ));
    assert!(matches!(
        read_events(scratch.0.join("absent")),
        Err(ReplayError::EventLog { line: 1, .. })
    ));
    let invalid = [event(
        1,
        "hall",
        EventKind::CutApplied {
            cutter: "missing".into(),
        },
    )];
    assert!(matches!(
        with_openings(augmented, &invalid, &model),
        Err(ReplayError::Opening { .. })
    ));
}

#[test]
fn replay_html_is_offline_and_includes_controls_in_size_budget() {
    let scene = scene(&["hall"]);
    let replay = timeline(&[ready(0, "hall")], &scene, &TimelineOptions::default()).unwrap();
    let bytes = serde_json::to_vec(&replay).unwrap();
    let decoded = serde_json::from_slice::<Timeline>(&bytes).unwrap();
    assert_eq!(
        decoded.sample(8., &scene.look).unwrap(),
        replay.sample(8., &scene.look).unwrap()
    );
    let (html, report) = share_replay_html(&scene, ".", &ShareOptions::default(), &bytes).unwrap();
    assert_eq!(html.len(), report.bytes);
    assert_eq!(
        report.parts.iter().map(|p| p.bytes).sum::<usize>(),
        html.len()
    );
    assert!(
        report
            .parts
            .iter()
            .any(|p| p.name == "Replay timeline and controls")
    );
    assert!(html.len() < 60_000_000);
    for marker in [
        "replay-play",
        "replay-scrub",
        "wasm_bindgen.start_replay",
        "connect-src 'none'",
    ] {
        assert!(html.contains(marker), "missing {marker}");
    }
    for forbidden in ["http://", "https://", "fetch(", "src=\"//"] {
        assert!(!html.contains(forbidden), "unexpected {forbidden}");
    }
    let budget = ShareOptions {
        max_mb: (report.bytes - 1) as f64 / 1_000_000.,
        ..ShareOptions::default()
    };
    assert!(matches!(
        share_replay_html(&scene, ".", &budget, &bytes),
        Err(ViewerError::ShareSize { .. })
    ));
    assert!(matches!(
        share_replay_html(&scene, ".", &ShareOptions::default(), &[]),
        Err(ViewerError::Invalid(_))
    ));
}

#[test]
fn two_gpu_replays_encode_identical_png_sequences() {
    let scene = scene(&["hall"]);
    let timeline = timeline(&[ready(0, "hall")], &scene, &TimelineOptions::default()).unwrap();
    let options = RenderOptions::default();
    let width = 112;
    let height = 64;
    let mut first = match SequenceRenderer::new(&scene, width, height, &options) {
        Err(RenderError::NoAdapter) => {
            eprintln!("Skipping byte comparison: no headless GPU adapter");
            return;
        }
        result => result.unwrap(),
    };
    let mut second = SequenceRenderer::new(&scene, width, height, &options).unwrap();
    let scratch = Scratch::new("frames");
    let mut previous = None;
    let track = &timeline.tracks()[0];
    for time in [
        0.,
        track.interval.start.midpoint(track.interval.end),
        timeline.duration(),
    ] {
        let mut frame = timeline.sample(time, &scene.look).unwrap();
        // Hold view and light fixed so a clip shader regression can't hide
        // behind motion of the camera or shifting shadows.
        frame.camera = scene.cameras[0].clone();
        frame.look.clone_from(&scene.look);
        let path_a = scratch.0.join("first.png");
        let path_b = scratch.0.join("second.png");
        first.render_to_png(&frame, &path_a).unwrap();
        second.render_to_png(&frame, &path_b).unwrap();
        let png = fs::read(path_a).unwrap();
        assert_eq!(png, fs::read(path_b).unwrap());
        assert_ne!(previous.as_ref(), Some(&png));
        assert_eq!(
            (first.report().width, first.report().height),
            (width, height)
        );
        previous = Some(png);
    }
}
