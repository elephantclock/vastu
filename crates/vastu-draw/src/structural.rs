//! Structural sheets driven by the sheet-id convention `S-nnn` (no contract change):
//! `S-100` foundation plan, `S-101`..`S-199` framing plan of the level named by the sheet's
//! `plan` view, `S-2nn` schedules, `S-3nn` typical details.

use std::collections::BTreeMap;

use vastu_bim::{
    Beam, BeamKind, Building, ElementClass, Footing, FootingShape, Level, RebarSet, Section,
    SheetView, Structure, polygon_area,
};

use crate::font;
use crate::ir::*;
use crate::{DrawError, Sheet, SheetInfo, invalid};

/// Printed in the title block of every structural sheet.
pub(crate) const PRELIM_NOTE: &str = "Preliminary: requires structural engineer design and stamp";

/// Levels closer than this to a higher level share its framing sheet (annex, service block).
const GROUP_GAP: f64 = 1.5;

pub(crate) fn is_structural(id: &str) -> bool {
    id.starts_with("S-")
}

pub(crate) fn sheet(
    building: &Building,
    definition: &vastu_bim::Sheet,
    info: SheetInfo,
) -> Result<Sheet, DrawError> {
    let st = building.structure.as_ref().ok_or_else(|| {
        invalid(
            &definition.id,
            "the building has no structure",
            "add a [structural] table or run the preliminary designer before drawing S- sheets",
        )
    })?;
    let ctx = Ctx::new(building, st, definition.scale)?;
    let number = definition.id[2..].parse::<u32>().unwrap_or(0);
    let unsupported = || DrawError::Unsupported {
        sheet: definition.id.clone(),
        view: format!("{:?}", definition.view),
    };
    match number {
        100 => Sheet::new(info, ctx.foundation_plan()),
        101..=199 => match &definition.view {
            SheetView::Plan { level, .. } => Sheet::new(info, ctx.framing_plan(level)?),
            _ => Err(unsupported()),
        },
        200..=299 => Sheet::with_tables(info, ctx.schedules()),
        300..=399 => Sheet::new(info, ctx.details()),
        _ => Err(unsupported()),
    }
}

// ---------------------------------------------------------------------------------------
// Type marks and schedules
// ---------------------------------------------------------------------------------------

/// Members with identical schedule data share a mark (F1, C1, B1 ...).
#[derive(Default)]
struct Types {
    /// Element id to mark.
    marks: BTreeMap<String, String>,
    /// Mark, schedule cells and member ids, in mark order.
    rows: Vec<(String, Vec<String>, Vec<String>)>,
}

impl Types {
    fn build(prefix: &str, items: Vec<(String, Vec<String>)>) -> Self {
        let mut order: Vec<Vec<String>> = Vec::new();
        let mut members: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for (id, key) in items {
            if !members.contains_key(&key) {
                order.push(key.clone());
            }
            members.entry(key).or_default().push(id);
        }
        let mut t = Self::default();
        for (n, key) in order.into_iter().enumerate() {
            let mark = format!("{prefix}{}", n + 1);
            let ids = members.remove(&key).unwrap_or_default();
            for id in &ids {
                t.marks.insert(id.clone(), mark.clone());
            }
            t.rows.push((mark, key, ids));
        }
        t
    }
}

fn layer_short(layer: &str) -> String {
    layer
        .split('(')
        .next()
        .unwrap_or("")
        .trim()
        .replace("bottom", "bot")
        .replace(", ", " ")
}

fn bar_text(r: &RebarSet) -> String {
    match r.spacing_mm {
        Some(s) => format!("T{}@{}", r.diameter_mm, s),
        None => format!("{}T{}", r.count, r.diameter_mm),
    }
}

/// Bars of one host whose layer starts with `prefix`, joined; "-" when there are none.
fn bars(st: &Structure, host: &str, prefix: &str) -> String {
    let v: Vec<String> = st
        .rebar
        .iter()
        .filter(|r| r.host == host && r.layer.starts_with(prefix))
        .map(|r| {
            let l = layer_short(&r.layer);
            let l = l.strip_prefix(prefix).unwrap_or(&l).trim().to_string();
            if l.is_empty() {
                bar_text(r)
            } else {
                format!("{} {l}", bar_text(r))
            }
        })
        .collect();
    if v.is_empty() {
        "-".into()
    } else {
        v.join(" + ")
    }
}

fn concrete(st: &Structure, class: ElementClass) -> (String, f64) {
    st.materials
        .concrete
        .iter()
        .find(|c| c.element == class)
        .map_or(("-".into(), 0.0), |c| (c.grade.clone(), c.cover_mm))
}

fn beam_class(b: &Beam) -> ElementClass {
    if b.kind == BeamKind::Ground {
        ElementClass::GroundBeam
    } else {
        ElementClass::Beam
    }
}

fn mm0(m: f64) -> String {
    format!("{:.0}", m * 1000.0)
}

fn section_text(s: &Section) -> String {
    match s {
        Section::Rect { b, h } => format!("{} x {}", mm0(*b), mm0(*h)),
        Section::Circle { d } => format!("D{}", mm0(*d)),
    }
}

fn footing_dims(f: &Footing) -> (String, String) {
    match &f.shape {
        FootingShape::Isolated { l, w } => {
            ("isolated".into(), format!("{} x {}", mm0(*l), mm0(*w)))
        }
        FootingShape::Combined { l, w } => {
            ("combined".into(), format!("{} x {}", mm0(*l), mm0(*w)))
        }
        FootingShape::Strip { width, .. } => ("strip".into(), format!("width {}", mm0(*width))),
        FootingShape::Raft { .. } => ("raft".into(), "outline".into()),
    }
}

/// A level and the lower levels (annex, service block) that share its framing sheet.
fn level_group<'a>(b: &'a Building, level: &str) -> Result<Vec<&'a Level>, DrawError> {
    let top = b
        .levels
        .iter()
        .find(|l| l.id == level)
        .ok_or_else(|| invalid(level, "unknown level", "name a level of the building"))?;
    Ok(b.levels
        .iter()
        .filter(|l| {
            l.id == level
                || (top.elevation - l.elevation > 0.0 && top.elevation - l.elevation < GROUP_GAP)
        })
        .collect())
}

struct Ctx<'a> {
    b: &'a Building,
    st: &'a Structure,
    /// Model metres per paper millimetre.
    u: f64,
    footings: Types,
    columns: Types,
    beams: Types,
    slabs: Types,
}

impl<'a> Ctx<'a> {
    fn new(b: &'a Building, st: &'a Structure, scale: u32) -> Result<Self, DrawError> {
        let u = paper_unit(scale)?;
        let (fg, fc) = concrete(st, ElementClass::Foundation);
        let footings = Types::build(
            "F",
            st.footings
                .iter()
                .map(|f| {
                    let (kind, size) = footing_dims(f);
                    (
                        f.id.clone(),
                        vec![
                            kind,
                            size,
                            mm0(f.thickness),
                            format!("{:.2}", f.bottom),
                            bars(st, &f.id, "bottom x"),
                            bars(st, &f.id, "bottom y"),
                            format!("{fg} / {fc:.0}"),
                        ],
                    )
                })
                .collect(),
        );
        let (cg, cc) = concrete(st, ElementClass::Column);
        let columns = Types::build(
            "C",
            st.columns
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        vec![
                            section_text(&c.section),
                            bars(st, &c.id, "vertical").replace(" vertical", ""),
                            bars(st, &c.id, "links").replace(" links", ""),
                            format!("{cg} / {cc:.0}"),
                        ],
                    )
                })
                .collect(),
        );
        let beams = Types::build(
            "B",
            st.beams
                .iter()
                .map(|bm| {
                    let (g, c) = concrete(st, beam_class(bm));
                    (
                        bm.id.clone(),
                        vec![
                            format!("{:?}", bm.kind).to_lowercase(),
                            format!("{} x {}", mm0(bm.b), mm0(bm.h)),
                            bars(st, &bm.id, "bottom"),
                            bars(st, &bm.id, "top")
                                .replace(" top", "")
                                .replace("top ", ""),
                            bars(st, &bm.id, "links").replace(" links", ""),
                            format!("{g} / {c:.0}"),
                        ],
                    )
                })
                .collect(),
        );
        let (sg, sc) = concrete(st, ElementClass::Slab);
        let slabs = Types::build(
            "S",
            st.slabs
                .iter()
                .map(|s| {
                    (
                        s.id.clone(),
                        vec![
                            mm0(s.thickness),
                            format!("{:?}", s.span_direction),
                            bars(st, &s.id, "bottom, short"),
                            bars(st, &s.id, "bottom, long"),
                            format!("{sg} / {sc:.0}"),
                        ],
                    )
                })
                .collect(),
        );
        Ok(Self {
            b,
            st,
            u,
            footings,
            columns,
            beams,
            slabs,
        })
    }

    fn schedules(&self) -> Vec<Table> {
        let table =
            |title: &str, columns: &[&str], types: &Types, extra: &dyn Fn(&[String]) -> String| {
                Table {
                    title: title.into(),
                    columns: columns.iter().map(|c| (*c).to_string()).collect(),
                    rows: types
                        .rows
                        .iter()
                        .map(|(mark, key, ids)| {
                            let mut row = vec![mark.clone()];
                            row.extend(key.iter().cloned());
                            row.push(ids.len().to_string());
                            row.push(extra(ids));
                            row
                        })
                        .collect(),
                }
            };
        let list = |ids: &[String]| {
            let shown: Vec<&str> = ids.iter().take(4).map(String::as_str).collect();
            if ids.len() > 4 {
                format!("{} ...", shown.join(" "))
            } else {
                shown.join(" ")
            }
        };
        vec![
            table(
                "Footing schedule (sizes and levels in mm and m; bars: bottom x, bottom y)",
                &[
                    "Mark",
                    "Type",
                    "Size",
                    "T",
                    "Founding",
                    "Bars x",
                    "Bars y",
                    "Grade / cover",
                    "No.",
                    "Members",
                ],
                &self.footings,
                &list,
            ),
            table(
                "Column schedule",
                &[
                    "Mark",
                    "Section",
                    "Vertical",
                    "Links",
                    "Grade / cover",
                    "No.",
                    "Members",
                ],
                &self.columns,
                &list,
            ),
            table(
                "Beam schedule (ground = tie beams)",
                &[
                    "Mark",
                    "Kind",
                    "b x h",
                    "Bottom",
                    "Top",
                    "Links",
                    "Grade / cover",
                    "No.",
                    "Members",
                ],
                &self.beams,
                &list,
            ),
            table(
                "Slab schedule",
                &[
                    "Mark",
                    "T",
                    "Span",
                    "Short span bars",
                    "Long span bars",
                    "Grade / cover",
                    "No.",
                    "Members",
                ],
                &self.slabs,
                &list,
            ),
        ]
    }

    // -----------------------------------------------------------------------------------
    // Shared drawing helpers
    // -----------------------------------------------------------------------------------

    fn column_ring(&self, c: &vastu_bim::Column) -> Vec<Point> {
        match &c.section {
            Section::Rect { b, h } => rect_at(c.at, *b, *h, c.rotation_deg).to_vec(),
            Section::Circle { d } => rect_at(c.at, *d, *d, 0.0).to_vec(),
        }
    }

    fn draw_columns<'c>(&self, view: &mut View, cols: impl Iterator<Item = &'c vastu_bim::Column>) {
        for c in cols {
            if let Section::Circle { d } = &c.section {
                view.push(
                    "S-COL",
                    Shape::Circle {
                        centre: c.at,
                        radius: d / 2.0,
                    },
                );
            } else {
                let ring = self.column_ring(c);
                view.push(
                    "S-COL",
                    Shape::Hatch {
                        rings: vec![ring.clone()],
                        pattern: Hatch::Solid,
                    },
                );
                view.push("S-COL", path(ring, true));
            }
        }
    }

    fn draw_beam(&self, view: &mut View, b: &Beam) {
        let d = sub(b.end, b.start);
        let len = distance(b.start, b.end);
        if len < EPS {
            return;
        }
        let n = mul(left(mul(d, 1.0 / len)), b.b / 2.0);
        let ring = vec![
            add(b.start, n),
            add(b.end, n),
            sub(b.end, n),
            sub(b.start, n),
        ];
        let layer = if b.kind == BeamKind::Ground {
            "S-BEAM-GND"
        } else {
            "S-BEAM"
        };
        view.push(layer, path(ring, true));
    }

    /// Place `value` at the first free candidate; the last candidate is used when all clash.
    fn label(
        &self,
        view: &mut View,
        placed: &mut Vec<[Point; 2]>,
        value: &str,
        th: f64,
        candidates: &[(Point, bool)],
    ) {
        let w = font::width(value, th);
        let rect = |at: Point, vertical: bool| -> [Point; 2] {
            if vertical {
                [[at[0] - th, at[1] - w / 2.0], [at[0], at[1] + w / 2.0]]
            } else {
                [[at[0] - w / 2.0, at[1]], [at[0] + w / 2.0, at[1] + th]]
            }
        };
        let hit = |r: [Point; 2], placed: &Vec<[Point; 2]>| {
            placed.iter().any(|p| {
                r[0][0] < p[1][0] && r[1][0] > p[0][0] && r[0][1] < p[1][1] && r[1][1] > p[0][1]
            })
        };
        let mut chosen = candidates.last().copied();
        for &(at, vertical) in candidates {
            if !hit(rect(at, vertical), placed) {
                chosen = Some((at, vertical));
                break;
            }
        }
        if let Some((at, vertical)) = chosen {
            placed.push(rect(at, vertical));
            view.push(
                "S-ANNO",
                Shape::Text(Text {
                    at,
                    height: th,
                    rotation_deg: if vertical { 90.0 } else { 0.0 },
                    align: Align::Centre,
                    value: value.into(),
                }),
            );
        }
    }

    /// Setting-out grid with bubbles and chained dimensions around `[lo, hi]`.
    fn grid(&self, view: &mut View, lo: Point, hi: Point) {
        let u = self.u;
        let r = 3.0 * u;
        let th = 2.2 * u;
        let ext = 1.2;
        let gap = 0.6 * u;
        let mut xs: Vec<(&str, f64)> = Vec::new();
        let mut ys: Vec<(&str, f64)> = Vec::new();
        for a in &self.st.grid {
            let (l, h, v) = match a.direction {
                vastu_bim::GridDirection::X => (lo[0], hi[0], a.offset),
                vastu_bim::GridDirection::Y => (lo[1], hi[1], a.offset),
            };
            if v < l - 0.5 || v > h + 0.5 {
                continue;
            }
            match a.direction {
                vastu_bim::GridDirection::X => xs.push((&a.name, a.offset)),
                vastu_bim::GridDirection::Y => ys.push((&a.name, a.offset)),
            }
        }
        xs.sort_by(|a, b| a.1.total_cmp(&b.1));
        ys.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (x0, x1) = (lo[0] - ext, hi[0] + ext);
        let (y0, y1) = (lo[1] - ext, hi[1] + ext);
        let bubble = |view: &mut View, c: Point, name: &str| {
            view.push(
                "S-GRID",
                Shape::Circle {
                    centre: c,
                    radius: r,
                },
            );
            let h = th.min(r * 1.3 / name.chars().count().max(2) as f64 * 1.6);
            let w = font::width(name, h);
            view.push(
                "S-ANNO",
                text([c[0] - w / 2.0, c[1] - h / 2.0], h, Align::Left, name),
            );
        };
        // Vertical axes: bubbles on top, staggered where axes are closer than a bubble.
        let mut row_end: Vec<f64> = Vec::new();
        for (name, x) in &xs {
            let row = row_end
                .iter()
                .position(|e| x - e >= 2.0 * r + gap)
                .unwrap_or(row_end.len());
            if row == row_end.len() {
                row_end.push(*x);
            } else {
                row_end[row] = *x;
            }
            let cy = y1 + r + row as f64 * (2.0 * r + gap);
            view.line("S-GRID", [*x, y0], [*x, cy - r]);
            bubble(view, [*x, cy], name);
        }
        let mut row_end: Vec<f64> = Vec::new();
        for (name, y) in &ys {
            let row = row_end
                .iter()
                .position(|e| y - e >= 2.0 * r + gap)
                .unwrap_or(row_end.len());
            if row == row_end.len() {
                row_end.push(*y);
            } else {
                row_end[row] = *y;
            }
            let cx = x0 - r - row as f64 * (2.0 * r + gap);
            view.line("S-GRID", [cx + r, *y], [x1, *y]);
            bubble(view, [cx, *y], name);
        }
        // Dimension chains: bottom for the x axes, right for the y axes.
        let chain = |view: &mut View, pts: Vec<f64>, line: f64, vertical: bool| {
            let pos = |t: f64, off: f64| {
                if vertical {
                    [line + off, t]
                } else {
                    [t, line + off]
                }
            };
            if pts.len() < 2 {
                return;
            }
            let (a, z) = (pts[0], pts[pts.len() - 1]);
            view.line("S-ANNO", pos(a, 0.0), pos(z, 0.0));
            let tick = 1.2 * u;
            for t in &pts {
                view.line("S-ANNO", pos(*t, -tick), pos(*t, tick));
            }
            let mut ends: Vec<f64> = Vec::new();
            let mut max_row = 0usize;
            for w in pts.windows(2) {
                let value = format!("{:.0}", (w[1] - w[0]) * 1000.0);
                let tw = font::width(&value, th);
                let mid = (w[0] + w[1]) / 2.0;
                let row = ends
                    .iter()
                    .position(|e| mid - tw / 2.0 >= e + 0.5 * u)
                    .unwrap_or(ends.len());
                if row == ends.len() {
                    ends.push(mid + tw / 2.0);
                } else {
                    ends[row] = mid + tw / 2.0;
                }
                max_row = max_row.max(row);
                // Row 0 sits beside the line on the plan side, further rows on the far side.
                let off = if row == 0 {
                    0.8 * u
                } else {
                    -(0.8 * u + th + (row as f64 - 1.0) * (th + 0.8 * u))
                };
                if vertical {
                    let x = line - off;
                    view.push(
                        "S-ANNO",
                        Shape::Text(Text {
                            at: [x - 0.0, mid],
                            height: th,
                            rotation_deg: 90.0,
                            align: Align::Centre,
                            value,
                        }),
                    );
                } else {
                    view.push("S-ANNO", text([mid, line + off], th, Align::Centre, value));
                }
            }
            let total = format!("{:.0}", (z - a) * 1000.0);
            let far = -(2.0 * th + 3.0 * u) - max_row as f64 * (th + 0.8 * u);
            let tl = if vertical {
                [line - far, 0.0]
            } else {
                [0.0, line + far]
            };
            let (p, q) = if vertical {
                ([tl[0], a], [tl[0], z])
            } else {
                ([a, tl[1]], [z, tl[1]])
            };
            view.line("S-ANNO", p, q);
            for e in [p, q] {
                let d = if vertical { [tick, 0.0] } else { [0.0, tick] };
                view.line("S-ANNO", sub(e, d), add(e, d));
            }
            let mid = (a + z) / 2.0;
            if vertical {
                view.push(
                    "S-ANNO",
                    Shape::Text(Text {
                        at: [tl[0] - 0.8 * u, mid],
                        height: th,
                        rotation_deg: 90.0,
                        align: Align::Centre,
                        value: total,
                    }),
                );
            } else {
                view.push(
                    "S-ANNO",
                    text([mid, tl[1] + 0.8 * u], th, Align::Centre, total),
                );
            }
        };
        chain(view, xs.iter().map(|a| a.1).collect(), y0 - 5.0 * u, false);
        chain(view, ys.iter().map(|a| a.1).collect(), x1 + 5.0 * u, true);
    }

    fn notes(&self, view: &mut View, lo: Point, lines: &[String]) {
        let th = 2.2 * self.u;
        let mut y = lo[1];
        for l in lines {
            view.push("S-ANNO", text([lo[0], y], th, Align::Left, l.as_str()));
            y -= 4.0 * self.u;
        }
    }

    fn bounds_of(&self, pts: impl IntoIterator<Item = Point>) -> [Point; 2] {
        crate::plan::bounds(pts)
    }

    fn material_notes(&self) -> Vec<String> {
        let mut v = Vec::new();
        for c in &self.st.materials.concrete {
            v.push(format!(
                "{:?}: {} concrete, nominal cover {:.0} mm ({:?})",
                c.element, c.grade, c.cover_mm, c.status
            ));
        }
        v.push(format!(
            "Reinforcement: main bars fy {:.0} MPa, links fy {:.0} MPa. T = high yield bar diameter in mm.",
            self.st.materials.steel_main_fy_mpa.value, self.st.materials.steel_links_fy_mpa.value
        ));
        v
    }

    // -----------------------------------------------------------------------------------
    // Plans
    // -----------------------------------------------------------------------------------

    fn foundation_plan(&self) -> View {
        let mut view = View::default();
        let u = self.u;
        let mut pts: Vec<Point> = Vec::new();
        for f in &self.st.footings {
            pts.extend(footing_outline(f));
        }
        for c in &self.st.columns {
            pts.push(c.at);
        }
        let [lo, hi] = self.bounds_of(pts);
        self.grid(&mut view, lo, hi);
        let mut placed: Vec<[Point; 2]> = Vec::new();
        for b in self.st.beams.iter().filter(|b| b.kind == BeamKind::Ground) {
            self.draw_beam(&mut view, b);
        }
        let th = 1.7 * u;
        for f in &self.st.footings {
            let ring = footing_outline(f);
            view.push("S-FTNG", path(ring.clone(), true));
            let [a, z] = self.bounds_of(ring);
            let mark = self.footings.marks.get(&f.id).cloned().unwrap_or_default();
            let size = footing_dims(f).1.replace(" x ", "x");
            let mid = (a[0] + z[0]) / 2.0;
            // Keep clear of beams along the pad's centre line when the pad is wide enough.
            let q = (z[0] - a[0]) / 4.0;
            let wide = font::width(&size, th * 0.85) / 2.0 + 0.1;
            let cx = if wide <= q { mid + q } else { mid };
            // Label inside the pad below the column, then just below the pad edge.
            let c1 = [cx, a[1] + 0.5 * u + th * 1.4];
            let c2 = [cx, a[1] + 0.5 * u];
            self.label(
                &mut view,
                &mut placed,
                &mark,
                th,
                &[(c1, false), (c2, false)],
            );
            if z[1] - a[1] > 0.0 {
                self.label(
                    &mut view,
                    &mut placed,
                    &size,
                    th * 0.85,
                    &[(c2, false), (c1, false)],
                );
            }
        }
        // Lowest segment of each column line is the neck that stands on the footing.
        let lowest = self.lowest_columns();
        self.draw_columns(&mut view, lowest.into_iter());
        let mut notes = vec![
            "FOUNDATION PLAN. Footings F1.. dashed ground beams, columns solid. Sizes in mm."
                .to_string(),
        ];
        let mut bottoms: Vec<f64> = self.st.footings.iter().map(|f| f.bottom).collect();
        bottoms.sort_by(f64::total_cmp);
        bottoms.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        notes.push(format!(
            "Founding levels (underside of footing, m): {}",
            bottoms
                .iter()
                .map(|b| format!("{b:.2}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        for l in &self.b.levels {
            notes.push(format!("Level {}: FFL {:+.2} m", l.name, l.elevation));
        }
        if let Some(s) = &self.b.site {
            notes.push(format!(
                "Datum: {}; finished ground level {:+.2} m",
                s.datum, s.ground_level
            ));
            notes.push(format!(
                "Allowable bearing {:.0} kPa ({:?}). Soil values are placeholders until the geotechnical report is approved.",
                s.soil.allowable_bearing_kpa, s.soil.status
            ));
        }
        notes.extend(self.material_notes());
        self.notes(&mut view, [lo[0] - 1.0, lo[1] - 1.2 - 28.0 * u], &notes);
        view
    }

    fn lowest_columns(&self) -> Vec<&vastu_bim::Column> {
        let mut low: BTreeMap<&str, &vastu_bim::Column> = BTreeMap::new();
        for c in &self.st.columns {
            let e = low.entry(c.line.as_str()).or_insert(c);
            if c.base < e.base {
                *e = c;
            }
        }
        low.into_values().collect()
    }

    fn framing_plan(&self, level: &str) -> Result<View, DrawError> {
        let group = level_group(self.b, level)?;
        let ids: Vec<&str> = group.iter().map(|l| l.id.as_str()).collect();
        let mut view = View::default();
        let u = self.u;
        let cols: Vec<_> = self
            .st
            .columns
            .iter()
            .filter(|c| ids.contains(&c.level.as_str()))
            .collect();
        let beams: Vec<_> = self
            .st
            .beams
            .iter()
            .filter(|b| ids.contains(&b.level.as_str()))
            .collect();
        let designs: Vec<_> = self
            .st
            .slabs
            .iter()
            .filter(|s| {
                self.b
                    .slabs
                    .iter()
                    .any(|a| a.id == s.slab && ids.contains(&a.level.as_str()))
            })
            .collect();
        let mut pts: Vec<Point> = Vec::new();
        pts.extend(cols.iter().map(|c| c.at));
        for b in &beams {
            pts.extend([b.start, b.end]);
        }
        for s in &designs {
            if let Some(a) = self.b.slabs.iter().find(|a| a.id == s.slab) {
                pts.extend(a.outline.iter().copied());
            }
        }
        if pts.is_empty() {
            return Err(invalid(
                level,
                "no structural members on this level",
                "name a level that carries columns, beams or slabs",
            ));
        }
        let [lo, hi] = self.bounds_of(pts);
        self.grid(&mut view, lo, hi);
        let th = 1.6 * u;
        let mut placed: Vec<[Point; 2]> = Vec::new();
        for s in &designs {
            let Some(a) = self.b.slabs.iter().find(|a| a.id == s.slab) else {
                continue;
            };
            let room = s
                .panel
                .as_ref()
                .and_then(|p| self.b.rooms.iter().find(|r| &r.id == p));
            let ring = room.map_or_else(|| a.outline.clone(), |r| r.boundary.clone());
            if ring.len() >= 3 {
                view.push("S-SLAB", path(ring.clone(), true));
            }
            let n = ring.len().max(1) as f64;
            let c = [
                ring.iter().map(|p| p[0]).sum::<f64>() / n,
                ring.iter().map(|p| p[1]).sum::<f64>() / n,
            ];
            let mark = self.slabs.marks.get(&s.id).cloned().unwrap_or_default();
            let lbl = format!("{mark} {}", mm0(s.thickness));
            self.label(
                &mut view,
                &mut placed,
                &lbl,
                th,
                &[
                    (c, false),
                    ([c[0], c[1] - 2.2 * th], false),
                    ([c[0], c[1] + 2.2 * th], false),
                ],
            );
        }
        for b in &beams {
            self.draw_beam(&mut view, b);
        }
        self.draw_columns(&mut view, cols.iter().copied());
        // Mark each column footprint with its type mark where there is room, then the beams.
        for c in &cols {
            if let Some(m) = self.columns.marks.get(&c.id) {
                let hh = match &c.section {
                    Section::Rect { b, h } => b.max(*h) / 2.0,
                    Section::Circle { d } => d / 2.0,
                };
                let p = [c.at[0], c.at[1] + hh + 0.5 * u];
                self.label(
                    &mut view,
                    &mut placed,
                    m,
                    th,
                    &[(p, false), ([c.at[0], c.at[1] - hh - 0.5 * u - th], false)],
                );
            }
        }
        for b in &beams {
            let Some(mark) = self.beams.marks.get(&b.id) else {
                continue;
            };
            let d = sub(b.end, b.start);
            let vertical = d[1].abs() > d[0].abs();
            let mut cands = Vec::new();
            for t in [0.5, 0.3, 0.7, 0.15, 0.85] {
                let m = add(b.start, mul(d, t));
                let off = b.b / 2.0 + 0.5 * u;
                if vertical {
                    cands.push(([m[0] - off, m[1]], true));
                    cands.push(([m[0] + off + th, m[1]], true));
                } else {
                    cands.push(([m[0], m[1] + off], false));
                    cands.push(([m[0], m[1] - off - th], false));
                }
            }
            self.label(&mut view, &mut placed, mark, th, &cands);
        }
        let mut notes = vec![format!(
            "{} STRUCTURAL LAYOUT. Columns solid (C marks), beams B marks (dashed = tie beams), slab panels S mark and thickness in mm.",
            group
                .iter()
                .map(|l| l.name.to_uppercase())
                .collect::<Vec<_>>()
                .join(" / ")
        )];
        for l in &group {
            let tops: Vec<f64> = beams
                .iter()
                .filter(|b| b.level == l.id)
                .map(|b| b.top)
                .collect();
            let range = if tops.is_empty() {
                String::new()
            } else {
                let lo = tops.iter().copied().fold(f64::MAX, f64::min);
                let hi = tops.iter().copied().fold(f64::MIN, f64::max);
                format!(", top of beams {lo:+.2} to {hi:+.2} m")
            };
            notes.push(format!(
                "Level {}: FFL {:+.2} m{range}",
                l.name, l.elevation
            ));
        }
        notes.extend(self.material_notes());
        self.notes(&mut view, [lo[0] - 1.0, lo[1] - 1.2 - 28.0 * u], &notes);
        Ok(view)
    }

    // -----------------------------------------------------------------------------------
    // Typical details
    // -----------------------------------------------------------------------------------

    fn details(&self) -> View {
        let mut view = View::default();
        let u = self.u;
        let th = 2.2 * u;
        let mut x = 0.0;
        // 1. Isolated footing section with column starter.
        let footing = self
            .st
            .footings
            .iter()
            .find(|f| matches!(f.shape, FootingShape::Isolated { .. }))
            .or_else(|| self.st.footings.first());
        if let Some(f) = footing {
            let width = match &f.shape {
                FootingShape::Isolated { l, .. } | FootingShape::Combined { l, .. } => *l,
                _ => 1.2,
            };
            x += width / 2.0;
            self.footing_detail(&mut view, f, x);
            x += width / 2.0 + 2.2;
        }
        // 2. Column and beam sections.
        if let Some(c) = self.lowest_columns().into_iter().next() {
            x += self.column_detail(&mut view, c, x);
            x += 2.4;
        }
        if let Some(b) = self.st.beams.iter().find(|b| b.kind != BeamKind::Ground) {
            self.beam_detail(&mut view, b, x);
        }
        let _ = th;
        view
    }

    fn caption(&self, view: &mut View, at: Point, lines: &[String]) {
        let u = self.u;
        let mut y = at[1];
        for (i, l) in lines.iter().enumerate() {
            let h = if i == 0 { 3.0 * u } else { 2.2 * u };
            view.push("S-ANNO", text([at[0], y], h, Align::Left, l.as_str()));
            y -= if i == 0 { 5.0 * u } else { 3.8 * u };
        }
    }

    fn footing_detail(&self, view: &mut View, f: &Footing, ox: f64) {
        let u = self.u;
        let (_, cover) = concrete(self.st, ElementClass::Foundation);
        let c = cover / 1000.0;
        let (l, t) = match &f.shape {
            FootingShape::Isolated { l, .. } | FootingShape::Combined { l, .. } => {
                (*l, f.thickness)
            }
            _ => (1.2, f.thickness),
        };
        let col = f
            .supports
            .first()
            .and_then(|id| self.st.columns.iter().find(|k| &k.id == id));
        let cb = match col.map(|k| &k.section) {
            Some(Section::Rect { b, .. }) => *b,
            Some(Section::Circle { d }) => *d,
            None => 0.4,
        };
        let rx: Vec<&RebarSet> = self.st.rebar.iter().filter(|r| r.host == f.id).collect();
        let d_bot = rx.first().map_or(12, |r| r.diameter_mm) as f64 / 1000.0;
        let pad = rect([ox - l / 2.0, 0.0], [ox + l / 2.0, t]);
        view.push("S-CONC", path(pad, true));
        view.push(
            "S-CONC",
            Shape::Hatch {
                rings: vec![pad.to_vec()],
                pattern: Hatch::Structure,
            },
        );
        view.push(
            "S-CONC",
            path(
                rect([ox - l / 2.0 - 0.1, -0.075], [ox + l / 2.0 + 0.1, 0.0]),
                true,
            ),
        );
        let stub = 0.9;
        view.push(
            "S-CONC",
            path(
                [
                    [ox - cb / 2.0, t],
                    [ox - cb / 2.0, t + stub],
                    [ox + cb / 2.0, t + stub],
                    [ox + cb / 2.0, t],
                ],
                false,
            ),
        );
        view.push(
            "S-COVER",
            path(
                rect([ox - l / 2.0 + c, c], [ox + l / 2.0 - c, t - 0.05]),
                true,
            ),
        );
        // Bottom bars running along the section: one long bar, hooks up.
        let by = c + d_bot / 2.0;
        let hook = 12.0 * d_bot;
        view.push(
            "S-REBAR",
            path(
                [
                    [ox - l / 2.0 + c, by + hook],
                    [ox - l / 2.0 + c, by],
                    [ox + l / 2.0 - c, by],
                    [ox + l / 2.0 - c, by + hook],
                ],
                false,
            ),
        );
        // Bars across the section as circles above the first layer.
        let n = rx.get(1).map_or(7, |r| r.count).clamp(2, 14) as usize;
        let cy = by + d_bot;
        for i in 0..n {
            let px =
                ox - l / 2.0 + c + d_bot / 2.0 + (l - 2.0 * c - d_bot) * i as f64 / (n - 1) as f64;
            view.push(
                "S-REBAR",
                Shape::Circle {
                    centre: [px, cy],
                    radius: d_bot / 2.0,
                },
            );
        }
        // Column starter: bars bent into the footing, links in the neck.
        let (_, ccover) = concrete(self.st, ElementClass::Column);
        let cc = ccover / 1000.0;
        let cd = self
            .st
            .rebar
            .iter()
            .find(|r| col.is_some_and(|k| r.host == k.id) && r.layer.starts_with("vertical"))
            .map_or(16, |r| r.diameter_mm) as f64
            / 1000.0;
        let ld = 0.008;
        let bx = cb / 2.0 - cc - ld - cd / 2.0;
        for s in [-1.0, 1.0] {
            let bottom = c + 2.0 * d_bot + cd / 2.0;
            view.push(
                "S-REBAR",
                path(
                    [
                        [ox + s * bx, t + stub - 0.1],
                        [ox + s * bx, bottom],
                        [ox + s * (bx + 12.0 * cd), bottom],
                    ],
                    false,
                ),
            );
        }
        let mut y = t + 0.05;
        while y < t + stub - 0.1 {
            view.push(
                "S-REBAR",
                path(
                    rect([ox - cb / 2.0 + cc, y], [ox + cb / 2.0 - cc, y + 0.0001]),
                    false,
                ),
            );
            y += 0.25;
        }
        // Dimensions and callouts.
        let dim = |view: &mut View, from: Point, to: Point, off: f64| {
            view.push(
                "S-ANNO",
                Shape::Dimension(Dimension {
                    from,
                    to,
                    offset: off,
                    text_height: 2.0 * u,
                }),
            );
        };
        dim(
            view,
            [ox - l / 2.0, -0.075],
            [ox + l / 2.0, -0.075],
            0.0 - 4.0 * u,
        );
        dim(view, [ox + l / 2.0, 0.0], [ox + l / 2.0, t], -5.0 * u);
        dim(
            view,
            [ox - l / 2.0 - 0.1, 0.0],
            [ox - l / 2.0 - 0.1, c],
            5.0 * u,
        );
        let mark = self.footings.marks.get(&f.id).cloned().unwrap_or_default();
        let mut lines = vec![
            format!("DETAIL 1: FOOTING {mark} SECTION"),
            format!(
                "Pad {} x {} thick, founding level {:+.2} m",
                mm0(l),
                mm0(t),
                f.bottom
            ),
            format!(
                "Bottom bars {} / {}",
                bars(self.st, &f.id, "bottom x"),
                bars(self.st, &f.id, "bottom y")
            ),
            format!(
                "Cover {:.0} mm to all bars (cast against blinding/earth)",
                cover
            ),
            "Blinding 50 to 75 mm (practice). Starter bars bent into the pad.".to_string(),
            "Hooks 12d. Neck column links per column schedule.".to_string(),
        ];
        self.caption(
            view,
            [ox - l / 2.0 - 0.3, -0.075 - 14.0 * u],
            &lines.split_off(0),
        );
    }

    fn column_detail(&self, view: &mut View, c: &vastu_bim::Column, ox: f64) -> f64 {
        let u = self.u;
        let (b, h) = match &c.section {
            Section::Rect { b, h } => (*b, *h),
            Section::Circle { d } => (*d, *d),
        };
        let (_, cov) = concrete(self.st, ElementClass::Column);
        let cv = cov / 1000.0;
        let vs = self
            .st
            .rebar
            .iter()
            .find(|r| r.host == c.id && r.layer.starts_with("vertical"));
        let (n, d) = vs.map_or((4, 16), |r| (r.count as usize, r.diameter_mm));
        let d = d as f64 / 1000.0;
        let ld = 0.008;
        let (x0, y0) = (ox, 0.0);
        view.push("S-CONC", path(rect([x0, y0], [x0 + b, y0 + h]), true));
        view.push(
            "S-COVER",
            path(rect([x0 + cv, y0 + cv], [x0 + b - cv, y0 + h - cv]), true),
        );
        view.push(
            "S-REBAR",
            path(rect([x0 + cv, y0 + cv], [x0 + b - cv, y0 + h - cv]), true),
        );
        let ix = cv + ld + d / 2.0;
        let (xa, xb, ya, yb) = (x0 + ix, x0 + b - ix, y0 + ix, y0 + h - ix);
        let mut pts = vec![[xa, ya], [xb, ya], [xb, yb], [xa, yb]];
        let extra = n.saturating_sub(4);
        let k1 = ((extra as f64 / 2.0) * b / (b + h)).round() as usize;
        let k2 = extra / 2 - k1.min(extra / 2);
        for i in 1..=k1 {
            let px = xa + (xb - xa) * i as f64 / (k1 + 1) as f64;
            pts.push([px, ya]);
            pts.push([px, yb]);
        }
        for i in 1..=k2 {
            let py = ya + (yb - ya) * i as f64 / (k2 + 1) as f64;
            pts.push([xa, py]);
            pts.push([xb, py]);
        }
        for p in pts {
            view.push(
                "S-REBAR",
                Shape::Circle {
                    centre: p,
                    radius: d / 2.0,
                },
            );
        }
        let dim = |view: &mut View, from: Point, to: Point, off: f64| {
            view.push(
                "S-ANNO",
                Shape::Dimension(Dimension {
                    from,
                    to,
                    offset: off,
                    text_height: 2.0 * u,
                }),
            );
        };
        dim(view, [x0, y0], [x0 + b, y0], -5.0 * u);
        dim(view, [x0 + b, y0], [x0 + b, y0 + h], -5.0 * u);
        let mark = self.columns.marks.get(&c.id).cloned().unwrap_or_default();
        self.caption(
            view,
            [x0 - 0.2, y0 - 14.0 * u],
            &[
                format!("DETAIL 2: COLUMN {mark} SECTION"),
                format!("{} x {}, {} T{} vertical", mm0(b), mm0(h), n, d * 1000.0),
                format!(
                    "Links {}",
                    bars(self.st, &c.id, "links").replace(" links", "")
                ),
                format!("Cover {:.0} mm to links", cov),
            ],
        );
        b.max(1.4)
    }

    fn beam_detail(&self, view: &mut View, bm: &Beam, ox: f64) {
        let u = self.u;
        let (_, cov) = concrete(self.st, beam_class(bm));
        let cv = cov / 1000.0;
        let find = |p: &str| {
            self.st
                .rebar
                .iter()
                .find(|r| r.host == bm.id && r.layer.starts_with(p))
        };
        let (nb, db) = find("bottom").map_or((2, 16), |r| (r.count as usize, r.diameter_mm));
        let (nt, dt) = find("top").map_or((2, 16), |r| (r.count as usize, r.diameter_mm));
        let (db, dt) = (db as f64 / 1000.0, dt as f64 / 1000.0);
        let ld = 0.008;
        let (x0, y0, b, h) = (ox, 0.0, bm.b, bm.h);
        view.push("S-CONC", path(rect([x0, y0], [x0 + b, y0 + h]), true));
        view.push(
            "S-COVER",
            path(rect([x0 + cv, y0 + cv], [x0 + b - cv, y0 + h - cv]), true),
        );
        view.push(
            "S-REBAR",
            path(rect([x0 + cv, y0 + cv], [x0 + b - cv, y0 + h - cv]), true),
        );
        for (n, d, y) in [
            (nb, db, y0 + cv + ld + db / 2.0),
            (nt, dt, y0 + h - cv - ld - dt / 2.0),
        ] {
            let (xa, xb) = (x0 + cv + ld + d / 2.0, x0 + b - cv - ld - d / 2.0);
            for i in 0..n.max(2) {
                let px = if n <= 1 {
                    (xa + xb) / 2.0
                } else {
                    xa + (xb - xa) * i as f64 / (n.max(2) - 1) as f64
                };
                view.push(
                    "S-REBAR",
                    Shape::Circle {
                        centre: [px, y],
                        radius: d / 2.0,
                    },
                );
            }
        }
        let dim = |view: &mut View, from: Point, to: Point, off: f64| {
            view.push(
                "S-ANNO",
                Shape::Dimension(Dimension {
                    from,
                    to,
                    offset: off,
                    text_height: 2.0 * u,
                }),
            );
        };
        dim(view, [x0, y0], [x0 + b, y0], -5.0 * u);
        dim(view, [x0 + b, y0], [x0 + b, y0 + h], -5.0 * u);
        let mark = self.beams.marks.get(&bm.id).cloned().unwrap_or_default();
        self.caption(
            view,
            [x0 - 0.2, y0 - 14.0 * u],
            &[
                format!("DETAIL 3: BEAM {mark} SECTION"),
                format!("{} x {}", mm0(b), mm0(h)),
                format!(
                    "Bottom {}, top {}",
                    bars(self.st, &bm.id, "bottom"),
                    bars(self.st, &bm.id, "top")
                ),
                format!(
                    "Links {}",
                    bars(self.st, &bm.id, "links").replace(" links", "")
                ),
                format!("Cover {:.0} mm to links", cov),
            ],
        );
        let _ = polygon_area;
    }
}

fn rect_at(c: Point, b: f64, h: f64, rot: f64) -> [Point; 4] {
    let q = [
        [-b / 2.0, -h / 2.0],
        [b / 2.0, -h / 2.0],
        [b / 2.0, h / 2.0],
        [-b / 2.0, h / 2.0],
    ];
    q.map(|p| add(c, rotate(p, rot)))
}

fn footing_outline(f: &Footing) -> Vec<Point> {
    match &f.shape {
        FootingShape::Isolated { l, w } | FootingShape::Combined { l, w } => {
            rect_at(f.at, *l, *w, 0.0).to_vec()
        }
        FootingShape::Strip { path, width } => {
            let mut left_side = Vec::new();
            let mut right_side = Vec::new();
            for (i, p) in path.iter().enumerate() {
                let d = if i + 1 < path.len() {
                    sub(path[i + 1], *p)
                } else {
                    sub(*p, path[i - 1])
                };
                let n = distance(d, [0.0; 2]).max(EPS);
                let nrm = mul(left(mul(d, 1.0 / n)), width / 2.0);
                left_side.push(add(*p, nrm));
                right_side.push(sub(*p, nrm));
            }
            right_side.reverse();
            left_side.extend(right_side);
            left_side
        }
        FootingShape::Raft { outline } => outline.clone(),
    }
}
