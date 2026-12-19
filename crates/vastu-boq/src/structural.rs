//! Structural sections of the bill: excavation, blinding, concrete by element class and
//! grade, reinforcement by diameter, formwork and below-grade waterproofing.
//!
//! Measurement conventions (also written into the bill notes):
//! - Excavation: each footing's plan, enlarged by [`WORKING_SPACE`] on every side, from
//!   finished ground level down to the footing underside plus the blinding thickness. Pads
//!   are measured as separate pits; overlap between neighbouring pits and trenches for
//!   ground beams are not deducted or added. No bulking, disposal or backfill.
//! - Blinding: footing plan enlarged by [`BLINDING_PROJECTION`] on every side,
//!   [`BLINDING_THICKNESS`] thick.
//! - Concrete: net member volumes. Beams are measured below the slab they support
//!   (overall depth minus the thickest slab on their level, never below zero); columns and
//!   beams are not deducted where they meet each other or footings.
//! - Reinforcement: designer's cut lengths x count x mass per metre (pi/4 d^2 x 7850 kg/m3).
//!   Laps, chairs and wastage are not added.
//! - Formwork: contact area. Footings: sides. Ground beams: sides and soffit. Columns: all
//!   sides. Beams: two sides and soffit below the slab. Slabs: soffit (not for the
//!   ground-supported base slab) and edges. No deduction where members meet.
//! - Waterproofing: bitumen coating to concrete in contact with earth: footing sides and
//!   top, ground-beam sides, column sides below finished ground level.
//!
//! Not for construction: requires review and stamp by a licensed engineer.

use std::collections::BTreeMap;
use vastu_bim::{
    Beam, BeamKind, Building, ElementClass, Footing, FootingShape, Section, Structure, polygon_area,
};

/// Working space each side of a footing for excavation, metres. Practice allowance, not a
/// code value.
pub const WORKING_SPACE: f64 = 0.30;
/// Lean-concrete blinding thickness under footings, metres. Practice allowance.
pub const BLINDING_THICKNESS: f64 = 0.05;
/// Blinding projection beyond the footing edge, metres. Practice allowance.
pub const BLINDING_PROJECTION: f64 = 0.10;

pub(crate) const SECTION_NAMES: [&str; 6] = [
    "Excavation",
    "Blinding",
    "Structural concrete",
    "Reinforcement",
    "Formwork",
    "Waterproofing below grade",
];

/// One row: section index within [`SECTION_NAMES`], description, unit, quantity, sources.
pub(crate) type Row = (usize, String, &'static str, f64, Vec<String>);

#[derive(Default)]
struct Acc {
    qty: f64,
    src: Vec<String>,
}

#[derive(Default)]
struct Rows(BTreeMap<(usize, String, String), (&'static str, Acc)>);

impl Rows {
    fn add(
        &mut self,
        section: usize,
        key: &str,
        desc: &str,
        unit: &'static str,
        q: f64,
        src: &str,
    ) {
        let e = self
            .0
            .entry((section, key.to_owned(), desc.to_owned()))
            .or_insert((unit, Acc::default()));
        e.1.qty += q;
        e.1.src.push(src.to_owned());
    }
}

/// Plan measures of a footing: (plan area, perimeter).
fn footing_plan(f: &Footing) -> (f64, f64) {
    match &f.shape {
        FootingShape::Isolated { l, w } | FootingShape::Combined { l, w } => (l * w, 2.0 * (l + w)),
        FootingShape::Strip { path, width } => {
            let len: f64 = path.windows(2).map(|s| dist(s[0], s[1])).sum();
            (len * width, 2.0 * (len + width))
        }
        FootingShape::Raft { outline } => {
            let n = outline.len();
            let per = (0..n).map(|i| dist(outline[i], outline[(i + 1) % n])).sum();
            (polygon_area(outline).abs(), per)
        }
    }
}

/// Plan area after enlarging by `d` on every side (exact for rectangles and strips,
/// area + perimeter x d + 4 d^2 otherwise for rafts).
fn enlarged(f: &Footing, d: f64) -> f64 {
    match &f.shape {
        FootingShape::Isolated { l, w } | FootingShape::Combined { l, w } => {
            (l + 2.0 * d) * (w + 2.0 * d)
        }
        FootingShape::Strip { path, width } => {
            let len: f64 = path.windows(2).map(|s| dist(s[0], s[1])).sum();
            (len + 2.0 * d) * (width + 2.0 * d)
        }
        FootingShape::Raft { .. } => {
            let (a, p) = footing_plan(f);
            a + p * d + 4.0 * d * d
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn grade(st: &Structure, class: ElementClass) -> String {
    st.materials
        .concrete
        .iter()
        .find(|c| c.element == class)
        .map_or_else(|| "grade not set".to_owned(), |c| c.grade.clone())
}

/// Mass per metre of a round bar, kg/m (7850 kg/m3).
pub fn bar_kg_per_m(diameter_mm: u32) -> f64 {
    let d = f64::from(diameter_mm) / 1000.0;
    std::f64::consts::PI / 4.0 * d * d * 7850.0
}

fn section_measures(s: &Section) -> (f64, f64) {
    match *s {
        Section::Rect { b, h } => (b * h, 2.0 * (b + h)),
        Section::Circle { d } => (std::f64::consts::PI * d * d / 4.0, std::f64::consts::PI * d),
    }
}

/// A concrete slab near ground level on a level no floor or roof beam supports is cast on
/// the ground: no soffit formwork. Same rule as the IFC `BASESLAB` type.
fn is_ground_supported(b: &Building, st: &Structure, s: &vastu_bim::Slab) -> bool {
    let ground = b.site.as_ref().map_or(0.0, |x| x.ground_level);
    let near = b
        .levels
        .iter()
        .find(|l| l.id == s.level)
        .is_some_and(|l| l.elevation <= ground + 1.0);
    let beamed = st
        .beams
        .iter()
        .any(|bm| bm.level == s.level && bm.kind != BeamKind::Ground);
    near && !beamed && s.material.to_lowercase().contains("concrete")
}

/// Net depth of a beam below the slab it supports.
fn beam_depth(b: &Building, bm: &Beam) -> f64 {
    if bm.kind == BeamKind::Ground {
        return bm.h;
    }
    let t = b
        .slabs
        .iter()
        .filter(|s| s.level == bm.level)
        .map(|s| s.thickness)
        .fold(0.0, f64::max);
    (bm.h - t).max(0.0)
}

/// Notes describing the allowances and conventions behind the structural sections.
pub(crate) fn notes() -> Vec<String> {
    vec![
        format!(
            "Structural quantities are preliminary (from the preliminary structural design). Practice allowances, not code values: excavation working space {WORKING_SPACE} m each side of footings; blinding {} mm thick projecting {} mm beyond footings.",
            (BLINDING_THICKNESS * 1000.0).round(),
            (BLINDING_PROJECTION * 1000.0).round()
        ),
        "Excavation is measured per footing (no bulking, disposal or backfill); beams are measured below the slab they support; no deduction where columns, beams and footings meet; reinforcement is net cut length without laps or wastage.".into(),
    ]
}

pub(crate) fn rows(b: &Building) -> Vec<Row> {
    let Some(st) = b.structure.as_ref() else {
        return vec![];
    };
    let ground = b.site.as_ref().map_or(0.0, |s| s.ground_level);
    let mut r = Rows::default();
    let (exc, bli, con, reb, frm, wp) = (0, 1, 2, 3, 4, 5);

    for f in &st.footings {
        let (area, perim) = footing_plan(f);
        let depth = (ground - f.bottom + BLINDING_THICKNESS).max(0.0);
        r.add(
            exc,
            "",
            &format!(
                "Excavation to founding level, working space {} mm each side",
                (WORKING_SPACE * 1000.0).round()
            ),
            "m3",
            enlarged(f, WORKING_SPACE) * depth,
            &f.id,
        );
        r.add(
            bli,
            "",
            &format!(
                "Blinding concrete {} mm under footings, projecting {} mm",
                (BLINDING_THICKNESS * 1000.0).round(),
                (BLINDING_PROJECTION * 1000.0).round()
            ),
            "m3",
            enlarged(f, BLINDING_PROJECTION) * BLINDING_THICKNESS,
            &f.id,
        );
        r.add(
            con,
            "1",
            &format!("Concrete {}, footings", grade(st, ElementClass::Foundation)),
            "m3",
            area * f.thickness,
            &f.id,
        );
        r.add(
            frm,
            "1",
            "Formwork to footing sides",
            "m2",
            perim * f.thickness,
            &f.id,
        );
        r.add(
            wp,
            "1",
            "Waterproofing to footing sides and tops",
            "m2",
            perim * f.thickness + area,
            &f.id,
        );
    }

    for bm in &st.beams {
        let ground_beam = bm.kind == BeamKind::Ground;
        let d = beam_depth(b, bm);
        let l = bm.span();
        if ground_beam {
            r.add(
                con,
                "2",
                &format!(
                    "Concrete {}, ground beams",
                    grade(st, ElementClass::GroundBeam)
                ),
                "m3",
                l * bm.b * d,
                &bm.id,
            );
            r.add(
                frm,
                "2",
                "Formwork to ground beam sides and soffit",
                "m2",
                l * (2.0 * d + bm.b),
                &bm.id,
            );
            let below = (ground - (bm.top - bm.h)).clamp(0.0, bm.h);
            r.add(
                wp,
                "2",
                "Waterproofing to ground beam sides",
                "m2",
                2.0 * l * below,
                &bm.id,
            );
        } else {
            r.add(
                con,
                "4",
                &format!("Concrete {}, beams", grade(st, ElementClass::Beam)),
                "m3",
                l * bm.b * d,
                &bm.id,
            );
            r.add(
                frm,
                "4",
                "Formwork to beam sides and soffit",
                "m2",
                l * (2.0 * d + bm.b),
                &bm.id,
            );
        }
    }

    for c in &st.columns {
        let (area, perim) = section_measures(&c.section);
        let h = (c.top - c.base).max(0.0);
        r.add(
            con,
            "3",
            &format!("Concrete {}, columns", grade(st, ElementClass::Column)),
            "m3",
            area * h,
            &c.id,
        );
        r.add(frm, "3", "Formwork to columns", "m2", perim * h, &c.id);
        let below = (ground - c.base).clamp(0.0, h);
        if below > 0.0 {
            r.add(
                wp,
                "3",
                "Waterproofing to columns below finished ground level",
                "m2",
                perim * below,
                &c.id,
            );
        }
    }

    let designed: std::collections::BTreeSet<&str> =
        st.slabs.iter().map(|d| d.slab.as_str()).collect();
    for s in &b.slabs {
        let on_ground = is_ground_supported(b, st, s);
        if !designed.contains(s.id.as_str()) && !on_ground {
            continue;
        }
        let holes: f64 = s.holes.iter().map(|h| polygon_area(h).abs()).sum();
        let area = (polygon_area(&s.outline).abs() - holes).max(0.0);
        let class = if on_ground {
            "Concrete {}, ground-supported slabs"
        } else {
            "Concrete {}, slabs"
        };
        r.add(
            con,
            "5",
            &class.replace("{}", &grade(st, ElementClass::Slab)),
            "m3",
            area * s.thickness,
            &s.id,
        );
        if !on_ground {
            r.add(frm, "5", "Formwork to slab soffits", "m2", area, &s.id);
        }
        let n = s.outline.len();
        let edge: f64 = (0..n)
            .map(|i| dist(s.outline[i], s.outline[(i + 1) % n]))
            .sum();
        let hole_edge: f64 = s
            .holes
            .iter()
            .map(|h| {
                (0..h.len())
                    .map(|i| dist(h[i], h[(i + 1) % h.len()]))
                    .sum::<f64>()
            })
            .sum();
        r.add(
            frm,
            "6",
            "Formwork to slab edges and openings",
            "m2",
            (edge + hole_edge) * s.thickness,
            &s.id,
        );
    }

    let fy = st.materials.steel_main_fy_mpa.value;
    for bar in &st.rebar {
        let kg = f64::from(bar.count) * f64::from(bar.cut_length_mm) / 1000.0
            * bar_kg_per_m(bar.diameter_mm);
        r.add(
            reb,
            &format!("{:03}", bar.diameter_mm),
            &format!("Reinforcement, {} mm bars, fy {fy} MPa", bar.diameter_mm),
            "kg",
            kg,
            &bar.host,
        );
    }

    r.0.into_iter()
        .map(|((s, _, d), (u, a))| (s, d, u, a.qty, a.src))
        .collect()
}
