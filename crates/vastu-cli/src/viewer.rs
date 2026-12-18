use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use serde_json::json;
use vastu_build::{BuildOptions, BuildOutput, build, plan};
use vastu_core::{self as core, Code, Diagnostic, Report};
use vastu_serve::{ServeOptions, serve};
use vastu_viewer::{ShareOptions, ViewerScene, encode_with_textures, load_textures, share_html};

use crate::{ViewOptions, print_report, read_model, watch};

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum Quality {
    Low,
    Medium,
    High,
}

impl From<Quality> for vastu_viewer::Quality {
    fn from(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self::Tier1,
            Quality::Medium => Self::Tier2,
            Quality::High => Self::Tier3,
        }
    }
}

const SHARE_SIZE: Code = code(
    "E-SHARE-SIZE",
    "Share exceeds the size limit",
    "The complete HTML, including inlined assets, exceeds the requested byte limit.",
    "Choose a lower --quality, use fewer textures, or raise --max-mb.",
);
const FORMAT: Code = code(
    "E-VSCN-001",
    "Unsupported viewer data",
    "The scene or patch could not be encoded or decoded.",
    "Regenerate the data with a compatible Vastu viewer or reduce the scene size.",
);
const INVALID: Code = code(
    "E-VSCN-002",
    "Invalid viewer scene",
    "The scene contains data or references the viewer cannot render.",
    "Correct the scene data or references at the reported location.",
);
const TEXTURE: Code = code(
    "E-VSCN-003",
    "Unreadable viewer texture",
    "The viewer could not load or convert a texture.",
    "Supply a readable PNG or JPEG under the world’s .vastu/library directory.",
);
const WEB: Code = code(
    "E-VIEW-WEB",
    "Browser viewer unavailable",
    "The embedded browser resources are missing or incompatible.",
    "Run crates/vastu-viewer/build-web.sh and rebuild the CLI.",
);
const SERVE_IO: Code = code(
    "E-SERVE-IO",
    "Local viewer I/O failure",
    "The server or watcher could not start or access a local resource.",
    "Check local port availability and system resources.",
);
const WORKER: Code = code(
    "E-SERVE-THREAD",
    "Local viewer worker stopped",
    "A server or watcher worker ended unexpectedly.",
    "Restart the local viewer.",
);
const WATCH_IO: Code = code(
    "E-WATCH-IO",
    "Cannot inspect watched path",
    "The watcher could not check a source path for changes.",
    "Check file permissions and parent directories.",
);
const WATCH_PATH: Code = code(
    "E-WATCH-PATH",
    "Watch list is empty",
    "The watcher received no source paths.",
    "Provide a world file with --world.",
);
const BROWSER: Code = code(
    "W-VIEW-OPEN",
    "Could not open browser",
    "The system browser launcher was unavailable or failed.",
    "Open the reported URL manually.",
);

pub(crate) const CODES: &[Code] = &[
    SHARE_SIZE, FORMAT, INVALID, TEXTURE, WEB, SERVE_IO, WORKER, WATCH_IO, WATCH_PATH, BROWSER,
];

const fn code(
    code: &'static str,
    title: &'static str,
    explanation: &'static str,
    fix_hint: &'static str,
) -> Code {
    Code {
        code,
        title,
        explanation,
        example: "vastu view --world world.toml",
        fix_hint,
    }
}

pub(crate) fn root(world: &str) -> &Path {
    Path::new(world)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub(crate) fn compile(command: &str, world: &str) -> Result<(BuildOutput, PathBuf), Report> {
    let model = read_model(world).map_err(|ds| Report::new(command, json!({}), ds))?;
    let graph = plan(&model, root(world));
    let output = build(&graph, BuildOptions::default());
    if !output.report.ok {
        return Err(Report::new(
            command,
            json!({"world":model.world.name,"stage":"build"}),
            output.report.diagnostics,
        ));
    }
    Ok((output, graph.asset_root))
}

pub(crate) fn share(world: &str, out: &Path, max_mb: u64, quality: Quality) -> Report {
    let command = "share";
    let (output, asset_root) = match compile(command, world) {
        Ok(compiled) => compiled,
        Err(report) => return report,
    };
    let destination = root(world).join(out);
    let options = ShareOptions {
        max_mb: max_mb as f64,
        quality: quality.into(),
    };
    let mut diagnostics = output.report.diagnostics;
    let (html, report) = match share_html(&output.scene, asset_root, &options) {
        Ok(result) => result,
        Err(error) => {
            diagnostics.push(viewer_diagnostic(&destination.to_string_lossy(), &error));
            return Report::new(command, json!({}), diagnostics);
        }
    };
    if let Err(error) = write_html(&destination, html.as_bytes()) {
        diagnostics.push(crate::problem(
            core::IO.code,
            &destination.to_string_lossy(),
            None,
            format!("cannot write HTML: {error}"),
            "Choose a writable --out path with enough free space.",
        ));
        return Report::new(command, json!({}), diagnostics);
    }
    let parts: Vec<_> = report
        .parts
        .into_iter()
        .map(|part| json!({"name":part.name,"bytes":part.bytes}))
        .collect();
    Report::new(
        command,
        json!({
            "world":output.scene.name,
            "path":destination,
            "bytes":report.bytes,
            "max_mb":max_mb,
            "parts":parts,
        }),
        diagnostics,
    )
}

pub(crate) fn write_html(path: &Path, html: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|path| !path.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    // Keep any previous share intact until the new file has been fully written.
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temporary)?;
    let written = file.write_all(html);
    drop(file);
    written
        .and_then(|()| fs::rename(&temporary, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(temporary);
        })
}

pub(crate) fn live(command: &str, options: ViewOptions) -> Report {
    let ViewOptions { world, open, port } = options;
    let watcher = if command == "watch" {
        match watch::Sources::new(&world) {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                return Report::new(command, json!({}), vec![serve_diagnostic(&world, &error)]);
            }
        }
    } else {
        None
    };
    let (output, asset_root) = match compile(command, &world) {
        Ok(compiled) => compiled,
        Err(report) => return report,
    };
    let mut diagnostics = output.report.diagnostics;
    let start = || {
        let textures = load_textures(&output.scene, asset_root)?;
        let bytes = encode_with_textures(&output.scene, &textures)?;
        let server = serve(
            bytes,
            ServeOptions {
                port: port.unwrap_or(0),
            },
        )?;
        Ok::<_, vastu_serve::Error>((server, textures))
    };
    let (server, textures) = match start() {
        Ok(started) => started,
        Err(error) => {
            diagnostics.push(serve_diagnostic(&world, &error));
            return Report::new(command, json!({}), diagnostics);
        }
    };
    print_report(
        &Report::new(
            command,
            json!({"url":server.url(),"world":output.scene.name}),
            diagnostics,
        ),
        true,
    );
    if open && let Err(error) = open_browser(server.url()) {
        let diagnostic = BROWSER.diagnostic(server.url(), "", None, error.to_string());
        log_report(&Report::new(command, json!({}), vec![diagnostic]));
    }
    if let Some(watcher) = watcher {
        watcher.run(
            &world,
            &server,
            ViewerScene {
                scene: output.scene,
                textures,
            },
            output.report.nodes,
        );
    }
    loop {
        thread::park();
    }
}

fn open_browser(url: &str) -> std::io::Result<()> {
    let executable = match std::env::consts::OS {
        "macos" => "open",
        "linux" => "xdg-open",
        _ => {
            return Err(std::io::Error::other(
                "no browser launcher for this platform",
            ));
        }
    };
    let status = Command::new(executable)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "{executable} exited with {status}"
        )))
    }
}

pub(crate) fn viewer_diagnostic(file: &str, error: &vastu_viewer::Error) -> Diagnostic {
    use vastu_viewer::Error::*;
    let (code, location) = match error {
        Format(..) => (FORMAT, file),
        Invalid(_) | Render(_) => (INVALID, file),
        Texture(path, _) => (TEXTURE, path.as_str()),
        WebAssets(_) => (WEB, "web/pkg"),
        ShareSize { .. } => (SHARE_SIZE, file),
    };
    code.diagnostic(location, "", None, error.to_string())
}

pub(crate) fn serve_diagnostic(file: &str, error: &vastu_serve::Error) -> Diagnostic {
    use vastu_serve::Error::*;
    let (code, location) = match error {
        Viewer(error) => return viewer_diagnostic(file, error),
        Io(..) => (SERVE_IO, file.into()),
        Worker(_) => (WORKER, file.into()),
        Watch(path, _) => (WATCH_IO, path.to_string_lossy()),
        NoPaths => (WATCH_PATH, file.into()),
    };
    code.diagnostic(&location, "", None, error.to_string())
}

pub(crate) fn log_report(report: &Report) {
    eprintln!(
        "{}",
        serde_json::to_string(report).expect("report contains only JSON values")
    );
}
