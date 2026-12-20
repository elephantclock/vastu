//! Rule packs in `vastu check` and the `vastu boq` command.

use crate::{problem, read_model};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use vastu_bim::{Building, RulePack};
use vastu_build::{BuildOptions, build, plan};
use vastu_core::{self as core, Diagnostic, Report};
use vastu_rules::{self as rules, Outcome};

/// Printed with every rule section: nothing here claims code compliance.
pub(super) const LABEL: &str = "advisory, not verified — no code compliance is claimed";

fn candidates(root: &Path, pack: &str) -> Vec<PathBuf> {
    let file = format!("rules/{pack}.toml");
    let mut out = vec![root.join(&file)];
    let start = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    out.extend(start.ancestors().skip(1).map(|d| d.join(&file)));
    if let Ok(exe) = std::env::current_exe() {
        out.extend(exe.ancestors().skip(1).map(|d| d.join(&file)));
    }
    out
}

fn load(root: &Path, pack: &str) -> Result<RulePack, Vec<Diagnostic>> {
    let world_local = root.join(format!("rules/{pack}.toml"));
    let found = if world_local.is_file() {
        Some(world_local)
    } else if pack == "generic" {
        return Ok(rules::generic_pack());
    } else {
        candidates(root, pack).into_iter().find(|p| p.is_file())
    };
    let Some(path) = found else {
        return Err(vec![problem(
            "E-RULE-004",
            &format!("rules/{pack}.toml"),
            None,
            format!("rule pack '{pack}' not found"),
            "Put the pack in the world's rules/ directory or use a bundled pack such as generic.",
        )]);
    };
    rules::load_pack(&path).map_err(|errs| errs.iter().map(diag).collect())
}

fn diag(e: &rules::RuleError) -> Diagnostic {
    let mut d = problem(
        e.code.code,
        &e.file,
        None,
        &e.message,
        "Fix the rule pack field named in the message.",
    );
    if e.line > 0 {
        d.source = Some(core::SourceLoc {
            file: e.file.clone(),
            line: e.line,
            col: e.col,
        });
    }
    d
}

/// Outcome of running the building's rule packs.
pub(super) struct Section {
    pub json: Value,
    pub failed: usize,
}

/// Run the packs named by the building (default `generic` when none are named).
pub(super) fn run(root: &Path, b: &Building) -> Result<Section, Vec<Diagnostic>> {
    let names: Vec<String> = if b.rule_packs.is_empty() {
        vec!["generic".into()]
    } else {
        b.rule_packs.clone()
    };
    let mut packs = Vec::new();
    let mut errors = Vec::new();
    for n in &names {
        match load(root, n) {
            Ok(p) => packs.push(p),
            Err(e) => errors.extend(e),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let results = rules::check_building(b, &packs)
        .map_err(|errs| errs.iter().map(diag).collect::<Vec<_>>())?;
    let count = |o: Outcome| results.iter().filter(|r| r.status == o).count();
    let failures: Vec<Value> = results
        .iter()
        .filter(|r| r.status == Outcome::Fail)
        .map(|r| {
            json!({"rule": r.rule, "element": r.element, "measured": r.measured,
                   "limit": r.limit, "message": r.message, "rule_status": r.rule_status})
        })
        .collect();
    let failed = failures.len();
    Ok(Section {
        json: json!({
            "packs": names,
            "label": LABEL,
            "pass": count(Outcome::Pass),
            "fail": failed,
            "not_applicable": count(Outcome::NotApplicable),
            "failures": failures,
            "disclaimer": rules::NOT_FOR_CONSTRUCTION,
        }),
        failed,
    })
}

/// The `services` section of a check report: per-system totals and the network checks
/// (`W-SVC-*`, `E-SVC-*`) with the building's packs. Advisory: never fails a check.
pub(super) fn services(root: &Path, b: &Building) -> Option<Value> {
    if b.systems.is_empty() {
        return None;
    }
    let names: Vec<String> = if b.rule_packs.is_empty() {
        vec!["generic".into()]
    } else {
        b.rule_packs.clone()
    };
    let packs: Vec<RulePack> = names.iter().filter_map(|n| load(root, n).ok()).collect();
    let pack = rules::merge_packs(&packs);
    let findings = vastu_services::check(b, &pack);
    let mut counts = std::collections::BTreeMap::new();
    for f in &findings {
        *counts.entry(f.code).or_insert(0usize) += 1;
    }
    Some(json!({
        "label": vastu_services::PRELIMINARY,
        "advisory": true,
        "systems": vastu_services::checks::summary(b),
        "findings_by_code": counts,
        "findings": findings,
        "disclaimer": vastu_services::NOT_FOR_CONSTRUCTION,
    }))
}

/// Human rendering of the `services` section of a check report.
pub(super) fn print_services(v: &Value) {
    let systems = v["systems"].as_array().map_or(0, Vec::len);
    let findings = v["findings"].as_array().map_or(0, Vec::len);
    println!(
        "services         {systems} systems, {findings} findings ({})",
        v["label"].as_str().unwrap_or("")
    );
    for f in v["findings"].as_array().into_iter().flatten() {
        println!(
            "  {} {} {}: {}",
            f["code"].as_str().unwrap_or(""),
            f["system"].as_str().unwrap_or(""),
            f["element"].as_str().unwrap_or(""),
            f["message"].as_str().unwrap_or("")
        );
    }
}

/// Human rendering of the `rules` section of a check report.
pub(super) fn print_human(v: &Value) {
    println!(
        "rules            {} pass, {} fail, {} n.a. ({})",
        v["pass"], v["fail"], v["not_applicable"], LABEL
    );
    for f in v["failures"].as_array().into_iter().flatten() {
        println!(
            "  FAIL {} {}: measured {} limit {} - {}",
            f["rule"].as_str().unwrap_or(""),
            f["element"].as_str().unwrap_or(""),
            f["measured"],
            f["limit"],
            f["message"].as_str().unwrap_or("")
        );
    }
}

#[derive(clap::Args)]
pub(super) struct BoqOptions {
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
    /// Output directory, relative to the world directory.
    #[arg(long, default_value = ".vastu/boq")]
    out: PathBuf,
    /// Comma-separated formats: csv, xlsx.
    #[arg(long, value_delimiter = ',', default_value = "csv,xlsx")]
    format: Vec<String>,
}

pub(super) fn boq(o: BoqOptions) -> Report {
    if let Some(bad) = o
        .format
        .iter()
        .find(|f| !matches!(f.as_str(), "csv" | "xlsx"))
    {
        return crate::usage(
            "boq",
            format!("unsupported format '{bad}', choose csv or xlsx"),
        );
    }
    let model = match read_model(&o.world) {
        Ok(m) => m,
        Err(ds) => return Report::new("boq", json!({}), ds),
    };
    let root = Path::new(&o.world).parent().unwrap_or(Path::new("."));
    let output = build(plan(&model, root), BuildOptions::default());
    if !output.report.ok {
        return Report::new(
            "boq",
            json!({"world":model.world.name,"stage":"build"}),
            output.report.diagnostics,
        );
    }
    let Some(building) = output.building else {
        return Report::new(
            "boq",
            json!({}),
            vec![problem(
                "E-BOQ-001",
                &o.world,
                None,
                "the world has no building tables",
                "Add [[level]], [[wall]] and related building tables, or run boq on a world that has a building.",
            )],
        );
    };
    let bill = vastu_boq::quantities(&building);
    let stem = if building.id.is_empty() {
        "boq"
    } else {
        building.id.as_str()
    };
    let dir = root.join(&o.out);
    let mut files = Vec::new();
    let mut write = || -> std::io::Result<()> {
        fs::create_dir_all(&dir)?;
        for f in &o.format {
            let path = dir.join(format!("{stem}.{f}"));
            let bytes = if f == "csv" {
                vastu_boq::to_csv(&bill).into_bytes()
            } else {
                vastu_boq::to_xlsx(&bill)
            };
            fs::write(&path, &bytes)?;
            files.push(json!({"format": f, "path": path, "bytes": bytes.len()}));
        }
        Ok(())
    };
    if let Err(e) = write() {
        return Report::new(
            "boq",
            json!({}),
            vec![core::IO.diagnostic(
                &dir.to_string_lossy(),
                "",
                None,
                format!("cannot write BoQ: {e}"),
            )],
        );
    }
    Report::new(
        "boq",
        json!({"world": model.world.name, "items": bill.items.len(), "files": files,
               "notice": vastu_boq::QUANTITY_DISCLAIMER,
               "disclaimer": vastu_boq::ENGINEERING_DISCLAIMER}),
        vec![],
    )
}
