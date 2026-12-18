//! Vastu CLI. Piped stdout carries a single JSON report.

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
    /// Look up a diagnostic and how to fix it.
    Explain { code: String },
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
        "notes": ["GPU probing arrives with the renderer (M3)."]
    })
}

fn run(command: Command) -> Report {
    match command {
        Command::Doctor => Report::new("doctor", doctor(), vec![]),
        Command::Schema => Report::new("schema", json!({"schema":vastu_schema::schema()}), vec![]),
        Command::Explain { code } => match core::CODES
            .iter()
            .chain(vastu_build::CODES)
            .find(|c| c.code == code)
        {
            Some(entry) => Report::new("explain", json!(entry), vec![]),
            None => usage("explain", format!("unknown code '{code}'")),
        },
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
    } else if doc.ok {
        println!("{} OK", doc.command);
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
    if json || !std::io::stdout().is_terminal() {
        println!(
            "{}",
            serde_json::to_string(&doc).expect("report contains only JSON values")
        );
    } else {
        human(&doc);
    }
    let status = match doc
        .diagnostics
        .iter()
        .find(|d| d.severity == core::Severity::Error)
    {
        _ if doc.ok => ExitCode::Ok,
        Some(d) if d.code.starts_with("E-ENV-") => ExitCode::Environment,
        Some(d) if d.code.starts_with("E-SCHEMA-") => ExitCode::InvalidInput,
        _ if matches!(doc.command.as_str(), "build" | "export") => ExitCode::BuildError,
        _ => ExitCode::InvalidInput,
    };
    (status as u8).into()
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
