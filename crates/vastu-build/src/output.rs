use crate::{
    BuildGraph, BuildNode, OpeningVolume, backend,
    cache::{Chunk, Outcome, write_atomic},
    diagnostics as diag,
    plan::digest,
};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};
use vastu_core::{Diagnostic, Severity, content_hash};
use vastu_export::{ExportOptions, to_glb_bytes};
use vastu_mesh::{Aabb, Mesh, Node, Scene, Transform};

/// Scene, deterministic report and replay log. Profiling data is separate
/// and is never included in a cache entry, digest or output file.
pub struct BuildOutput {
    /// Successfully assembled nodes, even if an independent node failed.
    pub scene: Scene,
    /// Resolved architecture, schedules and services when building input is present.
    pub building: Option<vastu_bim::Building>,
    /// Machine-readable build result.
    pub report: BuildReport,
    /// Ordered logical events, identical on cache hits.
    pub events: Vec<Event>,
    /// Logical structure or group IDs mapped to the roots of their placed assemblies.
    pub measurement_targets: BTreeMap<String, Vec<String>>,
    /// Actual removed volumes from the built-in architecture backend.
    /// A cutter piercing several parts has a record per host.
    pub openings: Vec<OpeningVolume>,
    /// Scene nodes outside the solid-parts topology check and their reasons.
    pub watertight_exclusions: BTreeMap<String, String>,
    /// Milliseconds per node for the CLI's --profile option.
    pub timing_ms: BTreeMap<String, f64>,
}

/// Result of executing a plan.
#[derive(Default, Serialize)]
pub struct BuildReport {
    /// True unless any error was recorded.
    pub ok: bool,
    /// Digest of selected inputs in ID order.
    pub input_hash: String,
    /// Digest of the exported GLB and scene metadata.
    pub output_hash: String,
    /// Per-node results in stable ID order.
    pub nodes: Vec<NodeReport>,
    /// Aggregate counts including instancing.
    pub totals: Totals,
    /// Planning, construction, cache and export diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

/// One executed node.
#[derive(Serialize)]
pub struct NodeReport {
    /// Node ID.
    pub id: String,
    /// Node kind.
    pub kind: String,
    /// Whether the current input matched a valid cache record.
    pub cached: bool,
    /// Triangles generated or placed by this node.
    pub triangles: usize,
    /// Content-addressed input key.
    pub hash: String,
}

/// Aggregate build and scene counts.
#[derive(Default, Serialize)]
pub struct Totals {
    /// Number of executed nodes.
    pub nodes: usize,
    /// Number of cache hits.
    pub cached: usize,
    /// Nodes computed this run.
    pub built: usize,
    /// Number of distinct meshes.
    pub meshes: usize,
    /// Single and repeated placements.
    pub instances: usize,
    /// Rendered triangle count after instancing.
    pub triangles: usize,
}

/// One ordered JSONL replay record.
#[derive(Debug, PartialEq, Serialize)]
pub struct Event {
    /// Zero-based logical sequence number.
    pub seq: usize,
    /// ID of the node producing the event.
    pub node: String,
    /// Event and any replay parameters.
    #[serde(flatten)]
    pub kind: EventKind,
}

/// Replay milestones. No cut is claimed for an uncut opening.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum EventKind {
    /// Processing began.
    Started,
    /// A new mesh is ready.
    MeshReady {
        /// Mesh triangle count.
        triangles: usize,
    },
    /// A backend applied a named cutter.
    CutApplied {
        /// Cutter ID.
        cutter: String,
    },
    /// All placements from one scatter node.
    ScatterBatch {
        /// Number of transforms in this batch.
        count: usize,
    },
    /// Processing ended, including any diagnostics.
    Finished,
}

impl BuildOutput {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            building: None,
            scene: Scene {
                name: name.into(),
                ..Default::default()
            },
            report: BuildReport::default(),
            events: Vec::new(),
            timing_ms: BTreeMap::new(),
            measurement_targets: BTreeMap::new(),
            openings: Vec::new(),
            watertight_exclusions: BTreeMap::new(),
        }
    }

    fn emit(&mut self, id: &str, kind: EventKind) {
        self.events.push(Event {
            seq: self.events.len(),
            node: id.into(),
            kind,
        });
    }

    fn single(&mut self, id: &str, mesh: Mesh) {
        self.scene.meshes.insert(id.into(), mesh);
        self.scene.nodes.push(Node {
            id: id.into(),
            mesh: id.into(),
            instances: vec![Transform::IDENTITY],
        });
    }

    pub(crate) fn merge(
        &mut self,
        graph: &BuildGraph,
        node: &BuildNode,
        hash: String,
        result: Outcome,
    ) {
        let id = node.id.as_str();
        self.emit(id, EventKind::Started);
        self.report.diagnostics.extend(result.diagnostics);
        self.timing_ms.insert(id.into(), result.millis);
        let mut triangles = 0;
        let mut applied = vec![];
        if let crate::plan::Work::Building(b) = &node.work {
            self.building = Some((**b).clone());
        }
        match result.chunk {
            Some(Chunk::Building(meshes)) => {
                for (part, mesh) in meshes {
                    if self.scene.meshes.contains_key(&part) {
                        self.report.diagnostics.push(graph.error(
                            id,
                            vastu_core::DUPLICATE,
                            format!("duplicate part '{part}'"),
                        ));
                        continue;
                    }
                    triangles += mesh.triangle_count();
                    self.single(&part, mesh);
                }
                if let Some(building) = &self.building {
                    self.openings
                        .extend(crate::measurements::building_openings(building));
                    applied = self.openings.iter().map(|o| o.id.clone()).collect();
                }
            }
            Some(Chunk::Solid {
                parts,
                misses,
                pending,
                modifiers,
                cuts,
                voids,
            }) => {
                if pending {
                    self.report
                        .diagnostics
                        .push(graph.locate(id, backend::uncut()));
                }
                if modifiers {
                    self.report.diagnostics.push(graph.error(
                        id,
                        diag::MODIFIERS,
                        "unsupported decoration or repetition recorded but not applied",
                    ));
                }
                for msg in misses {
                    self.report
                        .diagnostics
                        .push(graph.error(id, vastu_core::NO_CUT, msg));
                }
                let mut roots = BTreeSet::new();
                let mut instances = Vec::new();
                for (part, mesh) in parts {
                    let root = part.split('/').next().unwrap_or(&part);
                    if self.scene.meshes.contains_key(&part) || graph.groups.contains_key(root) {
                        self.report.diagnostics.push(graph.error(
                            id,
                            vastu_core::DUPLICATE,
                            format!("duplicate part '{part}'"),
                        ));
                        continue;
                    }
                    if roots.insert(root.to_owned()) {
                        instances.push(root.to_owned());
                    }
                    triangles += mesh.triangle_count();
                    self.single(&part, mesh);
                }
                self.measurement_targets.insert(id.into(), instances);
                applied = cuts;
                self.openings.extend(voids);
            }
            Some(Chunk::Terrain { land, water }) => {
                triangles = land.triangle_count();
                self.single(id, land);
                self.watertight_exclusions
                    .insert(id.into(), "terrain is an open heightfield".into());
                if let Some(mesh) = water {
                    triangles += mesh.triangle_count();
                    self.single("water", mesh);
                    self.watertight_exclusions
                        .insert("water".into(), "river water is an open surface".into());
                }
            }
            Some(Chunk::Species(mesh)) => {
                triangles = mesh.triangle_count();
                self.scene.meshes.insert(id.into(), mesh);
            }
            Some(Chunk::Scatter { key, instances }) => {
                self.watertight_exclusions
                    .insert(id.into(), "vegetation uses open foliage surfaces".into());
                self.emit(
                    id,
                    EventKind::ScatterBatch {
                        count: instances.len(),
                    },
                );
                self.scene.nodes.push(Node {
                    id: id.into(),
                    mesh: key,
                    instances,
                });
            }
            Some(Chunk::Camera(camera)) => self.scene.cameras.push(camera),
            Some(Chunk::Materials(materials)) => self.scene.materials = materials,
            Some(Chunk::Look(look)) => self.scene.look = look,
            None => {}
        }
        if triangles > 0 {
            self.emit(id, EventKind::MeshReady { triangles });
        }
        for cutter in applied {
            self.emit(id, EventKind::CutApplied { cutter });
        }
        self.emit(id, EventKind::Finished);
        self.report.nodes.push(NodeReport {
            id: id.into(),
            kind: node.kind.clone(),
            cached: result.cached,
            triangles,
            hash,
        });
    }

    pub(crate) fn finish(&mut self, graph: &BuildGraph) {
        let groups: Vec<_> = graph
            .groups
            .iter()
            .filter_map(|(group, children)| {
                let roots: Vec<_> = children
                    .iter()
                    .filter_map(|id| self.measurement_targets.get(id))
                    .flatten()
                    .cloned()
                    .collect();
                (!roots.is_empty()).then(|| (group.clone(), roots))
            })
            .collect();
        self.measurement_targets.extend(groups);
        self.scene.nodes.sort_by(|a, b| a.id.cmp(&b.id));
        let report = &mut self.report;
        let by_id: BTreeMap<_, _> = self
            .scene
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n))
            .collect();
        for n in &mut report.nodes {
            if n.kind == "scatter"
                && let Some(node) = by_id.get(n.id.as_str())
                && let Some(mesh) = self.scene.meshes.get(&node.mesh)
            {
                n.triangles = mesh.triangle_count() * node.instances.len();
            }
        }
        let inputs: Vec<_> = report.nodes.iter().map(|n| (&n.id, &n.hash)).collect();
        report.input_hash = digest((&self.scene.name, inputs));
        let cached = report.nodes.iter().filter(|n| n.cached).count();
        report.totals = Totals {
            nodes: report.nodes.len(),
            cached,
            built: report.nodes.len() - cached,
            meshes: self.scene.meshes.len(),
            instances: self.scene.nodes.iter().map(|n| n.instances.len()).sum(),
            triangles: self.scene.triangle_count(),
        };
        if report
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            return;
        }
        let opts = ExportOptions {
            asset_root: graph.asset_root.clone(),
            expand_instances: false,
        };
        let (glb, export) = match to_glb_bytes(&self.scene, &opts) {
            Ok(export) => export,
            Err(e) => {
                let id = match &e {
                    vastu_export::ExportError::Invalid(id, _) => id,
                    _ => "world",
                };
                report.diagnostics.push(graph.error(id, diag::EXPORT, &e));
                return;
            }
        };
        for warning in export.warnings {
            report
                .diagnostics
                .push(graph.error("materials", diag::TEXTURE, warning));
        }
        report.output_hash = digest((
            content_hash(&glb),
            &self.scene.look,
            &self.scene.materials,
            &self.scene.cameras,
        ));
        let out = graph.world_dir.join(".vastu/out");
        match self.write(&out, &glb) {
            Ok(()) => self.report.ok = true,
            Err(e) => self.report.diagnostics.push(diag::WRITE.diagnostic(
                &out.to_string_lossy(),
                "",
                None,
                e.to_string(),
            )),
        }
    }

    fn write(&self, out: &Path, glb: &[u8]) -> std::io::Result<()> {
        let nodes: Vec<_> = self
            .report
            .nodes
            .iter()
            .map(|n| {
                json!({
                    "id":n.id, "kind":n.kind, "hash":n.hash, "triangles":n.triangles,
                })
            })
            .collect();
        let mut bounds = Aabb::EMPTY;
        let placed: Vec<_> = self
            .scene
            .nodes
            .iter()
            .map(|node| {
                let mesh = &self.scene.meshes[&node.mesh];
                let node_bounds = placement_bounds(node, mesh.bounds());
                bounds = bounds.union(&node_bounds);
                json!({
                    "id":node.id, "mesh":node.mesh, "instances":node.instances.len(),
                    "triangles":mesh.triangle_count()*node.instances.len(),
                    "bounds":node_bounds, "material_slots":mesh.material_slots,
                })
            })
            .collect();
        let manifest = json!({
            "schema_version":1, "world":self.scene.name, "nodes":nodes, "scene_nodes":placed,
            "input_hash":self.report.input_hash, "output_hash":self.report.output_hash,
            "bounds":(!bounds.is_empty()).then_some(bounds),
            "triangles":self.report.totals.triangles, "instances":self.report.totals.instances,
            "materials":self.scene.materials, "cameras":self.scene.cameras, "look":self.scene.look,
            "measurement_targets":self.measurement_targets,
            "openings":self.openings,
            "watertight_exclusions":self.watertight_exclusions,
        });
        let mut log = Vec::new();
        for event in &self.events {
            serde_json::to_writer(&mut log, event)?;
            writeln!(log)?;
        }
        fs::create_dir_all(out)?;
        write_atomic(&out.join("world.glb"), glb)?;
        write_atomic(&out.join("events.jsonl"), &log)?;
        write_atomic(
            &out.join("scene.json"),
            &serde_json::to_vec_pretty(&manifest)?,
        )?;
        // Preliminary services report (networks and checks; not for construction).
        let report = out.join("services.json");
        match self.building.as_ref().filter(|b| !b.systems.is_empty()) {
            Some(b) => {
                let root = out.parent().and_then(Path::parent).unwrap_or(out);
                let pack = vastu_rules::load_named(root, &b.rule_packs);
                write_atomic(
                    &report,
                    &serde_json::to_vec_pretty(&serde_json::json!({
                        "status": vastu_services::PRELIMINARY,
                        "note": vastu_services::NOT_FOR_CONSTRUCTION,
                        "systems": vastu_services::checks::summary(b),
                        "findings": vastu_services::check(b, &pack),
                        "report": vastu_services::report(b, &pack),
                    "networks": b.systems,
                    // HVAC block (w22-hvac): loads, units, pairs, ducts.
                    "hvac": vastu_services::hvac::present(b)
                        .then(|| vastu_services::hvac::report(b, &pack)),
                    // electrical + fire alarm (w22-electrical)
                    "electrical": (!b.circuits.is_empty())
                        .then(|| vastu_services::electrical::analyze(b, &pack)),
                    "fire": vastu_services::fire::report(b, &pack),
                    }))?,
                )?
            }
            None if report.exists() => fs::remove_file(&report)?,
            None => {}
        }
        // Preliminary structural design report (not for construction).
        let report = out.join("structure.json");
        match self.building.as_ref().and_then(|b| b.structure.as_ref()) {
            Some(s) => write_atomic(
                &report,
                &serde_json::to_vec_pretty(&vastu_structure::report(s))?,
            )?,
            None if report.exists() => fs::remove_file(&report)?,
            None => {}
        }
        Ok(())
    }
}

// Bound all instances using the same transformed-local-box convention as Scene.
fn placement_bounds(node: &Node, local: Aabb) -> Aabb {
    let mut bounds = Aabb::EMPTY;
    for transform in &node.instances {
        for corner in 0..8 {
            let point = std::array::from_fn(|axis| {
                if corner & (1 << axis) == 0 {
                    local.min[axis]
                } else {
                    local.max[axis]
                }
            });
            bounds.expand(transform.apply_point(point));
        }
    }
    bounds
}
