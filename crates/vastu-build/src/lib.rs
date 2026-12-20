//! Deterministic incremental compilation of validated worlds into scenes and GLB.
//! Build nodes cache their data, never their timing or current source locations.
#![allow(
    clippy::result_large_err,
    reason = "The shared backend contract returns vastu_core::Diagnostic by value"
)]

mod architecture;
mod backend;
mod cache;
mod diagnostics;
mod environment;
mod landscape;
mod measurements;
mod output;
mod plan;

pub use backend::{
    CutBackend, Diag, GeometryBackend, NoCuts, NodeCtx, NodeOutput, StructureBackend,
};
pub use diagnostics::CODES;
pub use measurements::OpeningVolume;
pub use output::{BuildOutput, BuildReport, Event, EventKind, NodeReport, Totals};
pub use plan::{BuildGraph, BuildNode, plan, plan_with_assets};

use cache::{Chunk, Outcome};
use diagnostics as diag;
use landscape::Ground;
use plan::{Work, digest, seed};
use rayon::prelude::*;
use std::{
    borrow::Borrow,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use vastu_core::{self as core, Diagnostic};
use vastu_mesh::Camera;

/// Execution options. Relative cache paths are resolved against the world directory.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// Positive Rayon worker count.
    pub jobs: usize,
    /// Build only this ID and its transitive dependencies.
    pub only: Option<String>,
    /// Directory for versioned, content-addressed node data.
    pub cache_dir: PathBuf,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            jobs: std::thread::available_parallelism().map_or(1, usize::from),
            only: None,
            cache_dir: ".vastu/cache".into(),
        }
    }
}

/// Execute a plan with architectural parts and batched solid subtraction.
pub fn build(graph: impl Borrow<BuildGraph>, opts: BuildOptions) -> BuildOutput {
    let graph = graph.borrow();
    execute(graph, opts, None, &architecture::Booleans, None)
}

/// Execute with alternative backends. Change the version key whenever the
/// supplied implementation changes to keep its cached solids isolated.
pub fn build_with_backends(
    graph: &BuildGraph,
    opts: BuildOptions,
    structures: &dyn StructureBackend,
    cuts: &dyn CutBackend,
    version: &str,
) -> BuildOutput {
    execute(graph, opts, Some(structures), cuts, Some(version))
}

fn selected<'a>(graph: &'a BuildGraph, id: &'a str) -> BTreeSet<&'a str> {
    let mut required = BTreeSet::new();
    let mut todo = vec![id];
    while let Some(next) = todo.pop() {
        if required.insert(next) {
            if let Some(children) = graph.groups.get(next) {
                todo.extend(children.iter().map(String::as_str));
            }
            if let Some(node) = graph.nodes.iter().find(|n| n.id == next) {
                todo.extend(node.dependencies.iter().map(String::as_str));
            }
        }
    }
    required
}

struct Execution<'a> {
    graph: &'a BuildGraph,
    dir: &'a Path,
    ground: Ground,
    structures: Option<&'a dyn StructureBackend>,
    cuts: &'a dyn CutBackend,
    version: Option<&'a str>,
}

type Outcomes<'a> = BTreeMap<&'a str, Outcome>;

fn execute(
    graph: &BuildGraph,
    opts: BuildOptions,
    structures: Option<&dyn StructureBackend>,
    cuts: &dyn CutBackend,
    version: Option<&str>,
) -> BuildOutput {
    let selection = opts.only.as_deref().map(|id| selected(graph, id));
    let includes = |id: &str| selection.as_ref().is_none_or(|ids| ids.contains(id));
    let nodes: Vec<_> = graph.nodes.iter().filter(|n| includes(&n.id)).collect();
    let mut out = BuildOutput::new(&graph.model.world.name);
    for (id, code, msg) in &graph.problems {
        if includes(id) {
            out.report.diagnostics.push(graph.error(id, *code, msg));
        }
    }
    if opts.jobs == 0 || nodes.is_empty() {
        if out.report.diagnostics.is_empty() {
            let msg = if opts.jobs == 0 {
                "jobs must be positive".into()
            } else {
                format!(
                    "unknown node '{}'",
                    opts.only.as_deref().unwrap_or_default()
                )
            };
            out.report
                .diagnostics
                .push(core::USAGE.diagnostic("<argv>", "", None, msg));
        }
        return out;
    }
    let dir = graph.world_dir.join(&opts.cache_dir);
    if let Err(e) = fs::create_dir_all(&dir) {
        out.report.diagnostics.push(diag::CACHE.diagnostic(
            &dir.to_string_lossy(),
            "",
            None,
            e.to_string(),
        ));
    }
    let run = Execution {
        graph,
        dir: &dir,
        ground: Ground::default(),
        structures,
        cuts,
        version,
    };
    let pool = match rayon::ThreadPoolBuilder::new()
        .num_threads(opts.jobs)
        .build()
    {
        Ok(pool) => pool,
        Err(e) => {
            out.report
                .diagnostics
                .push(graph.error("world", diag::WRITE, e));
            return out;
        }
    };
    let mut results = pool.install(|| run.schedule(&nodes));
    for node in nodes {
        if let Some(result) = results.remove(node.id.as_str()) {
            out.merge(graph, node, run.key(node), result);
        }
    }
    out.finish(graph);
    out.report.diagnostics.extend(graph.model.warnings());
    out
}

impl Execution<'_> {
    fn key(&self, node: &BuildNode) -> String {
        match (&node.work, self.version) {
            (Work::Structure(..), Some(v)) => {
                digest((&node.input_hash, v, self.graph.model.world.seed))
            }
            _ => node.input_hash.clone(),
        }
    }

    // Only solids and placements consume other executable nodes. Path
    // dependencies are immutable inputs already resolved during planning.
    fn schedule<'a>(&self, nodes: &[&'a BuildNode]) -> Outcomes<'a> {
        let mut done = Outcomes::new();
        for dependent in [false, true] {
            let batch: Vec<_> = nodes
                .par_iter()
                .filter(|n| {
                    matches!(
                        n.work,
                        Work::Structure(..) | Work::Scatter(_) | Work::Building(_)
                    ) == dependent
                })
                .map(|n| {
                    let result = cache::run(self.dir, &n.id, &self.key(n), |warnings| {
                        self.compute(n, &done, warnings)
                    });
                    (n.id.as_str(), result)
                })
                .collect();
            done.extend(batch);
        }
        done
    }

    fn compute(
        &self,
        node: &BuildNode,
        done: &Outcomes<'_>,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<Chunk, Diagnostic> {
        let graph = self.graph;
        let id = node.id.as_str();
        let world = &graph.model;
        let node_seed = seed(world.world.seed, id);
        let dependency = |key: &str| done.get(key).and_then(|r| r.chunk.as_ref());
        match &node.work {
            Work::Materials => environment::materials(world, &graph.asset_root)
                .map(Chunk::Materials)
                .map_err(|e| graph.error(&e.node, e.code, &e)),
            Work::Look => environment::look(world)
                .map(Chunk::Look)
                .map_err(|(code, message)| graph.error(id, code, message)),
            Work::Camera(c) => {
                if c.position == c.target {
                    return Err(graph.error(
                        id,
                        diag::EXPORT,
                        "camera target must differ from position",
                    ));
                }
                Ok(Chunk::Camera(Camera {
                    id: c.id.clone(),
                    position: c.position,
                    target: c.target,
                    vertical_fov_deg: c.fov.unwrap_or(50.),
                }))
            }
            Work::Terrain => self
                .ground
                .meshes(graph)
                .map(|(land, water)| Chunk::Terrain { land, water })
                .map_err(|e| graph.error(id, diag::TERRAIN, e)),
            Work::Species(species) => landscape::tree(species, node_seed)
                .map(Chunk::Species)
                .map_err(|e| graph.error(id, diag::SCATTER, e)),
            Work::Scatter(s) => {
                let key = format!("species:{}", s.species);
                let Some(Chunk::Species(tree)) = dependency(&key) else {
                    return Err(graph.error(
                        id,
                        diag::SCATTER,
                        format!("missing species mesh '{}'", s.species),
                    ));
                };
                let height = tree.bounds().size()[2];
                let instances = self
                    .ground
                    .place(graph, s, height)
                    .map_err(|e| graph.error(id, diag::SCATTER, e))?;
                Ok(Chunk::Scatter { key, instances })
            }
            Work::Building(building) => {
                let Some(Chunk::Materials(materials)) = dependency("materials") else {
                    return Err(graph.error(id, diag::MATERIAL, "material library unavailable"));
                };
                vastu_building::compile(building, materials)
                    .map(|scene| Chunk::Building(scene.meshes))
                    .map_err(|e| {
                        let code = match &e.cause {
                            vastu_building::Failure::Material(_) => diag::MATERIAL,
                            vastu_building::Failure::Cut(err) => architecture::boolean_code(err),
                            _ => diag::INVALID_ARCH,
                        };
                        graph.error(&e.node, code, &e)
                    })
            }
            Work::Structure(s, placement) => {
                let Some(Chunk::Materials(materials)) = dependency("materials") else {
                    return Err(graph.error(id, diag::MATERIAL, "material library unavailable"));
                };
                let ctx = NodeCtx {
                    seed: node_seed,
                    paths: &graph.paths,
                    materials,
                };
                let output = match self.structures {
                    Some(backend) => backend.build(s, &ctx).map(|mut output| {
                        backend::transform_output(&mut output, &placement.parent);
                        output
                    }),
                    None => architecture::Architecture(&graph.model).build(s, &ctx, placement),
                }
                .map_err(|e| graph.locate(id, e))?;
                self.cut(id, output, warnings, materials)
            }
        }
    }

    fn cut(
        &self,
        id: &str,
        output: NodeOutput,
        warnings: &mut Vec<Diagnostic>,
        materials: &environment::Materials,
    ) -> Result<Chunk, Diagnostic> {
        if let Some(assembly) = output.assembly {
            return self.cut_parts(id, assembly, materials, output.modifiers_pending, warnings);
        }
        let mut mesh = output.mesh;
        let mut cuts: Vec<_> = output
            .cutters
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let mut pending = output.openings_pending;
        if !cuts.is_empty() {
            let (result, findings) = self
                .cuts
                .subtract_many(mesh, output.cutters)
                .map_err(|e| self.graph.locate(id, e))?;
            mesh = result;
            for d in findings {
                if d.code == diag::NO_BOOL.code {
                    pending = true;
                    cuts.clear();
                } else {
                    if d.code == core::NO_CUT.code {
                        if let Some(cutter) = d.node.as_ref().filter(|name| cuts.contains(name)) {
                            cuts.retain(|name| name != cutter);
                        } else {
                            cuts.clear();
                        }
                    }
                    let mut d = d;
                    if d.code == core::NO_CUT.code {
                        d.message = format!("{id}: {}", d.message);
                    }
                    warnings.push(self.graph.locate(id, d));
                }
            }
        }
        if mesh.triangle_count() == 0 {
            return Err(self
                .graph
                .error(id, core::GEOMETRY, "structure produced no triangles"));
        }
        Ok(Chunk::Solid {
            parts: vec![(id.into(), mesh)],
            misses: vec![],
            pending,
            modifiers: output.modifiers_pending,
            cuts,
            voids: vec![],
        })
    }

    fn opening_volume(
        &self,
        node: &str,
        host: &str,
        cutter: &str,
        target: &vastu_mesh::Mesh,
        raw: &vastu_mesh::Mesh,
        tangent: [f64; 3],
    ) -> Result<OpeningVolume, Diagnostic> {
        let out = vastu_csg::intersect(target, raw).map_err(|e| {
            self.graph.error(
                node,
                architecture::boolean_code(&e),
                format!("{host}, cutter {cutter}: {e}"),
            )
        })?;
        Ok(OpeningVolume::from_intersection(
            cutter, host, &out.mesh, tangent,
        ))
    }

    fn cut_parts(
        &self,
        id: &str,
        assembly: vastu_arch::Built,
        materials: &environment::Materials,
        modifiers: bool,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<Chunk, Diagnostic> {
        if assembly.parts.is_empty() {
            return Err(self
                .graph
                .error(id, core::GEOMETRY, "structure produced no parts"));
        }
        let mut parts = Vec::new();
        let mut misses = Vec::new();
        let mut matched = BTreeSet::new();
        let mut applied = BTreeSet::new();
        let mut voids = Vec::new();
        for part in assembly.parts {
            let slot = part.mesh.material_slots.first().ok_or_else(|| {
                self.graph.error(
                    id,
                    diag::MATERIAL,
                    format!("{} has no surface material", part.id),
                )
            })?;
            let tile = backend::material(id, slot, materials)
                .map_err(|e| self.graph.locate(id, e))?
                .tile_m;
            let cutters: Vec<_> = assembly
                .cutters
                .iter()
                .filter(|c| c.applies_to(&part))
                .collect();
            matched.extend(cutters.iter().map(|c| &c.id));
            let mut mesh = part.mesh;
            let invalid = |e| {
                self.graph
                    .error(id, core::GEOMETRY, format!("{}: {e}", part.id))
            };
            if !cutters.is_empty() {
                let (result, findings) = self
                    .cuts
                    .subtract_many(
                        mesh.clone(),
                        cutters
                            .iter()
                            .map(|c| (c.id.clone(), c.mesh.clone()))
                            .collect(),
                    )
                    .map_err(|mut e| {
                        e.message = format!("{}: {}", part.id, e.message);
                        self.graph.locate(id, e)
                    })?;
                for c in cutters {
                    if cut_applied(&c.id, &findings) {
                        applied.insert(&c.id);
                        if self.version.is_none() {
                            voids.push(
                                self.opening_volume(
                                    id, &part.id, &c.id, &mesh, &c.mesh, c.tangent,
                                )?,
                            );
                        }
                    }
                }
                mesh = result;
                for d in findings {
                    if d.code == core::NO_CUT.code {
                        misses.push(format!("{}: {}", part.id, d.message));
                    } else {
                        warnings.push(self.graph.locate(id, d));
                    }
                }
                // CSG separates corners along attribute seams. Rejoin coincident
                // positions before classifying edges by their dihedral angles.
                vastu_geom::weld(&mut mesh, 1e-10).map_err(invalid)?;
                vastu_geom::compute_normals_split(&mut mesh, 32.).map_err(invalid)?;
            }
            vastu_geom::box_uv(&mut mesh, tile.into()).map_err(invalid)?;
            parts.push((part.id, mesh));
        }
        for c in &assembly.cutters {
            if !matched.contains(&c.id) {
                misses.push(format!(
                    "{} misses every cuttable part of {}",
                    c.id, c.target_part
                ));
            }
        }
        Ok(Chunk::Solid {
            parts,
            misses,
            pending: false,
            modifiers,
            cuts: assembly
                .cutters
                .iter()
                .filter(|c| applied.contains(&c.id))
                .map(|c| c.id.clone())
                .collect(),
            voids,
        })
    }
}

fn cut_applied(id: &str, findings: &[Diagnostic]) -> bool {
    !findings.iter().any(|d| {
        d.code == diag::NO_BOOL.code
            || (d.code == core::NO_CUT.code && d.node.as_deref().is_none_or(|cutter| cutter == id))
    })
}
