//! Services site documents (w23-svc-clash): sleeve schedule, first-fix checklists per level
//! and an inspection chamber setting-out table.
//!
//! Preliminary: requires MEP engineer design and stamp. Not for construction: requires
//! review and stamp by a licensed engineer. Test values are `practice` unless a source id
//! is shown; the RAK ids are proxies and not verified.

use crate::export::{Page, TableDoc, n, t};
use crate::{Pour, WorkerError};
use std::collections::BTreeMap;
use vastu_bim::{Building, SystemKind};
use vastu_services::clash::Sleeve;

/// Printed on every services document.
pub const MEP_NOTE: &str = vastu_services::PRELIMINARY;

/// One row of the sleeve schedule.
#[derive(Clone, Debug, PartialEq)]
pub struct SleeveRow {
    /// Sleeve id.
    pub id: String,
    /// Pour card the sleeve is cast into, or a note for walls.
    pub pour: String,
    /// Host kind (`beam`, `ground_beam`, `slab`, `wall`).
    pub host_kind: String,
    /// Host element id.
    pub host: String,
    /// Level of the host.
    pub level: String,
    /// System and run.
    pub run: String,
    /// Plot coordinates (E, N) and level (m).
    pub at: [f64; 3],
    /// Axis of the run through the sleeve.
    pub axis: String,
    /// Size text, e.g. "round 90 mm".
    pub size: String,
}

/// One first-fix check.
#[derive(Clone, Debug, PartialEq)]
pub struct FirstFix {
    /// Level name.
    pub level: String,
    /// System group.
    pub system: String,
    /// Length of run on the level, m.
    pub length_m: f64,
    /// What to do.
    pub check: String,
    /// Source: a cited id, or `practice`.
    pub basis: String,
}

/// One inspection chamber to set out.
#[derive(Clone, Debug, PartialEq)]
pub struct ChamberRow {
    /// Chamber id.
    pub id: String,
    /// Plot east, m.
    pub e: f64,
    /// Plot north, m.
    pub n: f64,
    /// Cover level, m.
    pub cover: f64,
    /// Invert level, m.
    pub invert: f64,
    /// Depth cover to invert, m.
    pub depth: f64,
    /// Outgoing pipe, mm.
    pub pipe_mm: f64,
    /// Role.
    pub role: String,
}

/// The services site documents.
#[derive(Clone, Debug, PartialEq)]
pub struct ServicesDocs {
    /// Sleeve schedule, in sleeve id order.
    pub sleeves: Vec<SleeveRow>,
    /// First-fix checklist rows, by level then system group.
    pub first_fix: Vec<FirstFix>,
    /// Inspection chambers, in id order.
    pub chambers: Vec<ChamberRow>,
    /// Hard clashes (`E-CLS-*`) still open when the documents were made.
    pub open_errors: usize,
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

fn plot_origin(b: &Building) -> [f64; 2] {
    b.site
        .as_ref()
        .filter(|s| !s.plot.is_empty())
        .map_or([0.0, 0.0], |s| {
            [
                s.plot.iter().map(|p| p[0]).fold(f64::MAX, f64::min),
                s.plot.iter().map(|p| p[1]).fold(f64::MAX, f64::min),
            ]
        })
}

/// Tie each sleeve to the pour that holds its host and add the pre-pour check.
pub fn attach_sleeves(pours: &mut [Pour], sleeves: &[Sleeve]) {
    for p in pours.iter_mut() {
        let mut ids: Vec<String> = sleeves
            .iter()
            .filter(|s| s.host_kind != "wall" && p.elements.contains(&s.host))
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        if !ids.is_empty() {
            p.checklist.push(crate::Check {
                hold: "-".into(),
                text: format!(
                    "Services sleeves fixed, sized and positioned to the sleeve schedule before the pour: {}",
                    ids.join(" ")
                ),
                basis: "RAK-197 (RAK proxy, unverified); sleeve schedule; engineer approval of beam sleeves".into(),
            });
        }
        p.sleeves = ids;
    }
}

fn level_of(b: &Building, z: f64) -> String {
    let mut levels: Vec<&vastu_bim::Level> = b.levels.iter().collect();
    levels.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
    levels
        .iter()
        .rev()
        .find(|l| l.elevation <= z + 0.3)
        .or(levels.first())
        .map_or(String::new(), |l| l.name.clone())
}

/// Build the services documents; `None` when the building has no services.
pub fn services_docs(
    b: &Building,
    pours: &[Pour],
    sleeves: &[Sleeve],
    clashes: &[vastu_services::clash::Clash],
    drainage: &serde_json::Value,
) -> Result<Option<ServicesDocs>, WorkerError> {
    if b.systems.is_empty() && b.circuits.is_empty() {
        return Ok(None);
    }
    let o = plot_origin(b);
    let rows = sleeves
        .iter()
        .map(|s| {
            let pour = pours
                .iter()
                .find(|p| p.elements.contains(&s.host))
                .map_or_else(
                    || {
                        if s.host_kind == "wall" {
                            "built into the wall".to_string()
                        } else {
                            "-".to_string()
                        }
                    },
                    |p| p.id.clone(),
                );
            SleeveRow {
                id: s.id.clone(),
                pour,
                host_kind: s.host_kind.into(),
                host: s.host.clone(),
                level: s.level.clone(),
                run: format!("{} {}", s.system, s.element),
                at: [
                    r3(s.position[0] - o[0]),
                    r3(s.position[1] - o[1]),
                    s.position[2],
                ],
                axis: s.axis.into(),
                size: if s.shape == "round" {
                    format!("round {:.0} mm", s.width_mm)
                } else {
                    format!("rect {:.0} x {:.0} mm", s.width_mm, s.height_mm)
                },
            }
        })
        .collect();

    // Run length per level and group.
    let group = |k: SystemKind| match k {
        SystemKind::ColdWater | SystemKind::HotWater => "Water supply",
        SystemKind::Drainage
        | SystemKind::Vent
        | SystemKind::Rainwater
        | SystemKind::Condensate => "Drainage, vent and condensate",
        SystemKind::Refrigerant => "Refrigerant",
        SystemKind::HvacSupply | SystemKind::HvacReturn => "Ducts",
        SystemKind::Power | SystemKind::Lighting => "Power and lighting cables",
        SystemKind::Data => "Data cables",
        SystemKind::FireAlarm => "Fire alarm cables",
    };
    let mut len: BTreeMap<(String, &str), f64> = BTreeMap::new();
    for s in &b.systems {
        for g in &s.segments {
            if let Some(p) = vastu_services::checks::polyline(s, g) {
                let l = vastu_services::checks::length(&p);
                let z = (p[0][2] + p[p.len() - 1][2]) / 2.0;
                *len.entry((level_of(b, z), group(s.kind))).or_default() += l;
            }
        }
    }
    for c in &b.circuits {
        if c.route.len() >= 2 {
            let l = vastu_services::checks::length(&c.route);
            let z = c.route[c.route.len() / 2][2];
            *len.entry((level_of(b, z), "Power and lighting cables"))
                .or_default() += l;
        }
    }
    let mut level_rank: Vec<&vastu_bim::Level> = b.levels.iter().collect();
    level_rank.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
    let mut first_fix = Vec::new();
    for l in &level_rank {
        for g in [
            "Water supply",
            "Drainage, vent and condensate",
            "Refrigerant",
            "Ducts",
            "Power and lighting cables",
            "Data cables",
            "Fire alarm cables",
        ] {
            let Some(&m) = len.get(&(l.name.clone(), g)) else {
                continue;
            };
            let (check, basis): (&str, &str) = match g {
                "Water supply" => (
                    "Pressure test the cold and hot pipework before it is covered: hydrostatic test at 1.5 x the working pressure, held 1 h with no drop; check supports, expansion allowance and insulation gaps; record the gauge reading",
                    "practice (test pressure and hold time are not from a cited source)",
                ),
                "Drainage, vent and condensate" => (
                    "Air or water test the drains before they are covered: 3 m head of water (or equivalent air test), no loss; check falls with a level, rodding access, sleeves in slabs and walls and vent connections",
                    "RAK-195 (RAK proxy, unverified); falls practice",
                ),
                "Refrigerant" => (
                    "Pressure and leak test the refrigerant pipes with dry nitrogen and record it before insulating; check line insulation and the condensate fall",
                    "practice; follow the equipment maker",
                ),
                "Ducts" => (
                    "Check duct sizes, supports, sealing and clearance to cables and pipes against the clash report before the ceiling closes",
                    "practice",
                ),
                "Power and lighting cables" => (
                    "Insulation resistance test at 500 V DC before energising: at least 0.5 M ohm; continuity of earth and bonding; polarity",
                    "EL-153 to EL-158 (DOE, unverified)",
                ),
                "Data cables" => (
                    "Cat6 LSZH cable tested end to end, labelled both ends, kept apart from power cables",
                    "practice",
                ),
                _ => (
                    "Fire alarm cabling in its own segregated containment, apart from power and data; PH120 cable; 500 V DC insulation test; loop continuity before devices are fitted",
                    "EL-098, EL-099, EL-153 to EL-158 (DOE, unverified); segregation practice",
                ),
            };
            first_fix.push(FirstFix {
                level: l.name.clone(),
                system: g.into(),
                length_m: r3(m),
                check: check.into(),
                basis: basis.into(),
            });
        }
        let k = sleeves.iter().filter(|s| s.level == l.id).count();
        if k > 0 {
            first_fix.push(FirstFix {
                level: l.name.clone(),
                system: "Sleeves".into(),
                length_m: 0.0,
                check: format!(
                    "{k} sleeves on this level set out and fixed to the sleeve schedule before the slab and beam pours; wall sleeves built in as the wall rises"
                ),
                basis: "RAK-197 (RAK proxy, unverified)".into(),
            });
        }
    }

    let mut chambers = Vec::new();
    for entry in drainage.as_array().into_iter().flatten() {
        for c in entry["chambers"].as_array().into_iter().flatten() {
            let f = |k: &str| c[k].as_f64().unwrap_or(0.0);
            chambers.push(ChamberRow {
                id: c["id"].as_str().unwrap_or("").into(),
                e: r3(f("x") - o[0]),
                n: r3(f("y") - o[1]),
                cover: f("cover_level_m"),
                invert: f("invert_level_m"),
                depth: f("depth_m"),
                pipe_mm: f("pipe_mm"),
                role: if c["outlet"].as_bool().unwrap_or(false) {
                    "outlet".into()
                } else {
                    "chamber".into()
                },
            });
        }
    }
    chambers.sort_by(|a, c| a.id.cmp(&c.id));
    chambers.dedup_by(|a, c| a.id == c.id);
    Ok(Some(ServicesDocs {
        sleeves: rows,
        first_fix,
        chambers,
        open_errors: clashes.iter().filter(|c| c.code.starts_with("E-")).count(),
    }))
}

fn table(
    file: &str,
    sheet: &str,
    title: String,
    cols: &[&str],
    rows: Vec<Vec<crate::Cell>>,
) -> TableDoc {
    TableDoc {
        file: file.into(),
        sheet: sheet.into(),
        title,
        columns: cols.iter().map(|c| (*c).to_string()).collect(),
        rows,
    }
}

impl ServicesDocs {
    /// Sleeve schedule table.
    pub fn sleeve_tables(&self) -> Vec<TableDoc> {
        let rows = self
            .sleeves
            .iter()
            .map(|s| {
                vec![
                    t(&s.id),
                    t(&s.pour),
                    t(&s.host_kind),
                    t(&s.host),
                    t(&s.level),
                    t(&s.run),
                    n(s.at[0], 3),
                    n(s.at[1], 3),
                    n(s.at[2], 3),
                    t(&s.axis),
                    t(&s.size),
                    t("[ ]"),
                ]
            })
            .collect();
        vec![table(
            "sleeve-schedule",
            "Sleeves",
            "Sleeve schedule: fix before the pours (pour card in column 2); plot metres; size = outside size + margin; beam sleeves need engineer approval (RAK-197)".to_string(),
            &[
                "Sleeve",
                "Pour",
                "Host kind",
                "Host",
                "Level",
                "Run",
                "E (m)",
                "N (m)",
                "Z (m)",
                "Axis",
                "Size",
                "Fixed",
            ],
            rows,
        )]
    }

    /// First-fix checklist table.
    pub fn first_fix_tables(&self) -> Vec<TableDoc> {
        let rows = self
            .first_fix
            .iter()
            .map(|f| {
                vec![
                    t(&f.level),
                    t(&f.system),
                    n(f.length_m, 1),
                    t(&f.check),
                    t(&f.basis),
                    t("[ ]"),
                ]
            })
            .collect();
        vec![table(
            "first-fix-checklist",
            "First fix",
            format!(
                "First-fix checklist per level. Test values are practice unless a source id is shown. {MEP_NOTE}"
            ),
            &["Level", "System", "Run (m)", "Check", "Basis", "Done"],
            rows,
        )]
    }

    /// Inspection chamber setting-out table.
    pub fn chamber_tables(&self) -> Vec<TableDoc> {
        let rows = self
            .chambers
            .iter()
            .map(|c| {
                vec![
                    t(&c.id),
                    n(c.e, 3),
                    n(c.n, 3),
                    n(c.cover, 3),
                    n(c.invert, 3),
                    n(c.depth, 3),
                    n(c.pipe_mm, 0),
                    t(&c.role),
                ]
            })
            .collect();
        vec![table(
            "inspection-chambers",
            "Chambers",
            "Inspection chamber setting-out: plot metres, site datum levels".to_string(),
            &[
                "Chamber",
                "E (m)",
                "N (m)",
                "Cover level (m)",
                "Invert level (m)",
                "Depth (m)",
                "Pipe (mm)",
                "Role",
            ],
            rows,
        )]
    }

    /// The three documents as `(stem, tables)`.
    pub fn sets(&self) -> Vec<(&'static str, Vec<TableDoc>)> {
        vec![
            ("sleeve-schedule", self.sleeve_tables()),
            ("first-fix-checklist", self.first_fix_tables()),
            ("inspection-chambers", self.chamber_tables()),
        ]
    }
}

/// PDF pages of a services table set.
pub fn services_pages(tables: &[TableDoc]) -> Vec<Page> {
    tables
        .iter()
        .flat_map(|d| {
            d.pages(
                &format!("W-SVC-{}", d.sheet.to_uppercase().replace(' ', "-")),
                &format!("Services: {}", d.sheet),
            )
        })
        .collect()
}
