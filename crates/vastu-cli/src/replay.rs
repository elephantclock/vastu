use clap::ArgGroup;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use vastu_build::{BuildOptions, build, plan};
use vastu_core::{Code, Diagnostic, Report};
use vastu_mesh::Scene;
use vastu_render::{RenderError, RenderOptions, SequenceRenderer};
use vastu_replay::{ReplayError, Timeline, TimelineOptions, timeline, with_openings};
use vastu_viewer::{ShareOptions, share_replay_html};

use crate::{preview, read_model, viewer};

#[derive(clap::Args)]
#[command(group(ArgGroup::new("replay_output").required(true).args(["out", "frames"])))]
pub(super) struct Options {
    /// Path to the build file. Default: build.toml in the current directory.
    #[arg(
        short = 'f',
        long = "file",
        alias = "world",
        value_name = "PATH",
        default_value = "",
        hide_default_value = true
    )]
    pub(crate) world: String,
    /// Write a standalone offline HTML replay.
    #[arg(long, value_name = "FILE.html")]
    out: Option<PathBuf>,
    /// Write numbered PNGs into a new or empty directory.
    #[arg(long, value_name = "DIR")]
    frames: Option<PathBuf>,
    /// Playback time, 10 to 20 seconds.
    #[arg(long, default_value_t = 15.)]
    seconds: f64,
    /// Use this world camera with a gentle push-in.
    #[arg(long)]
    camera: Option<String>,
    /// PNG sequence frame rate.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=120))]
    fps: u32,
    /// PNG sequence pixel dimensions.
    #[arg(long, default_value = "1280x720", value_parser = resolution)]
    size: (u32, u32),
    /// Maximum offline HTML size in decimal megabytes.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..))]
    max_mb: u64,
}

const INPUT: Code = issue(
    "E-REPLAY-001",
    "Invalid replay input",
    "Use a 10 to 20 second duration, an existing camera, and --out file.html or --frames dir.",
);
const OPENING: Code = issue(
    "E-REPLAY-002",
    "Replay opening geometry",
    "Rebuild the world and check that its opening declarations match the cut events.",
);
const LOG: Code = issue(
    "E-REPLAY-003",
    "Invalid event log",
    "Rebuild the world to regenerate events.jsonl.",
);
const UNKNOWN: Code = issue(
    "W-REPLAY-001",
    "Unknown event node",
    "Rebuild from the current world so the event log matches the scene.",
);
const MISSING: Code = issue(
    "W-REPLAY-002",
    "Missing mesh milestone",
    "Rebuild the full world to record milestones for every visible node.",
);
const CUTTER: Code = issue(
    "W-REPLAY-003",
    "Missing cutter geometry",
    "Restore the original opening declarations and rebuild the scene.",
);
const SCATTER: Code = issue(
    "W-REPLAY-004",
    "Scatter count mismatch",
    "Rebuild the world to synchronize scatter events and placements.",
);
const IO: Code = issue(
    "E-ENV-REPLAY-IO",
    "Cannot publish replay output",
    "Choose a writable path with free space and a new or empty directory for PNG frames.",
);
const GPU_MISSING: Code = issue(
    "E-GPU-001",
    "GPU adapter unavailable",
    "Enable Metal, Vulkan or DX12 on the rendering host.",
);
const GPU_ERROR: Code = issue(
    "E-GPU-002",
    "GPU rendering failed",
    "Check the driver and adapter limits or use a smaller --size.",
);
const RENDER: Code = issue(
    "E-RENDER-001",
    "Invalid frame data",
    "Check image dimensions, scene geometry and camera parameters.",
);
const PNG: Code = issue(
    "E-PNG",
    "Cannot write PNG frame",
    "Check the output directory and available disk space.",
);
const TEXTURE: Code = issue(
    "W-TEXTURE",
    "Texture fallback",
    "Supply a readable PNG or JPEG in the asset library.",
);

pub(super) const CODES: &[Code] = &[INPUT, OPENING, LOG, UNKNOWN, MISSING, CUTTER, SCATTER, IO];

const fn issue(code: &'static str, title: &'static str, fix_hint: &'static str) -> Code {
    Code {
        code,
        title,
        explanation: title,
        example: "vastu replay --out replay.html",
        fix_hint,
    }
}

fn resolution(value: &str) -> Result<(u32, u32), String> {
    value
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0)
        .ok_or_else(|| "specify positive pixel dimensions, e.g. --size 1280x720".into())
}

pub(super) fn run(opts: Options) -> Report {
    let command = "replay";
    let invalid = |message: &str| {
        Report::new(
            command,
            json!({}),
            vec![INPUT.diagnostic("<argv>", "", None, message.into())],
        )
    };
    if !(10. ..=20.).contains(&opts.seconds) {
        return invalid("--seconds must be between 10 and 20");
    }
    if opts.out.as_ref().is_some_and(|p| {
        p.extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("html"))
    }) {
        return invalid(
            "--out requires an HTML filename. For video, render --frames and run ffmpeg -framerate 30 -i frames/%06d.png -pix_fmt yuv420p replay.mp4",
        );
    }
    let root = viewer::root(&opts.world);
    let model = match read_model(&opts.world) {
        Ok(model) => model,
        Err(diagnostics) => return Report::new(command, json!({}), diagnostics),
    };
    let graph = plan(&model, root);
    let mut result = build(&graph, BuildOptions::default());
    let mut diagnostics = result.report.diagnostics;
    let mut payload = json!({"world":model.world.name});
    if !result.report.ok {
        payload["stage"] = json!("build");
        return Report::new(command, payload, diagnostics);
    }
    // The build emits cameras in node order. For the replay, use the first
    // declaration in the source as the final orbit direction.
    if let Some(first) = model.camera.first()
        && let Some(index) = result
            .scene
            .cameras
            .iter()
            .position(|camera| camera.id == first.id)
    {
        result.scene.cameras[..=index].rotate_right(1);
    }
    // The in-memory log is the same one written to .vastu/out/events.jsonl.
    // Keeping it paired with its scene avoids a race with another build.
    let data = with_openings(result.scene, &result.events, &model).and_then(|scene| {
        let timeline = timeline(
            &result.events,
            &scene,
            &TimelineOptions {
                seconds: opts.seconds,
                seed: model.world.seed,
                camera: opts.camera,
            },
        )?;
        Ok((scene, timeline))
    });
    let (mut scene, timeline) = match data {
        Ok(data) => data,
        Err(error) => {
            diagnostics.push(replay_diagnostic(&opts.world, &error));
            return Report::new(command, payload, diagnostics);
        }
    };
    let log = root.join(".vastu/out/events.jsonl");
    for warning in timeline.warnings() {
        let mut diagnostic = crate::problem(
            warning.code,
            &log.to_string_lossy(),
            Some(&warning.node),
            warning.message,
            warning.fix,
        );
        if let Some(source) = &mut diagnostic.source {
            source.line = warning.seq.map_or(1, |seq| seq.saturating_add(1));
        }
        diagnostics.push(diagnostic);
    }

    payload["seconds"] = json!(timeline.duration());
    if let Err(error) = preview::textures(&mut scene, &graph.asset_root, model.world.seed) {
        diagnostics.push(IO.diagnostic(&graph.asset_root.to_string_lossy(), "", None, error));
        return Report::new(command, payload, diagnostics);
    }
    if let Some(path) = opts.out {
        let path = root.join(path);
        match html(&path, &scene, &timeline, &graph.asset_root, opts.max_mb) {
            Ok(data) => payload["output"] = data,
            Err(diagnostic) => diagnostics.push(*diagnostic),
        }
    } else if let Some(path) = opts.frames {
        let path = root.join(path);
        match frames(
            &path,
            &scene,
            &timeline,
            &graph.asset_root,
            opts.size,
            opts.fps,
            &mut diagnostics,
        ) {
            Ok(data) => payload["output"] = data,
            Err(diagnostic) => diagnostics.push(*diagnostic),
        }
    }
    Report::new(command, payload, diagnostics)
}

type Output = Result<Value, Box<Diagnostic>>;

fn html(path: &Path, scene: &Scene, timeline: &Timeline, assets: &Path, max_mb: u64) -> Output {
    let location = path.to_string_lossy();
    let options = ShareOptions {
        max_mb: max_mb as f64,
        ..ShareOptions::default()
    };
    let data = serde_json::to_vec(timeline)
        .map_err(|e| INPUT.diagnostic(&location, "", None, e.to_string()))?;
    let (page, report) = share_replay_html(scene, assets, &options, &data)
        .map_err(|e| viewer::viewer_diagnostic(&location, &e))?;
    viewer::write_html(path, page.as_bytes()).map_err(|e| io_diagnostic(path, &e))?;
    let parts: Vec<_> = report
        .parts
        .iter()
        .map(|p| json!({"name":p.name,"bytes":p.bytes}))
        .collect();
    Ok(
        json!({"format":"html","path":slashed(path),"bytes":report.bytes,"max_mb":max_mb,"parts":parts}),
    )
}

fn frames(
    path: &Path,
    scene: &Scene,
    timeline: &Timeline,
    assets: &Path,
    (width, height): (u32, u32),
    fps: u32,
    diagnostics: &mut Vec<Diagnostic>,
) -> Output {
    let directory = FrameDirectory::new(path).map_err(|e| io_diagnostic(path, &e))?;
    let count = (timeline.duration() * f64::from(fps)).round() as u32;
    let options = RenderOptions {
        asset_root: assets.into(),
    };
    let mut renderer = SequenceRenderer::new(scene, width, height, &options)
        .map_err(|e| render_diagnostic(path, &e))?;
    for message in &renderer.report().warnings {
        diagnostics.push(TEXTURE.diagnostic(&assets.to_string_lossy(), "", None, message.clone()));
    }
    let aspect = f64::from(width) / f64::from(height);
    let sample_at = |time| {
        timeline
            .sample_at_aspect(time, &scene.look, aspect)
            .map_err(|e| Box::new(replay_diagnostic(&path.to_string_lossy(), &e)))
    };
    let final_frame = sample_at(timeline.duration())?;
    for index in 0..count {
        let sample = timeline.duration() * (f64::from(index) / f64::from(count - 1));
        let presentation = sample_at(sample)?;
        let name = format!("{index:06}.png");
        renderer
            .render_to_png(&presentation, &directory.staging.join(&name))
            .map_err(|e| render_diagnostic(&path.join(name), &e))?;
    }
    directory
        .publish(path)
        .map_err(|e| io_diagnostic(path, &e))?;
    Ok(
        json!({"format":"png","path":slashed(path),"count":count,"fps":fps,
        "width":width,"height":height,"pattern":"%06d.png","gpu_adapter":renderer.report().gpu_adapter,
        "final_camera":final_frame.camera}),
    )
}

struct FrameDirectory {
    staging: PathBuf,
    published: bool,
}

impl FrameDirectory {
    fn new(out: &Path) -> io::Result<Self> {
        match fs::symlink_metadata(out) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(metadata) if metadata.is_dir() && fs::read_dir(out)?.next().is_none() => {}
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "choose a new or empty --frames directory",
                ));
            }
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut name = out.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".replay-{}.tmp", std::process::id()));
        let staging = out.with_file_name(name);
        fs::create_dir(&staging)?;
        Ok(Self {
            staging,
            published: false,
        })
    }

    fn publish(mut self, out: &Path) -> io::Result<()> {
        #[cfg(windows)]
        if out.is_dir() {
            // Windows rename cannot replace a directory. remove_dir refuses
            // to remove contents if another process used it in the meantime.
            fs::remove_dir(out)?;
            fs::rename(&self.staging, out).inspect_err(|_| {
                let _ = fs::create_dir(out);
            })?;
        } else {
            fs::rename(&self.staging, out)?;
        }
        #[cfg(not(windows))]
        fs::rename(&self.staging, out)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for FrameDirectory {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.staging);
        }
    }
}

/// Path text with forward slashes so JSON output is the same on every OS.
fn slashed(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

fn io_diagnostic(path: &Path, error: &io::Error) -> Diagnostic {
    IO.diagnostic(&path.to_string_lossy(), "", None, error.to_string())
}

fn render_diagnostic(path: &Path, error: &RenderError) -> Diagnostic {
    let code = match error {
        RenderError::NoAdapter => GPU_MISSING,
        RenderError::Gpu(_) => GPU_ERROR,
        RenderError::Invalid(_) => RENDER,
        RenderError::Png(..) => PNG,
    };
    code.diagnostic(&path.to_string_lossy(), "", None, error.to_string())
}

fn replay_diagnostic(world: &str, error: &ReplayError) -> Diagnostic {
    let (code, file, node, line) = match error {
        ReplayError::Invalid(_) => (INPUT, world.into(), None, 1),
        ReplayError::Opening { node, .. } => (OPENING, world.into(), Some(node.as_str()), 1),
        ReplayError::EventLog { path, line, .. } => (LOG, path.to_string_lossy(), None, *line),
    };
    let mut diagnostic = code.diagnostic(&file, "", node, error.to_string());
    if let Some(source) = &mut diagnostic.source {
        source.line = line;
    }
    diagnostic
}
