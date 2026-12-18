//! Vastu CLI. Piped stdout carries a single JSON report.

mod inspect;
mod new;
mod preview;
mod replay;
mod viewer;
mod watch;

use clap::{Parser, Subcommand};
use serde_json::json;
use std::{
    fs,
    io::IsTerminal,
    path::{Path, PathBuf},
    time::Instant,
};
use vastu_build::{BuildOptions, build, plan};
use vastu_core::{self as core, ExitCode, Report};
use vastu_schema::ValidationError;

#[derive(Parser)]
#[command(
    name = "vastu",
    version,
    about = "Agent-native world compiler (pre-alpha)"
)]
struct Cli {
    /// Emit a single JSON report even on a terminal.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scaffold a starter world from an embedded template.
    New {
        /// Template name, or omit it with --list.
        template: Option<String>,
        /// Destination directory. Defaults to ./<template>.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// World name written to [world].name. Defaults to the template name.
        #[arg(long)]
        name: Option<String>,
        /// List the available starter worlds.
        #[arg(long)]
        list: bool,
    },
    /// Report the environment: version, OS, CPU threads.
    Doctor,
    /// Print the JSON Schema for world.toml.
    Schema,
    /// Check the world without building geometry.
    Validate {
        #[arg(long, default_value = "world.toml")]
        world: String,
    },
    /// Compile the world, write the scene manifest, replay log and GLB.
    Build {
        #[arg(long, default_value = "world.toml")]
        world: String,
        /// Maximum number of parallel workers.
        #[arg(long)]
        jobs: Option<usize>,
        /// Include only this node and its dependencies.
        #[arg(long)]
        only: Option<String>,
        /// Include elapsed milliseconds for every node.
        #[arg(long)]
        profile: bool,
    },
    /// Build from cache and export the scene as a self-contained GLB.
    Export {
        #[arg(long, default_value = "world.toml")]
        world: String,
        #[arg(long, default_value = "glb")]
        format: String,
        /// Destination relative to the world directory.
        #[arg(long, default_value = ".vastu/out/world.glb")]
        out: PathBuf,
    },
    /// Verify dimensions, solid topology, budgets and additional assertions.
    Check {
        #[arg(long, default_value = "world.toml")]
        world: String,
        /// A verification expression or file of expressions, one per line.
        #[arg(long = "assert")]
        assertions: Vec<String>,
    },
    /// Measure a node or the distance between two nodes or [x,y,z] points.
    Measure {
        #[arg(long, default_value = "world.toml")]
        world: String,
        a: String,
        b: Option<String>,
    },
    /// Render a named camera or every camera to PNG.
    Preview {
        #[arg(long, default_value = "world.toml")]
        world: String,
        #[command(flatten)]
        options: preview::Options,
    },
    /// Start the local viewer.
    View(ViewOptions),
    /// Start the viewer and rebuild on changes.
    Watch(ViewOptions),
    /// Write a self-contained HTML viewer.
    Share {
        #[arg(long, default_value = "world.toml")]
        world: String,
        #[arg(long)]
        out: PathBuf,
        /// Maximum file size in decimal megabytes.
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u64).range(1..))]
        max_mb: u64,
        /// Maximum resolution of embedded textures.
        #[arg(long, value_enum, default_value = "medium")]
        quality: viewer::Quality,
    },
    /// Turn the build events into an offline timelapse or PNG frame sequence.
    Replay(replay::Options),
    /// Look up a diagnostic and how to fix it.
    Explain { code: String },
}

#[derive(clap::Args)]
struct ViewOptions {
    #[arg(long, default_value = "world.toml")]
    world: String,
    #[arg(long)]
    open: bool,
    #[arg(long)]
    port: Option<u16>,
}

fn doctor() -> serde_json::Value {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    json!({
        "vastu_version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpu_threads": threads,
        "gpu": null,
        "notes": ["Run preview to test the GPU adapter."]
    })
}

fn run(command: Command) -> Report {
    match command {
        Command::New {
            template,
            dir,
            name,
            list,
        } => new::run(template.as_deref(), dir.as_deref(), name.as_deref(), list),
        Command::Doctor => Report::new("doctor", doctor(), vec![]),
        Command::Schema => Report::new("schema", json!({"schema":vastu_schema::schema()}), vec![]),
        Command::Explain { code } => match core::CODES
            .iter()
            .chain(vastu_build::CODES)
            .chain(new::CODES)
            .chain(viewer::CODES)
            .chain(replay::CODES)
            .find(|c| c.code == code)
        {
            Some(entry) => Report::new("explain", json!(entry), vec![]),
            None => usage("explain", format!("unknown code '{code}'")),
        },
        Command::Check { world, assertions } => {
            with_scene("check", &world, |scene| inspect::check(scene, assertions))
        }
        Command::Measure { world, a, b } => with_scene("measure", &world, |scene| {
            inspect::measure(scene, &a, b.as_deref())
        }),
        Command::Preview { world, options } => {
            with_scene("preview", &world, |scene| preview::render(scene, options))
        }
        Command::Replay(options) => replay::run(options),
        Command::View(options) => viewer::live("view", options),
        Command::Watch(options) => viewer::live("watch", options),
        Command::Share {
            world,
            out,
            max_mb,
            quality,
        } => viewer::share(&world, &out, max_mb, quality),
        Command::Validate { world } => match read_model(&world) {
            Ok(s) => Report::new("validate", json!({"world":s.world.name}), vec![]),
            Err(ds) => Report::new("validate", json!({}), ds),
        },
        Command::Build {
            world,
            jobs,
            only,
            profile,
        } => {
            let mut opts = BuildOptions {
                only,
                ..BuildOptions::default()
            };
            if let Some(jobs) = jobs {
                opts.jobs = jobs;
            }
            compile(&world, opts, profile, None)
        }
        Command::Export { world, format, out } => {
            if format != "glb" {
                return usage(
                    "export",
                    format!("unsupported format '{format}', choose glb"),
                );
            }
            compile(&world, BuildOptions::default(), false, Some(out))
        }
    }
}

fn read_model(world: &str) -> Result<vastu_schema::SceneModel, Vec<core::Diagnostic>> {
    let text = fs::read_to_string(world)
        .map_err(|e| vec![core::IO.diagnostic(world, "", None, e.to_string())])?;
    vastu_schema::validate(world, &text).map_err(|ValidationError::Invalid(ds)| ds)
}

struct Compiled<'a> {
    root: &'a Path,
    model: vastu_schema::SceneModel,
    scene: vastu_mesh::Scene,
    seconds: f64,
}

fn with_scene(command: &str, world: &str, run: impl FnOnce(Compiled<'_>) -> Report) -> Report {
    let model = match read_model(world) {
        Ok(m) => m,
        Err(ds) => return Report::new(command, json!({}), ds),
    };
    let root = Path::new(world).parent().unwrap_or(Path::new("."));
    let start = Instant::now();
    let output = build(plan(&model, root), BuildOptions::default());
    let mut ds = output.report.diagnostics;
    if !output.report.ok {
        return Report::new(
            command,
            json!({"world":model.world.name,"stage":"build"}),
            ds,
        );
    }
    let mut report = run(Compiled {
        root,
        model,
        scene: output.scene,
        seconds: start.elapsed().as_secs_f64(),
    });
    ds.append(&mut report.diagnostics);
    report.diagnostics = ds;
    report
}

fn problem(
    code: &'static str,
    file: &str,
    node: Option<&str>,
    message: impl ToString,
    hint: &'static str,
) -> core::Diagnostic {
    core::Code {
        code,
        title: "",
        explanation: "",
        example: "",
        fix_hint: hint,
    }
    .diagnostic(file, "", node, message.to_string())
}

fn compile(world: &str, opts: BuildOptions, profile: bool, export: Option<PathBuf>) -> Report {
    let command = if export.is_some() { "export" } else { "build" };
    let start = Instant::now();
    let model = match read_model(world) {
        Ok(model) => model,
        Err(ds) => return Report::new(command, json!({}), ds),
    };
    let root = Path::new(world).parent().unwrap_or(Path::new("."));
    let output = build(plan(&model, root), opts);
    let mut report = output.report;
    let mut payload = json!({
        "world": model.world.name, "input_hash":report.input_hash,
        "output_hash":report.output_hash, "nodes":report.nodes, "totals":report.totals,
        "timing_ms":{"build":start.elapsed().as_secs_f64()*1000.},
    });
    if profile {
        payload["timing_ms"]["nodes"] = json!(output.timing_ms);
    }
    if let Some(path) = export
        && report.ok
    {
        let destination = root.join(&path);
        let glb = root.join(".vastu/out/world.glb");
        match export_glb(&glb, &destination) {
            Ok(bytes) => {
                payload["path"] = json!(destination);
                payload["bytes"] = json!(bytes);
            }
            Err(e) => {
                let mut d = core::IO.diagnostic(
                    &destination.to_string_lossy(),
                    "",
                    None,
                    format!("cannot write GLB: {e}"),
                );
                if let Some(fix) = &mut d.fix {
                    fix.explain = "Choose a writable --out path with enough free space.".into();
                }
                report.diagnostics.push(d);
            }
        }
    }
    Report::new(command, payload, report.diagnostics)
}

fn export_glb(glb: &Path, destination: &Path) -> std::io::Result<u64> {
    if destination == glb
        || destination
            .canonicalize()
            .is_ok_and(|dest| glb.canonicalize().is_ok_and(|src| src == dest))
    {
        return Ok(fs::metadata(glb)?.len());
    }
    if let Some(dir) = destination.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::copy(glb, destination)
}

fn usage(command: &str, message: String) -> Report {
    let d = core::USAGE.diagnostic("<argv>", "", None, message);
    Report::new(command, json!({}), vec![d])
}

fn human(doc: &Report) {
    if doc.command == "schema" {
        println!("{:#}", doc.payload["schema"]);
    } else if doc.ok || doc.command == "check" {
        println!("{} {}", doc.command, if doc.ok { "OK" } else { "FAILED" });
        if let Some(fields) = doc.payload.as_object() {
            for (key, value) in fields {
                match value.as_str() {
                    Some(s) => println!("{key:16} {s}"),
                    None => println!("{key:16} {value}"),
                }
            }
        }
    }
    for d in &doc.diagnostics {
        if let Some(s) = &d.source {
            print!("{}:{}:{} ", s.file, s.line, s.col);
        }
        println!("{} {}", d.code, d.message);
        if let Some(fix) = &d.fix {
            println!("  {}", fix.explain);
        }
    }
}

fn main() -> std::process::ExitCode {
    let (doc, json) = match Cli::try_parse() {
        Ok(cli) => (run(cli.command), cli.json),
        Err(e) if !e.use_stderr() => e.exit(),
        Err(e) => {
            let json = std::env::args_os().any(|a| a == "--json");
            let verb = std::env::args_os()
                .skip(1)
                .find(|arg| !arg.to_string_lossy().starts_with('-'));
            (
                usage(
                    verb.as_deref().and_then(|v| v.to_str()).unwrap_or("vastu"),
                    e.to_string(),
                ),
                json,
            )
        }
    };
    print_report(&doc, json);
    let status = match doc
        .diagnostics
        .iter()
        .find(|d| d.severity == core::Severity::Error)
    {
        _ if doc.ok => ExitCode::Ok,
        _ if doc.payload["stage"] == "build" => ExitCode::BuildError,
        _ if doc.command == "check"
            && doc.payload["summary"]["failed"]
                .as_u64()
                .is_some_and(|v| v > 0) =>
        {
            return 4.into();
        }
        Some(d)
            if d.code.starts_with("E-ENV-")
                || d.code.starts_with("E-GPU-")
                || matches!(
                    d.code,
                    "E-PNG" | "E-SERVE-IO" | "E-SERVE-THREAD" | "E-WATCH-IO" | "E-VIEW-WEB"
                ) =>
        {
            ExitCode::Environment
        }
        Some(d) if d.code.starts_with("E-SCHEMA-") => ExitCode::InvalidInput,
        _ if matches!(doc.command.as_str(), "build" | "export") => ExitCode::BuildError,
        _ => ExitCode::InvalidInput,
    };
    (status as u8).into()
}

fn print_report(doc: &Report, json: bool) {
    if json
        || matches!(doc.command.as_str(), "view" | "watch" | "share" | "replay")
        || !std::io::stdout().is_terminal()
    {
        println!(
            "{}",
            serde_json::to_string(doc).expect("report contains only JSON values")
        );
    } else {
        human(doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_reports_contract_fields() {
        let d = json!(run(Command::Doctor));
        assert_eq!(d["schema_version"], 1);
        assert_eq!(d["command"], "doctor");
        assert_eq!(d["ok"], true);
        assert!(d["cpu_threads"].as_u64().unwrap() >= 1);
    }
}
