use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs, io,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver},
};

use serde_json::json;
use vastu_build::NodeReport;
use vastu_core::{Diagnostic, Report};
use vastu_serve::{Error, ServerHandle, Watcher};
use vastu_viewer::{Patch, ViewerScene, encode_patch, encode_with_textures, load_textures};

use crate::viewer::{compile, log_report, root, serve_diagnostic};

type Change = Result<Vec<PathBuf>, Error>;

pub(crate) struct Sources {
    watcher: Watcher,
    changes: Receiver<Change>,
    paths: BTreeSet<PathBuf>,
}

impl Sources {
    pub(crate) fn new(world: &str) -> Result<Self, Error> {
        let paths = source_paths(world);
        let (sender, changes) = mpsc::channel();
        let watcher = Watcher::new(paths.iter().cloned(), move |change| {
            let _ = sender.send(change);
        })?;
        let mut sources = Self {
            watcher,
            changes,
            paths,
        };
        sources.refresh(world)?;
        Ok(sources)
    }

    fn refresh(&mut self, world: &str) -> Result<(), Error> {
        let paths = source_paths(world);
        if paths != self.paths {
            self.watcher.replace_paths(paths.iter().cloned())?;
            self.paths = paths;
        }
        Ok(())
    }

    pub(crate) fn run(
        mut self,
        world: &str,
        server: &ServerHandle,
        mut scene: ViewerScene,
        mut nodes: Vec<NodeReport>,
    ) -> ! {
        while let Ok(change) = self.changes.recv() {
            let mut report = match change {
                Ok(paths) => match self.refresh(world) {
                    Ok(()) => {
                        let mut report = rebuild(world, server, &mut scene, &mut nodes);
                        report.payload["paths"] = json!(paths);
                        report
                    }
                    Err(error) => failure(world, &error),
                },
                Err(error) => failure(world, &error),
            };
            let overlay = (!report.ok).then(|| overlay(&report.diagnostics));
            if let Err(error) = server.push_diagnostics(overlay) {
                report.ok = false;
                report.diagnostics.push(serve_diagnostic(world, &error));
            }
            log_report(&report);
        }
        log_report(&failure(world, &Error::Worker("watcher")));
        std::process::exit(4);
    }
}

fn failure(world: &str, error: &Error) -> Report {
    Report::new("watch", json!({}), vec![serve_diagnostic(world, error)])
}

// Source locations in SceneModel cover declarations, but an include can contain
// only other includes or be empty. Read the include directives to find all paths,
// even while validation is failing or a declared include has yet to be created.
fn source_paths(world: &str) -> BTreeSet<PathBuf> {
    let path = Path::new(world);
    let mut paths = BTreeSet::new();
    match (root(world).canonicalize(), path.file_name()) {
        (Ok(root), Some(name)) => visit(&root.join(name), &root, &mut paths, &mut Vec::new()),
        _ => {
            paths.insert(path.into());
        }
    }
    paths
}

fn visit(path: &Path, root: &Path, paths: &mut BTreeSet<PathBuf>, stack: &mut Vec<PathBuf>) {
    if !paths.insert(path.into()) {
        return;
    }
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if stack.contains(&canonical) || stack.len() >= 64 {
        return;
    }
    let Some(document) = fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
    else {
        return;
    };
    let Some(includes) = document.get("include").and_then(toml::Value::as_array) else {
        return;
    };
    stack.push(canonical);
    for name in includes.iter().filter_map(toml::Value::as_str) {
        if Path::new(name).is_relative()
            && let Some(parent) = path.parent()
        {
            let next = parent.join(name);
            if within_root(&next, root) {
                visit(&next, root, paths, stack);
            }
        }
    }
    stack.pop();
}

fn within_root(path: &Path, root: &Path) -> bool {
    match path.canonicalize() {
        Ok(path) => path.starts_with(root),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let Ok(relative) = path.strip_prefix(root) else {
                return false;
            };
            let mut depth = 0_usize;
            for component in relative.components() {
                match component {
                    Component::Normal(_) => depth += 1,
                    Component::ParentDir if depth > 0 => depth -= 1,
                    Component::CurDir => {}
                    _ => return false,
                }
            }
            path.ancestors()
                .skip(1)
                .find_map(|ancestor| ancestor.canonicalize().ok())
                .is_some_and(|ancestor| ancestor.starts_with(root))
        }
        Err(_) => false,
    }
}

fn rebuild(
    world: &str,
    server: &ServerHandle,
    scene: &mut ViewerScene,
    nodes: &mut Vec<NodeReport>,
) -> Report {
    let (output, asset_root) = match compile("watch", world) {
        Ok(compiled) => compiled,
        Err(report) => return report,
    };
    let changed = changed_nodes(nodes, &output.report.nodes);
    let mut diagnostics = output.report.diagnostics;
    let payload = json!({
        "world": output.scene.name,
        "nodes": output.report.nodes,
        "totals": output.report.totals,
        "changed_nodes": changed,
    });
    let update = || {
        let textures = load_textures(&output.scene, asset_root)?;
        let next = ViewerScene {
            scene: output.scene,
            textures,
        };
        publish(server, scene, &next)?;
        Ok::<_, Error>(next)
    };
    match update() {
        Ok(next) => {
            *scene = next;
            *nodes = output.report.nodes;
        }
        Err(error) => diagnostics.push(serve_diagnostic(world, &error)),
    }
    Report::new("watch", payload, diagnostics)
}

fn changed_nodes(before: &[NodeReport], after: &[NodeReport]) -> Vec<String> {
    let mut hashes: BTreeMap<_, _> = before.iter().map(|node| (&node.id, &node.hash)).collect();
    let mut changed: Vec<_> = after
        .iter()
        .filter(|node| hashes.remove(&node.id) != Some(&node.hash))
        .map(|node| node.id.clone())
        .collect();
    changed.extend(hashes.into_keys().cloned());
    changed.sort_unstable();
    changed
}

fn publish(server: &ServerHandle, before: &ViewerScene, after: &ViewerScene) -> Result<(), Error> {
    if before.scene.name != after.scene.name
        || before.scene.look != after.scene.look
        || before.scene.cameras != after.scene.cameras
    {
        return server.replace_scene(encode_with_textures(&after.scene, &after.textures)?);
    }

    let meshes = edits(&before.scene.meshes, &after.scene.meshes, |_| false);
    let nodes = edits(
        before.scene.nodes.iter().map(|node| (&node.id, node)),
        after.scene.nodes.iter().map(|node| (&node.id, node)),
        |id| meshes.contains_key(id),
    );
    let patch = Patch {
        meshes,
        nodes,
        materials: edits(&before.scene.materials, &after.scene.materials, |_| false),
        textures: edits(&before.textures, &after.textures, |_| false),
    };
    if patch != Patch::default() {
        server.push_patch(encode_patch(&patch)?)?;
    }
    Ok(())
}

fn edits<'a, T: Clone + PartialEq + 'a>(
    before: impl IntoIterator<Item = (&'a String, &'a T)>,
    after: impl IntoIterator<Item = (&'a String, &'a T)>,
    include: impl Fn(&str) -> bool,
) -> BTreeMap<String, Option<T>> {
    let mut remaining: BTreeMap<_, _> = before.into_iter().collect();
    let mut edits: BTreeMap<_, _> = after
        .into_iter()
        .filter(|(id, value)| remaining.remove(id) != Some(value) || include(id))
        .map(|(id, value)| (id.clone(), Some(value.clone())))
        .collect();
    edits.extend(remaining.into_keys().map(|id| (id.clone(), None)));
    edits
}

fn overlay(diagnostics: &[Diagnostic]) -> String {
    let mut message = String::new();
    for diagnostic in diagnostics {
        if let Some(source) = &diagnostic.source {
            let _ = write!(message, "{}:{}:{} ", source.file, source.line, source.col);
        }
        let _ = writeln!(message, "{} {}", diagnostic.code, diagnostic.message);
        if let Some(fix) = &diagnostic.fix {
            let _ = writeln!(message, "  {}", fix.explain);
        }
    }
    message
}
