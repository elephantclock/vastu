//! Vastu CLI. Piped stdout carries a single JSON report.

use clap::{Parser, Subcommand};
use serde_json::json;
use std::io::IsTerminal;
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
        Command::Explain { code } => match core::CODES.iter().find(|c| c.code == code) {
            Some(entry) => Report::new("explain", json!(entry), vec![]),
            None => usage("explain", format!("unknown code '{code}'")),
        },
        Command::Validate { world } => {
            let scene = std::fs::read_to_string(&world)
                .map_err(|e| vec![core::IO.diagnostic(&world, "", None, e.to_string())])
                .and_then(|s| {
                    vastu_schema::validate(&world, &s).map_err(|ValidationError::Invalid(ds)| ds)
                });
            match scene {
                Ok(s) => Report::new("validate", json!({"world":s.world.name}), vec![]),
                Err(ds) => Report::new("validate", json!({}), ds),
            }
        }
    }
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
            (usage("vastu", e.to_string()), json)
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
    let status = match doc.diagnostics.first() {
        _ if doc.ok => ExitCode::Ok,
        Some(d) if d.code == core::IO.code => ExitCode::Environment,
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
