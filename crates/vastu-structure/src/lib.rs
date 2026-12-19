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
pub const GROUND_BEAM_WIDTH: f64 = 0.30;
pub const BEAM_DEPTH_MIN: f64 = 0.40;
pub const GROUND_BEAM_DEPTH_MIN: f64 = 0.50;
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
    if st.auto {
        layout(b, &storeys, &mut st, site, &mut notes);
    } else {
        st.grid = input.grid.clone();
        st.columns = input.columns.clone();
        st.beams = input.beams.clone();
        st.footings = input.footings.clone();
        explicit_supports(&mut st);
        notes.push(
            "Members are authored in world.toml; the designer checks them without resizing.".into(),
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
        "The ground-floor slab is a slab on grade bearing on compacted fill; ground-floor walls are carried by the ground beams to the footings.".into(),
        format!(
            "Columns at wall corners and junctions (candidates within {} m merged), extra columns so wall lines span at most {} m; a column continues upward only inside a wall.",
            frame::MERGE,
            st.span_limit
        ),
        format!(
            "Columns at least {} m across the wall, widened in 25 mm steps for slenderness (k = {}, braced by slabs and infill) but kept 20 mm inside external walls and at most 25 mm proud of partition faces (nibs); columns turn and shorten to stay inside walls and clear of doors and windows.",
            COLUMN_ACROSS,
            members::K_EFFECTIVE
        ),
        "Beam moments wL²/10 between columns, wL²/8 where an end sits on another beam; no moment redistribution.".into(),
        "Slab panels: the beam-bounded bay holding most of each room under the slab; top reinforcement over beams and trimmer beams at stair openings are for detailing.".into(),
        "Pads are centred on the load resultant; bearing uses linear pressure p = N/A·(1 + 6e/L). Pads at the plot line are shifted inside it and act as strap footings: the ground beam to the next column carries M = N·e (strap beam design by the engineer) and their bearing is taken as uniform; combined pads are widened across their column group and their longitudinal bending between columns is for the engineer.".into(),
        format!(
            "GS-077 (unverified): the checklist asks for a detail or note where column f'c is below 1.4 × slab f'c; with column {} and slab {} this applies, so the drawings need that note. Under the ACI 318 principle the 1.4 ratio concerns columns stronger than the floor; to be verified against [ALD p3 2.5].",
            st.materials.concrete.iter().find(|c| c.element == ElementClass::Column).map_or("?", |c| c.grade.as_str()),
            st.materials.concrete.iter().find(|c| c.element == ElementClass::Slab).map_or("?", |c| c.grade.as_str()),
        ),
    ]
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

/// Clear height between lateral restraints: from the floor slab soffit (slab on grade or
/// the ground beams for the lowest segment) to the underside of the deepest beam framing
/// into the column top.
fn clear_height(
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
    let lower = if lowest {
        storeys
            .iter()
            .find(|s| s.level == c.level)
            .and_then(|s| s.floor)
            .map(|f| frame::slab_top(b, &b.slabs[f]) - b.slabs[f].thickness)
            .unwrap_or(site.ground_level - GROUND_BEAM_COVER)
            .max(c.base)
    } else {
        c.base
    };
    let beam_depth = st
        .beams
        .iter()
        .filter(|m| {
            (m.top - c.top).abs() < 0.05 && {
                let (cb, ch) = section_dims(c);
                let reach = cb.max(ch) / 2.0 + 0.01;
                geom::dist(m.start, c.at) <= reach || geom::dist(m.end, c.at) <= reach
            }
        })
        .map(|m| m.h)
        .fold(0.0, f64::max);
    (c.top - lower - beam_depth).max(0.0)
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
            .map(|c| clear_height(b, storeys, site, st, c))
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
                    let (sn, cs) = angle.to_radians().sin_cos();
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
                (GROUND_BEAM_DEPTH_MIN, GROUND_BEAM_WIDTH)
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
    let mut t = 0.4;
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
        let proj = overhang(cols, at, l, w);
        let mut need = (0.4f64).max(ceil_to(proj / 2.0, 0.05));
        let d = need - cover - 0.016;
        let punch = cols
            .iter()
            .map(|c| members::punching(c.nu, c.dx, c.dy, d, l * w * c.nu / nu.max(1e-9), fc))
            .fold(0.0, f64::max);
        if punch > 1.0 {
            need = need.max(t + 0.05);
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
        self.rebar.push(bim::RebarSet {
            mark: format!("{host}-{tag}{n}"),
            host: host.into(),
            diameter_mm: d,
            shape_code: shape.into(),
            count: count.max(1),
            spacing_mm: spacing,
            cut_length_mm: members::cut(len_mm),
            layer: layer.into(),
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
            let rho = members::column_rho(nu, ag, fc, fy).min(0.04);
            let cap = members::column_capacity(ag, rho, fc, fy);
            self.push(check(
                &c.id,
                "axial",
                nu,
                cap,
                "kN",
                &format!("Nu = 1.2D + 1.6L vs φPn = 0.80·0.65·(0.85 f'c (Ag − Ast) + fy Ast), ρ = {:.3} (ACI 318 principle)", rho),
            ));
            let lowest = !st
                .columns
                .iter()
                .any(|o| o.line == c.line && o.base < c.base - 1e-9);
            let lu = clear_height(self.b, self.storeys, self.site, st, c);
            let r = 0.3 * b.min(h);
            self.push(check(
                &c.id,
                "slenderness",
                members::K_EFFECTIVE * lu / r,
                members::SLENDER_LIMIT,
                "k·lu/r",
                &format!("braced short-column limit, k = {}, lu = {:.2} m, r = 0.3·{:.2} m (ACI 318 principle)", members::K_EFFECTIVE, lu, b.min(h)),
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
            let s = geom::floor_to(
                (16.0 * d as f64).min(48.0 * 8.0).min(b.min(h) * 1000.0),
                25.0,
            );
            self.bars(
                &c.id,
                "l",
                8,
                "51",
                (height / s).floor() as u32 + 1,
                Some(s as u32),
                members::link_length(b * 1000.0 - 2.0 * cover, h * 1000.0 - 2.0 * cover, 8) as f64,
                "links",
            );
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
                    len,
                    "top (continuity over supports)",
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
            let s = geom::floor_to(s * 1000.0, 25.0).max(100.0);
            self.bars(
                &beam.id,
                "l",
                8,
                "51",
                (span * 1000.0 / s).floor() as u32 + 1,
                Some(s as u32),
                members::link_length(
                    beam.b * 1000.0 - 2000.0 * cover,
                    beam.h * 1000.0 - 2000.0 * cover,
                    8,
                ) as f64,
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
                        bim::EquipmentKind::Manhole => 0.4,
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
        for si in loads::suspended(self.b, self.storeys) {
            let slab = &self.b.slabs[si];
            let Some(below) = self.storeys.iter().find(|s| s.ceiling == Some(si)) else {
                continue;
            };
            let mut rooms: Vec<&bim::Room> = below
                .rooms
                .iter()
                .map(|&r| &self.b.rooms[r])
                .filter(|r| {
                    r.room_use != bim::RoomUse::Stair
                        && frame::on_slab(geom::centroid(&r.boundary), slab)
                })
                .collect();
            rooms.sort_by(|a, b| a.id.cmp(&b.id));
            let beams = loads::beams_under(self.b, st, si);
            for r in rooms {
                let (dx, dy) = panel(&r.boundary, slab, &beams);
                let (lx, ly) = (dx.min(dy), dx.max(dy));
                let (mut dir, req) = members::slab_thickness(lx, ly, BEAM_WIDTH, fy);
                if dir == bim::SpanDirection::OneWayX && dy < dx {
                    dir = bim::SpanDirection::OneWayY;
                }
                let req = ceil_to(req, 0.005);
                let id = format!("s_{}_{}", slab.id, r.id);
                self.slabs.push(bim::SlabDesign {
                    id: id.clone(),
                    slab: slab.id.clone(),
                    panel: Some(r.id.clone()),
                    span_direction: dir,
                    short_span: mm(lx),
                    long_span: mm(ly),
                    required_thickness: mm(req),
                    thickness: slab.thickness,
                });
                self.push(check(
                    &id,
                    "span_depth",
                    req,
                    slab.thickness,
                    "m",
                    "required thickness: one-way ln/24, two-way ln(0.8 + fy/1400)/(36 + 9β), at least 125 mm (ACI 318 principle; GS-091)",
                ));
                let w = loads::area_load(
                    self.b,
                    self.storeys,
                    &st.loads,
                    si,
                    geom::centroid(&r.boundary),
                )
                .uls(&st.loads);
                let alpha = if dir == bim::SpanDirection::TwoWay {
                    members::short_share(lx, ly)
                } else {
                    1.0
                };
                let mx = alpha * w * lx * lx / 10.0;
                let my = (1.0 - alpha) * w * ly * ly / 10.0;
                let d = slab.thickness - cover - 0.006;
                let (k, z) = members::flexure(mx, 1.0, d, fc);
                self.push(check(&id, "flexure", k, members::K_LIMIT, "K", &format!("short span m = α·w·lx²/10 = {mx:.1} kNm/m, α = {alpha:.2} (Rankine–Grashof)")));
                let as_min = m.rho_min_slab() * slab.thickness * 1e6;
                let max_s = (3.0 * slab.thickness * 1000.0).min(300.0);
                let (bx, sx) = members::mesh(members::steel(mx, z, fy).max(as_min), max_s);
                let (_, zy) = members::flexure(my, 1.0, d - 0.012, fc);
                let (by, sy) = members::mesh(members::steel(my, zy, fy).max(as_min), max_s);
                // Bars spanning the short direction first.
                let (short_len, long_len) = (lx, ly);
                self.bars(
                    &id,
                    "b",
                    bx,
                    "00",
                    (long_len * 1000.0 / sx as f64).floor() as u32 + 1,
                    Some(sx),
                    short_len * 1000.0 + 2.0 * 10.0 * bx as f64,
                    "bottom, short span",
                );
                self.bars(
                    &id,
                    "b",
                    by,
                    "00",
                    (short_len * 1000.0 / sy as f64).floor() as u32 + 1,
                    Some(sy),
                    long_len * 1000.0 + 2.0 * 10.0 * by as f64,
                    "bottom, long span",
                );
            }
        }
    }
}

/// Panel spans (x, y) for a room: the beam-bounded bay containing most of the room.
/// The room is sampled on a 0.5 m grid (on the slab, outside holes); at each sample the
/// bay runs to the nearest beam in each of the four directions (the room's extent where
/// no beam is hit). The most frequent bay wins; ties go to the larger bay.
fn panel(boundary: &[P2], slab: &bim::Slab, beams: &[&bim::Beam]) -> (f64, f64) {
    let (lo, hi) = geom::bounds(boundary);
    let mut counts: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let step = 0.5;
    let (nx, ny) = (
        ((hi[0] - lo[0]) / step).ceil() as usize,
        ((hi[1] - lo[1]) / step).ceil() as usize,
    );
    for i in 0..nx {
        for j in 0..ny {
            let p = [
                lo[0] + (i as f64 + 0.5) * step,
                lo[1] + (j as f64 + 0.5) * step,
            ];
            if geom::inside(p, boundary) && frame::on_slab(p, slab) {
                let (dx, dy) = bay(p, lo, hi, beams);
                *counts
                    .entry(((dx * 1000.0).round() as i64, (dy * 1000.0).round() as i64))
                    .or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .max_by(|(a, n), (b, m)| n.cmp(m).then((a.0 * a.1).cmp(&(b.0 * b.1))))
        .map_or_else(
            || bay(geom::centroid(boundary), lo, hi, beams),
            |((x, y), _)| (x as f64 / 1000.0, y as f64 / 1000.0),
        )
}

fn bay(c: P2, lo: P2, hi: P2, beams: &[&bim::Beam]) -> (f64, f64) {
    let hit = |axis: usize, sign: f64, fallback: f64| -> f64 {
        let other = 1 - axis;
        beams
            .iter()
            .filter_map(|m| {
                let (a, b) = (m.start, m.end);
                let (ao, bo) = (a[other], b[other]);
                if (ao - bo).abs() < 1e-9 {
                    return None; // parallel to the ray
                }
                let t = (c[other] - ao) / (bo - ao);
                if !(-1e-6..=1.0 + 1e-6).contains(&t) {
                    return None;
                }
                let x = a[axis] + t * (b[axis] - a[axis]);
                ((x - c[axis]) * sign > 0.05).then_some(x)
            })
            .min_by(|x, y| ((x - c[axis]) * sign).total_cmp(&((y - c[axis]) * sign)))
            .unwrap_or(fallback)
    };
    (
        hit(0, 1.0, hi[0]) - hit(0, -1.0, lo[0]),
        hit(1, 1.0, hi[1]) - hit(1, -1.0, lo[1]),
    )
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
