use crate::{diagnostics as diag, environment};
use serde::Serialize;
use std::{
    borrow::Borrow,
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use vastu_core::{Code, content_hash};
use vastu_mesh::Transform;
use vastu_schema::{Camera, Scatter, SceneModel, Structure, Xy};

/// A reusable, immutable build plan. Paths are source dependencies, so they
/// have hashes but do not produce cache entries or meshes of their own.
pub struct BuildGraph {
    /// Executable nodes sorted by stable ID.
    pub nodes: Vec<BuildNode>,
    /// Directory containing the root world file.
    pub world_dir: PathBuf,
    /// Root for relative texture paths.
    pub asset_root: PathBuf,
    pub(crate) model: SceneModel,
    pub(crate) paths: BTreeMap<String, Vec<Xy>>,
    pub(crate) groups: BTreeMap<String, Vec<String>>,
    pub(crate) origins: BTreeMap<String, String>,
    pub(crate) problems: Vec<(String, Code, String)>,
}

/// One planned unit of work.
#[derive(Serialize)]
pub struct BuildNode {
    /// Stable ID used in reports, events and --only.
    pub id: String,
    /// Scene kind or generated resource kind.
    pub kind: String,
    /// BLAKE3 of version, parameters and dependency hashes.
    pub input_hash: String,
    /// IDs of input nodes and referenced paths.
    pub dependencies: Vec<String>,
    #[serde(skip)]
    pub(crate) work: Work,
}

pub(crate) enum Work {
    Materials,
    Building(Box<vastu_bim::Building>),
    Look,
    Terrain,
    Structure(Box<Structure>, Box<Placement>),
    Species(String),
    Scatter(Scatter),
    Camera(Camera),
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub(crate) struct Placement {
    pub parent: Transform,
    pub inherited_frame: Option<Transform>,
}

pub(crate) fn pose(position: Option<[f64; 3]>, rotation: Option<f64>) -> Transform {
    Transform::translation(position.unwrap_or_default())
        .mul(&Transform::rotation_z_deg(rotation.unwrap_or_default()))
}

const SALT: &str = concat!("vastu-build/", env!("CARGO_PKG_VERSION"), "/3");

pub(crate) fn digest(value: impl Serialize) -> String {
    // All plan inputs are typed records, ordered sequences and BTreeMaps.
    content_hash(&serde_json::to_vec(&value).expect("serializable scene records with string keys"))
}

pub(crate) fn seed(world: u64, id: &str) -> u64 {
    u64::from_str_radix(&digest((world, id))[..16], 16).expect("hexadecimal BLAKE3")
}

/// Expand prefabs and hash the dependency graph, using .vastu/library for maps.
/// Planning failures are retained for the build report so other nodes can run.
pub fn plan(model: impl Borrow<SceneModel>, world_dir: impl AsRef<Path>) -> BuildGraph {
    plan_with_assets(model, world_dir, ".vastu/library")
}

/// Plan with an explicit absolute or world-relative asset directory.
pub fn plan_with_assets(
    model: impl Borrow<SceneModel>,
    world_dir: impl AsRef<Path>,
    assets: impl AsRef<Path>,
) -> BuildGraph {
    let model = model.borrow();
    let world_dir = world_dir.as_ref().to_path_buf();
    let asset_root = world_dir.join(assets);
    let paths = model
        .path
        .iter()
        .map(|p| (p.id.clone(), p.points.clone()))
        .collect();
    let mut graph = BuildGraph {
        model: model.clone(),
        world_dir,
        asset_root,
        paths,
        nodes: Vec::new(),
        groups: BTreeMap::new(),
        origins: BTreeMap::new(),
        problems: Vec::new(),
    };
    let mut hashes: BTreeMap<_, _> = model
        .path
        .iter()
        .map(|p| (p.id.clone(), digest(p)))
        .collect();
    let has_water = model
        .terrain
        .as_ref()
        .is_some_and(|t| t.river.is_some() || !t.rivers.is_empty());
    let building = match model.building() {
        // Preliminary structural layout and design run before hashing, so member changes
        // invalidate the building node and the design report travels with the model.
        Ok(Some(mut b)) => {
            match vastu_structure::apply(&mut b) {
                Ok(findings) => {
                    for f in findings {
                        graph.problems.push((f.node, *f.code, f.message));
                    }
                }
                Err(e) => {
                    graph.problems.push((
                        e.element.clone(),
                        vastu_core::STRUCT_DESIGN,
                        e.to_string(),
                    ));
                    b.structure = None;
                }
            }
            // Route `route = "auto"` services on the designed frame. Worlds without systems
            // skip this, so their output is unchanged. Findings are advisory: `vastu check`
            // reports them; they never fail the build.
            if b.systems.iter().any(|s| s.auto) {
                // Same packs as `vastu check` (the world's `[rules] packs`).
                let pack = vastu_rules::load_named(&graph.world_dir, &b.rule_packs);
                vastu_services::apply(&mut b, &pack);
            }
            Some(b)
        }
        Ok(value) => value,
        Err(e) => {
            graph
                .problems
                .push((format!("{}/{}", e.table, e.id), *e.code, e.to_string()));
            None
        }
    };
    let textures = environment::texture_hashes(model, &graph.asset_root);
    let mut expansion_errors = vec![];
    let structures = structures(
        model,
        &mut graph.groups,
        &mut graph.origins,
        &mut expansion_errors,
    );
    for id in graph.groups.keys().filter(|id| hashes.contains_key(*id)) {
        expansion_errors.push((
            id.clone(),
            vastu_core::DUPLICATE,
            format!("duplicate group ID '{id}'"),
        ));
    }
    let mut add = |id: &str, kind: &str, params: String, mut deps: Vec<String>, work: Work| {
        if hashes.contains_key(id) || graph.groups.contains_key(id) || (has_water && id == "water")
        {
            graph.problems.push((
                id.into(),
                vastu_core::DUPLICATE,
                format!("duplicate or reserved node ID '{id}'"),
            ));
            return;
        }
        deps.sort();
        deps.dedup();
        let inputs: Vec<_> = deps.iter().map(|d| (d, hashes.get(d))).collect();
        let input_hash = digest((SALT, id, kind, params, inputs));
        hashes.insert(id.into(), input_hash.clone());
        graph.nodes.push(BuildNode {
            id: id.into(),
            kind: kind.into(),
            input_hash,
            dependencies: deps,
            work,
        });
    };
    let w = &model.world;
    add(
        "materials",
        "materials",
        match environment::stock_key(model) {
            Some(library) => digest((&model.material, textures, library)),
            None => digest((&model.material, textures)),
        },
        vec![],
        Work::Materials,
    );
    add(
        "look",
        "look",
        digest((&w.look, &w.origin, &model.look)),
        vec![],
        Work::Look,
    );
    if let Some(b) = building {
        for w in &model.wall {
            if let Some(path) = &w.path {
                for i in 1..=path.len() {
                    graph
                        .origins
                        .insert(format!("wall/{}_{i}", w.id), format!("wall/{}", w.id));
                }
            }
        }
        add(
            "building",
            "building",
            digest(&b),
            vec!["materials".into()],
            Work::Building(Box::new(b)),
        );
    }
    if let Some(t) = &model.terrain {
        let mut deps: Vec<_> = t
            .river
            .iter()
            .chain(&t.rivers)
            .map(|r| r.path.clone())
            .collect();
        deps.push("materials".into());
        add(
            "terrain",
            "terrain",
            digest((w.seed, t)),
            deps,
            Work::Terrain,
        );
    }
    for (s, placement) in structures {
        let mut deps = vec!["materials".into()];
        if let Structure::Sweep { path: Some(p), .. } | Structure::Wall { path: Some(p), .. } = &s {
            deps.push(p.clone());
        }
        let id = s.id().to_owned();
        add(
            &id,
            s.kind(),
            digest((&s, placement, crate::architecture::cap_source(model, &s))),
            deps,
            Work::Structure(Box::new(s), Box::new(placement)),
        );
    }
    let mut species = std::collections::BTreeSet::new();
    for s in &model.scatter {
        let key = format!("species:{}", s.species);
        if species.insert(&s.species) {
            add(
                &key,
                "species",
                digest((w.seed, &s.species)),
                vec![],
                Work::Species(s.species.clone()),
            );
            graph.origins.insert(key.clone(), s.id.clone());
        }
        let mut deps = s.along.clone().unwrap_or_default();
        deps.push("materials".into());
        deps.push(key);
        if model.terrain.is_some() {
            deps.push("terrain".into());
        }
        add(
            &s.id,
            "scatter",
            digest((w.seed, s)),
            deps,
            Work::Scatter(s.clone()),
        );
    }
    for c in &model.camera {
        add(&c.id, "camera", digest(c), vec![], Work::Camera(c.clone()));
    }
    graph.problems.extend(expansion_errors);
    graph.nodes.sort_by(|a, b| a.id.cmp(&b.id));
    graph
}

fn structures(
    model: &SceneModel,
    groups: &mut BTreeMap<String, Vec<String>>,
    origins: &mut BTreeMap<String, String>,
    errors: &mut Vec<(String, Code, String)>,
) -> Vec<(Structure, Placement)> {
    let mut expansion = Expansion {
        model,
        groups,
        origins,
        errors,
        leaves: Vec::new(),
    };
    expansion.scope(&model.structure, Placement::default(), None, None);
    expansion.leaves
}

struct Expansion<'a> {
    model: &'a SceneModel,
    groups: &'a mut BTreeMap<String, Vec<String>>,
    origins: &'a mut BTreeMap<String, String>,
    errors: &'a mut Vec<(String, Code, String)>,
    leaves: Vec<(Structure, Placement)>,
}

impl Expansion<'_> {
    fn scope(
        &mut self,
        structures: &[Structure],
        placement: Placement,
        source: Option<&str>,
        material: Option<&str>,
    ) -> Vec<String> {
        let parents = match vastu_schema::group_parents(structures) {
            Ok(parents) => parents,
            Err(e) => {
                let message = e.to_string();
                self.errors.push((
                    source.unwrap_or(&e.group).into(),
                    vastu_core::STRUCTURE,
                    message,
                ));
                return Vec::new();
            }
        };
        let by_id: BTreeMap<_, _> = structures.iter().map(|s| (s.id(), s)).collect();
        let mut leaves = Vec::new();
        for s in structures.iter().filter(|s| !parents.contains_key(s.id())) {
            leaves.extend(self.visit(s, &by_id, placement, source, material));
        }
        leaves
    }

    fn visit(
        &mut self,
        s: &Structure,
        by_id: &BTreeMap<&str, &Structure>,
        placement: Placement,
        source: Option<&str>,
        material: Option<&str>,
    ) -> Vec<String> {
        let id = s.id();
        if let Some(source) = source.filter(|source| *source != id) {
            self.origins.insert(id.into(), source.into());
        }
        match s {
            Structure::Group {
                children,
                position,
                rotation,
                transform,
                ..
            } => {
                let mut parent = placement.parent.mul(&pose(*position, *rotation));
                if let Some(t) = transform {
                    let local = pose(t.position, t.rotation)
                        .mul(&Transform::scale(t.scale.unwrap_or([1.; 3])));
                    parent = parent.mul(&local);
                }
                let placement = Placement {
                    parent,
                    inherited_frame: Some(parent),
                };
                let leaves: Vec<_> = children
                    .iter()
                    .flat_map(|child| {
                        self.visit(
                            by_id[child.as_str()],
                            by_id,
                            placement,
                            source,
                            s.material().or(material),
                        )
                    })
                    .collect();
                self.groups.insert(id.into(), leaves.clone());
                leaves
            }
            Structure::Use(instance) => {
                let result = self
                    .model
                    .prefab
                    .iter()
                    .find(|p| p.id == instance.template)
                    .ok_or_else(|| format!("unknown prefab '{}'", instance.template))
                    .and_then(|p| p.expand(instance).map_err(|e| e.to_string()));
                match result {
                    Ok(parts) => {
                        let frame = pose(instance.position, instance.rotation);
                        let placement = Placement {
                            parent: placement.parent,
                            inherited_frame: Some(placement.parent.mul(&frame)),
                        };
                        let leaves = self.scope(&parts, placement, Some(id), material);
                        if leaves.len() != 1 || leaves[0] != id {
                            self.groups.insert(id.into(), leaves.clone());
                        }
                        leaves
                    }
                    Err(message) => {
                        self.errors.push((id.into(), diag::PREFAB, message));
                        vec![id.into()]
                    }
                }
            }
            _ => {
                let mut s = s.clone();
                if let Some(material) = material {
                    s.inherit_material(material);
                }
                self.leaves.push((s, placement));
                vec![id.into()]
            }
        }
    }
}
