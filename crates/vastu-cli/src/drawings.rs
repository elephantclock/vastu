//! `vastu drawings`: render the building's sheets to PDF, SVG and DXF.

use crate::{problem, read_model, usage};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use vastu_bim::{Building, Compass, ScheduleOf, Sheet as Definition, SheetView};
use vastu_build::{BuildOptions, build, plan};
use vastu_core::{self as core, Report};
use vastu_draw::{DrawError, Sheet};

/// Printed when the world supplies no date. Fixed so output never depends on the clock.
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
    #[arg(long, default_value = ".vastu/drawings")]
    out: PathBuf,
    /// Comma-separated formats: pdf, svg, dxf.
    #[arg(long, value_delimiter = ',', default_value = "pdf,svg,dxf")]
    format: Vec<String>,
    /// Draw only this sheet ID. Repeat for several.
    #[arg(long = "sheet")]
    sheets: Vec<String>,
    /// Date printed on every sheet, YYYY-MM-DD. Defaults to a fixed value, never the clock.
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

/// Sheets for a building with no `[[sheet]]` tables: a plan per level, a section through the
/// first stair (or the building middle), four elevations and three schedules.
fn default_sheets(b: &Building) -> Vec<Definition> {
    let sheet = |id: &str, title: &str, paper: &str, scale, view| Definition {
        id: id.into(),
        title: title.into(),
        paper: paper.into(),
        scale,
        view,
    };
    let mut out = Vec::new();
    if let Some(l) = b.levels.first() {
        out.push(sheet(
            "A-100",
            "Site plan",
            "A1",
            100,
            SheetView::Plan {
                level: l.id.clone(),
                cut_height: 1.2,
            },
        ));
    }
    for (i, l) in b.levels.iter().enumerate() {
        out.push(sheet(
            &format!("A-1{:02}", i + 1),
            &format!("{} plan", l.name),
            "A1",
            50,
            SheetView::Plan {
                level: l.id.clone(),
                cut_height: 1.2,
            },
        ));
    }
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for w in &b.walls {
        for p in [w.start, w.end] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    if lo[0] <= hi[0] {
        let x = b
            .stairs
            .first()
            .map_or((lo[0] + hi[0]) / 2.0, |s| s.origin[0]);
        out.push(sheet(
            "A-201",
            "Section A-A",
            "A1",
            50,
            SheetView::Section {
                from: [x, lo[1] - 1.0],
                to: [x, hi[1] + 1.0],
            },
        ));
    }
    for (n, (c, name)) in [
        (Compass::South, "South"),
        (Compass::North, "North"),
        (Compass::East, "East"),
        (Compass::West, "West"),
    ]
    .into_iter()
    .enumerate()
    {
        out.push(sheet(
            &format!("A-30{}", n + 1),
            &format!("{name} elevation"),
            "A1",
            50,
            SheetView::Elevation { facing: c },
        ));
    }
    for (n, (of, name)) in [
        (ScheduleOf::Rooms, "Room"),
        (ScheduleOf::Doors, "Door"),
        (ScheduleOf::Windows, "Window"),
    ]
    .into_iter()
    .enumerate()
    {
        out.push(sheet(
            &format!("A-60{}", n + 1),
            &format!("{name} schedule"),
            "A3",
            50,
            SheetView::Schedule { of },
        ));
    }
    out
}

/// Rule packs are named by the building but their values are not loaded here, so none can be
/// shown as verified.
fn rule_notes(b: &Building) -> Vec<String> {
    if b.rule_packs.is_empty() {
        vec!["No rule pack applied; no code compliance is claimed.".into()]
    } else {
        vec![format!(
            "Rule packs {} are not verified against a licensed source; no code compliance is claimed.",
            b.rule_packs.join(", ")
        )]
    }
}

/// Board schedules for the single-line sheets: the electrical design with the building's rule
/// packs. Empty when the building has no circuits (the sheets then read the building).
fn services_data(root: &Path, b: &Building) -> vastu_draw::ServicesData {
    use vastu_draw::{BoardData, CircuitData};
    let pack = vastu_rules::load_named(root, &b.rule_packs);
    let chambers = if b.systems.is_empty() {
        Vec::new()
    } else {
        vastu_services::report(b, &pack)["drainage"][0]["chambers"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| {
                        Some(vastu_draw::ChamberData {
                            id: c["id"].as_str()?.to_string(),
                            cover_m: c["cover_level_m"].as_f64()?,
                            invert_m: c["invert_level_m"].as_f64()?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    if b.circuits.is_empty() {
        return vastu_draw::ServicesData {
            boards: Vec::new(),
            chambers,
        };
    }
    let report = vastu_services::electrical::analyze(b, &pack);
    let boards = report
        .boards
        .iter()
        .map(|r| BoardData {
            id: r.id.clone(),
            level: r.level.clone(),
            parent: report
                .single_line
                .iter()
                .find(|n| n.board == r.id)
                .and_then(|n| n.parent.clone()),
            ways: r.ways,
            incomer_a: r.incomer_a,
            submain: r.submain.as_ref().map(|s| (s.cable.clone(), s.length_m)),
            demand_a: r.demand_a,
            circuits: r
                .circuits
                .iter()
                .map(|c| CircuitData {
                    id: c.id.clone(),
                    way: c.way,
                    purpose: c.purpose.clone(),
                    device_a: c.device_a,
                    rcd: c.rcd.clone(),
                    cable: c.cable.clone(),
                    length_m: c.length_m,
                    design_a: c.design_a,
                    connected_w: c.connected_w,
                    devices: c.devices,
                })
                .collect(),
        })
        .collect();
    vastu_draw::ServicesData { boards, chambers }
}

fn draw_problem(world: &str, e: &DrawError) -> core::Diagnostic {
    let (code, node, hint) = match e {
        DrawError::Invalid { location, .. } => (
            "E-DRAW-001",
            location.clone(),
            "Correct the model element or sheet field named in the message.",
        ),
        DrawError::Unsupported { sheet, .. } => (
            "E-DRAW-002",
            sheet.clone(),
            "Select a plan, section, elevation or supported schedule.",
        ),
        DrawError::Layout { sheet, .. } => (
            "E-DRAW-003",
            sheet.clone(),
            "Use larger paper, a larger scale denominator or shorter annotations.",
        ),
    };
    problem(code, world, Some(&node), e, hint)
}

pub(super) fn run(o: Options) -> Report {
    let fail = |ds| Report::new("drawings", json!({}), ds);
    let formats: Vec<&str> = ["pdf", "svg", "dxf"]
        .into_iter()
        .filter(|f| o.format.iter().any(|x| x.eq_ignore_ascii_case(f)))
        .collect();
    if let Some(bad) = o
        .format
        .iter()
        .find(|x| !["pdf", "svg", "dxf"].contains(&x.to_ascii_lowercase().as_str()))
    {
        return usage(
            "drawings",
            format!("unsupported format '{bad}', choose pdf, svg or dxf"),
        );
    }
    if let Some(date) = o.date.as_deref()
        && !valid_date(date)
    {
        return usage("drawings", format!("invalid date '{date}', use YYYY-MM-DD"));
    }
    let model = match read_model(&o.world) {
        Ok(m) => m,
        Err(ds) => return fail(ds),
    };
    let root = Path::new(&o.world).parent().unwrap_or(Path::new("."));
    let output = build(plan(&model, root), BuildOptions::default());
    if !output.report.ok {
        return Report::new(
            "drawings",
            json!({"world":model.world.name,"stage":"build"}),
            output.report.diagnostics,
        );
    }
    let Some(building) = output.building else {
        return fail(vec![problem(
            "E-DRAW-004",
            &o.world,
            None,
            "the world has no building tables",
            "Add [[level]], [[wall]] and related building tables, or draw a world that has a building.",
        )]);
    };
    // Date: --date, else the project date from the world file, else the fixed default.
    let date = o
        .date
        .as_deref()
        .or(building.project.date.as_deref())
        .unwrap_or(DEFAULT_DATE);
    let revision = building.project.revision_id();
    let definitions = if building.sheets.is_empty() {
        default_sheets(&building)
    } else {
        building.sheets.clone()
    };
    let selected: Vec<&Definition> = if o.sheets.is_empty() {
        definitions.iter().collect()
    } else {
        let mut picked = Vec::new();
        for id in &o.sheets {
            match definitions.iter().find(|d| &d.id == id) {
                Some(d) => picked.push(d),
                None => {
                    let known: Vec<_> = definitions.iter().map(|d| d.id.as_str()).collect();
                    return usage(
                        "drawings",
                        format!("unknown sheet '{id}', choose from {}", known.join(", ")),
                    );
                }
            }
        }
        picked
    };
    let notes = rule_notes(&building);
    let data = services_data(root, &building);
    let mut sheets = Vec::new();
    for d in &selected {
        match Sheet::from_building_with(&building, d, date, revision, &notes, &data) {
            Ok(s) => sheets.push(s),
            Err(e) => return fail(vec![draw_problem(&o.world, &e)]),
        }
    }
    if sheets.is_empty() || formats.is_empty() {
        return usage("drawings", "nothing to draw: no sheets or formats".into());
    }
    let dir = root.join(&o.out);
    let mut files = Vec::new();
    let mut write = |name: String, bytes: Vec<u8>| -> Result<(), Box<core::Diagnostic>> {
        let path = dir.join(&name);
        fs::create_dir_all(&dir)
            .and_then(|()| fs::write(&path, bytes))
            .map_err(|e| {
                Box::new(problem(
                    "E-ENV-002",
                    &path.to_string_lossy(),
                    None,
                    e,
                    "Check the output directory, permissions and available disk space.",
                ))
            })?;
        files.push(path.to_string_lossy().into_owned());
        Ok(())
    };
    let result = (|| -> Result<(), Box<core::Diagnostic>> {
        if formats.contains(&"pdf") {
            let pdf = vastu_draw::pdf(&sheets).map_err(|e| Box::new(draw_problem(&o.world, &e)))?;
            write("sheet-set.pdf".into(), pdf)?;
        }
        for s in &sheets {
            let id = &s.info.id;
            if formats.contains(&"svg") {
                let svg = vastu_draw::svg(s).map_err(|e| Box::new(draw_problem(&o.world, &e)))?;
                write(format!("{id}.svg"), svg.into_bytes())?;
            }
            if formats.contains(&"dxf") {
                let dxf = vastu_draw::dxf(s).map_err(|e| Box::new(draw_problem(&o.world, &e)))?;
                write(format!("{id}.dxf"), dxf.into_bytes())?;
            }
        }
        Ok(())
    })();
    let ds: Vec<_> = result.err().map(|d| *d).into_iter().collect();
    Report::new(
        "drawings",
        json!({
            "world": model.world.name,
            "date": date,
            "out": dir,
            "sheets": sheets.iter().map(|s| &s.info.id).collect::<Vec<_>>(),
            "files": files,
        }),
        ds,
    )
}
