//! Vastu CLI. Piped stdout carries a single JSON report.

mod drawings;
mod inspect;
mod new;
mod preview;
mod replay;
mod rules;
mod viewer;
mod watch;
mod worker;

use clap::{CommandFactory, Parser, Subcommand};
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
    about = "Agent-native world compiler (pre-alpha)",
    after_help = "Example: vastu new minaret --dir ./my-world",
    disable_help_subcommand = true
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
    #[command(
        alias = "init",
        after_help = "Example: vastu new minaret --dir ./my-world"
    )]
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
    #[command(alias = "env", after_help = "Example: vastu doctor --json")]
    Doctor,
    /// Print the JSON Schema for build.toml.
    #[command(alias = "json-schema", after_help = "Example: vastu schema --json")]
    Schema,
    /// Check the world without building geometry.
    #[command(
        alias = "check-input",
        after_help = "Example: vastu validate --file build.toml"
    )]
    Validate {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
        world: String,
    },
    /// Compile the world, write the scene manifest, replay log and GLB.
    #[command(
        alias = "compile",
        after_help = "Example: vastu build --jobs 4 --profile"
    )]
    Build {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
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
    /// Build from cache and export the scene as a self-contained GLB, or the building as IFC4.
    #[command(
        alias = "pack",
        after_help = "Example: vastu export --format glb --out world.glb\nExample: vastu export --format ifc --out villa.ifc"
    )]
    Export {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
        world: String,
        #[arg(long, default_value = "glb")]
        format: String,
        /// Destination relative to the world directory.
        #[arg(long, default_value = ".vastu/out/world.glb")]
        out: PathBuf,
    },
    /// Verify dimensions, solid topology, budgets and additional assertions.
    #[command(
        alias = "verify",
        after_help = "Example: vastu check --assert 'top(dome) == 64'\nExample: vastu check --file examples/villa/build.toml --strict-rules"
    )]
    Check {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
        world: String,
        /// A verification expression or file of expressions, one per line.
        #[arg(long = "assert")]
        assertions: Vec<String>,
        /// Make failures of default or unverified rules fail the check (they are advisory otherwise).
        #[arg(long)]
        strict_rules: bool,
    },
    /// Write the bill of quantities as CSV and XLSX (estimates, not for tender).
    #[command(
        alias = "quantities",
        after_help = "Example: vastu boq --file examples/villa/build.toml --format csv,xlsx"
    )]
    Boq(rules::BoqOptions),
    /// Measure a node or the distance between two nodes or [x,y,z] points.
    #[command(alias = "inspect", after_help = "Example: vastu measure dome")]
    Measure {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
        world: String,
        a: String,
        b: Option<String>,
    },
    /// Render a named camera or every camera to PNG.
    #[command(
        alias = "render",
        after_help = "Example: vastu preview --camera front --size 1280x720"
    )]
    Preview {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
        world: String,
        #[command(flatten)]
        options: preview::Options,
    },
    /// Draw plans, sections, elevations and schedules as PDF, SVG and DXF sheets.
    #[command(
        alias = "sheets",
        after_help = "Example: vastu drawings --file examples/villa/build.toml --format pdf,svg --sheet A-101"
    )]
    Drawings(drawings::Options),
    /// Write site-worker documents: bar bending schedule, pour cards and setting-out.
    #[command(
        after_help = "Example: vastu worker --file examples/villa/build.toml --format pdf,csv,xlsx"
    )]
    Worker(worker::Options),
    /// Start the local viewer.
    #[command(alias = "serve", after_help = "Example: vastu view --open --port 8080")]
    View(ViewOptions),
    /// Start the viewer and rebuild on changes.
    #[command(alias = "dev", after_help = "Example: vastu watch --port 8080")]
    Watch(ViewOptions),
    /// Write a self-contained HTML viewer.
    #[command(alias = "bundle", after_help = "Example: vastu share --out world.html")]
    Share {
        /// Path to the build file. Default: build.toml in the current directory.
        #[arg(
            short = 'f',
            long = "file",
            alias = "world",
            value_name = "PATH",
            default_value = "",
            hide_default_value = true
        )]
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
    #[command(
        alias = "timelapse",
        after_help = "Example: vastu replay --out replay.html"
    )]
    Replay(replay::Options),
    /// Look up a diagnostic and how to fix it.
    #[command(alias = "why", after_help = "Example: vastu explain E-SCHEMA-004")]
    Explain {
        /// Diagnostic code to explain. Use --list to enumerate every code.
        code: Option<String>,
        /// List all diagnostic codes grouped by family.
        #[arg(long, conflicts_with = "code")]
        list: bool,
    },
    /// Show the top-level or command-specific help.
    #[command(alias = "h", after_help = "Example: vastu help build")]
    Help {
        /// Command whose help should be shown.
        command: Option<String>,
    },
}

#[derive(clap::Args)]
struct ViewOptions {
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

impl Command {
    /// The build-file argument of every command that reads one.
    fn file_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Validate { world }
            | Self::Build { world, .. }
            | Self::Export { world, .. }
            | Self::Check { world, .. }
            | Self::Measure { world, .. }
            | Self::Preview { world, .. }
            | Self::Share { world, .. } => Some(world),
            Self::View(o) | Self::Watch(o) => Some(&mut o.world),
            Self::Boq(o) => Some(&mut o.world),
            Self::Drawings(o) => Some(&mut o.world),
            Self::Worker(o) => Some(&mut o.world),
            Self::Replay(o) => Some(&mut o.world),
            Self::New { .. }
            | Self::Doctor
            | Self::Schema
            | Self::Explain { .. }
            | Self::Help { .. } => None,
        }
    }
}

/// The old file name, still read when no build.toml exists.
const OLD_FILE: &str = "world.toml";
const BUILD_FILE: &str = "build.toml";

/// Pick the build file. An explicit `--file` is used as given. Otherwise `build.toml` in the
/// current directory; the old `world.toml` is accepted with a warning. Returns the path and the
/// warnings to attach to the report.
fn resolve_file(
    explicit: &str,
    dir: &Path,
) -> Result<(String, Vec<core::Diagnostic>), Box<core::Diagnostic>> {
    if !explicit.is_empty() {
        return Ok((explicit.to_owned(), vec![]));
    }
    let new = dir.join(BUILD_FILE).is_file();
    let old = dir.join(OLD_FILE).is_file();
    match (new, old) {
        (true, false) => Ok((BUILD_FILE.into(), vec![])),
        (true, true) => Ok((
            BUILD_FILE.into(),
            vec![core::FILE_BOTH.diagnostic(
                OLD_FILE,
                "",
                None,
                "both build.toml and world.toml exist; using build.toml and ignoring world.toml. Delete or rename world.toml".into(),
            )],
        )),
        (false, true) => Ok((
            OLD_FILE.into(),
            vec![core::FILE_OLD_NAME.diagnostic(
                OLD_FILE,
                "",
                None,
                "world.toml is the old name; rename it to build.toml".into(),
            )],
        )),
        (false, false) => Err(Box::new(core::NO_BUILD_FILE.diagnostic(
            BUILD_FILE,
            "",
            None,
            "no build.toml in the current directory (and no world.toml); pass --file <PATH>, run from the folder that holds build.toml, or create one with vastu new".into(),
        ))),
    }
}

fn run(mut command: Command) -> Report {
    let mut warnings = vec![];
    if let Some(file) = command.file_mut() {
        match resolve_file(file, Path::new(".")) {
            Ok((path, found)) => {
                *file = path;
                warnings = found;
            }
            Err(d) => {
                let name = match &command {
                    Command::Validate { .. } => "validate",
                    Command::Build { .. } => "build",
                    Command::Export { .. } => "export",
                    Command::Check { .. } => "check",
                    Command::Measure { .. } => "measure",
                    Command::Preview { .. } => "preview",
                    Command::Share { .. } => "share",
                    Command::View(_) => "view",
                    Command::Watch(_) => "watch",
                    Command::Boq(_) => "boq",
                    Command::Drawings(_) => "drawings",
                    Command::Worker(_) => "worker",
                    Command::Replay(_) => "replay",
                    _ => "vastu",
                };
                return Report::new(name, json!({}), vec![*d]);
            }
        }
    }
    for w in &warnings {
        eprintln!("warning: {} {}", w.code, w.message);
    }
    let mut report = run_command(command);
    report.diagnostics.splice(0..0, warnings);
    report
}

fn run_command(command: Command) -> Report {
    // Keep module-local registries linked for callers that use those modules directly;
    // the user-facing explain index is the complete core registry below.
    let _ = (new::CODES, viewer::CODES, replay::CODES);
    match command {
        Command::New {
            template,
            dir,
            name,
            list,
        } => new::run(template.as_deref(), dir.as_deref(), name.as_deref(), list),
        Command::Doctor => Report::new("doctor", doctor(), vec![]),
        Command::Schema => Report::new("schema", json!({"schema":vastu_schema::schema()}), vec![]),
        Command::Explain { code, list } => {
            if list {
                let mut families = std::collections::BTreeMap::<String, Vec<core::Code>>::new();
                for entry in core::CODES {
                    families
                        .entry(family(entry.code).to_owned())
                        .or_default()
                        .push(*entry);
                }
                for entries in families.values_mut() {
                    entries.sort_by_key(|entry| entry.code);
                }
                Report::new("explain", json!({"families": families}), vec![])
            } else {
                match code {
                    Some(code) => match core::CODES.iter().find(|c| c.code == code) {
                        Some(entry) => Report::new("explain", json!(entry), vec![]),
                        None => usage("explain", format!("unknown code '{code}'")),
                    },
                    None => usage("explain", "supply a code or use --list".into()),
                }
            }
        }
        Command::Help { command } => match command_help(command.as_deref()) {
            Ok(help) => Report::new(
                "help",
                json!({"target": command.unwrap_or_else(|| "vastu".into()), "help": help}),
                vec![],
            ),
            Err(message) => Report::new(
                "help",
                json!({}),
                vec![core::CLI_HELP.diagnostic("<argv>", "", None, message)],
            ),
        },
        Command::Check {
            world,
            assertions,
            strict_rules,
        } => with_scene("check", &world, |scene| {
            inspect::check(scene, assertions, strict_rules)
        }),
        Command::Boq(options) => rules::boq(options),
        Command::Measure { world, a, b } => with_scene("measure", &world, |scene| {
            inspect::measure(scene, &a, b.as_deref())
        }),
        Command::Preview { world, options } => {
            with_scene("preview", &world, |scene| preview::render(scene, options))
        }
        Command::Drawings(options) => drawings::run(options),
        Command::Worker(options) => worker::run(options),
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
            Ok(s) => Report::new("validate", json!({"world":s.world.name}), s.warnings()),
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
        Command::Export { world, format, out } => match format.as_str() {
            "glb" => compile(&world, BuildOptions::default(), false, Some(out)),
            "ifc" => {
                let out = if out == Path::new(".vastu/out/world.glb") {
                    PathBuf::from(".vastu/out/world.ifc")
                } else {
                    out
                };
                export_ifc(&world, &out)
            }
            _ => usage(
                "export",
                format!("unsupported format '{format}', choose glb or ifc"),
            ),
        },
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
    measurement_targets: std::collections::BTreeMap<String, Vec<String>>,
    openings: Vec<vastu_build::OpeningVolume>,
    building: Option<vastu_bim::Building>,
    watertight_exclusions: std::collections::BTreeMap<String, String>,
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
        measurement_targets: output.measurement_targets,
        openings: output.openings,
        building: output.building,
        watertight_exclusions: output.watertight_exclusions,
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

/// Write the world's building as IFC4 (STEP). Scenery-only worlds have nothing to export.
fn export_ifc(world: &str, out: &Path) -> Report {
    let model = match read_model(world) {
        Ok(model) => model,
        Err(ds) => return Report::new("export", json!({}), ds),
    };
    let root = Path::new(world).parent().unwrap_or(Path::new("."));
    let output = build(plan(&model, root), BuildOptions::default());
    if !output.report.ok {
        return Report::new(
            "export",
            json!({"world":model.world.name,"stage":"build"}),
            output.report.diagnostics,
        );
    }
    let Some(building) = output.building else {
        return Report::new(
            "export",
            json!({"world":model.world.name}),
            vec![problem(
                "E-IFC-001",
                world,
                None,
                "the world has no building tables, so there is nothing to write as IFC",
                "Add [[level]], [[wall]] and related building tables, or export --format glb.",
            )],
        );
    };
    let destination = root.join(out);
    let options = vastu_ifc::IfcOptions {
        timestamp: building.project.date.as_ref().map_or_else(
            || vastu_ifc::IfcOptions::default().timestamp,
            |date| format!("{date}T00:00:00"),
        ),
        file_name: destination
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "world.ifc".into()),
        ..Default::default()
    };
    let text = match vastu_ifc::write_ifc(&building, &options) {
        Ok(text) => text,
        Err(e) => {
            let d = e.code().diagnostic(world, "", None, e.to_string());
            return Report::new("export", json!({"world":model.world.name}), vec![d]);
        }
    };
    let written = destination
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&destination, text.as_bytes()));
    if let Err(e) = written {
        let d = vastu_core::IFC_WRITE.diagnostic(
            &destination.to_string_lossy(),
            "",
            None,
            format!("cannot write IFC: {e}"),
        );
        return Report::new("export", json!({"world":model.world.name}), vec![d]);
    }
    Report::new(
        "export",
        json!({"world":model.world.name,"format":"ifc","schema":"IFC4","path":destination,"bytes":text.len(),
            "note":"Not for construction: requires review and stamp by a licensed engineer."}),
        vec![],
    )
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

fn family(code: &str) -> &str {
    code.split('-')
        .next()
        .zip(code.split('-').nth(1))
        .map_or(code, |(severity, area)| {
            // The returned slice is taken from `code`, so this is allocation-free and stable.
            &code[..severity.len() + 1 + area.len()]
        })
}

fn command_help(name: Option<&str>) -> Result<String, String> {
    let mut root = Cli::command();
    let Some(name) = name else {
        return Ok(root.render_help().to_string());
    };
    root.find_subcommand(name)
        .map(|command| command.clone().render_help().to_string())
        .ok_or_else(|| format!("unknown command '{name}', run vastu --help"))
}

fn human(doc: &Report) {
    if doc.command == "help" {
        if let Some(help) = doc.payload["help"].as_str() {
            print!("{help}");
        }
    } else if doc.command == "schema" {
        println!("{:#}", doc.payload["schema"]);
    } else if doc.ok || doc.command == "check" {
        println!("{} {}", doc.command, if doc.ok { "OK" } else { "FAILED" });
        if let Some(fields) = doc.payload.as_object() {
            for (key, value) in fields {
                if key == "rules" {
                    rules::print_human(value);
                    continue;
                }
                if key == "services" {
                    rules::print_services(value);
                    continue;
                }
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
