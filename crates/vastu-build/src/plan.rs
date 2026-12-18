use crate::{diagnostics as diag, environment};
use serde::Serialize;
use std::{
    borrow::Borrow,
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use vastu_core::{Code, content_hash};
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
    Look,
    Terrain,
    Structure(Box<Structure>),
    Species(String),
    Scatter(Scatter),
    Camera(Camera),
}

const SALT: &str = concat!("vastu-build/", env!("CARGO_PKG_VERSION"), "/2");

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
    let textures = environment::texture_hashes(&model.material, &graph.asset_root);
    let mut add = |id: &str, kind: &str, params: String, mut deps: Vec<String>, work: Work| {
        if hashes.contains_key(id) || (has_water && id == "water") {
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
        digest((&model.material, textures)),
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
    let mut expansion_errors = vec![];
    for original in &model.structure {
        let parts = if let Structure::Use(instance) = original {
            let result = model
                .prefab
                .iter()
                .find(|p| p.id == instance.template)
                .ok_or_else(|| format!("unknown prefab '{}'", instance.template))
                .and_then(|p| p.expand(instance).map_err(|e| e.to_string()));
            match result {
                Ok(parts) => parts,
                Err(e) => {
                    expansion_errors.push((instance.id.clone(), diag::PREFAB, e));
                    continue;
                }
            }
        } else {
            vec![original.clone()]
        };
        for s in parts {
            let mut deps = vec!["materials".into()];
            if let Structure::Sweep { path: Some(p), .. } | Structure::Wall { path: Some(p), .. } =
                &s
            {
                deps.push(p.clone());
            }
            let id = s.id().to_owned();
            if id != original.id() {
                graph.origins.insert(id.clone(), original.id().into());
            }
            add(
                &id,
                s.kind(),
                digest((&s, crate::architecture::cap_source(model, &s))),
                deps,
                Work::Structure(Box::new(s)),
            );
        }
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
