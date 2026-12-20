//! Pour cards: what is poured together, how much, with which concrete, and what is checked
//! before the concrete arrives. Volumes are gross (no deduction where members overlap).

use std::collections::BTreeMap;
use vastu_bim::{BeamKind, Building, ElementClass, Footing, FootingShape, Level, polygon_area};

use crate::{Bbs, WorkerError};

/// Concrete of one grade in a pour.
#[derive(Clone, Debug, PartialEq)]
pub struct PourVolume {
    /// Element class.
    pub class: String,
    /// Grade label, e.g. "C35".
    pub grade: String,
    /// Nominal cover, mm.
    pub cover_mm: f64,
    /// Exposure text from the model.
    pub exposure: String,
    /// Status of the grade and cover values.
    pub status: String,
    /// Gross volume, m3.
    pub m3: f64,
}

/// One line of the pre-pour checklist.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// Hold point id from VILLA-SPEC (H4.1, H5.2 ...), or "-" for an ordinary check.
    pub hold: String,
    /// What to check.
    pub text: String,
    /// Where the requirement comes from; `practice` where there is no UAE source.
    pub basis: String,
}

/// A pour card.
#[derive(Clone, Debug, PartialEq)]
pub struct Pour {
    /// Pour id, P01 ...
    pub id: String,
    /// Description.
    pub title: String,
    /// Substructure or superstructure (VILLA-SPEC stage 5 or 6).
    pub stage: String,
    /// Element ids poured together, sorted.
    pub elements: Vec<String>,
    /// Volume per grade.
    pub volumes: Vec<PourVolume>,
    /// Total gross volume, m3.
    pub volume_m3: f64,
    /// Reinforcement from the bar bending schedule, kg.
    pub steel_kg: f64,
    /// Slump and target, a practice value.
    pub slump: String,
    /// Pre-pour checklist with hold points.
    pub checklist: Vec<Check>,
    /// Ids of the services sleeves cast into this pour (`SL001` ...), sorted.
    pub sleeves: Vec<String>,
}

const SLUMP: &str = "S3, 100 to 150 mm, target 125 mm (practice, not from a cited source)";

fn footing_volume(f: &Footing) -> f64 {
    match &f.shape {
        FootingShape::Isolated { l, w } | FootingShape::Combined { l, w } => l * w * f.thickness,
        FootingShape::Strip { path, width } => {
            let len: f64 = path
                .windows(2)
                .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
                .sum();
            len * width * f.thickness
        }
        FootingShape::Raft { outline } => polygon_area(outline).abs() * f.thickness,
    }
}

/// Group key for a level: the highest level within 1.5 m above it, else itself.
fn host_level<'a>(levels: &'a [Level], l: &'a Level) -> &'a Level {
    levels
        .iter()
        .filter(|o| o.elevation - l.elevation > 0.0 && o.elevation - l.elevation < 1.5)
        .max_by(|a, b| a.elevation.total_cmp(&b.elevation))
        .unwrap_or(l)
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

struct Item {
    id: String,
    class: ElementClass,
    m3: f64,
    kg: f64,
}

pub fn pours(b: &Building, bbs: &Bbs) -> Result<Vec<Pour>, WorkerError> {
    let st = b.structure.as_ref().ok_or(WorkerError::NoStructure)?;
    let mut groups: Vec<(String, String, bool, Vec<Item>)> = Vec::new();
    // (title, stage, is_substructure, items)
    groups.push((
        "Footings".into(),
        "Substructure (VILLA-SPEC stage 5)".into(),
        true,
        st.footings
            .iter()
            .map(|f| Item {
                id: f.id.clone(),
                class: ElementClass::Foundation,
                m3: footing_volume(f),
                kg: bbs.member_kg(&f.id),
            })
            .collect(),
    ));
    groups.push((
        "Ground (tie) beams".into(),
        "Substructure (VILLA-SPEC stage 5)".into(),
        true,
        st.beams
            .iter()
            .filter(|bm| bm.kind == BeamKind::Ground)
            .map(|bm| Item {
                id: bm.id.clone(),
                class: ElementClass::GroundBeam,
                m3: bm.b * bm.h * bm.span(),
                kg: bbs.member_kg(&bm.id),
            })
            .collect(),
    ));
    let mut hosts: Vec<&Level> = b.levels.iter().map(|l| host_level(&b.levels, l)).collect();
    hosts.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
    hosts.dedup_by(|a, c| a.id == c.id);
    for h in hosts {
        let members: Vec<&str> = b
            .levels
            .iter()
            .filter(|l| host_level(&b.levels, l).id == h.id)
            .map(|l| l.id.as_str())
            .collect();
        let stage = "Superstructure (VILLA-SPEC stage 6)".to_string();
        groups.push((
            format!("Columns, {}", h.name),
            stage.clone(),
            false,
            st.columns
                .iter()
                .filter(|c| members.contains(&c.level.as_str()))
                .map(|c| {
                    let area = match &c.section {
                        vastu_bim::Section::Rect { b, h } => b * h,
                        vastu_bim::Section::Circle { d } => std::f64::consts::PI * d * d / 4.0,
                    };
                    Item {
                        id: c.id.clone(),
                        class: ElementClass::Column,
                        m3: area * (c.top - c.base),
                        kg: bbs.member_kg(&c.id),
                    }
                })
                .collect(),
        ));
        let mut items: Vec<Item> = st
            .beams
            .iter()
            .filter(|bm| bm.kind != BeamKind::Ground && members.contains(&bm.level.as_str()))
            .map(|bm| Item {
                id: bm.id.clone(),
                class: ElementClass::Beam,
                m3: bm.b * bm.h * bm.span(),
                kg: bbs.member_kg(&bm.id),
            })
            .collect();
        let mut seen: Vec<&str> = Vec::new();
        for s in &st.slabs {
            let Some(a) = b.slabs.iter().find(|a| a.id == s.slab) else {
                continue;
            };
            if !members.contains(&a.level.as_str()) || seen.contains(&a.id.as_str()) {
                continue;
            }
            seen.push(&a.id);
            let area = polygon_area(&a.outline).abs()
                - a.holes.iter().map(|h| polygon_area(h).abs()).sum::<f64>();
            items.push(Item {
                id: a.id.clone(),
                class: ElementClass::Slab,
                m3: area * a.thickness,
                kg: st
                    .slabs
                    .iter()
                    .filter(|d| d.slab == a.id)
                    .map(|d| bbs.member_kg(&d.id))
                    .sum(),
            });
        }
        groups.push((format!("Beams and slabs, {}", h.name), stage, false, items));
    }
    let mut out = Vec::new();
    for (title, stage, sub, mut items) in groups {
        if items.is_empty() {
            continue;
        }
        items.sort_by(|a, c| a.id.cmp(&c.id));
        let mut per: BTreeMap<String, f64> = BTreeMap::new();
        for i in &items {
            *per.entry(format!("{:?}", i.class)).or_default() += i.m3;
        }
        let mut volumes = Vec::new();
        let mut classes: Vec<ElementClass> = items.iter().map(|i| i.class).collect();
        classes.sort();
        classes.dedup();
        for c in classes {
            let spec = st.materials.concrete.iter().find(|s| s.element == c);
            volumes.push(PourVolume {
                class: format!("{c:?}"),
                grade: spec.map_or("-".into(), |s| s.grade.clone()),
                cover_mm: spec.map_or(0.0, |s| s.cover_mm),
                exposure: spec.map_or(String::new(), |s| s.exposure.clone()),
                status: spec.map_or("assumed".into(), |s| {
                    format!("{:?}", s.status).to_lowercase()
                }),
                m3: r3(per[&format!("{c:?}")]),
            });
        }
        let id = format!("P{:02}", out.len() + 1);
        let steel_kg: f64 = items.iter().map(|i| i.kg).sum();
        let covers = volumes
            .iter()
            .map(|v| format!("{} {:.0} mm", v.class, v.cover_mm))
            .collect::<Vec<_>>()
            .join(", ");
        let grades = volumes
            .iter()
            .map(|v| format!("{} {}", v.class, v.grade))
            .collect::<Vec<_>>()
            .join(", ");
        let mut checklist = Vec::new();
        let mut c = |hold: &str, text: String, basis: &str| {
            checklist.push(Check {
                hold: hold.into(),
                text,
                basis: basis.into(),
            });
        };
        c(
            "H4.1",
            "Grid lines and levels set out and checked by the consultant (setting-out sheet)"
                .into(),
            "VILLA-SPEC 3.4 H4.1: hold point is practice",
        );
        if sub {
            if title == "Footings" {
                c(
                    "H5.1",
                    "Formation inspected and approved; blinding laid".into(),
                    "VILLA-SPEC 3.5 H5.1: practice",
                );
            }
            c(
                "H5.2",
                format!(
                    "Reinforcement fixed to the bar bending schedule and cover checked before the pour: {covers}"
                ),
                "VILLA-SPEC 3.5 H5.2: hold point is practice; covers cited (GS-068 to GS-072, unverified)",
            );
        } else {
            c(
                "H6.1",
                format!("Formwork, reinforcement and cover checked before the pour: {covers}"),
                "VILLA-SPEC 3.6 H6.1: hold point is practice; covers cited (GS-068 to GS-072, unverified)",
            );
        }
        c(
            "-",
            format!("Delivery tickets show the specified grade: {grades}; exposure per model"),
            "model values, status per volume table",
        );
        c(
            "-",
            format!("Slump measured on arrival: {SLUMP}"),
            "practice",
        );
        c(
            "H6.2",
            "Cubes taken for 7 and 28 day tests; results recorded against this pour id".into(),
            "VILLA-SPEC 3.6 H6.2: practice",
        );
        c(
            "-",
            "Cast-in items (sleeves, earth rods, starter bars) positioned before the pour".into(),
            "practice",
        );
        if sub {
            c(
                "H5.3",
                "Waterproofing to below-ground concrete inspected before backfill".into(),
                "VILLA-SPEC 3.5 H5.3: practice",
            );
        }
        let volume_m3 = r3(volumes.iter().map(|v| v.m3).sum());
        out.push(Pour {
            id,
            title,
            stage,
            elements: items.into_iter().map(|i| i.id).collect(),
            volumes,
            volume_m3,
            steel_kg: (steel_kg * 10.0).round() / 10.0,
            slump: SLUMP.into(),
            checklist,
            sleeves: Vec::new(),
        });
    }
    Ok(out)
}
