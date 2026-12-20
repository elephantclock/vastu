use crate::{Compiled, problem, usage};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};
use vastu_core::{CPU_FALLBACK, GPU_UNAVAILABLE, Report, content_hash};
use vastu_mesh::{Camera, Material, Scene};
use vastu_render::{RenderError, RenderOptions};

#[derive(clap::Args)]
pub(super) struct Options {
    /// Render one named camera.
    #[arg(long, conflicts_with = "all")]
    camera: Option<String>,
    /// Render every camera.
    #[arg(long)]
    all: bool,
    /// Image size in pixels.
    #[arg(long, default_value = "1600x900")]
    size: String,
    /// Directory for regular preview PNGs.
    #[arg(long, default_value = ".vastu/preview")]
    out: PathBuf,
    /// Automatically select a GPU adapter or render explicitly on GPU or CPU.
    #[arg(long, value_enum, default_value = "auto")]
    backend: Backend,
    /// Write reference candidates and a manifest to refs/proposed for review.
    #[arg(long, conflicts_with = "out")]
    propose_refs: bool,
    /// Keep only nodes whose id starts with one of these prefixes, e.g. `column/,beam/,footing/`.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// Drop nodes whose id starts with one of these prefixes, e.g. `terrain,wall/`.
    #[arg(long, value_delimiter = ',')]
    hide: Vec<String>,
}

/// Keep nodes matching `only` (all when empty) and not matching `hide`; returns the count kept.
fn filter_nodes(scene: &mut Scene, only: &[String], hide: &[String]) -> usize {
    let starts = |id: &str, set: &[String]| set.iter().any(|p| id.starts_with(p.as_str()));
    scene
        .nodes
        .retain(|n| (only.is_empty() || starts(&n.id, only)) && !starts(&n.id, hide));
    scene.nodes.len()
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Backend {
    Auto,
    Gpu,
    Cpu,
}

impl Backend {
    fn name(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Gpu => Some("gpu"),
            Self::Cpu => Some("cpu"),
        }
    }
}

const SIDE: u32 = 256;

fn missing_maps(m: &Material, stock: &Material) -> [bool; 3] {
    [
        m.base_color_texture.is_none() && m.base_color[..3] == stock.base_color[..3],
        m.normal_texture.is_none(),
        m.roughness_texture.is_none() && m.roughness == stock.roughness,
    ]
}

pub(super) fn generated_bytes(m: &Material, stock: &Material) -> usize {
    let maps = missing_maps(m, stock)
        .into_iter()
        .filter(|missing| *missing)
        .count();
    maps * 4 * SIDE as usize * SIDE as usize
}

// Use content-addressed subdirectories so generating preview maps neither
// invalidates geometry cache keys nor replaces artist-supplied stock maps.
pub(super) fn textures(scene: &mut Scene, root: &Path, seed: u64) -> Result<(), String> {
    let library = vastu_material::library();
    let used: BTreeSet<_> = scene
        .meshes
        .values()
        .flat_map(|m| &m.material_slots)
        .collect();
    for name in used {
        let (Some(stock), Some(m)) = (library.get(name), scene.materials.get_mut(name)) else {
            continue;
        };
        let [use_base, use_normal, use_rough] = missing_maps(m, stock);
        if !(use_base || use_normal || use_rough) {
            continue;
        }
        let key = content_hash(
            &serde_json::to_vec(&("preview/v1", name, seed, SIDE, &m))
                .map_err(|e| e.to_string())?,
        );
        let dir = format!("generated/{key}/{name}");
        let paths = ["basecolor", "normal", "roughness"].map(|map| format!("{dir}/{map}.png"));
        if paths.iter().any(|p| !root.join(p).is_file()) {
            let set =
                vastu_material::generate_material(name, SIDE, seed).map_err(|e| e.to_string())?;
            fs::create_dir_all(root.join(&dir)).map_err(|e| e.to_string())?;
            for (path, map) in paths.iter().zip([set.basecolor, set.normal, set.roughness]) {
                let path = root.join(path);
                let temp = path.with_extension(format!("{}.png", std::process::id()));
                map.save(&temp).map_err(|e| e.to_string())?;
                fs::rename(temp, path).map_err(|e| e.to_string())?;
            }
        }
        let [base, normal, rough] = paths;
        // The procedural maps already encode the stock colour and roughness.
        if use_base {
            m.base_color_texture = Some(base);
            m.base_color[..3].fill(1.);
        }
        if use_normal {
            m.normal_texture = Some(normal);
        }
        if use_rough {
            m.roughness_texture = Some(rough);
            m.roughness = 1.;
        }
    }
    Ok(())
}

fn save_preview(
    image: &image::RgbaImage,
    path: &Path,
    backend: Backend,
) -> Result<(), RenderError> {
    if backend == Backend::Gpu && image.pixels().all(|pixel| pixel.0[..3] == [0; 3]) {
        return Err(RenderError::Gpu(
            "readback contains only black pixels".into(),
        ));
    }
    image
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| RenderError::Png(path.into(), e))
}

pub(super) fn render(mut input: Compiled<'_>, options: Options) -> Report {
    let Some((w, h)) = options
        .size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0)
    else {
        return usage(
            "preview",
            "specify positive pixel dimensions, e.g. --size 1600x900".into(),
        );
    };
    if (!options.only.is_empty() || !options.hide.is_empty())
        && filter_nodes(&mut input.scene, &options.only, &options.hide) == 0
    {
        return usage(
            "preview",
            "--only/--hide removed every node; check the id prefixes".into(),
        );
    }
    let cameras: Vec<_> = if options.all || (options.propose_refs && options.camera.is_none()) {
        input.scene.cameras.clone()
    } else {
        options
            .camera
            .or_else(|| input.model.camera.first().map(|c| c.id.clone()))
            .and_then(|id| input.scene.cameras.iter().find(|camera| camera.id == id))
            .cloned()
            .into_iter()
            .collect()
    };
    if cameras.is_empty() {
        return usage(
            "preview",
            "choose an existing camera with --camera or --all".into(),
        );
    }
    let mut backend = options.backend;
    let mut payload = json!({"world":input.scene.name,"images":[],"backend":backend.name()});
    let opts = RenderOptions {
        asset_root: input.root.join(".vastu/library"),
    };
    if let Err(e) = textures(&mut input.scene, &opts.asset_root, input.model.world.seed) {
        return Report::new("preview", payload, vec![io_problem(&opts.asset_root, e)]);
    }
    let mut proposal = None;
    let out = if options.propose_refs {
        let path = input.root.join("refs/proposed");
        match Proposal::new(input.root, &path) {
            Ok(staged) => proposal = Some(staged),
            Err(e) => return Report::new("preview", payload, vec![io_problem(&path, e)]),
        }
        path
    } else {
        let path = input.root.join(options.out);
        if let Err(e) = fs::create_dir_all(&path) {
            return Report::new("preview", payload, vec![io_problem(&path, e)]);
        }
        path
    };
    let mut images = Vec::new();
    let mut ds = Vec::new();
    let mut candidates = Vec::new();
    for camera in cameras {
        let id = &camera.id;
        let name = format!("{id}.png");
        let path = out.join(&name);
        let write_path = proposal
            .as_ref()
            .map_or_else(|| path.clone(), |p| p.stage.join(&name));
        let result = if backend == Backend::Cpu {
            vastu_render::cpu::render(&input.scene, id, w, h, &opts)
        } else {
            match vastu_render::render(&input.scene, id, w, h, &opts) {
                Err(RenderError::NoAdapter) if backend == Backend::Auto => {
                    backend = Backend::Cpu;
                    ds.push(CPU_FALLBACK.diagnostic(
                        "adapter discovery",
                        "",
                        None,
                        "No GPU adapter available. Using the CPU preview renderer.".into(),
                    ));
                    vastu_render::cpu::render(&input.scene, id, w, h, &opts)
                }
                result => {
                    if result.is_ok() {
                        backend = Backend::Gpu;
                    }
                    result
                }
            }
        };
        let result = result.and_then(|(pixels, report)| {
            save_preview(&pixels, &write_path, backend)?;
            Ok(report)
        });
        match result {
            Ok(r) => {
                for warning in r.warnings {
                    ds.push(problem(
                        "W-TEXTURE",
                        &opts.asset_root.to_string_lossy(),
                        Some(id),
                        warning,
                        "Supply a readable PNG or JPEG.",
                    ));
                }
                images.push(json!({"camera":id,"path":path,"width":w,"height":h,"triangles":r.triangles_drawn,"draw_calls":r.draw_calls,"gpu_adapter":r.gpu_adapter,"millis":r.millis}));
                if proposal.is_some() {
                    candidates.push((camera, name));
                }
            }
            Err(e) => {
                let (code, fix) = match e {
                    RenderError::NoAdapter => (GPU_UNAVAILABLE.code, GPU_UNAVAILABLE.fix_hint),
                    RenderError::Gpu(_) => ("E-GPU-002", "Check the GPU driver and device limits."),
                    RenderError::Invalid(_) => (
                        "E-RENDER-001",
                        "Check camera, image dimensions and geometry at render precision.",
                    ),
                    RenderError::Png(..) => ("E-PNG", "Check the destination and available space."),
                };
                ds.push(problem(code, &path.to_string_lossy(), Some(id), e, fix));
            }
        }
    }
    payload["backend"] = json!(backend.name());
    if let Some(proposal) = proposal {
        if ds.iter().all(|d| d.severity != vastu_core::Severity::Error) {
            match proposal.publish(&out, backend, w, h, &candidates) {
                Ok(manifest) => {
                    payload["manifest"] = json!(manifest);
                    payload["instruction"] = json!("review and move to refs/approved/ to approve");
                    payload["images"] = json!(images);
                }
                Err(e) => ds.push(io_problem(&out, e)),
            }
        }
        if let Err(e) = fs::remove_dir_all(&proposal.stage) {
            ds.push(io_problem(&proposal.stage, e));
        }
    } else {
        payload["images"] = json!(images);
    }
    Report::new("preview", payload, ds)
}

fn io_problem(path: &Path, error: impl ToString) -> vastu_core::Diagnostic {
    problem(
        "E-ENV-002",
        &path.to_string_lossy(),
        None,
        error,
        "Check the output directory, permissions and available disk space.",
    )
}

struct Proposal {
    input_hash: String,
    stage: PathBuf,
}

impl Proposal {
    fn new(root: &Path, out: &Path) -> io::Result<Self> {
        // The build that supplied the scene has already published its input digest.
        let report: Value = serde_json::from_slice(&fs::read(root.join(".vastu/out/scene.json"))?)?;
        let input_hash = report["input_hash"]
            .as_str()
            .ok_or_else(|| io::Error::other("the build scene manifest is missing its input hash"))?
            .to_owned();
        // A symlink at either level could redirect candidate writes into approved refs.
        create_plain_directory(&root.join("refs"))?;
        create_plain_directory(out)?;
        let stage = out.join(".preview-staging");
        fs::create_dir(&stage).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                io::Error::other(format!(
                    "{} already exists. Wait for the other proposal or remove this directory if an interrupted preview left it behind.",
                    stage.display()
                ))
            } else {
                e
            }
        })?;
        Ok(Self { input_hash, stage })
    }

    fn publish(
        &self,
        out: &Path,
        backend: Backend,
        width: u32,
        height: u32,
        candidates: &[(Camera, String)],
    ) -> io::Result<PathBuf> {
        let cameras: Vec<_> = candidates
            .iter()
            .map(|(camera, name)| json!({"camera":camera,"path":name}))
            .collect();
        let manifest = json!({
            "schema_version": 1,
            "world_input_hash": self.input_hash,
            "backend": backend.name(),
            "size": {"width": width, "height": height},
            "cameras": cameras,
        });
        let staged_manifest = self.stage.join("manifest.json");
        fs::write(&staged_manifest, serde_json::to_vec_pretty(&manifest)?)?;
        let path = out.join("manifest.json");
        // Publish the manifest last, so it only describes a complete set of candidate PNGs.
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        for (_, name) in candidates {
            // Rename replaces any existing link without writing through it.
            fs::rename(self.stage.join(name), out.join(name))?;
        }
        fs::rename(staged_manifest, &path)?;
        Ok(path)
    }
}

fn create_plain_directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "{} must be a directory with no symlink",
                    path.display()
                )))
            }
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    struct World(PathBuf);

    impl World {
        fn new(label: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("vastu-proposal-{label}-{}", std::process::id()));
            fs::create_dir(&root).unwrap();
            fs::write(
                root.join("build.toml"),
                r#"
                world.name = "CPU proposal"
                structure = [{id="box", kind="box", size=[3, 2, 4]}]
                camera = [
                    {id="front", position=[0, -12, 3], target=[0, 0, 2]},
                    {id="side", position=[12, 0, 3], target=[0, 0, 2]}
                ]
            "#,
            )
            .unwrap();
            Self(root)
        }

        fn preview(&self, args: &[&str]) -> Value {
            let source = self.0.join("build.toml");
            let cli = crate::Cli::try_parse_from(
                [
                    "vastu",
                    "preview",
                    "--json",
                    "--world",
                    source.to_str().unwrap(),
                    "--size",
                    "65x33",
                ]
                .into_iter()
                .chain(args.iter().copied()),
            )
            .unwrap();
            serde_json::to_value(crate::run(cli.command)).unwrap()
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn node_filter_applies_only_then_hide() {
        let node = |id: &str| vastu_mesh::Node {
            id: id.into(),
            mesh: String::new(),
            instances: vec![],
        };
        let mut scene = Scene {
            nodes: ["column/a", "beam/b", "wall/w", "terrain"].map(node).into(),
            ..Scene::default()
        };
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(filter_nodes(&mut scene.clone(), &[], &[]), 4);
        assert_eq!(
            filter_nodes(&mut scene.clone(), &v(&["column/", "beam/"]), &[]),
            2
        );
        assert_eq!(
            filter_nodes(&mut scene.clone(), &[], &v(&["wall/", "terrain"])),
            2
        );
        let n = filter_nodes(&mut scene, &v(&["column/", "beam/"]), &v(&["beam/"]));
        assert_eq!((n, scene.nodes[0].id.as_str()), (1, "column/a"));
    }

    #[test]
    fn only_and_hide_parse_comma_lists() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct W {
            #[command(flatten)]
            o: Options,
        }
        let w = W::parse_from(["x", "--only", "column/,beam/", "--hide", "wall/"]);
        assert_eq!(w.o.only, ["column/", "beam/"]);
        assert_eq!(w.o.hide, ["wall/"]);
    }

    #[test]
    fn cpu_preview_reports_actual_backend_and_png_in_json() {
        let world = World::new("cpu");
        let doc = world.preview(&["--backend", "cpu"]);
        assert_eq!(doc["ok"], true, "{doc}");
        assert_eq!(doc["schema_version"], 1);
        assert_eq!(doc["command"], "preview");
        assert_eq!(doc["backend"], "cpu");
        assert_eq!(doc["images"][0]["camera"], "front");
        let path = doc["images"][0]["path"].as_str().unwrap();
        assert_eq!(image::image_dimensions(path).unwrap(), (65, 33));
        assert!(
            doc["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .all(|d| d["code"] != "W-RENDER-CPU")
        );
        assert!(!world.0.join("refs").exists());
    }

    #[test]
    fn auto_reports_fallback_only_if_the_gpu_is_unavailable() {
        let world = World::new("auto");
        let forced = world.preview(&["--backend", "gpu", "--camera", "side"]);
        let auto = world.preview(&["--backend", "auto", "--camera", "side"]);
        assert_eq!(auto["ok"], true, "{auto}");
        let fallback = auto["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["code"] == "W-RENDER-CPU");
        match auto["backend"].as_str() {
            Some("cpu") => {
                assert_eq!(forced["ok"], false, "{forced}");
                assert!(
                    forced["diagnostics"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d["code"] == "E-GPU-001")
                );
                assert!(
                    fallback.unwrap()["fix"]["explain"]
                        .as_str()
                        .unwrap()
                        .contains("--size")
                );
            }
            Some("gpu") => {
                assert_eq!(forced["ok"], true, "{forced}");
                assert!(fallback.is_none());
            }
            _ => panic!("missing backend: {auto}"),
        }
    }

    #[test]
    fn proposals_write_pngs_and_camera_manifest_beside_approved_refs() {
        let world = World::new("proposal");
        let proposed = world.0.join("refs/proposed");
        let approved = world.0.join("refs/approved");
        fs::create_dir_all(&approved).unwrap();
        fs::write(approved.join("front.png"), b"approved").unwrap();
        let doc = world.preview(&["--backend", "cpu", "--propose-refs"]);
        assert_eq!(doc["ok"], true, "{doc}");
        assert_eq!(
            doc["instruction"],
            "review and move to refs/approved/ to approve"
        );
        assert_eq!(doc["manifest"], json!(proposed.join("manifest.json")));
        let files: BTreeSet<_> = fs::read_dir(&proposed)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            files,
            ["front.png", "manifest.json", "side.png"]
                .map(String::from)
                .into()
        );
        assert_eq!(fs::read(approved.join("front.png")).unwrap(), b"approved");
        assert_eq!(fs::read_dir(approved).unwrap().count(), 1);
        assert!(!world.0.join(".vastu/preview").exists());
        let manifest: Value =
            serde_json::from_slice(&fs::read(proposed.join("manifest.json")).unwrap()).unwrap();
        let built: Value =
            serde_json::from_slice(&fs::read(world.0.join(".vastu/out/scene.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["world_input_hash"], built["input_hash"]);
        assert_eq!(manifest["backend"], "cpu");
        assert_eq!(manifest["size"], json!({"width":65,"height":33}));
        assert_eq!(
            manifest["cameras"][0]["camera"]["position"],
            json!([0., -12., 3.])
        );
        assert_eq!(
            manifest["cameras"][0]["camera"]["target"],
            json!([0., 0., 2.])
        );
        assert!(manifest["cameras"][0]["camera"]["vertical_fov_deg"].is_number());
        for image in doc["images"].as_array().unwrap() {
            let path = Path::new(image["path"].as_str().unwrap());
            assert_eq!(path.parent(), Some(proposed.as_path()));
            assert_eq!(image::image_dimensions(path).unwrap(), (65, 33));
        }
    }

    #[cfg(unix)]
    #[test]
    fn proposals_do_not_follow_symlinks_to_approved_refs() {
        use std::os::unix::fs::symlink;

        let world = World::new("symlink");
        let proposed = world.0.join("refs/proposed");
        let approved = world.0.join("refs/approved");
        fs::create_dir_all(&approved).unwrap();
        fs::write(approved.join("front.png"), b"approved").unwrap();
        symlink(&approved, &proposed).unwrap();
        let args = ["--backend", "cpu", "--propose-refs", "--camera", "front"];
        let rejected = world.preview(&args);
        assert_eq!(rejected["ok"], false, "{rejected}");
        assert_eq!(rejected["diagnostics"][0]["code"], "E-ENV-002");
        assert_eq!(rejected["images"], json!([]));

        fs::remove_file(&proposed).unwrap();
        fs::create_dir(&proposed).unwrap();
        symlink(approved.join("front.png"), proposed.join("front.png")).unwrap();
        let written = world.preview(&args);
        assert_eq!(written["ok"], true, "{written}");
        assert_eq!(fs::read(approved.join("front.png")).unwrap(), b"approved");
        assert_eq!(fs::read_dir(approved).unwrap().count(), 1);
        assert_eq!(
            image::image_dimensions(proposed.join("front.png")).unwrap(),
            (65, 33)
        );
    }

    #[test]
    fn opaque_black_readback_is_an_error_before_encoding() {
        let pixels = image::RgbaImage::from_pixel(8, 4, image::Rgba([0, 0, 0, 255]));
        let result = save_preview(&pixels, Path::new("unused.png"), Backend::Gpu);
        assert!(matches!(result, Err(RenderError::Gpu(_))));
    }
}
