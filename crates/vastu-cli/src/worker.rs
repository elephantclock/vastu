//! `vastu worker`: bar bending schedule, pour cards and setting-out sheet.

use crate::{problem, read_model, usage};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use vastu_build::{BuildOptions, build, plan};
use vastu_core::{self as core, Report};
use vastu_worker::{WorkerError, documents};

/// Printed when no date is given. Fixed so output never depends on the clock.
const DEFAULT_DATE: &str = "2026-01-01";

#[derive(clap::Args)]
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
    /// Output directory, relative to the world directory.
    #[arg(long, default_value = ".vastu/worker")]
    out: PathBuf,
    /// Comma-separated formats: pdf, csv, xlsx.
    #[arg(long, value_delimiter = ',', default_value = "pdf,csv,xlsx")]
    format: Vec<String>,
    /// Date printed on every page, YYYY-MM-DD. Defaults to a fixed value, never the clock.
    #[arg(long)]
    date: Option<String>,
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn worker_problem(world: &str, e: &WorkerError) -> core::Diagnostic {
    let (code, hint) = match e {
        WorkerError::NoStructure => (
            "E-WORKER-001",
            "Add [site] soil data and a [structural] table, then run vastu worker again.",
        ),
        WorkerError::Layout { .. } => (
            "E-DRAW-003",
            "Shorten the content or split the table across pages.",
        ),
        WorkerError::Shape { .. } => (
            "E-WORKER-002",
            "Use shape code 00, 11 or 51, or extend the schedule formulas.",
        ),
    };
    problem(code, world, None, e, hint)
}

pub(super) fn run(o: Options) -> Report {
    let formats: Vec<String> = o.format.iter().map(|f| f.to_ascii_lowercase()).collect();
    if let Some(bad) = formats
        .iter()
        .find(|f| !["pdf", "csv", "xlsx"].contains(&f.as_str()))
    {
        return usage(
            "worker",
            format!("unsupported format '{bad}', choose pdf, csv or xlsx"),
        );
    }
    if let Some(date) = o.date.as_deref()
        && !valid_date(date)
    {
        return usage("worker", format!("invalid date '{date}', use YYYY-MM-DD"));
    }
    let model = match read_model(&o.world) {
        Ok(m) => m,
        Err(ds) => return Report::new("worker", json!({}), ds),
    };
    let root = Path::new(&o.world).parent().unwrap_or(Path::new("."));
    let output = build(plan(&model, root), BuildOptions::default());
    if !output.report.ok {
        return Report::new(
            "worker",
            json!({"world":model.world.name,"stage":"build"}),
            output.report.diagnostics,
        );
    }
    let Some(building) = output.building else {
        return Report::new(
            "worker",
            json!({}),
            vec![worker_problem(&o.world, &WorkerError::NoStructure)],
        );
    };
    // Date: --date, else the project date from the world file, else the fixed default.
    let date = o
        .date
        .as_deref()
        .or(building.project.date.as_deref())
        .unwrap_or(DEFAULT_DATE);
    let revision = building.project.revision_id();
    let header = building.header_lines(Some(date));
    let docs = match documents(&building) {
        Ok(d) => d,
        Err(e) => return Report::new("worker", json!({}), vec![worker_problem(&o.world, &e)]),
    };
    let dir = root.join(&o.out);
    let mut files: Vec<String> = Vec::new();
    let result = (|| -> Result<(), Box<core::Diagnostic>> {
        let io = |path: &Path, e: std::io::Error| {
            Box::new(problem(
                "E-ENV-002",
                &path.to_string_lossy(),
                None,
                e,
                "Check the output directory, permissions and available disk space.",
            ))
        };
        let wp = |e: WorkerError| Box::new(worker_problem(&o.world, &e));
        fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
        let mut write = |name: &str, bytes: Vec<u8>| -> Result<(), Box<core::Diagnostic>> {
            let path = dir.join(name);
            fs::write(&path, bytes).map_err(|e| io(&path, e))?;
            files.push(path.to_string_lossy().into_owned());
            Ok(())
        };
        // (document stem, tables, pdf pages)
        let sets = [
            (
                "bar-bending-schedule",
                docs.bbs_tables(),
                vastu_worker::bbs_pages(&docs.bbs),
            ),
            (
                "pour-cards",
                docs.pour_tables(),
                vastu_worker::pour_pages(&docs.pours),
            ),
            (
                "setting-out",
                docs.setout_tables(),
                vastu_worker::setout_pages(&docs.setting_out),
            ),
        ];
        let mut sets: Vec<(
            String,
            Vec<vastu_worker::TableDoc>,
            Vec<vastu_worker::Page>,
            bool,
        )> = sets
            .into_iter()
            .map(|(a, b, c)| (a.to_string(), b, c, false))
            .collect();
        // Services documents (w23-svc-clash): sleeves, first fix, inspection chambers.
        if let Some(sv) = &docs.services {
            for (stem, tables) in sv.sets() {
                let pages = vastu_worker::services_pages(&tables);
                sets.push((stem.to_string(), tables, pages, true));
            }
        }
        for (stem, tables, pages, mep) in &sets {
            if formats.iter().any(|f| f == "csv") {
                for t in tables {
                    write(
                        &format!("{}.csv", t.file),
                        vastu_worker::csv_with_header(t, &header).into_bytes(),
                    )?;
                }
            }
            if formats.iter().any(|f| f == "xlsx") {
                write(
                    &format!("{stem}.xlsx"),
                    vastu_worker::xlsx_with_header(tables, &header),
                )?;
            }
            if formats.iter().any(|f| f == "pdf") {
                let bytes = if *mep {
                    vastu_worker::pdf_notes(
                        &building,
                        date,
                        revision,
                        pages,
                        &[vastu_worker::MEP_NOTE],
                    )
                } else {
                    vastu_worker::pdf(&building, date, revision, pages)
                }
                .map_err(wp)?;
                write(&format!("{stem}.pdf"), bytes)?;
            }
        }
        Ok(())
    })();
    let ds: Vec<_> = result.err().map(|d| *d).into_iter().collect();
    Report::new(
        "worker",
        json!({
            "world": model.world.name,
            "date": date,
            "out": dir,
            "bars": docs.bbs.rows.len(),
            "steel_kg": (docs.bbs.total_kg * 10.0).round() / 10.0,
            "pours": docs.pours.iter().map(|p| &p.id).collect::<Vec<_>>(),
            "sleeves": docs.services.as_ref().map_or(0, |s| s.sleeves.len()),
            "chambers": docs.services.as_ref().map_or(0, |s| s.chambers.len()),
            "files": files,
        }),
        ds,
    )
}
