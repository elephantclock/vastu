//! Vastu CLI (M0 skeleton). Every command prints exactly one JSON document to stdout.

use clap::{Parser, Subcommand};
use serde_json::json;
use std::process::ExitCode;

/// Schema version of every JSON document the CLI emits.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Parser)]
#[command(
    name = "vastu",
    version,
    about = "Agent-native world compiler (pre-alpha)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report the environment: version, OS, CPU threads.
    Doctor,
}

fn doctor() -> serde_json::Value {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    json!({
        "schema_version": SCHEMA_VERSION,
        "command": "doctor",
        "ok": true,
        "vastu_version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpu_threads": threads,
        "gpu": null,
        "notes": ["GPU probing arrives with the renderer (M3)."]
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let doc = match cli.command {
        Command::Doctor => doctor(),
    };
    println!("{doc}");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_reports_contract_fields() {
        let d = doctor();
        assert_eq!(d["schema_version"], SCHEMA_VERSION);
        assert_eq!(d["command"], "doctor");
        assert_eq!(d["ok"], true);
        assert!(d["cpu_threads"].as_u64().unwrap() >= 1);
    }
}
