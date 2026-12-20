//! Deterministic preliminary structural design for Vastu buildings.
//!
//! Input: a resolved [`vastu_bim::Building`] whose `structure` holds either `auto = true`
//! or explicit members, and whose `site` holds the soil data. Output: the same
//! `Structure` with the frame laid out (auto), members sized, reinforcement listed, a
//! check per member (utilisation, bearing pressure, span/depth, cover) and the
//! assumptions behind them. Every result carries [`vastu_bim::PRELIMINARY`] and
//! [`vastu_bim::NOT_FOR_CONSTRUCTION`]: this is a starting point for a licensed
//! structural engineer, not a design.
//!
//! Layout rules are in [`frame`], load take-down in [`loads`] and member formulas in
//! [`members`]. Everything is deterministic: inputs are visited in sorted order and no
//! clocks or hash maps are used.
pub mod defaults;
pub mod frame;
mod geom;
pub mod loads;
pub mod members;

use frame::{GAP, Storey, Support};
use geom::{ceil_to, mm};
use loads::Demand;
use members::{Mat, check, check_min};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{self as bim, Building, ElementClass, P2, Structure};
use vastu_core::Code;

/// A design result that needs attention (a failed check, an unsupported member).
#[derive(Clone, Debug)]
pub struct Finding {
    /// Scene node, e.g. `footing/f_c01`.
    pub node: String,
    pub code: &'static Code,
    pub message: String,
}

/// The structure cannot be designed at all.
#[derive(Debug, thiserror::Error)]
#[error("{element}: {message}")]
pub struct DesignError {
    pub element: String,
    pub message: String,
}

/// Initial and minimum member sizes (practice), metres.
pub const COLUMN_ACROSS: f64 = 0.25;
pub const COLUMN_ALONG_MIN: f64 = 0.40;
pub const BEAM_WIDTH: f64 = 0.25;
/// Ground beam width under 300 mm external walls; ground beams follow their wall's
/// thickness (see `ground_beam_width`) with [`GROUND_BEAM_WIDTH_MIN`] as the floor.
pub const GROUND_BEAM_WIDTH: f64 = 0.30;
pub const GROUND_BEAM_WIDTH_MIN: f64 = 0.25;
pub const BEAM_DEPTH_MIN: f64 = 0.40;
pub const GROUND_BEAM_DEPTH_MIN: f64 = 0.50;
/// Minimum pad thickness (practice for villa pads with 75 mm cover and two bar layers).
pub const FOOTING_MIN_THICKNESS: f64 = 0.40;
/// Minimum slab-on-grade thickness (practice for residential ground slabs).
pub const SOG_MIN_THICKNESS: f64 = 0.125;
/// Largest bar spacing in a slab-on-grade mesh, mm (practice for crack control).
pub const SOG_MAX_SPACING: f64 = 200.0;
/// Edge cover of the slab-on-grade mesh, metres (practice).
pub const SOG_EDGE_COVER: f64 = 0.05;
/// Ground beams stop this far below finished ground, metres.
pub const GROUND_BEAM_COVER: f64 = 0.05;

/// Design `b.structure` in place. Worlds without a structure are left unchanged.
pub fn apply(b: &mut Building) -> Result<Vec<Finding>, DesignError> {
    let Some(input) = b.structure.clone() else {
        return Ok(vec![]);
    };
    let (s, findings) = design(b, &input)?;
    b.structure = Some(s);
    Ok(findings)
}

/// Lay out (when `input.auto`), size and check the structure of `b`.
pub fn design(b: &Building, input: &Structure) -> Result<(Structure, Vec<Finding>), DesignError> {
    let site = b.site.as_ref().ok_or_else(|| DesignError {
        element: "structural".into(),
        message: "structural design needs [site] soil data".into(),
    })?;
    let mut st = Structure {
        status: bim::PRELIMINARY.into(),
        note: bim::NOT_FOR_CONSTRUCTION.into(),
        auto: input.auto,
        span_limit: if input.span_limit > 0.0 {
            input.span_limit
        } else {
            6.0
        },
        materials: defaults::merge_materials(&input.materials),
        loads: defaults::merge_loads(&input.loads),
        ..Default::default()
    };
    let storeys = frame::storeys(b, st.loads.masonry_density.value);
    if storeys.iter().all(|s| s.ceiling.is_none()) {
        return Err(DesignError {
            element: "structural".into(),
            message: "no storey has rooms under a slab; add [[slab]] tables over the rooms".into(),
        });
    }
    let mut notes = assumptions(&st, site);
    notes.extend(base_floor_notes(b, &storeys));
    if st.auto {
        layout(b, &storeys, &mut st, site, &mut notes);
    } else {
        st.grid = input.grid.clone();
        st.columns = input.columns.clone();
        st.beams = input.beams.clone();
        st.footings = input.footings.clone();
        explicit_supports(&mut st);
        notes.push(
            "Members are authored in build.toml; the designer checks them without resizing.".into(),
        );
    }
    // Column-line nodes (wall junctions); sized columns may sit slightly off them.
    let nodes: BTreeMap<String, P2> = st.columns.iter().map(|c| (c.line.clone(), c.at)).collect();
    for _ in 0..3 {
        set_column_bases(&mut st);
        let dem = loads::take_down(b, &storeys, &st.loads, &st);
        if st.auto {
            size_columns(b, &storeys, site, &mut st, &dem, &nodes);
            size_beams(b, &storeys, &mut st, &dem);
            size_footings(&mut st, &dem, site);
        }
    }
    set_column_bases(&mut st);
    let dem: Demand = loads::take_down(b, &storeys, &st.loads, &st);
    for s in &dem.wall_borne {
        notes.push(format!(
            "Slab '{s}' has no columns under it; its load goes to the walls below as a line load (load-bearing blockwork to be checked by the engineer)."
        ));
    }
    let mut out = Checker {
        b,
        storeys: &storeys,
        site,
        dem: &dem,
        checks: vec![],
        rebar: vec![],
        slabs: vec![],
    };
    out.run(&st);
    st.checks = out.checks;
    st.rebar = out.rebar;
    st.slabs = out.slabs;
    st.assumptions = notes;
    let findings = findings(&st);
    Ok((st, findings))
}

fn assumptions(st: &Structure, site: &bim::Site) -> Vec<String> {
    vec![
        format!("{} {}.", bim::PRELIMINARY, bim::NOT_FOR_CONSTRUCTION),
        format!(
            "Soil: allowable bearing {} kPa, groundwater {} m below ground, founding {} m below ground ({:?}: {}).",
            site.soil.allowable_bearing_kpa,
            site.soil.groundwater_depth,
            site.soil.founding_depth,
            site.soil.status,
            site.soil.source
        ),
        format!("Load factors: {}.", defaults::FACTORS),
        "Gravity loads only. Wind (GS-085), earth and water pressure (GS-086) and the full ULS/SLS combinations (GS-088, GS-089) are for the engineer's analysis.".into(),
        "Loads go to the nearest column and the nearest beam from 0.25 m samples of each suspended slab (tributary areas by proximity).".into(),
        format!(
            "Slabs marked on_grade bear on compacted fill: a single mesh each way near the top at the shrinkage and temperature ratio max(0.0014, 0.0018·420/fy) (ACI 318 principle applied as practice), spacing ≤ {} mm, edge cover {} mm, at least {} m thick (practice); they are the lower lateral restraint of the columns through them. Base-storey walls are carried by the ground beams to the footings.",
            SOG_MAX_SPACING, SOG_EDGE_COVER * 1000.0, SOG_MIN_THICKNESS
        ),
        format!(
            "Columns at wall corners and junctions (candidates within {} m merged), extra columns so wall lines span at most {} m; a column continues upward only inside a wall.",
            frame::MERGE,
            st.span_limit
        ),
        format!(
            "Columns at least {} m across the wall, widened in 25 mm steps towards k·lu/r ≤ 40 (k = {}, braced frame) but kept 20 mm inside external walls and at most 25 mm proud of partition faces (nibs); columns turn and shorten to stay inside walls and clear of doors and windows.",
            COLUMN_ACROSS,
            members::K_EFFECTIVE
        ),
        "Beam moments wL²/10 between columns, wL²/8 where an end sits on another beam; no moment redistribution. Continuity top bars run 25d past each support centre so neighbouring spans lap 50d over the support.".into(),
        "Links (practice: intermediate-frame detailing, ACI 318 §18.4 principle; confirm the seismic design category with the engineer): floor and roof beams at ≤ min(d/4, 8 db, 24 dt, 300 mm) over 2h from each support and at the shear spacing (≤ d/2) elsewhere; columns at ≤ min(8 db, 24 dt, least/2, 300 mm) over l0 = max(largest dimension, lu/6, 450 mm) at each end and through the beam depth at the top, ≤ min(16 db, 48 dt, least dimension) elsewhere. Ground beams: shear spacing only. First link 50 mm from each face.".into(),
        format!(
            "Bars longer than a {} m stock length are lapped {}d (practice); column verticals lap 50d above each floor and the lowest bend into the footing.",
            members::STOCK_MM / 1000.0,
            members::LAP_D
        ),
        format!(
            "Columns: lu per axis to the members restraining that direction (ceiling slab soffit, or a deeper beam framing in along that axis); lower restraint the floor below, or for the lowest segment the ground beams or an on_grade floor slab soffit. k·lu/r ≤ 40 is a short column; 40 to {} is a slender braced column designed for δ·Pu·(15 mm + 0.03h) with δ = 1/(1 − Pu/0.75Pc), EI = 0.4EcIg/(1 + βdns), δ ≤ 1.4 and a linear P–M interaction, raising ρ to at most 4 % (ACI 318 moment magnifier principle).",
            members::SLENDER_MAX
        ),
        format!(
            "Footing thickness: the least in 50 mm steps from {} m (practice) that passes punching (d/2), one-way shear (d from the face) and cantilever flexure (ACI 318 principles); plan size from the net allowable bearing, side rounded up to 50 mm, at least 1 m.",
            FOOTING_MIN_THICKNESS
        ),
        format!(
            "Ground beams: at least {} m deep or L/16, as wide as the thickest wall they carry rounded up to 50 mm and at least {} m; where a pad is shifted inside the plot the ground beam to that column along the shift carries top steel for its gravity hogging plus Mu = Nu·e (strap), less its continuity bars.",
            GROUND_BEAM_DEPTH_MIN, GROUND_BEAM_WIDTH_MIN
        ),
        "Slab panels: the unique bays bounded by beams, slab edges and hole edges, found from 0.25 m samples of each suspended slab and counted once each (strips over the edge beams excluded); stair-opening trimmer beams are for detailing.".into(),
        "Slab steel per bay (ACI 318 and BS EN 1992 principles): bottom bars both ways for m = share·w·l²/10 (l²/8 between two discontinuous edges), share by Rankine–Grashof, at least max(0.0014, 0.0018·420/fy)·b·h, spacing ≤ min(2h, 300 mm); top bars at continuous edges for share·w·l²/10 over 0.3 l from the support, at discontinuous edges on a beam 25 % of the span steel over 0.2 l with an L-bend into the beam; top distribution bars of 20 % at ≤ 300 mm; top corner bars both ways over l/5 where two discontinuous edges meet (two-way panels). Roof slabs get a continuous top mesh at the minimum ratio both ways (practice against thermal cracking in the Gulf climate), and edge and corner bars only add what it lacks.".into(),
        "Pads are centred on the load resultant; bearing uses linear pressure p = N/A·(1 + 6e/L). Pads at the plot line are shifted inside it and act as strap footings: the ground beam to the next column carries M = N·e (its top steel is sized for it; strap shear and detailing by the engineer) and their bearing is taken as uniform; combined pads are widened across their column group and their longitudinal bending between columns is for the engineer.".into(),
        format!(
            "GS-077 (unverified): the checklist asks for a detail or note where column f'c is below 1.4 × slab f'c; with column {} and slab {} this applies, so the drawings need that note. Under the ACI 318 principle the 1.4 ratio concerns columns stronger than the floor; to be verified against [ALD p3 2.5].",
            st.materials.concrete.iter().find(|c| c.element == ElementClass::Column).map_or("?", |c| c.grade.as_str()),
            st.materials.concrete.iter().find(|c| c.element == ElementClass::Slab).map_or("?", |c| c.grade.as_str()),
        ),
    ]
}

/// Notes on base-storey floors: which are slabs on grade and which are not structural.
fn base_floor_notes(b: &Building, storeys: &[Storey]) -> Vec<String> {
    let mut grade = BTreeSet::new();
    let mut other = BTreeSet::new();
    let mut none = BTreeSet::new();
    for s in storeys
        .iter()
        .filter(|s| s.below.is_none() && s.ceiling.is_some())
    {
        match s.floor.map(|f| &b.slabs[f]) {
            Some(f) if f.on_grade => grade.insert(f.id.as_str()),
            Some(f) => other.insert(f.id.as_str()),
            None => none.insert(s.level.as_str()),
        };
    }
    let list = |v: &BTreeSet<&str>| v.iter().copied().collect::<Vec<_>>().join(", ");
    let mut out = vec![];
    if !grade.is_empty() {
        out.push(format!(
            "Slabs on grade (marked on_grade): {}.",
            list(&grade)
        ));
    }
    if !other.is_empty() {
        out.push(format!(
            "Base floor slab(s) not marked on_grade: {}. They are taken as non-structural floors (screed or paving on fill): no design and no restraint to the columns, which are braced at the ground beams. Mark them on_grade if they are structural ground slabs.",
            list(&other)
        ));
    }
    if !none.is_empty() {
        out.push(format!(
            "Base storey(s) with no floor slab: {}; their columns are braced at the ground beams.",
            list(&none)
        ));
    }
    out
}

// ---------------------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------------------

fn layout(
    b: &Building,
    storeys: &[Storey],
    st: &mut Structure,
    site: &bim::Site,
    notes: &mut Vec<String>,
) {
    let mut lines = frame::column_lines(storeys, st.span_limit);
    lines.sort_by(|a, c| {
        (a.at[1], a.at[0])
            .partial_cmp(&(c.at[1], c.at[0]))
            .expect("finite")
    });
    st.grid = frame::grid(&lines.iter().map(|l| l.at).collect::<Vec<_>>());
    let bottom = site.ground_level - site.soil.founding_depth;
    for (n, line) in lines.iter().enumerate() {
        let lid = format!("c{:02}", n + 1);
        let mut base = bottom + 0.4;
        for &si in &line.storeys {
            let s = &storeys[si];
            let ceiling = &b.slabs[s.ceiling.expect("continued storeys have ceilings")];
            let top = frame::slab_top(b, ceiling) - GAP;
            st.columns.push(bim::Column {
                id: format!("{lid}_{}", s.level),
                line: lid.clone(),
                level: s.level.clone(),
                at: line.at,
                grid: frame::grid_ref(&st.grid, line.at),
                base: mm(base),
                top: mm(top),
                section: bim::Section::Rect {
                    b: COLUMN_ALONG_MIN,
                    h: COLUMN_ACROSS,
                },
                rotation_deg: line.angle_deg,
            });
            base = top;
        }
        st.footings.push(bim::Footing {
            id: format!("f_{lid}"),
            shape: bim::FootingShape::Isolated { l: 1.0, w: 1.0 },
            at: line.at,
            thickness: 0.4,
            bottom: mm(bottom),
            supports: vec![format!("{lid}_{}", storeys[line.storeys[0]].level)],
        });
    }
    let mut loose = 0;
    for (i, s) in storeys.iter().enumerate() {
        let Some(ci) = s.ceiling else { continue };
        let slab = &b.slabs[ci];
        let up = frame::above(storeys, i);
        let mut segs = s.framed.clone();
        if let Some(u) = up {
            segs.extend(frame::under(&storeys[u].walls, slab));
        }
        let cols: Vec<(P2, String)> = st
            .columns
            .iter()
            .filter(|c| c.level == s.level)
            .map(|c| (c.at, c.id.clone()))
            .collect();
        let kind = if up.is_some() {
            bim::BeamKind::Floor
        } else {
            bim::BeamKind::Roof
        };
        let top = frame::slab_top(b, slab) - GAP;
        loose += add_runs(
            st,
            &segs,
            &cols,
            &format!("b_{}", slab.id),
            kind,
            &slab.level,
            top,
            BEAM_WIDTH,
            BEAM_DEPTH_MIN,
        );
    }
    for s in storeys
        .iter()
        .filter(|s| s.below.is_none() && s.ceiling.is_some())
    {
        let cols: Vec<(P2, String)> = st
            .columns
            .iter()
            .filter(|c| c.level == s.level)
            .map(|c| (c.at, c.id.clone()))
            .collect();
        let top = site.ground_level - GROUND_BEAM_COVER;
        add_runs(
            st,
            &s.framed,
            &cols,
            &format!("gb_{}", s.level),
            bim::BeamKind::Ground,
            &s.level,
            top,
            GROUND_BEAM_WIDTH,
            GROUND_BEAM_DEPTH_MIN,
        );
    }
    if loose > 0 {
        notes.push(format!(
            "{loose} wall line(s) above suspended slabs have lengths with no beam under them; those walls stand on the slab (line load on the slab, to be checked)."
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn add_runs(
    st: &mut Structure,
    segs: &[frame::Seg],
    cols: &[(P2, String)],
    prefix: &str,
    kind: bim::BeamKind,
    level: &str,
    top: f64,
    width: f64,
    depth: f64,
) -> usize {
    let (runs, loose) = frame::beam_runs(segs, cols);
    let id = |k: usize| format!("{prefix}_{:02}", k + 1);
    for (k, r) in runs.iter().enumerate() {
        let supports = r
            .supports
            .iter()
            .map(|s| match s {
                Support::Column(c) => c.clone(),
                Support::Beam(j) => id(*j),
            })
            .collect();
        st.beams.push(bim::Beam {
            id: id(k),
            kind,
            level: level.into(),
            start: [mm(r.start[0]), mm(r.start[1])],
            end: [mm(r.end[0]), mm(r.end[1])],
            top: mm(top),
            b: width,
            h: depth,
            supports,
        });
    }
    loose
}

/// Supports of authored beams: a column at the end (within 50 mm), else another beam.
fn explicit_supports(st: &mut Structure) {
    let snapshot = st.beams.clone();
    for m in &mut st.beams {
        m.supports.clear();
        for p in [m.start, m.end] {
            if let Some(c) = st
                .columns
                .iter()
                .find(|c| geom::dist(c.at, p) <= 0.05 && (c.top - m.top).abs() < 0.5)
            {
                m.supports.push(c.id.clone());
            } else if let Some(o) = snapshot.iter().find(|o| {
                o.id != m.id
                    && (o.top - m.top).abs() < 0.05
                    && geom::seg_dist(p, o.start, o.end) <= 0.05
            }) {
                m.supports.push(o.id.clone());
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Sizing
// ---------------------------------------------------------------------------------------

/// Plan size of a column section in X and Y.
fn plan_dims(c: &bim::Column) -> (f64, f64) {
    let (b, h) = match c.section {
        bim::Section::Rect { b, h } => (b, h),
        bim::Section::Circle { d } => (d, d),
    };
    let a = c.rotation_deg.rem_euclid(180.0);
    if a.abs() < 1e-6 {
        (b, h)
    } else if (a - 90.0).abs() < 1e-6 {
        (h, b)
    } else {
        (b.max(h), b.max(h))
    }
}

fn section_dims(c: &bim::Column) -> (f64, f64) {
    match c.section {
        bim::Section::Rect { b, h } => (b, h),
        bim::Section::Circle { d } => (d * 0.886, d * 0.886),
    }
}

fn mat(st: &Structure) -> Mat<'_> {
    Mat {
        m: &st.materials,
        loads: &st.loads,
    }
}

/// Lower lateral restraint of a column segment, absolute metres. Upper segments: their
/// base (the floor they stand on). The lowest segment: the ground beams (top at ground
/// level − [`GROUND_BEAM_COVER`]) or the soffit of its storey's floor slab when that slab is
/// marked `on_grade`, whichever is higher. A floor slab not marked `on_grade` (a screed or
/// paving on fill) is not taken as a restraint.
fn lower_restraint(
    b: &Building,
    storeys: &[Storey],
    site: &bim::Site,
    st: &Structure,
    c: &bim::Column,
) -> f64 {
    let lowest = !st
        .columns
        .iter()
        .any(|o| o.line == c.line && o.base < c.base - 1e-9);
    if !lowest {
        return c.base;
    }
    let ground_beams = site.ground_level - GROUND_BEAM_COVER;
    storeys
        .iter()
        .find(|s| s.level == c.level)
        .and_then(|s| s.floor)
        .map(|f| &b.slabs[f])
        .filter(|f| f.on_grade)
        .map_or(ground_beams, |f| {
            (frame::slab_top(b, f) - f.thickness).max(ground_beams)
        })
        .max(c.base)
}

/// Deepest beam framing into the top of column `c`, metres.
fn top_beam_depth(st: &Structure, c: &bim::Column) -> f64 {
    st.beams
        .iter()
        .filter(|m| (m.top - c.top).abs() < 0.05 && frames_into(m, c))
        .map(|m| m.h)
        .fold(0.0, f64::max)
}

/// Does beam `m` end at column `c` (within its half section)?
fn frames_into(m: &bim::Beam, c: &bim::Column) -> bool {
    let (cb, ch) = section_dims(c);
    let reach = cb.max(ch) / 2.0 + 0.01;
    geom::dist(m.start, c.at) <= reach || geom::dist(m.end, c.at) <= reach
}

/// Clear heights between lateral restraints for buckling along the column's local x and
/// local y axes (ACI 318 principle: lu is measured to the members that restrain the column
/// in the direction considered). From the lower restraint ([`lower_restraint`]) up to the
/// soffit of its ceiling slab, or of a deeper beam framing into the column top along
/// that direction.
fn clear_heights(
    b: &Building,
    storeys: &[Storey],
    site: &bim::Site,
    st: &Structure,
    c: &bim::Column,
) -> (f64, f64) {
    let lower = lower_restraint(b, storeys, site, st, c);
    let slab = storeys
        .iter()
        .find(|s| s.level == c.level)
        .and_then(|s| s.ceiling)
        .map_or(0.0, |i| b.slabs[i].thickness);
    let (sn, cs) = vastu_math::sin_cos(c.rotation_deg.to_radians());
    let mut depth = [slab, slab];
    for m in st
        .beams
        .iter()
        .filter(|m| (m.top - c.top).abs() < 0.05 && frames_into(m, c))
    {
        let span = m.span().max(1e-9);
        let along_x = ((m.end[0] - m.start[0]) * cs + (m.end[1] - m.start[1]) * sn).abs() / span;
        if along_x > 0.95 {
            depth[0] = depth[0].max(m.h);
        } else if along_x < 0.3 {
            depth[1] = depth[1].max(m.h);
        }
    }
    (
        (c.top - lower - depth[0]).max(0.0),
        (c.top - lower - depth[1]).max(0.0),
    )
}

/// Column sizes. Across the wall (per line): the smallest 25 mm step from 0.25 m that
/// keeps k·lu/r within the braced limit, but at most 25 mm proud of each face of the
/// walls it sits in and 20 mm thinner than an external wall. Along the wall (per line): from 0.40 m in 50 mm steps until the axial
/// capacity at 1 % steel covers the factored load. Each storey segment is then fitted to
/// its own walls: turned along the wall passing through its node, shortened so it stays
/// inside wall material and clear of doors and windows, and shifted off the node where
/// one side has more room (at most half its length, so the node stays inside it).
fn size_columns(
    b: &Building,
    storeys: &[Storey],
    site: &bim::Site,
    st: &mut Structure,
    dem: &Demand,
    nodes: &BTreeMap<String, P2>,
) {
    let (fc, fy) = {
        let m = mat(st);
        (m.fck(ElementClass::Column), m.fy())
    };
    let lines: BTreeSet<String> = st.columns.iter().map(|c| c.line.clone()).collect();
    for line in lines {
        let node = nodes[&line];
        let segs: Vec<&bim::Column> = st.columns.iter().filter(|c| c.line == line).collect();
        let nu = segs
            .iter()
            .map(|c| {
                dem.axial
                    .get(&c.id)
                    .copied()
                    .unwrap_or_default()
                    .uls(&st.loads)
            })
            .fold(0.0, f64::max);
        let lu = segs
            .iter()
            .map(|c| clear_heights(b, storeys, site, st, c).1)
            .fold(0.0, f64::max);
        let walls_of = |level: &str| -> (&[frame::Seg], &[frame::Opening]) {
            storeys
                .iter()
                .find(|s| s.level == level)
                .map_or((&[][..], &[][..]), |s| (&s.framed[..], &s.openings[..]))
        };
        let wall = segs
            .iter()
            .flat_map(|c| {
                walls_of(&c.level)
                    .0
                    .iter()
                    .filter(|w| w.external && geom::seg_dist(node, w.a, w.b) <= geom::TOL)
                    .map(|w| w.thickness)
            })
            .fold(f64::INFINITY, f64::min);
        let need = ceil_to(
            members::K_EFFECTIVE * lu / (0.3 * members::SLENDER_LIMIT),
            0.025,
        );
        // Thickest wall through the node, in the storey where it is thinnest.
        let host = segs
            .iter()
            .map(|c| {
                walls_of(&c.level)
                    .0
                    .iter()
                    .filter(|w| geom::seg_dist(node, w.a, w.b) <= geom::TOL)
                    .map(|w| w.thickness)
                    .fold(0.0, f64::max)
            })
            .fold(f64::INFINITY, f64::min);
        let mut across = need.max(COLUMN_ACROSS);
        if host.is_finite() && host > 0.0 && across > host + 0.05 {
            across = (host + 0.05).max(COLUMN_ACROSS);
        }
        if wall.is_finite() && across > wall - 0.02 {
            across = (wall - 0.02).max(COLUMN_ACROSS);
        }
        let mut along_req = COLUMN_ALONG_MIN.max(across);
        while along_req < 1.0 - 1e-9
            && members::column_capacity(along_req * across, 0.01, fc, fy) < nu
        {
            along_req += 0.05;
        }
        for c in st.columns.iter_mut().filter(|c| c.line == line) {
            let (walls, openings) = walls_of(&c.level);
            // Try each wall direction through the node: prefer one whose across sides
            // are clear of openings, then one with room for the full length.
            let fit =
                |angle: f64| {
                    let (sn, cs) = vastu_math::sin_cos(angle.to_radians());
                    let (d, n) = ([cs, sn], [-sn, cs]);
                    let minus = frame::reach(walls, openings, node, geom::scale(d, -1.0));
                    let plus = frame::reach(walls, openings, node, d);
                    let side = frame::opening_gap(walls, openings, node, n).min(
                        frame::opening_gap(walls, openings, node, geom::scale(n, -1.0)),
                    );
                    (
                        side >= across / 2.0 + GAP,
                        minus + plus >= along_req - 1e-9,
                        minus + plus,
                        angle,
                        d,
                        minus,
                        plus,
                    )
                };
            let options: Vec<_> = frame::directions(walls, node)
                .into_iter()
                .map(fit)
                .collect();
            let best = options
                .iter()
                .enumerate()
                .max_by(|(i, a), (j, b)| {
                    (a.0, a.1)
                        .cmp(&(b.0, b.1))
                        .then(a.2.min(along_req).total_cmp(&b.2.min(along_req)))
                        .then(j.cmp(i))
                })
                .map(|(_, o)| *o)
                .expect("a direction");
            let (_, _, total, angle, d, minus, plus) = best;
            let along = along_req.min(total).max(0.2);
            let offset = if along <= total {
                0.0f64.clamp(along / 2.0 - minus, plus - along / 2.0)
            } else {
                (plus - minus) / 2.0
            };
            c.at = [mm(node[0] + d[0] * offset), mm(node[1] + d[1] * offset)];
            c.rotation_deg = angle;
            c.section = bim::Section::Rect {
                b: mm(along),
                h: mm(across),
            };
        }
    }
}

fn continuous(st: &Structure, m: &bim::Beam) -> bool {
    m.supports.len() == 2
        && m.supports
            .iter()
            .all(|s| st.columns.iter().any(|c| c.id == *s))
}

fn class_of(m: &bim::Beam) -> ElementClass {
    if m.kind == bim::BeamKind::Ground {
        ElementClass::GroundBeam
    } else {
        ElementClass::Beam
    }
}

/// What a beam soffit has to clear: the highest ceiling plate it crosses and the highest
/// door or window head in the walls it runs along, plus the slab it carries.
struct Below {
    plate: Option<f64>,
    head: Option<f64>,
    slab_thickness: f64,
}

fn below(b: &Building, storeys: &[Storey], beam: &bim::Beam) -> Option<Below> {
    if beam.kind == bim::BeamKind::Ground {
        return None;
    }
    let (s, ci) = storeys.iter().find_map(|s| {
        let ci = s.ceiling?;
        let slab = &b.slabs[ci];
        ((frame::slab_top(b, slab) - GAP - beam.top).abs() < 0.05 && slab.level == beam.level)
            .then_some((s, ci))
    })?;
    let span = beam.span();
    let u = geom::scale(geom::sub(beam.end, beam.start), 1.0 / span);
    let n = [-u[1], u[0]];
    let samples = (span / 0.25).ceil() as usize;
    let mut plate: f64 = f64::NEG_INFINITY;
    for &r in &s.rooms {
        let room = &b.rooms[r];
        let Some(h) = room.ceiling_height else {
            continue;
        };
        let touched = (0..=samples).any(|k| {
            let c = geom::add(beam.start, geom::scale(u, span * k as f64 / samples as f64));
            [-1.0, 1.0].iter().any(|side| {
                geom::inside(
                    geom::add(c, geom::scale(n, side * (beam.b / 2.0 - 0.001))),
                    &room.boundary,
                )
            })
        });
        if touched {
            plate = plate.max(s.elevation + h + 0.015);
        }
    }
    let mut head: f64 = f64::NEG_INFINITY;
    for o in &s.openings {
        let Some(w) = s.walls.iter().find(|w| w.id == o.wall) else {
            continue;
        };
        let wu = geom::scale(geom::sub(w.b, w.a), 1.0 / geom::dist(w.a, w.b));
        if geom::cross(u, wu).abs() > 1e-6
            || geom::cross(u, geom::sub(w.a, beam.start)).abs() > geom::TOL
        {
            continue;
        }
        let t = |x: f64| geom::dot(geom::sub(geom::add(w.a, geom::scale(wu, x)), beam.start), u);
        let (lo, hi) = (t(o.lo).min(t(o.hi)), t(o.lo).max(t(o.hi)));
        if hi > 0.0 && lo < span {
            head = head.max(s.elevation + o.z1);
        }
    }
    Some(Below {
        plate: plate.is_finite().then_some(plate),
        head: head.is_finite().then_some(head),
        slab_thickness: b.slabs[ci].thickness,
    })
}

/// Ground beam width: the thickest base-storey wall it carries, rounded up to 50 mm, at
/// least [`GROUND_BEAM_WIDTH_MIN`] (practice: a tie beam is at least as wide as its wall).
fn ground_beam_width(storeys: &[Storey], beam: &bim::Beam) -> f64 {
    let span = beam.span().max(1e-9);
    let u = geom::scale(geom::sub(beam.end, beam.start), 1.0 / span);
    let mid = geom::scale(geom::add(beam.start, beam.end), 0.5);
    let t = storeys
        .iter()
        .filter(|s| s.level == beam.level)
        .flat_map(|s| s.framed.iter())
        .filter(|w| {
            geom::cross(u, geom::sub(w.b, w.a)).abs() < 1e-6 * geom::dist(w.a, w.b).max(1.0)
                && geom::seg_dist(mid, w.a, w.b) <= geom::TOL
        })
        .map(|w| w.thickness)
        .fold(0.0, f64::max);
    ceil_to(t, 0.05).max(GROUND_BEAM_WIDTH_MIN)
}

/// Beam sizes. Depth from L/16 (at least 0.40 m, ground beams 0.50 m), deepened in 50 mm
/// steps for flexure and shear. Where a ceiling or an opening head below leaves less
/// room, the downstand is reduced; with less than 50 mm of downstand room the beam is
/// concealed in the slab (20 mm shallower than it, so no face meets the soffit). Reduced
/// and concealed beams widen in 50 mm steps (to 0.60 m) instead of deepening.
fn size_beams(b: &Building, storeys: &[Storey], st: &mut Structure, dem: &Demand) {
    let mut sizes = vec![];
    {
        let m = mat(st);
        for beam in &st.beams {
            let class = class_of(beam);
            let (fc, cover) = (m.fck(class), m.cover(class));
            let d = members::beam_demand(
                dem.beam.get(&beam.id).copied().unwrap_or_default(),
                beam.span(),
                continuous(st, beam),
                &st.loads,
            );
            let (min, width) = if class == ElementClass::GroundBeam {
                (GROUND_BEAM_DEPTH_MIN, ground_beam_width(storeys, beam))
            } else {
                (BEAM_DEPTH_MIN, BEAM_WIDTH)
            };
            let mut h = min.max(ceil_to(beam.span() / members::SPAN_DEPTH_BEAM, 0.05));
            let mut w = width;
            let mut capped = false;
            if let Some(under) = below(b, storeys, beam)
                && let Some(clear) = under.plate.into_iter().chain(under.head).reduce(f64::max)
            {
                let room = geom::floor_to(beam.top - clear - 0.005, 0.01);
                if h > room {
                    capped = true;
                    h = if room >= under.slab_thickness + 0.05 {
                        room
                    } else {
                        under.slab_thickness - 0.02
                    };
                }
            }
            loop {
                let dd = members::beam_d(h, cover);
                let (k, _) = members::flexure(d.mu, w, dd, fc);
                let (v, _) = members::beam_shear(d.vu, w, dd, fc, m.fyt());
                if k <= members::K_LIMIT && v <= 1.0 {
                    break;
                }
                if capped {
                    if w >= 0.6 - 1e-9 {
                        break;
                    }
                    w += 0.05;
                } else {
                    if h >= 1.0 - 1e-9 {
                        break;
                    }
                    h += 0.05;
                }
            }
            sizes.push((mm(w), mm(h)));
        }
    }
    for (beam, (w, h)) in st.beams.iter_mut().zip(sizes) {
        beam.b = w;
        beam.h = h;
    }
}

struct PadInput {
    at: P2,
    dx: f64,
    dy: f64,
    ns: f64,
    nu: f64,
}

fn footing_inputs(st: &Structure, dem: &Demand, f: &bim::Footing) -> Vec<PadInput> {
    f.supports
        .iter()
        .filter_map(|id| st.columns.iter().find(|c| c.id == *id))
        .map(|c| {
            let mut load = dem.axial.get(&c.id).copied().unwrap_or_default();
            load.add(dem.base.get(&c.id).copied().unwrap_or_default());
            let (dx, dy) = plan_dims(c);
            PadInput {
                at: c.at,
                dx,
                dy,
                ns: load.service(),
                nu: load.uls(&st.loads),
            }
        })
        .collect()
}

/// Gross bearing pressure under a rectangular pad (kPa): linear pressure under the
/// load resultant, p = N/A·(1 + 6·ex/l + 6·ey/w), plus the pad and backfill weight.
#[allow(clippy::too_many_arguments)]
fn bearing(
    cols: &[PadInput],
    at: P2,
    l: f64,
    w: f64,
    t: f64,
    site: &bim::Site,
    gc: f64,
    strap: bool,
) -> (f64, f64, f64) {
    // A strap (ground) beam balances the moment of a pad shifted off its column.
    let k = if strap { 0.0 } else { 1.0 };
    let ns: f64 = cols.iter().map(|c| c.ns).sum::<f64>().max(1e-9);
    let ex = (cols.iter().map(|c| c.ns * c.at[0]).sum::<f64>() / ns - at[0]).abs();
    let ey = (cols.iter().map(|c| c.ns * c.at[1]).sum::<f64>() / ns - at[1]).abs();
    let df = site.soil.founding_depth;
    let p = ns / (l * w) * (1.0 + k * (6.0 * ex / l + 6.0 * ey / w))
        + gc * t
        + site.soil.unit_weight_kn_m3 * (df - t).max(0.0);
    (p, ex, ey)
}

/// Clear distance kept between a pad and the plot boundary, metres.
const PLOT_GAP: f64 = 0.05;

/// Move a pad centre so the pad stays inside the plot's bounding box.
fn inside_plot(at: P2, l: f64, w: f64, site: &bim::Site) -> P2 {
    if site.plot.len() < 3 {
        return at;
    }
    let (lo, hi) = geom::bounds(&site.plot);
    let fit = |c: f64, half: f64, lo: f64, hi: f64| {
        if c - half < lo + PLOT_GAP {
            lo + PLOT_GAP + half
        } else if c + half > hi - PLOT_GAP {
            hi - PLOT_GAP - half
        } else {
            c
        }
    };
    [
        mm(fit(at[0], l / 2.0, lo[0], hi[0])),
        mm(fit(at[1], w / 2.0, lo[1], hi[1])),
    ]
}

/// Size one pad for its columns; returns (shape, centre, thickness).
/// The pad is centred on the load resultant, kept inside the plot (shifting boundary
/// pads inward), then grown until the eccentric bearing pressure is within the allowable.
fn size_pad(
    cols: &[PadInput],
    site: &bim::Site,
    gc: f64,
    fc: f64,
    cover: f64,
) -> (bim::FootingShape, P2, f64) {
    let q = site.soil.allowable_bearing_kpa;
    let gs = site.soil.unit_weight_kn_m3;
    let df = site.soil.founding_depth;
    let ns: f64 = cols.iter().map(|c| c.ns).sum();
    let nu: f64 = cols.iter().map(|c| c.nu).sum();
    let weight = ns.max(1e-9);
    let centroid = [
        mm(cols.iter().map(|c| c.ns * c.at[0]).sum::<f64>() / weight),
        mm(cols.iter().map(|c| c.ns * c.at[1]).sum::<f64>() / weight),
    ];
    let single = cols.len() == 1;
    let centre = if single { cols[0].at } else { centroid };
    // Smallest pad covering every column with a 0.5 m edge.
    let span = |axis: usize, size: fn(&PadInput) -> f64| {
        2.0 * cols
            .iter()
            .map(|c| (c.at[axis] - centre[axis]).abs() + size(c) / 2.0)
            .fold(0.0, f64::max)
            + 1.0
    };
    let (l0, w0) = if single {
        (1.0f64, 1.0f64)
    } else {
        (span(0, |c| c.dx), span(1, |c| c.dy))
    };
    let mut t = FOOTING_MIN_THICKNESS;
    let (mut l, mut w, mut at) = (l0, w0, centre);
    for _ in 0..20 {
        let qnet = (q - gc * t - gs * (df - t).max(0.0)).max(q * 0.1);
        let area = ns / qnet;
        if single {
            let side = ceil_to(area.sqrt(), 0.05).max(1.0);
            (l, w) = (side, side);
        } else if l0 >= w0 {
            // Keep the length along the column group and widen across it.
            (l, w) = (ceil_to(l0, 0.05), ceil_to(w0.max(area / l0), 0.05));
        } else {
            (l, w) = (ceil_to(l0.max(area / w0), 0.05), ceil_to(w0, 0.05));
        }
        at = inside_plot(centre, l, w, site);
        for _ in 0..200 {
            if bearing(cols, at, l, w, t, site, gc, at != centre).0 <= q {
                break;
            }
            if single || l0 < w0 {
                l += 0.05;
            }
            if single || l0 >= w0 {
                w += 0.05;
            }
            at = inside_plot(centre, l, w, site);
        }
        // Thickness: the least, in 50 mm steps from the minimum, that passes punching,
        // one-way shear and flexure of the cantilever (no rigid-pad depth rule).
        let proj = overhang(cols, at, l, w);
        let qu = nu / (l * w);
        let mut need = FOOTING_MIN_THICKNESS;
        while need < 2.0 - 1e-9 {
            let d = need - cover - 0.016;
            let punch = cols
                .iter()
                .map(|c| members::punching(c.nu, c.dx, c.dy, d, l * w * c.nu / nu.max(1e-9), fc))
                .fold(0.0, f64::max);
            let shear = members::oneway_shear(qu, proj, d, fc);
            let (k, _) = members::flexure(qu * proj * proj / 2.0, 1.0, d, fc);
            if punch <= 1.0 && shear <= 1.0 && k <= members::K_LIMIT {
                break;
            }
            need = mm(need + 0.05);
        }
        if (need - t).abs() < 1e-9 {
            break;
        }
        t = need;
    }
    let shape = if single {
        bim::FootingShape::Isolated { l: mm(l), w: mm(w) }
    } else {
        bim::FootingShape::Combined { l: mm(l), w: mm(w) }
    };
    (shape, at, mm(t))
}

/// Largest cantilever of a pad beyond the outermost column faces, metres.
fn overhang(cols: &[PadInput], centre: P2, l: f64, w: f64) -> f64 {
    let reach = |axis: usize, size: fn(&PadInput) -> f64| {
        cols.iter()
            .map(|c| (c.at[axis] - centre[axis]).abs() + size(c) / 2.0)
            .fold(0.0, f64::max)
    };
    (l / 2.0 - reach(0, |c| c.dx))
        .max(w / 2.0 - reach(1, |c| c.dy))
        .max(0.0)
}

fn rect(f: &bim::Footing) -> Option<(P2, P2)> {
    match f.shape {
        bim::FootingShape::Isolated { l, w } | bim::FootingShape::Combined { l, w } => Some((
            [f.at[0] - l / 2.0, f.at[1] - w / 2.0],
            [f.at[0] + l / 2.0, f.at[1] + w / 2.0],
        )),
        _ => None,
    }
}

/// Clear gap kept between pads, metres.
const PAD_GAP: f64 = 0.1;

fn size_footings(st: &mut Structure, dem: &Demand, site: &bim::Site) {
    let (gc, fc, cover) = {
        let m = mat(st);
        (
            st.loads.concrete_density.value,
            m.fck(ElementClass::Foundation),
            m.cover(ElementClass::Foundation),
        )
    };
    let resize = |st: &Structure, f: &mut bim::Footing| {
        let cols = footing_inputs(st, dem, f);
        if !cols.is_empty() {
            let (shape, at, t) = size_pad(&cols, site, gc, fc, cover);
            f.shape = shape;
            f.at = at;
            f.thickness = t;
        }
    };
    let mut pads = st.footings.clone();
    for f in &mut pads {
        resize(st, f);
    }
    // Merge overlapping pads into combined pads until none overlap.
    loop {
        let mut pair = None;
        'outer: for i in 0..pads.len() {
            for j in i + 1..pads.len() {
                if let (Some(a), Some(c)) = (rect(&pads[i]), rect(&pads[j]))
                    && a.0[0] < c.1[0] + PAD_GAP
                    && c.0[0] < a.1[0] + PAD_GAP
                    && a.0[1] < c.1[1] + PAD_GAP
                    && c.0[1] < a.1[1] + PAD_GAP
                {
                    pair = Some((i, j));
                    break 'outer;
                }
            }
        }
        let Some((i, j)) = pair else { break };
        let other = pads.remove(j);
        let f = &mut pads[i];
        f.supports.extend(other.supports);
        f.supports.sort();
        f.supports.dedup();
        f.shape = bim::FootingShape::Combined { l: 1.0, w: 1.0 };
        let mut merged = f.clone();
        resize(st, &mut merged);
        pads[i] = merged;
    }
    st.footings = pads;
}

/// Base of each lowest column segment = top of the footing that supports it.
fn set_column_bases(st: &mut Structure) {
    for f in &st.footings {
        let top = mm(f.bottom + f.thickness);
        for id in &f.supports {
            if let Some(c) = st.columns.iter_mut().find(|c| c.id == *id) {
                c.base = top;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Checks and reinforcement
// ---------------------------------------------------------------------------------------

struct Checker<'a> {
    b: &'a Building,
    storeys: &'a [Storey],
    site: &'a bim::Site,
    dem: &'a Demand,
    checks: Vec<bim::MemberCheck>,
    rebar: Vec<bim::RebarSet>,
    slabs: Vec<bim::SlabDesign>,
}

const COVER_MIN: [(ElementClass, f64, &str); 6] = [
    (ElementClass::Foundation, 75.0, "GS-072"),
    (ElementClass::GroundBeam, 75.0, "GS-072"),
    (ElementClass::Column, 30.0, "GS-071"),
    (ElementClass::Beam, 30.0, "GS-070"),
    (ElementClass::Slab, 25.0, "GS-068"),
    (ElementClass::Wall, 30.0, "GS-069"),
];

impl Checker<'_> {
    fn push(&mut self, c: bim::MemberCheck) {
        self.checks.push(c);
    }

    #[allow(clippy::too_many_arguments)]
    fn bars(
        &mut self,
        host: &str,
        tag: &str,
        d: u32,
        shape: &str,
        count: u32,
        spacing: Option<u32>,
        len_mm: f64,
        layer: &str,
    ) {
        let n = self.rebar.iter().filter(|r| r.host == host).count() + 1;
        // Runs longer than a stock bar are made of lapped pieces.
        let (pieces, piece) = members::lapped(len_mm, d);
        self.rebar.push(bim::RebarSet {
            mark: format!("{host}-{tag}{n}"),
            host: host.into(),
            diameter_mm: d,
            shape_code: shape.into(),
            count: count.max(1) * pieces,
            spacing_mm: spacing,
            cut_length_mm: members::cut(piece),
            layer: if pieces > 1 {
                format!("{layer} ({pieces} pieces lapped {}d)", members::LAP_D)
            } else {
                layer.into()
            },
        });
    }

    fn run(&mut self, st: &Structure) {
        let m = mat(st);
        // Materials.
        for (class, min, gs) in COVER_MIN {
            let spec = m.spec(class);
            self.push(check_min(
                &format!("materials/{}", class_name(class)),
                "cover",
                spec.cover_mm,
                min,
                "mm",
                &format!("minimum cover {min} mm [ALD p2 2.1] {gs} (unverified)"),
            ));
        }
        let gw = self.site.soil.groundwater_depth;
        self.push(check(
            "site",
            "groundwater_below_founding",
            self.site.soil.founding_depth,
            gw,
            "m",
            "founding depth / groundwater depth; deeper footings need dewatering and uplift design (GS-079, GS-086)",
        ));
        self.columns(st, &m);
        self.beams(st, &m);
        self.footings(st, &m);
        self.slab_panels(st, &m);
    }

    fn columns(&mut self, st: &Structure, m: &Mat) {
        let (fc, fy) = (m.fck(ElementClass::Column), m.fy());
        let cover = m.cover(ElementClass::Column) * 1000.0;
        let with_footing: BTreeSet<&str> = st
            .footings
            .iter()
            .flat_map(|f| f.supports.iter().map(String::as_str))
            .collect();
        for c in &st.columns {
            let (b, h) = section_dims(c);
            let ag = b * h;
            let nu = self
                .dem
                .axial
                .get(&c.id)
                .copied()
                .unwrap_or_default()
                .uls(&st.loads);
            let lowest = !st
                .columns
                .iter()
                .any(|o| o.line == c.line && o.base < c.base - 1e-9);
            let (lu_x, lu_y) = clear_heights(self.b, self.storeys, self.site, st, c);
            let lu = lu_x.max(lu_y);
            let k = members::K_EFFECTIVE;
            // Governing direction: buckling along local x is resisted by b, along y by h.
            let (klr, lu_g, t, w) = {
                let (rx, ry) = (k * lu_x / (0.3 * b), k * lu_y / (0.3 * h));
                if rx >= ry {
                    (rx, lu_x, b, h)
                } else {
                    (ry, lu_y, h, b)
                }
            };
            let mut rho = members::column_rho(nu, ag, fc, fy).min(0.04);
            if klr <= members::SLENDER_LIMIT {
                self.push(check(
                    &c.id,
                    "slenderness",
                    klr,
                    members::SLENDER_LIMIT,
                    "k·lu/r",
                    &format!("braced short column: k·lu/r ≤ 40, slenderness neglected (ACI 318 principle), k = {k}, lu = {lu_g:.2} m, r = 0.3·{t:.3} m"),
                ));
            } else {
                // Slender braced column: moments magnified by the non-sway method; the
                // steel ratio rises (to 4 %) until the magnified section check passes.
                let dl = self.dem.axial.get(&c.id).copied().unwrap_or_default();
                let sustained = st.loads.dead_factor * dl.d / dl.uls(&st.loads).max(1e-9);
                let mut sl = members::slender(nu, t, w, lu_g, rho, sustained, fc, fy, cover);
                while sl.interaction > 1.0 && rho < 0.04 - 1e-9 {
                    rho = (rho + 0.0025).min(0.04);
                    sl = members::slender(nu, t, w, lu_g, rho, sustained, fc, fy, cover);
                }
                self.push(check(
                    &c.id,
                    "slenderness",
                    klr,
                    members::SLENDER_MAX,
                    "k·lu/r",
                    &format!("slender braced column (k·lu/r > 40): designed for magnified moments up to the 100 limit of the moment-magnifier method (ACI 318 principle), k = {k}, lu = {lu_g:.2} m, r = 0.3·{t:.3} m"),
                ));
                self.push(check(
                    &c.id,
                    "moment_magnifier",
                    sl.delta,
                    1.4,
                    "δ",
                    &format!("δ = Cm/(1 − Pu/0.75Pc), Cm = 1, Pc = π²EI/(k lu)², EI = 0.4 Ec Ig/(1 + βdns), βdns = {sustained:.2}, Pc = {:.0} kN; second-order moment at most 1.4 × first-order (ACI 318 principle)", sl.pc),
                ));
                self.push(check(
                    &c.id,
                    "second_order",
                    sl.interaction,
                    1.0,
                    "Pu/φPo + Mc/φMo",
                    &format!("Mc = δ·Pu·(15 mm + 0.03h) = {:.1} kNm (minimum moment), linear P–M interaction (conservative), ρ = {rho:.4}", sl.mc),
                ));
            }
            let cap = members::column_capacity(ag, rho, fc, fy);
            self.push(check(
                &c.id,
                "axial",
                nu,
                cap,
                "kN",
                &format!("Nu = 1.2D + 1.6L vs φPn = 0.80·0.65·(0.85 f'c (Ag − Ast) + fy Ast), ρ = {:.3} (ACI 318 principle)", rho),
            ));
            let supported = if lowest {
                with_footing.contains(c.id.as_str())
            } else {
                true
            };
            self.push(flag(
                &c.id,
                "support",
                usize::from(!supported),
                "lowest segment of each column line stands on a footing",
            ));
            // Doors and windows the column cuts into (plan overlap; it spans the storey).
            let quad = frame::corners(c.at, b, h, c.rotation_deg);
            let clashes: Vec<&str> = self
                .storeys
                .iter()
                .filter(|s| s.level == c.level)
                .flat_map(|s| s.openings.iter().map(move |o| (s, o)))
                .filter(|(s, o)| {
                    s.walls
                        .iter()
                        .find(|w| w.id == o.wall)
                        .is_some_and(|w| frame::overlap(&quad, &frame::opening_quad(w, o)))
                })
                .map(|(_, o)| o.id.as_str())
                .collect();
            self.push(flag(
                &c.id,
                "opening_clearance",
                clashes.len(),
                &format!(
                    "column clear of doors and windows{}",
                    if clashes.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", clashes.join(", "))
                    }
                ),
            ));
            // Bars: T16 (T20 above 12 bars), at least 4 and even.
            let as_req = rho * ag * 1e6;
            let mut d = 16;
            let mut n = ((as_req / members::bar_area(16)).ceil() as u32).max(4);
            if n > 12 {
                d = 20;
                n = ((as_req / members::bar_area(20)).ceil() as u32).max(4);
            }
            n += n % 2;
            let height = (c.top - c.base) * 1000.0;
            if lowest {
                let footing_t = st
                    .footings
                    .iter()
                    .find(|f| f.supports.contains(&c.id))
                    .map_or(0.4, |f| f.thickness);
                let starter = footing_t * 1000.0 - m.cover(ElementClass::Foundation) * 1000.0
                    + 12.0 * d as f64;
                self.bars(
                    &c.id,
                    "v",
                    d,
                    "11",
                    n,
                    None,
                    height + 50.0 * d as f64 + starter,
                    "vertical (starter bent into footing)",
                );
            } else {
                self.bars(
                    &c.id,
                    "v",
                    d,
                    "00",
                    n,
                    None,
                    height + 50.0 * d as f64,
                    "vertical (lap 50d above floor)",
                );
            }
            // Links: ≤ min(16 db, 48 dt, least dimension) along the column (ACI 318
            // principle); at each end over l0 = max(largest dimension, lu/6, 450 mm) and
            // through the beam-column joint at ≤ min(8 db, 24 dt, least/2, 300 mm)
            // (practice: intermediate-frame detailing, ACI 318 §18.4 principle).
            let least = b.min(h) * 1000.0;
            let s_mid = geom::floor_to((16.0 * d as f64).min(48.0 * 8.0).min(least), 25.0);
            let s_end = geom::floor_to(
                (8.0 * d as f64).min(24.0 * 8.0).min(least / 2.0).min(300.0),
                25.0,
            );
            let l0 = (b.max(h) * 1000.0).max(lu * 1000.0 / 6.0).max(450.0);
            let joint = top_beam_depth(st, c) * 1000.0;
            let z = members::links(height, 2.0 * l0 + joint, s_end, s_mid);
            let link =
                members::link_length(b * 1000.0 - 2.0 * cover, h * 1000.0 - 2.0 * cover, 8) as f64;
            self.bars(
                &c.id,
                "l",
                8,
                "51",
                z.n_end,
                Some(z.s_end),
                link,
                "links, end zones and joint",
            );
            self.bars(&c.id, "l", 8, "51", z.n_mid, Some(z.s_mid), link, "links");
        }
    }

    fn beams(&mut self, st: &Structure, m: &Mat) {
        let ids: BTreeSet<&str> = st
            .columns
            .iter()
            .map(|c| c.id.as_str())
            .chain(st.beams.iter().map(|b| b.id.as_str()))
            .collect();
        for beam in &st.beams {
            let class = class_of(beam);
            let (fc, fy, cover) = (m.fck(class), m.fy(), m.cover(class));
            let span = beam.span();
            let cont = continuous(st, beam);
            let d = members::beam_demand(
                self.dem.beam.get(&beam.id).copied().unwrap_or_default(),
                span,
                cont,
                &st.loads,
            );
            let dd = members::beam_d(beam.h, cover);
            let supported =
                beam.supports.len() == 2 && beam.supports.iter().all(|s| ids.contains(s.as_str()));
            self.push(flag(
                &beam.id,
                "support",
                usize::from(!supported),
                "both ends on a column or another beam",
            ));
            self.clearances(beam);
            self.push(check(
                &beam.id,
                "span",
                span,
                st.span_limit,
                "m",
                "span between supports within the layout limit",
            ));
            self.push(check(
                &beam.id,
                "span_depth",
                span / beam.h,
                members::SPAN_DEPTH_BEAM,
                "L/h",
                "deflection without calculation, simply supported limit L/16 (ACI 318 principle)",
            ));
            let (k, z) = members::flexure(d.mu, beam.b, dd, fc);
            self.push(check(
                &beam.id,
                "flexure",
                k,
                members::K_LIMIT,
                "K",
                &format!(
                    "M = wL²/{} = {:.1} kNm, K = M/(b d² fck) ≤ 0.167 (BS EN 1992 simplified)",
                    if cont { 10 } else { 8 },
                    d.mu
                ),
            ));
            let (v, s) = members::beam_shear(d.vu, beam.b, dd, fc, m.fyt());
            self.push(check(
                &beam.id,
                "shear",
                v,
                1.0,
                "Vu/φVn,max",
                &format!(
                    "Vu = {:.1} kN vs φ(Vc + Vs,max), Vc = 0.17√f'c b d (ACI 318 principle)",
                    d.vu
                ),
            ));
            let as_min = (0.25 * fc.sqrt() / fy).max(1.4 / fy) * beam.b * dd * 1e6;
            let as_req = members::steel(d.mu, z, fy).max(as_min);
            let mut bar = 16;
            let mut n = ((as_req / members::bar_area(16)).ceil() as u32).max(2);
            let clear = beam.b * 1000.0 - 2.0 * cover * 1000.0 - 16.0;
            if n > 1 && (clear - n as f64 * 16.0) / (n - 1) as f64 <= 25.0 {
                bar = 20;
                n = ((as_req / members::bar_area(20)).ceil() as u32).max(2);
            }
            let len = span * 1000.0 + 2.0 * 12.0 * bar as f64;
            self.bars(&beam.id, "b", bar, "00", n, None, len, "bottom");
            if cont {
                self.bars(
                    &beam.id,
                    "t",
                    bar,
                    "00",
                    n,
                    None,
                    // 25d past each support centre: a 50d lap with the next span's bars
                    // where the hogging moment is highest.
                    span * 1000.0 + members::LAP_D * bar as f64,
                    "top (continuity over supports, lapped)",
                );
            } else {
                self.bars(
                    &beam.id,
                    "t",
                    12,
                    "00",
                    2,
                    None,
                    span * 1000.0 + 2.0 * 12.0 * 12.0,
                    "top (hangers)",
                );
            }
            // Links: shear spacing ≤ d/2 (ACI 318 principle). Floor and roof beams also get
            // closer links over 2h from each support at ≤ min(d/4, 8 db, 24 dt, 300 mm)
            // (practice: intermediate-frame detailing, ACI 318 §18.4 principle).
            let s_mid = geom::floor_to(s * 1000.0, 25.0).max(100.0);
            let (s_end, zones) = if class == ElementClass::GroundBeam {
                (s_mid, 0.0)
            } else {
                (
                    geom::floor_to(
                        (dd * 1000.0 / 4.0)
                            .min(8.0 * bar as f64)
                            .min(24.0 * 8.0)
                            .min(300.0),
                        25.0,
                    )
                    .max(75.0),
                    4.0 * beam.h * 1000.0,
                )
            };
            let z = members::links(span * 1000.0, zones, s_end, s_mid);
            let link = members::link_length(
                beam.b * 1000.0 - 2000.0 * cover,
                beam.h * 1000.0 - 2000.0 * cover,
                8,
            ) as f64;
            if zones > 0.0 {
                self.bars(
                    &beam.id,
                    "l",
                    8,
                    "51",
                    z.n_end,
                    Some(z.s_end),
                    link,
                    "links (2 legs), end zones",
                );
            }
            self.bars(
                &beam.id,
                "l",
                8,
                "51",
                z.n_mid,
                Some(z.s_mid),
                link,
                "links (2 legs)",
            );
        }
    }

    /// Beam soffit above the ceiling plates of the rooms it crosses and above the heads
    /// of doors and windows in the walls it runs along.
    fn clearances(&mut self, beam: &bim::Beam) {
        let Some(under) = below(self.b, self.storeys, beam) else {
            return;
        };
        let bottom = beam.top - beam.h;
        if let Some(plate) = under.plate {
            self.push(check(
                &beam.id,
                "ceiling_clearance",
                plate,
                bottom,
                "m",
                "ceiling plate top under the beam soffit",
            ));
        }
        if let Some(head) = under.head {
            self.push(check(
                &beam.id,
                "opening_clearance",
                head,
                bottom,
                "m",
                "door and window heads in the wall below under the beam soffit",
            ));
        }
    }

    fn footings(&mut self, st: &Structure, m: &Mat) {
        let (fc, fy, cover) = (
            m.fck(ElementClass::Foundation),
            m.fy(),
            m.cover(ElementClass::Foundation),
        );
        let q = self.site.soil.allowable_bearing_kpa;
        let gc = st.loads.concrete_density.value;
        let gs = self.site.soil.unit_weight_kn_m3;
        for f in &st.footings {
            let cols = footing_inputs(st, self.dem, f);
            let ns: f64 = cols.iter().map(|c| c.ns).sum();
            let nu: f64 = cols.iter().map(|c| c.nu).sum();
            let t = f.thickness;
            let df = (self.site.ground_level - f.bottom).max(t);
            let (l, w) = match &f.shape {
                bim::FootingShape::Isolated { l, w } | bim::FootingShape::Combined { l, w } => {
                    (*l, *w)
                }
                bim::FootingShape::Strip { path, width } => (
                    path.windows(2).map(|p| geom::dist(p[0], p[1])).sum::<f64>(),
                    *width,
                ),
                bim::FootingShape::Raft { outline } => (
                    bim::polygon_area(outline).abs().sqrt(),
                    bim::polygon_area(outline).abs().sqrt(),
                ),
            };
            let area = l * w;
            let pad = matches!(
                f.shape,
                bim::FootingShape::Isolated { .. } | bim::FootingShape::Combined { .. }
            );
            let (ex, ey) = if pad && ns > 0.0 {
                (
                    (cols.iter().map(|c| c.ns * c.at[0]).sum::<f64>() / ns - f.at[0]).abs(),
                    (cols.iter().map(|c| c.ns * c.at[1]).sum::<f64>() / ns - f.at[1]).abs(),
                )
            } else {
                (0.0, 0.0)
            };
            let clearance = match (rect(f), self.site.plot.len() >= 3) {
                (Some((lo, hi)), true) => {
                    let n = self.site.plot.len();
                    [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
                        .iter()
                        .map(|p| {
                            let d = (0..n)
                                .map(|i| {
                                    geom::seg_dist(
                                        *p,
                                        self.site.plot[i],
                                        self.site.plot[(i + 1) % n],
                                    )
                                })
                                .fold(f64::INFINITY, f64::min);
                            if geom::inside(*p, &self.site.plot) {
                                d
                            } else {
                                -d
                            }
                        })
                        .fold(f64::INFINITY, f64::min)
                }
                _ => f64::INFINITY,
            };
            // A pad pushed off its column by the plot line is a strap footing: the ground
            // beam to the next column carries the moment N·e, so bearing is uniform.
            let strap = pad && (ex > 0.005 || ey > 0.005) && clearance <= PLOT_GAP + 0.005;
            let k = if strap { 0.0 } else { 1.0 };
            let p = ns / area * (1.0 + k * (6.0 * ex / l + 6.0 * ey / w)) + gc * t + gs * (df - t);
            self.push(check(
                &f.id,
                "bearing_pressure",
                p,
                q,
                "kPa",
                &format!(
                    "N/A·(1 + 6ex/l + 6ey/w) + γc·t + γs·(Df − t), N = {ns:.1} kN, A = {area:.2} m², e = ({ex:.2}, {ey:.2}) m{} ≤ allowable (GS-078)",
                    if strap { " balanced by the strap beam" } else { "" }
                ),
            ));
            if strap {
                let tied = f.supports.iter().all(|id| {
                    st.columns.iter().find(|c| c.id == *id).is_some_and(|c| {
                        let (cb, ch) = section_dims(c);
                        st.beams.iter().any(|m| {
                            m.kind == bim::BeamKind::Ground
                                && (geom::dist(m.start, c.at) <= cb.max(ch) / 2.0 + 0.01
                                    || geom::dist(m.end, c.at) <= cb.max(ch) / 2.0 + 0.01)
                        })
                    })
                });
                // Design the strap: the ground beam from the column along the shift carries
                // the hogging moment Mu = Nu·e as top steel.
                let strap = f.supports.iter().find_map(|id| {
                    let c = st.columns.iter().find(|c| c.id == *id)?;
                    let e = [f.at[0] - c.at[0], f.at[1] - c.at[1]];
                    st.beams
                        .iter()
                        .filter(|m| m.kind == bim::BeamKind::Ground && frames_into(m, c))
                        .max_by(|a, b| {
                            let along = |m: &bim::Beam| {
                                let u = geom::sub(m.end, m.start);
                                (u[0] * e[0] + u[1] * e[1]).abs() / m.span().max(1e-9)
                            };
                            along(a).total_cmp(&along(b)).then(b.id.cmp(&a.id))
                        })
                });
                if let Some(gb) = strap {
                    let (gfc, gcover) = (
                        m.fck(ElementClass::GroundBeam),
                        m.cover(ElementClass::GroundBeam),
                    );
                    // The strap moment adds to the beam's own gravity hogging at the column.
                    let strap_m = nu * ex.max(ey);
                    let gravity = members::beam_demand(
                        self.dem.beam.get(&gb.id).copied().unwrap_or_default(),
                        gb.span(),
                        continuous(st, gb),
                        &st.loads,
                    )
                    .mu;
                    let mu = gravity + strap_m;
                    let gd = members::beam_d(gb.h, gcover);
                    let (k, z) = members::flexure(mu, gb.b, gd, gfc);
                    self.push(check(
                        &gb.id,
                        "strap_flexure",
                        k,
                        members::K_LIMIT,
                        "K",
                        &format!(
                            "strap for footing {}: Mu = gravity hogging {gravity:.1} + Nu·e {strap_m:.1} = {mu:.1} kNm, K = M/(b d² fck) (BS EN 1992 simplified)",
                            f.id
                        ),
                    ));
                    // Top steel for the combined moment, less the beam's own top bars.
                    let provided: f64 = self
                        .rebar
                        .iter()
                        .filter(|r| r.host == gb.id && r.layer.starts_with("top"))
                        .map(|r| members::bar_area(r.diameter_mm) * f64::from(r.count))
                        .sum();
                    let need = members::steel(mu, z, fy) - provided;
                    let n = (need / members::bar_area(16)).ceil().max(0.0) as u32;
                    if n > 0 {
                        self.bars(
                            &gb.id,
                            "s",
                            16,
                            "00",
                            n,
                            None,
                            gb.span() * 1000.0 + 2.0 * 12.0 * 16.0,
                            &format!("top (strap moment from {})", f.id),
                        );
                    }
                }
                self.push(flag(
                    &f.id,
                    "strap_beam",
                    usize::from(!tied),
                    &format!(
                        "pad shifted inside the plot by e = ({ex:.2}, {ey:.2}) m; a ground beam to the next column must act as a strap beam for M = N·e = {:.1} kNm (engineer to design)",
                        ns * ex.max(ey)
                    ),
                ));
            } else if pad {
                self.push(check(
                    &f.id,
                    "eccentricity",
                    (6.0 * ex / l).max(6.0 * ey / w),
                    1.0,
                    "6e/L",
                    "load resultant within the middle third of the pad (no uplift at an edge)",
                ));
            }
            if clearance.is_finite() {
                self.push(bim::MemberCheck {
                    element: f.id.clone(),
                    check: "inside_plot".into(),
                    value: mm(clearance),
                    limit: 0.0,
                    unit: "m".into(),
                    utilisation: if clearance >= 0.0 {
                        0.0
                    } else {
                        mm(1.0 - clearance)
                    },
                    pass: clearance >= 0.0,
                    basis: "every pad corner inside the plot boundary".into(),
                });
            }
            let d = t - cover - 0.016;
            let punch = cols
                .iter()
                .map(|c| members::punching(c.nu, c.dx, c.dy, d, area * c.nu / nu.max(1e-9), fc))
                .fold(0.0, f64::max);
            self.push(check(
                &f.id,
                "punching",
                punch,
                1.0,
                "Vu/φVc",
                "punching at d/2 from the column, Vc = 0.33√f'c b0 d (ACI 318 principle; GS-095)",
            ));
            let qu = nu / area;
            let proj = overhang(&cols, f.at, l, w);
            let moment = qu * proj * proj / 2.0;
            let (k, z) = members::flexure(moment, 1.0, d, fc);
            self.push(check(
                &f.id,
                "flexure",
                k,
                members::K_LIMIT,
                "K",
                &format!(
                    "cantilever {proj:.2} m at the column face, m = qu·a²/2 = {moment:.1} kNm/m"
                ),
            ));
            self.push(check(
                &f.id,
                "oneway_shear",
                members::oneway_shear(qu, proj, d, fc),
                1.0,
                "Vu/φVc",
                &format!(
                    "one-way shear at d from the column face, Vu = qu·(a − d), Vc = 0.17√f'c d (ACI 318 principle), a = {proj:.2} m"
                ),
            ));
            let as_req = members::steel(moment, z, fy).max(m.rho_min_slab() * t * 1e6);
            let (bar, s) = members::mesh(as_req, (3.0 * t * 1000.0).min(300.0));
            self.bars(
                &f.id,
                "b",
                bar,
                "00",
                ((w - 2.0 * cover) * 1000.0 / s as f64).floor() as u32 + 1,
                Some(s),
                (l - 2.0 * cover) * 1000.0,
                "bottom x",
            );
            self.bars(
                &f.id,
                "b",
                bar,
                "00",
                ((l - 2.0 * cover) * 1000.0 / s as f64).floor() as u32 + 1,
                Some(s),
                (w - 2.0 * cover) * 1000.0,
                "bottom y",
            );
            // Clearance to buried tanks and manholes (plan radius: tank 1.0 m, manhole 0.4 m).
            if let Some((lo, hi)) = rect(f) {
                for e in &self.b.equipment {
                    let r = match e.kind {
                        bim::EquipmentKind::WaterTank { .. } if e.position[2] < 0.0 => 1.0,
                        bim::EquipmentKind::Manhole
                        | bim::EquipmentKind::InspectionChamber { .. } => 0.4,
                        _ => continue,
                    };
                    let p = [e.position[0], e.position[1]];
                    let dx = (lo[0] - p[0]).max(p[0] - hi[0]).max(0.0);
                    let dy = (lo[1] - p[1]).max(p[1] - hi[1]).max(0.0);
                    let gap = (dx * dx + dy * dy).sqrt();
                    if gap < r + 0.5 {
                        self.push(check_min(&f.id, "clearance", gap, r + 0.5, "m", &format!("plan clearance to buried '{}' (assumed radius {r} m) of at least 0.5 m", e.id)));
                    }
                }
            }
        }
    }

    fn slab_panels(&mut self, st: &Structure, m: &Mat) {
        let (fc, fy, cover) = (
            m.fck(ElementClass::Slab),
            m.fy(),
            m.cover(ElementClass::Slab),
        );
        let as_min_ratio = m.rho_min_slab();
        for si in loads::suspended(self.b, self.storeys) {
            let slab = &self.b.slabs[si];
            let Some(below) = self.storeys.iter().find(|s| s.ceiling == Some(si)) else {
                continue;
            };
            let beams = loads::beams_under(self.b, st, si);
            let h = slab.thickness;
            let as_min = as_min_ratio * h * 1e6;
            let mut used: BTreeSet<String> = BTreeSet::new();
            for bay in bays(self.b, self.storeys, &st.loads, si, below, &beams) {
                let (dx, dy) = (bay.hi[0] - bay.lo[0], bay.hi[1] - bay.lo[1]);
                let (lx, ly) = (dx.min(dy), dx.max(dy));
                let (mut dir, req) = members::slab_thickness(lx, ly, BEAM_WIDTH, fy);
                if dir == bim::SpanDirection::OneWayX && dy < dx {
                    dir = bim::SpanDirection::OneWayY;
                }
                let req = ceil_to(req, 0.005);
                let name = bay.room.clone().unwrap_or_else(|| "bay".into());
                let mut id = format!("s_{}_{name}", slab.id);
                let mut k = 2;
                while used.contains(&id) {
                    id = format!("s_{}_{name}_{k}", slab.id);
                    k += 1;
                }
                used.insert(id.clone());
                self.slabs.push(bim::SlabDesign {
                    id: id.clone(),
                    slab: slab.id.clone(),
                    panel: bay.room.clone(),
                    span_direction: dir,
                    short_span: mm(lx),
                    long_span: mm(ly),
                    required_thickness: mm(req),
                    thickness: h,
                });
                self.push(check(
                    &id,
                    "span_depth",
                    req,
                    h,
                    "m",
                    "required thickness: one-way ln/24, two-way ln(0.8 + fy/1400)/(36 + 9β), at least 125 mm (ACI 318 principle; GS-091)",
                ));
                let w = bay.w_uls;
                // Share of the load spanning x and y: Rankine–Grashof for two-way panels,
                // all of it on the short span for one-way panels.
                let alpha = if dir == bim::SpanDirection::TwoWay {
                    members::short_share(lx, ly)
                } else {
                    1.0
                };
                let share = |along_x: bool| {
                    if (dx <= dy) == along_x {
                        alpha
                    } else {
                        1.0 - alpha
                    }
                };
                let d_main = h - cover - 0.006;
                // Per direction (x then y): span, sagging coefficient (wL²/10 with a
                // continuous edge, wL²/8 between two discontinuous ones) and moments.
                let mut max_k: f64 = 0.0;
                let mut bottom_as = [0.0; 2];
                let mut steel_for = |mu: f64, d: f64| -> f64 {
                    let (k, z) = members::flexure(mu, 1.0, d, fc);
                    max_k = max_k.max(k);
                    members::steel(mu, z, fy)
                };
                let spans = [dx, dy];
                let cont = [
                    bay.continuous[0] || bay.continuous[1],
                    bay.continuous[2] || bay.continuous[3],
                ];
                let max_s = (2.0 * h * 1000.0).min(300.0);
                let mut sets = vec![];
                for axis in 0..2 {
                    let l = spans[axis];
                    let coef = if cont[axis] { 10.0 } else { 8.0 };
                    let mu = share(axis == 0) * w * l * l / coef;
                    // The second layer sits one bar deeper.
                    let d = if (dx <= dy) == (axis == 0) {
                        d_main
                    } else {
                        d_main - 0.012
                    };
                    let need = steel_for(mu, d).max(as_min);
                    bottom_as[axis] = need;
                    let (bar, s) = members::mesh(need, max_s);
                    let rows = (bay.area / spans[1 - axis] * 1000.0 / s as f64).floor() as u32 + 1;
                    sets.push((
                        "b",
                        bar,
                        "00",
                        rows,
                        s,
                        l * 1000.0 + 2.0 * 10.0 * bar as f64,
                        format!("bottom, spanning {}", ["x", "y"][axis]),
                    ));
                }
                // Top steel at each bay edge with a beam: continuous edges for the hogging
                // moment share·w·l²/10 over 0.3 l (ACI 318 detailing principle), discontinuous
                // edges at least 25 % of the span steel over 0.2 l (partial fixity, BS EN
                // 1992 9.3.1.2 principle); each with distribution bars of 20 % of it at
                // ≤ 300 mm (BS EN 1992 9.3.1.1 principle).
                // Roof slabs (exposed to the sun) get a continuous top mesh at the minimum
                // ratio each way against thermal and shrinkage cracking (practice in the
                // Gulf climate); edge and corner bars then only add what the mesh lacks.
                let roof = loads::floor_of(self.storeys, si).is_none();
                let mesh_top = if roof {
                    let (bar, s) = members::mesh(as_min, max_s);
                    for axis in 0..2 {
                        let rows =
                            (bay.area / spans[1 - axis] * 1000.0 / s as f64).floor() as u32 + 1;
                        sets.push((
                            "m",
                            bar,
                            "00",
                            rows,
                            s,
                            spans[axis] * 1000.0 + members::LAP_D * bar as f64,
                            format!("top mesh, spanning {} (roof)", ["x", "y"][axis]),
                        ));
                    }
                    1000.0 * members::bar_area(bar) / s as f64
                } else {
                    0.0
                };
                for (e, name) in ["x0", "x1", "y0", "y1"].iter().enumerate() {
                    if !bay.beam[e] {
                        continue;
                    }
                    let axis = e / 2;
                    let l = spans[axis];
                    let along = bay.area / l;
                    let (need, reach, shape, extra) = if bay.continuous[e] {
                        let mu = share(axis == 0) * w * l * l / 10.0;
                        (
                            steel_for(mu, d_main).max(as_min),
                            0.3 * l,
                            "00",
                            BEAM_WIDTH / 2.0,
                        )
                    } else {
                        (0.25 * bottom_as[axis], 0.2 * l, "11", BEAM_WIDTH - cover)
                    };
                    let need = need - mesh_top;
                    if need <= 1.0 {
                        continue;
                    }
                    let (bar, s) = members::mesh(need, max_s);
                    sets.push((
                        "t",
                        bar,
                        shape,
                        (along * 1000.0 / s as f64).floor() as u32 + 1,
                        s,
                        (reach + extra) * 1000.0
                            + if shape == "11" {
                                12.0 * bar as f64
                            } else {
                                0.0
                            },
                        format!(
                            "top, {} edge {name}",
                            if bay.continuous[e] {
                                "continuous"
                            } else {
                                "discontinuous"
                            }
                        ),
                    ));
                    if roof {
                        continue; // the top mesh distributes
                    }
                    let provided = 1000.0 * members::bar_area(bar) / s as f64;
                    let (db, ds) = members::mesh(0.2 * provided, 300.0);
                    sets.push((
                        "d",
                        db,
                        "00",
                        (reach * 1000.0 / ds as f64).floor() as u32 + 1,
                        ds,
                        along * 1000.0,
                        format!("top distribution, edge {name}"),
                    ));
                }
                // Corners where two discontinuous edges meet: top bars both ways over l/5
                // for the largest span steel (ACI 318 corner reinforcement principle).
                if dir == bim::SpanDirection::TwoWay {
                    let exterior = |e: usize| bay.beam[e] && !bay.continuous[e];
                    let corners = [(0, 2), (0, 3), (1, 2), (1, 3)]
                        .iter()
                        .filter(|(a, b)| exterior(*a) && exterior(*b))
                        .count() as u32;
                    let need = bottom_as[0].max(bottom_as[1]) - mesh_top;
                    if corners > 0 && need > 1.0 {
                        let side = ly / 5.0;
                        let (bar, s) = members::mesh(need, max_s);
                        let rows = (side * 1000.0 / s as f64).floor() as u32 + 1;
                        sets.push((
                            "c",
                            bar,
                            "00",
                            2 * corners * rows,
                            s,
                            side * 1000.0,
                            "top, exterior corners both ways".into(),
                        ));
                    }
                }
                self.push(check(
                    &id,
                    "flexure",
                    max_k,
                    members::K_LIMIT,
                    "K",
                    &format!(
                        "largest of the sagging and hogging moments, w = {w:.1} kN/m², share α = {alpha:.2} on the short span (Rankine–Grashof), m = share·w·l²/10 (8 between discontinuous edges)"
                    ),
                ));
                for (tag, bar, shape, count, s, len, layer) in sets {
                    self.bars(&id, tag, bar, shape, count, Some(s), len, &layer);
                }
            }
        }
        // Slabs on grade: one mesh each way near the top, at least the shrinkage and
        // temperature ratio, spacing ≤ 200 mm (practice for crack control).
        for slab in self.b.slabs.iter().filter(|s| s.on_grade) {
            let holes: f64 = slab.holes.iter().map(|h| bim::polygon_area(h).abs()).sum();
            let area = (bim::polygon_area(&slab.outline).abs() - holes).max(0.0);
            let (lo, hi) = geom::bounds(&slab.outline);
            let (dx, dy) = (hi[0] - lo[0], hi[1] - lo[1]);
            let id = format!("s_{}", slab.id);
            self.slabs.push(bim::SlabDesign {
                id: id.clone(),
                slab: slab.id.clone(),
                panel: None,
                span_direction: bim::SpanDirection::TwoWay,
                short_span: mm(dx.min(dy)),
                long_span: mm(dx.max(dy)),
                required_thickness: SOG_MIN_THICKNESS,
                thickness: slab.thickness,
            });
            self.push(check_min(
                &id,
                "thickness",
                slab.thickness,
                SOG_MIN_THICKNESS,
                "m",
                "slab on grade at least 125 mm (practice for residential ground slabs)",
            ));
            let need = as_min_ratio * slab.thickness * 1e6;
            let (bar, s) = members::mesh(need, SOG_MAX_SPACING);
            let edge = SOG_EDGE_COVER * 1000.0;
            for (axis, span) in [(0, dx), (1, dy)] {
                self.bars(
                    &id,
                    "m",
                    bar,
                    "00",
                    (area / span * 1000.0 / s as f64).floor() as u32 + 1,
                    Some(s),
                    span * 1000.0 - 2.0 * edge,
                    &format!(
                        "mesh {}, one layer near the top (slab on grade)",
                        ["x", "y"][axis]
                    ),
                );
            }
        }
    }
}

/// A beam-bounded bay of a suspended slab, found from 0.25 m samples of the slab.
struct Bay {
    lo: P2,
    hi: P2,
    /// Net slab area of the bay (its rectangle times the share of samples on the slab,
    /// outside holes), m².
    area: f64,
    /// Room of the storey below holding most of the bay.
    room: Option<String>,
    /// Largest factored area load over the bay, kN/m².
    w_uls: f64,
    /// Edges x0, x1, y0, y1: bounded by a beam ...
    beam: [bool; 4],
    /// ... and the slab continues beyond that beam (continuous edge).
    continuous: [bool; 4],
}

const BAY_STEP: f64 = 0.25;
/// Bays narrower than this are slab edges over the supporting beams, not panels, metres.
const BAY_MIN: f64 = 0.6;

/// The unique beam-bounded bays of slab `si`: samples with the same four limits from
/// [`bay_edges`] (beams, slab edges and hole edges) form one bay, counted once whatever
/// rooms it spans.
fn bays(
    b: &Building,
    storeys: &[Storey],
    loads: &bim::Loads,
    si: usize,
    below: &Storey,
    beams: &[&bim::Beam],
) -> Vec<Bay> {
    struct Acc {
        n: usize,
        rooms: BTreeMap<String, usize>,
        w: f64,
        sum: P2,
        hit: [bool; 4],
    }
    let slab = &b.slabs[si];
    let (lo, hi) = geom::bounds(&slab.outline);
    let stops = stops(slab, beams);
    let (nx, ny) = (
        ((hi[0] - lo[0]) / BAY_STEP).ceil() as usize,
        ((hi[1] - lo[1]) / BAY_STEP).ceil() as usize,
    );
    let mut groups: BTreeMap<[i64; 4], Acc> = BTreeMap::new();
    for j in 0..ny {
        for i in 0..nx {
            let p = [
                lo[0] + (i as f64 + 0.5) * BAY_STEP,
                lo[1] + (j as f64 + 0.5) * BAY_STEP,
            ];
            if !frame::on_slab(p, slab) {
                continue;
            }
            let (e, hit) = bay_edges(p, lo, hi, &stops);
            if edge_strip(&e, &hit, &stops) {
                continue;
            }
            let key = e.map(|v| (v * 1000.0).round() as i64);
            let acc = groups.entry(key).or_insert(Acc {
                n: 0,
                rooms: BTreeMap::new(),
                w: 0.0,
                sum: [0.0, 0.0],
                hit,
            });
            acc.n += 1;
            acc.sum = geom::add(acc.sum, p);
            acc.w = acc
                .w
                .max(loads::area_load(b, storeys, loads, si, p).uls(loads));
            if let Some(r) = below
                .rooms
                .iter()
                .map(|&r| &b.rooms[r])
                .find(|r| geom::inside(p, &r.boundary))
            {
                *acc.rooms.entry(r.id.clone()).or_default() += 1;
            }
        }
    }
    let mut out = vec![];
    for (key, acc) in groups {
        let e = key.map(|v| v as f64 / 1000.0);
        let (blo, bhi) = ([e[0], e[2]], [e[1], e[3]]);
        if bhi[0] - blo[0] < BAY_MIN || bhi[1] - blo[1] < BAY_MIN {
            continue;
        }
        let c = geom::scale(acc.sum, 1.0 / acc.n as f64);
        let probe = [
            [blo[0] - 0.3, c[1]],
            [bhi[0] + 0.3, c[1]],
            [c[0], blo[1] - 0.3],
            [c[0], bhi[1] + 0.3],
        ];
        let continuous: [bool; 4] =
            std::array::from_fn(|k| acc.hit[k] && frame::on_slab(probe[k], slab));
        let room = acc
            .rooms
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(r, _)| r.clone());
        // Net area: the bay rectangle times the share of its grid samples on the slab
        // (this removes the 0.25 m grid's rounding at the bay edges).
        let inside = |lo_: f64, hi_: f64, start: f64, n: usize| {
            (0..n)
                .filter(|&k| {
                    let c = start + (k as f64 + 0.5) * BAY_STEP;
                    c > lo_ && c < hi_
                })
                .count()
        };
        let cells = inside(blo[0], bhi[0], lo[0], nx) * inside(blo[1], bhi[1], lo[1], ny);
        let rect = (bhi[0] - blo[0]) * (bhi[1] - blo[1]);
        let area = if cells > 0 {
            rect * acc.n as f64 / cells as f64
        } else {
            acc.n as f64 * BAY_STEP * BAY_STEP
        };
        out.push(Bay {
            lo: blo,
            hi: bhi,
            area,
            room,
            w_uls: acc.w,
            beam: acc.hit,
            continuous,
        });
    }
    out.sort_by(|a, c| {
        (a.lo[1], a.lo[0], a.hi[1], a.hi[0])
            .partial_cmp(&(c.lo[1], c.lo[0], c.hi[1], c.hi[0]))
            .expect("finite")
    });
    out
}

/// Is the bay `e` a slab edge strip: does a beam run inside it within 0.4 m of one of its
/// free (slab or hole edge) sides? Such samples lie over the supporting beam and wall.
fn edge_strip(e: &[f64; 4], beam: &[bool; 4], stops: &[Stop]) -> bool {
    (0..4).any(|k| {
        if beam[k] {
            return false;
        }
        let axis = k / 2; // the side is the line axis-coordinate = e[k]
        let along = 1 - axis;
        let (blo, bhi) = (e[2 * along], e[2 * along + 1]);
        stops.iter().any(|m| {
            m.beam
                && (m.a[axis] - m.b[axis]).abs() < 1e-9
                && (m.a[axis] - e[k]).abs() <= 0.4
                && m.a[axis] > e[2 * axis] + 1e-6
                && m.a[axis] < e[2 * axis + 1] - 1e-6
                && m.a[along].max(m.b[along]) > blo + 0.05
                && m.a[along].min(m.b[along]) < bhi - 0.05
        })
    })
}

/// A line that bounds bays: a beam (a support) or a slab or hole edge (a free edge).
struct Stop {
    a: P2,
    b: P2,
    beam: bool,
}

fn stops(slab: &bim::Slab, beams: &[&bim::Beam]) -> Vec<Stop> {
    let mut out: Vec<Stop> = beams
        .iter()
        .map(|m| Stop {
            a: m.start,
            b: m.end,
            beam: true,
        })
        .collect();
    for poly in std::iter::once(&slab.outline).chain(slab.holes.iter()) {
        let n = poly.len();
        for i in 0..n {
            out.push(Stop {
                a: poly[i],
                b: poly[(i + 1) % n],
                beam: false,
            });
        }
    }
    out
}

/// Limits [x0, x1, y0, y1] of the bay around `c` and whether each is a beam. The first
/// axis runs to the nearest stop crossing the ray through `c` (strictly beyond it); the
/// other axis to the nearest stop parallel to the first that overlaps the band found
/// (so a beam that only partly bounds the bay still divides it). Both orders are tried
/// and the bay with the shorter long side wins (then the smaller area). The slab's
/// bounding box closes any side with no stop.
fn bay_edges(c: P2, lo: P2, hi: P2, stops: &[Stop]) -> ([f64; 4], [bool; 4]) {
    let ray = |axis: usize, sign: f64| -> Option<(f64, bool)> {
        let other = 1 - axis;
        stops
            .iter()
            .filter_map(|m| {
                let (ao, bo) = (m.a[other], m.b[other]);
                if (ao - bo).abs() < 1e-9 {
                    return None; // parallel to the ray
                }
                let t = (c[other] - ao) / (bo - ao);
                if !(-1e-6..=1.0 + 1e-6).contains(&t) {
                    return None;
                }
                let x = m.a[axis] + t * (m.b[axis] - m.a[axis]);
                ((x - c[axis]) * sign > 1e-6).then_some((x, m.beam))
            })
            .min_by(|x, y| {
                ((x.0 - c[axis]) * sign)
                    .total_cmp(&((y.0 - c[axis]) * sign))
                    .then(y.1.cmp(&x.1))
            })
    };
    // Stops parallel to `along` that overlap the band (lo, hi) in `along`.
    let band = |along: usize, sign: f64, (blo, bhi): (f64, f64)| -> Option<(f64, bool)> {
        let other = 1 - along;
        stops
            .iter()
            .filter_map(|m| {
                if (m.a[other] - m.b[other]).abs() > 1e-9 {
                    return None;
                }
                let (s0, s1) = (m.a[along].min(m.b[along]), m.a[along].max(m.b[along]));
                if s1 <= blo + 0.05 || s0 >= bhi - 0.05 {
                    return None;
                }
                let x = m.a[other];
                ((x - c[other]) * sign > 1e-6).then_some((x, m.beam))
            })
            .min_by(|x, y| {
                ((x.0 - c[other]) * sign)
                    .total_cmp(&((y.0 - c[other]) * sign))
                    .then(y.1.cmp(&x.1))
            })
    };
    let fallback = [lo[0], hi[0], lo[1], hi[1]];
    let pick = |r: Option<(f64, bool)>, k: usize| r.unwrap_or((fallback[k], false));
    let rect = |first: usize| -> ([f64; 4], [bool; 4]) {
        let second = 1 - first;
        let (a0, a1) = (
            pick(ray(first, -1.0), 2 * first),
            pick(ray(first, 1.0), 2 * first + 1),
        );
        let (b0, b1) = (
            pick(band(first, -1.0, (a0.0, a1.0)), 2 * second),
            pick(band(first, 1.0, (a0.0, a1.0)), 2 * second + 1),
        );
        let mut e = [0.0; 4];
        let mut beam = [false; 4];
        for (k, v) in [
            (2 * first, a0),
            (2 * first + 1, a1),
            (2 * second, b0),
            (2 * second + 1, b1),
        ] {
            e[k] = v.0;
            beam[k] = v.1;
        }
        (e, beam)
    };
    let size = |e: &[f64; 4]| {
        let (dx, dy) = (e[1] - e[0], e[3] - e[2]);
        (dx.max(dy), dx * dy)
    };
    let (x, y) = (rect(0), rect(1));
    let (sx, sy) = (size(&x.0), size(&y.0));
    if sy.0 < sx.0 - 1e-9 || ((sy.0 - sx.0).abs() <= 1e-9 && sy.1 < sx.1 - 1e-9) {
        y
    } else {
        x
    }
}

fn class_name(c: ElementClass) -> &'static str {
    match c {
        ElementClass::Foundation => "foundation",
        ElementClass::GroundBeam => "ground_beam",
        ElementClass::Column => "column",
        ElementClass::Beam => "beam",
        ElementClass::Slab => "slab",
        ElementClass::Wall => "wall",
    }
}

/// Pass/fail check with no numeric limit: `bad` counts the problems found.
fn flag(element: &str, check: &str, bad: usize, basis: &str) -> bim::MemberCheck {
    bim::MemberCheck {
        element: element.into(),
        check: check.into(),
        value: bad as f64,
        limit: 0.0,
        unit: "count".into(),
        utilisation: if bad == 0 { 0.0 } else { 1.0 + bad as f64 },
        pass: bad == 0,
        basis: basis.into(),
    }
}

/// Scene node of a checked element.
fn node(st: &Structure, element: &str) -> String {
    if st.columns.iter().any(|c| c.id == element) {
        format!("column/{element}")
    } else if st.beams.iter().any(|b| b.id == element) {
        format!("beam/{element}")
    } else if st.footings.iter().any(|f| f.id == element) {
        format!("footing/{element}")
    } else if let Some(s) = st.slabs.iter().find(|s| s.id == element) {
        format!("slab/{}", s.slab)
    } else {
        element.to_owned()
    }
}

fn findings(st: &Structure) -> Vec<Finding> {
    st.checks
        .iter()
        .filter(|c| !c.pass)
        .map(|c| Finding {
            node: node(st, &c.element),
            code: &vastu_core::STRUCT_CHECK,
            message: format!(
                "{} {}: {} {} exceeds {} {} (utilisation {:.2}; {}). {}",
                c.element,
                c.check,
                c.value,
                c.unit,
                c.limit,
                c.unit,
                c.utilisation,
                c.basis,
                bim::PRELIMINARY
            ),
        })
        .collect()
}

/// Largest utilisation per check kind, for summaries.
pub fn max_utilisation(st: &Structure) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for c in &st.checks {
        let e = out.entry(c.check.clone()).or_insert(0.0f64);
        *e = e.max(c.utilisation);
    }
    out
}

/// The design report as deterministic JSON-ready data: the structure plus a summary.
pub fn report(st: &Structure) -> Report<'_> {
    Report {
        status: &st.status,
        note: &st.note,
        summary: Summary {
            columns: st.columns.len(),
            column_lines: st
                .columns
                .iter()
                .map(|c| &c.line)
                .collect::<BTreeSet<_>>()
                .len(),
            beams: st
                .beams
                .iter()
                .filter(|b| b.kind != bim::BeamKind::Ground)
                .count(),
            ground_beams: st
                .beams
                .iter()
                .filter(|b| b.kind == bim::BeamKind::Ground)
                .count(),
            footings: st.footings.len(),
            slab_panels: st.slabs.len(),
            rebar_sets: st.rebar.len(),
            checks: st.checks.len(),
            failed: st.checks.iter().filter(|c| !c.pass).count(),
            max_utilisation: max_utilisation(st),
        },
        structure: st,
    }
}

#[derive(serde::Serialize)]
pub struct Report<'a> {
    pub status: &'a str,
    pub note: &'a str,
    pub summary: Summary,
    pub structure: &'a Structure,
}

#[derive(serde::Serialize)]
pub struct Summary {
    pub columns: usize,
    pub column_lines: usize,
    pub beams: usize,
    pub ground_beams: usize,
    pub footings: usize,
    pub slab_panels: usize,
    pub rebar_sets: usize,
    pub checks: usize,
    pub failed: usize,
    pub max_utilisation: BTreeMap<String, f64>,
}

#[cfg(test)]
mod tests;
