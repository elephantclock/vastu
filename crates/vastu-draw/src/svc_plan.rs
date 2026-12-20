//! Services plans (w23): the architectural plan greyed back, services drawn per system.
//! Preliminary: requires MEP engineer design and stamp.

use std::collections::BTreeMap;

use vastu_bim::{
    Building, CircuitPurpose, DeviceKind, EquipmentKind, FixtureKind, NodeKind, SegmentSize,
    SystemKind,
};

use crate::DrawError;
use crate::ir::*;
use crate::model::{Model, anchor, polygon, rings, sorted, union};
use crate::plan::{Rect, box_shape, circle, fixture_symbol, grow, overlaps, text_rect};
use crate::services::{Levels, ServicesData, cable_text};
use crate::sheet::SERVICES_NOTE;

/// Cap height of labels on paper, mm.
const LABEL_MM: f64 = 1.8;
/// Same-text labels of one system closer than this are not repeated, m.
const REPEAT_M: f64 = 2.0;
/// Points closer than this along a run are merged (router jogs), m.
const JOG_M: f64 = 0.06;

pub(crate) struct LayerSpec {
    pub kind: SystemKind,
    pub layer: &'static str,
    pub weight: f64,
    pub line: LineType,
    pub name: &'static str,
}

const SPECS: [LayerSpec; 13] = [
    LayerSpec {
        kind: SystemKind::ColdWater,
        layer: "P-DOMW-COLD",
        weight: 0.35,
        line: LineType::Continuous,
        name: "Cold water supply",
    },
    LayerSpec {
        kind: SystemKind::HotWater,
        layer: "P-DOMW-HOT",
        weight: 0.35,
        line: LineType::Centre,
        name: "Hot water supply",
    },
    LayerSpec {
        kind: SystemKind::Drainage,
        layer: "P-SANR-DRN",
        weight: 0.50,
        line: LineType::Dashed,
        name: "Soil and waste drainage, fall as marked",
    },
    LayerSpec {
        kind: SystemKind::Vent,
        layer: "P-SANR-VENT",
        weight: 0.20,
        line: LineType::Dashed,
        name: "Vent pipe",
    },
    LayerSpec {
        kind: SystemKind::Rainwater,
        layer: "P-STRM-RWP",
        weight: 0.35,
        line: LineType::Centre,
        name: "Rainwater drain",
    },
    LayerSpec {
        kind: SystemKind::Condensate,
        layer: "P-CNDS",
        weight: 0.20,
        line: LineType::Dashed,
        name: "AC condensate drain",
    },
    LayerSpec {
        kind: SystemKind::Power,
        layer: "EL-POWR-CBLE",
        weight: 0.15,
        line: LineType::Continuous,
        name: "Power cable (W = way, A = device rating)",
    },
    LayerSpec {
        kind: SystemKind::Lighting,
        layer: "EL-LITE-CBLE",
        weight: 0.12,
        line: LineType::Continuous,
        name: "Lighting cable",
    },
    LayerSpec {
        kind: SystemKind::Data,
        layer: "EL-DATA-CBLE",
        weight: 0.10,
        line: LineType::Dashed,
        name: "Data cable (Cat6)",
    },
    LayerSpec {
        kind: SystemKind::FireAlarm,
        layer: "FA-CBLE",
        weight: 0.25,
        line: LineType::Centre,
        name: "Fire alarm loop cable",
    },
    LayerSpec {
        kind: SystemKind::HvacSupply,
        layer: "M-DUCT-SUPP",
        weight: 0.18,
        line: LineType::Continuous,
        name: "Supply duct, width x height mm",
    },
    LayerSpec {
        kind: SystemKind::HvacReturn,
        layer: "M-DUCT-RETN",
        weight: 0.18,
        line: LineType::Dashed,
        name: "Return duct, width x height mm",
    },
    LayerSpec {
        kind: SystemKind::Refrigerant,
        layer: "M-REFG",
        weight: 0.20,
        line: LineType::Centre,
        name: "Refrigerant pipe",
    },
];

pub(crate) fn spec(kind: SystemKind) -> &'static LayerSpec {
    SPECS.iter().find(|s| s.kind == kind).unwrap_or(&SPECS[0])
}

pub(crate) fn ensure_layer(view: &mut View, name: &str, weight_mm: f64, line_type: LineType) {
    view.layers.entry(name.into()).or_insert(Style {
        weight_mm,
        line_type,
    });
}

fn material_text(m: &str) -> String {
    match m {
        "pp_r" => "PP-R".into(),
        "upvc" => "uPVC".into(),
        "copper" => "Cu".into(),
        "cpvc" => "CPVC".into(),
        "galvanised_steel" => "GS".into(),
        other => other.replace('_', "-").to_uppercase(),
    }
}

/// A drawn run on one level: a polyline with its label.
struct Run {
    kind: SystemKind,
    pts: Vec<Point>,
    z0: f64,
    z1: f64,
    label: String,
    width: Option<f64>,
    own: usize,
}

type RawRun = (SystemKind, Vec<Point>, f64, f64, String, Option<f64>);

struct Riser {
    at: Point,
    label: String,
}

fn dedupe(pts: &mut Vec<Point>) {
    let mut out: Vec<Point> = Vec::new();
    let last = pts.len().saturating_sub(1);
    for (i, p) in pts.iter().enumerate() {
        if out
            .last()
            .is_none_or(|q| distance(*q, *p) >= JOG_M || i == last)
        {
            if i == last && out.len() > 1 && distance(out[out.len() - 1], *p) < JOG_M {
                out.pop();
            }
            out.push(*p);
        }
    }
    *pts = out;
}

fn length_of(pts: &[Point]) -> f64 {
    pts.windows(2).map(|w| distance(w[0], w[1])).sum()
}

/// Split a 3D path into the runs on `level` plus the vertical drops that cross it.
fn split_path(
    levels: &Levels<'_>,
    level: &str,
    gravity: bool,
    path3: &[[f64; 3]],
    runs: &mut Vec<(Vec<Point>, f64, f64)>,
    drops: &mut Vec<Point>,
) {
    let mut cur: Vec<Point> = Vec::new();
    let (mut z0, mut z1) = (0.0, 0.0);
    for w in path3.windows(2) {
        let (p, q) = (w[0], w[1]);
        let dh = vastu_math::hypot(q[0] - p[0], q[1] - p[1]);
        if dh < 0.02 {
            if (q[2] - p[2]).abs() > 0.2 && levels.spans(level, [p[0], p[1]], p[2], q[2]) {
                drops.push([p[0], p[1]]);
            }
            if !cur.is_empty() {
                runs.push((std::mem::take(&mut cur), z0, z1));
            }
            continue;
        }
        let mid = [
            (p[0] + q[0]) / 2.0,
            (p[1] + q[1]) / 2.0,
            (p[2] + q[2]) / 2.0,
        ];
        if levels.includes(level, gravity, mid) {
            if cur.is_empty() {
                cur.push([p[0], p[1]]);
                z0 = p[2];
            }
            cur.push([q[0], q[1]]);
            z1 = q[2];
        } else if !cur.is_empty() {
            runs.push((std::mem::take(&mut cur), z0, z1));
        }
    }
    if !cur.is_empty() {
        runs.push((cur, z0, z1));
    }
}

fn fall_text(run: &Run) -> String {
    let h = length_of(&run.pts);
    let fall = (run.z0 - run.z1).abs() / h.max(1e-9);
    if run.kind.is_gravity() && h > 0.4 && fall > 0.004 {
        let n = (1.0 / fall / 5.0).round() * 5.0;
        format!(" 1:{n:.0}")
    } else {
        String::new()
    }
}

fn collect(
    b: &Building,
    levels: &Levels<'_>,
    level: &str,
    kinds: &[SystemKind],
    data: &ServicesData,
) -> (Vec<Run>, Vec<Riser>) {
    let mut raw: Vec<RawRun> = Vec::new();
    let mut risers: Vec<Riser> = Vec::new();
    for system in &b.systems {
        if !kinds.contains(&system.kind) {
            continue;
        }
        let nodes: BTreeMap<&str, &vastu_bim::Node> =
            system.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        for seg in &system.segments {
            let (Some(a), Some(z)) = (nodes.get(seg.from.as_str()), nodes.get(seg.to.as_str()))
            else {
                continue;
            };
            let mut path3 = vec![a.position];
            path3.extend(seg.route.iter().copied());
            path3.push(z.position);
            path3.dedup_by(|p, q| {
                (p[0] - q[0]).abs() < 1e-6
                    && (p[1] - q[1]).abs() < 1e-6
                    && (p[2] - q[2]).abs() < 1e-6
            });
            let mut runs = Vec::new();
            let mut drops = Vec::new();
            split_path(
                levels,
                level,
                system.kind.is_gravity(),
                &path3,
                &mut runs,
                &mut drops,
            );
            let shaft = [a, z].iter().find_map(|n| match &n.kind {
                NodeKind::Riser { shaft } => shaft.clone(),
                _ => None,
            });
            for at in drops {
                risers.push(Riser {
                    at,
                    label: shaft.clone().unwrap_or_default(),
                });
            }
            let width = match seg.size {
                Some(SegmentSize::Duct { width_mm, .. }) => Some(width_mm / 1000.0),
                Some(SegmentSize::RoundDuct { diameter_mm }) => Some(diameter_mm / 1000.0),
                _ => None,
            };
            let size = seg.size.as_ref().map(cable_text).unwrap_or_default();
            let label = match (&seg.size, size.is_empty()) {
                (Some(SegmentSize::Pipe { .. }), false) => {
                    format!("{size} {}", material_text(&seg.material))
                }
                (_, false) => size,
                _ => String::new(),
            };
            for (pts, z0, z1) in runs {
                raw.push((system.kind, pts, z0, z1, label.clone(), width));
            }
        }
    }
    let wants_power = kinds.contains(&SystemKind::Power);
    let wants_light = kinds.contains(&SystemKind::Lighting);
    let mut circuits: Vec<_> = b.circuits.iter().collect();
    circuits.sort_by_key(|c| (c.board.clone(), c.way, c.id.clone()));
    for c in circuits {
        let lighting = c.purpose == CircuitPurpose::Lighting;
        if !(lighting && wants_light || !lighting && wants_power) || c.route.len() < 2 {
            continue;
        }
        let kind = if lighting {
            SystemKind::Lighting
        } else {
            SystemKind::Power
        };
        let cable = data
            .boards
            .iter()
            .flat_map(|d| d.circuits.iter())
            .find(|d| d.id == c.id)
            .map(|d| d.cable.clone())
            .or_else(|| c.cable.as_ref().map(cable_text))
            .unwrap_or_default();
        let short = cable.split(' ').take(2).collect::<Vec<_>>().join("");
        let label = format!("W{} {}A {short}", c.way, c.protective_device_a);
        let mut runs = Vec::new();
        let mut drops = Vec::new();
        split_path(levels, level, false, &c.route, &mut runs, &mut drops);
        for (pts, z0, z1) in runs {
            raw.push((kind, pts, z0, z1, label.clone(), None));
        }
    }
    let runs = raw
        .into_iter()
        .enumerate()
        .filter_map(|(i, (kind, mut pts, z0, z1, label, width))| {
            dedupe(&mut pts);
            (pts.len() >= 2).then_some(Run {
                kind,
                pts,
                z0,
                z1,
                label,
                width,
                own: i,
            })
        })
        .collect();
    (runs, risers)
}

/// Double line at true duct width, mitred at bends.
fn offset_pair(pts: &[Point], half: f64) -> [Vec<Point>; 2] {
    let n = pts.len();
    let mut out = [Vec::new(), Vec::new()];
    for i in 0..n {
        let dir = |a: Point, c: Point| {
            let d = sub(c, a);
            let l = distance(a, c).max(1e-9);
            [d[0] / l, d[1] / l]
        };
        let (d0, d1) = match i {
            0 => (dir(pts[0], pts[1]), dir(pts[0], pts[1])),
            _ if i == n - 1 => (dir(pts[i - 1], pts[i]), dir(pts[i - 1], pts[i])),
            _ => (dir(pts[i - 1], pts[i]), dir(pts[i], pts[i + 1])),
        };
        let (n0, n1) = (left(d0), left(d1));
        let m = add(n0, n1);
        let ml = vastu_math::hypot(m[0], m[1]);
        let m = if ml < 0.5 { n0 } else { mul(m, 1.0 / ml) };
        let cos = dot(m, n0).max(0.5);
        let off = mul(m, half / cos);
        out[0].push(add(pts[i], off));
        out[1].push(sub(pts[i], off));
    }
    out
}

fn seg_hits(a: Point, b: Point, [lo, hi]: Rect) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let d = sub(b, a);
    for k in 0..2 {
        let (p, q) = (-d[k], d[k]);
        for (p, q) in [(p, a[k] - lo[k]), (q, hi[k] - a[k])] {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
    }
    t0 <= t1
}

/// Collision book-keeping for labels: hard boxes (symbols, placed labels), soft boxes (room
/// names) and the drawn lines.
#[derive(Default)]
struct Placer {
    hard: Vec<Rect>,
    soft: Vec<Rect>,
    lines: Vec<(usize, Point, Point)>,
}

impl Placer {
    fn clear(&self, r: Rect, own: Option<usize>, soft: bool) -> bool {
        let g = grow(r, 0.0);
        !self.hard.iter().any(|h| overlaps(g, *h, 0.0))
            && (!soft || !self.soft.iter().any(|h| overlaps(g, *h, 0.0)))
            && !self
                .lines
                .iter()
                .any(|(o, a, c)| Some(*o) != own && seg_hits(*a, *c, g))
    }
}

fn norm_rot(deg: f64) -> f64 {
    let d = (deg + 360.0) % 360.0;
    if d > 90.0 && d <= 270.0 {
        d - 180.0
    } else if d > 270.0 {
        d - 360.0
    } else {
        d
    }
}

struct Ctx<'a> {
    view: &'a mut View,
    placer: Placer,
    mm: f64,
}

impl Ctx<'_> {
    fn label_run(&mut self, run: &Run, text_value: &str, inside: bool) -> Option<Point> {
        let h = LABEL_MM * self.mm;
        let w = crate::font::width(text_value, h);
        let mut legs: Vec<(usize, f64)> = run
            .pts
            .windows(2)
            .enumerate()
            .map(|(i, p)| (i, distance(p[0], p[1])))
            .filter(|(_, l)| *l >= w + 0.3)
            .collect();
        legs.sort_by(|a, c| c.1.total_cmp(&a.1).then(a.0.cmp(&c.0)));
        for soft in [true, false] {
            for (i, len) in &legs {
                let (a, c) = (run.pts[*i], run.pts[*i + 1]);
                let dir = mul(sub(c, a), 1.0 / len);
                let rot = norm_rot(angle(dir));
                let up = left(unit(rot));
                for t in [0.5, 0.3, 0.7, 0.2, 0.8] {
                    if t * len - w / 2.0 < 0.1 || (1.0 - t) * len - w / 2.0 < 0.1 {
                        continue;
                    }
                    let pos = add(a, mul(dir, len * t));
                    let gap = if inside { -0.5 * h } else { 0.45 * h };
                    let at = add(pos, mul(up, gap));
                    let t = Text {
                        at,
                        height: h,
                        rotation_deg: rot,
                        align: Align::Centre,
                        value: text_value.into(),
                    };
                    let rect = text_rect(&t);
                    if self.placer.clear(rect, Some(run.own), soft) {
                        self.placer.hard.push(rect);
                        self.view.push("X-LABL", Shape::Text(t));
                        return Some(pos);
                    }
                }
            }
        }
        None
    }

    /// Place lines of text beside `at`, trying east, west, north and south.
    fn label_point(&mut self, at: Point, reach: f64, lines: &[String]) {
        let h = LABEL_MM * self.mm;
        let pitch = 1.5 * h;
        let w = lines
            .iter()
            .map(|l| crate::font::width(l, h))
            .fold(0.0, f64::max);
        let tall = pitch * lines.len() as f64;
        let gap = 0.3 * h;
        let cands = [
            [at[0] + reach + gap, at[1] - tall / 2.0],
            [at[0] - reach - gap - w, at[1] - tall / 2.0],
            [at[0] - w / 2.0, at[1] + reach + gap],
            [at[0] - w / 2.0, at[1] - reach - gap - tall],
            [at[0] + reach + gap, at[1] + reach],
            [at[0] - reach - gap - w, at[1] + reach],
            [at[0] + reach + gap, at[1] - reach - tall],
            [at[0] - reach - gap - w, at[1] - reach - tall],
        ];
        for soft in [true, false] {
            for c in cands {
                let rect = [sub(c, [0.2 * h, 0.2 * h]), add(c, [w + 0.2 * h, tall])];
                if self.placer.clear(rect, None, soft) {
                    self.placer.hard.push(rect);
                    for (i, l) in lines.iter().enumerate() {
                        let y = c[1] + tall - pitch * (i as f64 + 1.0) + 0.4 * h;
                        self.view
                            .push("X-LABL", text([c[0], y], h, Align::Left, l.clone()));
                    }
                    return;
                }
            }
        }
    }
}

fn q(shapes: Vec<Shape>) -> Vec<Shape> {
    shapes
}

fn line2(a: Point, b: Point) -> Shape {
    path([a, b], false)
}

/// Symbol blocks of devices: layer, block name, shapes, systems that show them.
fn device_block(
    kind: &DeviceKind,
) -> Option<(
    &'static str,
    &'static str,
    Vec<Shape>,
    &'static [SystemKind],
)> {
    use SystemKind::*;
    Some(match kind {
        DeviceKind::Light { .. } => (
            "E-LITE",
            "LIGHT",
            q(vec![
                circle([0.0, 0.0], 0.12),
                line2([-0.085, -0.085], [0.085, 0.085]),
                line2([-0.085, 0.085], [0.085, -0.085]),
            ]),
            &[Lighting],
        ),
        DeviceKind::Switch { .. } => (
            "E-LITE",
            "SWITCH",
            vec![circle([0.0, 0.0], 0.065), line2([0.04, 0.05], [0.15, 0.15])],
            &[Lighting],
        ),
        DeviceKind::EmergencyLight => (
            "E-LITE",
            "EMERG",
            vec![
                circle([0.0, 0.0], 0.12),
                line2([-0.12, 0.0], [0.12, 0.0]),
                line2([0.0, -0.12], [0.0, 0.12]),
            ],
            &[Lighting],
        ),
        DeviceKind::Socket { .. } => (
            "E-POWR",
            "SOCKET",
            vec![
                circle([0.0, 0.0], 0.09),
                line2([-0.04, -0.12], [-0.04, 0.12]),
                line2([0.04, -0.12], [0.04, 0.12]),
            ],
            &[Power],
        ),
        DeviceKind::Isolator { .. } => (
            "E-POWR",
            "ISOLATOR",
            vec![box_shape(0.09, 0.09), line2([-0.09, -0.09], [0.09, 0.09])],
            &[Power],
        ),
        DeviceKind::DataPoint => (
            "E-DATA",
            "DATA",
            vec![path([[-0.09, -0.07], [0.09, -0.07], [0.0, 0.1]], true)],
            &[Data],
        ),
        DeviceKind::SmokeDetector => (
            "FA-DEVC",
            "SMOKE",
            vec![circle([0.0, 0.0], 0.14), circle([0.0, 0.0], 0.05)],
            &[FireAlarm],
        ),
        DeviceKind::HeatDetector => (
            "FA-DEVC",
            "HEAT",
            vec![
                circle([0.0, 0.0], 0.14),
                path([[-0.09, -0.06], [0.09, -0.06], [0.0, 0.09]], true),
            ],
            &[FireAlarm],
        ),
        DeviceKind::ManualCallPoint => (
            "FA-DEVC",
            "CALLPT",
            vec![
                box_shape(0.12, 0.12),
                line2([-0.12, -0.12], [0.12, 0.12]),
                line2([-0.12, 0.12], [0.12, -0.12]),
            ],
            &[FireAlarm],
        ),
        DeviceKind::Sounder => (
            "FA-DEVC",
            "SOUNDER",
            vec![
                circle([0.0, 0.0], 0.1),
                Shape::Arc {
                    centre: [0.0, 0.0],
                    radius: 0.18,
                    start_deg: -40.0,
                    sweep_deg: 80.0,
                },
                Shape::Arc {
                    centre: [0.0, 0.0],
                    radius: 0.25,
                    start_deg: -40.0,
                    sweep_deg: 80.0,
                },
            ],
            &[FireAlarm],
        ),
        DeviceKind::ExtractFan { .. } => (
            "M-DEVC",
            "FAN",
            vec![
                circle([0.0, 0.0], 0.15),
                line2([-0.1, -0.1], [0.1, 0.1]),
                line2([-0.1, 0.1], [0.1, -0.1]),
            ],
            &[HvacSupply, HvacReturn],
        ),
        DeviceKind::Thermostat => (
            "M-DEVC",
            "STAT",
            vec![
                circle([0.0, 0.0], 0.08),
                line2([-0.05, 0.03], [0.05, 0.03]),
                line2([0.0, 0.03], [0.0, -0.05]),
            ],
            &[HvacSupply, HvacReturn],
        ),
        DeviceKind::Diffuser { supply: true, .. } => (
            "M-DIFF",
            "DIFFUSER",
            vec![
                box_shape(0.15, 0.15),
                line2([-0.15, -0.15], [0.15, 0.15]),
                line2([-0.15, 0.15], [0.15, -0.15]),
            ],
            &[HvacSupply],
        ),
        DeviceKind::Diffuser { supply: false, .. } => (
            "M-DIFF",
            "GRILLE",
            vec![box_shape(0.15, 0.15), line2([-0.15, -0.15], [0.15, 0.15])],
            &[HvacReturn],
        ),
        _ => return None,
    })
}

/// Layer, block name, shapes, reach and the systems that show the symbol.
type EquipBlock = (
    &'static str,
    &'static str,
    Vec<Shape>,
    f64,
    &'static [SystemKind],
);

/// Equipment symbols: layer, block, shapes, reach, systems that show them.
fn equipment_block(kind: &EquipmentKind) -> Option<EquipBlock> {
    use SystemKind::*;
    Some(match kind {
        EquipmentKind::DistributionBoard { .. } => (
            "E-EQPM",
            "DB",
            vec![
                path(rect([-0.25, -0.15], [0.25, 0.15]), true),
                line2([-0.25, -0.15], [0.25, 0.15]),
                line2([-0.25, 0.15], [0.25, -0.15]),
            ],
            0.3,
            &[Power, Lighting],
        ),
        EquipmentKind::Meter => (
            "E-EQPM",
            "METER",
            vec![box_shape(0.2, 0.2), circle([0.0, 0.0], 0.12)],
            0.3,
            &[Power],
        ),
        EquipmentKind::WaterTank { .. } => (
            "P-EQPM",
            "TANK",
            vec![
                path(rect([-0.4, -0.3], [0.4, 0.3]), true),
                line2([-0.4, -0.3], [0.4, 0.3]),
                line2([-0.4, 0.3], [0.4, -0.3]),
            ],
            0.5,
            &[ColdWater],
        ),
        EquipmentKind::Pump { .. } => (
            "P-EQPM",
            "PUMP",
            vec![
                circle([0.0, 0.0], 0.2),
                path([[-0.12, -0.12], [0.2, 0.0], [-0.12, 0.12]], true),
            ],
            0.3,
            &[ColdWater],
        ),
        EquipmentKind::WaterHeater { .. } => (
            "P-EQPM",
            "HEATER",
            vec![circle([0.0, 0.0], 0.2), line2([-0.2, 0.0], [0.2, 0.0])],
            0.3,
            &[ColdWater, HotWater],
        ),
        EquipmentKind::SolarWaterHeater { .. } => (
            "P-EQPM",
            "SOLAR",
            vec![
                path(rect([-0.5, -0.3], [0.5, 0.3]), true),
                circle([0.0, 0.0], 0.15),
                line2([-0.5, 0.0], [0.5, 0.0]),
            ],
            0.6,
            &[ColdWater, HotWater],
        ),
        EquipmentKind::AcIndoor { .. } => (
            "M-EQPM",
            "ACIN",
            vec![
                path(rect([-0.45, -0.15], [0.45, 0.15]), true),
                line2([-0.45, -0.15], [0.45, 0.15]),
            ],
            0.5,
            &[HvacSupply, HvacReturn, Refrigerant, Condensate],
        ),
        EquipmentKind::AcOutdoor { .. } => (
            "M-EQPM",
            "ACOUT",
            vec![box_shape(0.4, 0.4), circle([0.0, 0.0], 0.28)],
            0.5,
            &[Refrigerant],
        ),
        EquipmentKind::InspectionChamber { .. } | EquipmentKind::Manhole => (
            "P-SANR",
            "CHAMBER",
            vec![
                circle([0.0, 0.0], 0.25),
                circle([0.0, 0.0], 0.15),
                line2([-0.25, 0.0], [0.25, 0.0]),
            ],
            0.3,
            &[Drainage],
        ),
        EquipmentKind::FireAlarmPanel => (
            "FA-EQPM",
            "FACP",
            vec![
                path(rect([-0.3, -0.2], [0.3, 0.2]), true),
                box_shape(0.15, 0.1),
            ],
            0.35,
            &[FireAlarm],
        ),
        EquipmentKind::ElvRack => (
            "E-EQPM",
            "ELV",
            vec![
                path(rect([-0.25, -0.2], [0.25, 0.2]), true),
                line2([-0.25, 0.0], [0.25, 0.0]),
            ],
            0.3,
            &[Data],
        ),
        EquipmentKind::Other { name } if name.contains("soak") => (
            "P-STRM",
            "SOAKAWAY",
            vec![
                circle([0.0, 0.0], 0.6),
                circle([0.0, 0.0], 0.4),
                line2([-0.6, 0.0], [0.6, 0.0]),
                line2([0.0, -0.6], [0.0, 0.6]),
            ],
            0.7,
            &[Rainwater, Drainage],
        ),
        _ => return None,
    })
}

fn insert(view: &mut View, layer: &str, name: &str, shapes: Vec<Shape>, at: Point, rot: f64) {
    ensure_layer(view, layer, 0.18, LineType::Continuous);
    view.blocks.entry(name.into()).or_insert(Block { shapes });
    view.push(
        layer,
        Shape::Insert {
            block: name.into(),
            at,
            rotation_deg: rot,
        },
    );
}

fn reach(shapes: &[Shape]) -> f64 {
    shapes
        .iter()
        .map(|s| match s {
            Shape::Polyline { points, .. } => points
                .iter()
                .map(|p| vastu_math::hypot(p[0], p[1]))
                .fold(0.0, f64::max),
            Shape::Circle { centre, radius } => vastu_math::hypot(centre[0], centre[1]) + radius,
            Shape::Arc { radius, .. } => *radius,
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}

fn is_site_level(b: &Building, levels: &Levels<'_>, level: &str) -> bool {
    level == levels.fallback() || b.rooms.iter().all(|r| r.level != level)
}

/// Architectural background: wall outlines, door jambs and room names, drawn in thin lines.
fn background(
    b: &Building,
    model: &Model<'_>,
    levels: &Levels<'_>,
    level: &str,
    ctx: &mut Ctx<'_>,
) {
    let mm = ctx.mm;
    ensure_layer(ctx.view, "X-BACK", 0.07, LineType::Continuous);
    ensure_layer(ctx.view, "X-BACK-TEXT", 0.07, LineType::Continuous);
    ensure_layer(ctx.view, "X-BACK-SITE", 0.10, LineType::Centre);
    let site = is_site_level(b, levels, level);
    let polys: Vec<_> = model
        .walls
        .values()
        .filter(|h| h.wall.level == level && (site || !h.is_site()))
        .map(|h| polygon(&h.footprint()))
        .collect();
    for poly in union(&polys).0 {
        for ring in rings(&poly) {
            if ring.len() >= 3 {
                ctx.view.push("X-BACK", path(ring, true));
            }
        }
    }
    for host in model.walls.values().filter(|h| h.wall.level == level) {
        let t = host.kind.thickness() / 2.0;
        let n = left(host.wall.direction());
        for o in &host.openings {
            if let crate::model::Opening::Door(_) = o {
                for s in o.span() {
                    let c = host.wall.point_at(s);
                    ctx.view
                        .line("X-BACK", add(c, mul(n, t)), sub(c, mul(n, t)));
                }
            }
        }
    }
    if let (true, Some(s)) = (site, &b.site) {
        {
            if s.plot.len() >= 3 {
                ctx.view.push("X-BACK-SITE", path(s.plot.clone(), true));
            }
            for sb in &s.buildings {
                if sb.outline.len() >= 3 {
                    ctx.view.push("X-BACK", path(sb.outline.clone(), true));
                    let c = anchor(&sb.outline);
                    let t = text(c, 2.2 * mm, Align::Centre, sb.name.clone());
                    if let Shape::Text(tt) = &t {
                        ctx.placer.soft.push(text_rect(tt));
                    }
                    ctx.view.push("X-BACK-TEXT", t);
                }
            }
        }
    }
    for room in sorted(&b.rooms, |r| &r.id)
        .into_iter()
        .filter(|r| r.level == level)
    {
        if room.boundary.len() < 3 {
            continue;
        }
        let c = anchor(&room.boundary);
        let t = text(c, 1.6 * mm, Align::Centre, room.name.clone());
        if let Shape::Text(tt) = &t {
            ctx.placer.soft.push(text_rect(tt));
        }
        ctx.view.push("X-BACK-TEXT", t);
    }
}

fn arrow(view: &mut View, at: Point, dir: Point, size: f64) {
    let n = left(dir);
    let back = sub(at, mul(dir, size));
    view.push(
        "X-LABL",
        path(
            [
                add(back, mul(n, size * 0.4)),
                at,
                sub(back, mul(n, size * 0.4)),
            ],
            false,
        ),
    );
}

/// Services plan of one level for the given system kinds. Systems are drawn on the level
/// whose ceiling void or slab soffit carries them (see [`Levels::of`]).
pub(crate) fn services_plan(
    b: &Building,
    level: &str,
    kinds: &[SystemKind],
    scale: u32,
    data: &ServicesData,
) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let model = Model::new(b)?;
    let levels = Levels::new(b);
    crate::model::lookup(&model.levels, level, level, "level")?;
    let mut view = View::default();
    let mut ctx = Ctx {
        view: &mut view,
        placer: Placer::default(),
        mm,
    };
    background(b, &model, &levels, level, &mut ctx);
    let (runs, risers) = collect(b, &levels, level, kinds, data);
    for s in SPECS.iter().filter(|s| kinds.contains(&s.kind)) {
        ensure_layer(ctx.view, s.layer, s.weight, s.line);
    }
    ensure_layer(ctx.view, "X-LABL", 0.09, LineType::Continuous);
    for r in &runs {
        let s = spec(r.kind);
        match r.width {
            Some(w) if w >= 4.0 * mm * 0.5 => {
                for side in offset_pair(&r.pts, w / 2.0) {
                    ctx.view.push(s.layer, path(side, false));
                }
            }
            _ => ctx.view.push(s.layer, path(r.pts.clone(), false)),
        }
        for w in r.pts.windows(2) {
            ctx.placer.lines.push((r.own, w[0], w[1]));
        }
    }
    // Symbols first, so labels keep clear of them.
    let mut shown: Vec<(&'static str, Vec<Shape>)> = Vec::new();
    let wanted = |sys: &[SystemKind]| sys.iter().any(|k| kinds.contains(k));
    let plumbing = [
        SystemKind::ColdWater,
        SystemKind::HotWater,
        SystemKind::Drainage,
    ];
    let note = |ctx: &mut Ctx<'_>, at: Point, r: f64| {
        ctx.placer.hard.push(grow([at; 2], r));
    };
    if wanted(&plumbing) {
        for f in sorted(&b.fixtures, |f| &f.id) {
            if model
                .rooms
                .get(f.room.as_str())
                .is_none_or(|r| r.level != level)
            {
                continue;
            }
            let (name, shapes) = fixture_symbol(&f.kind);
            let r = reach(&shapes);
            if f.kind == FixtureKind::FloorDrain && !kinds.contains(&SystemKind::Drainage) {
                continue;
            }
            shown.push((name, shapes.clone()));
            insert(ctx.view, "P-SANR", name, shapes, f.position, f.rotation_deg);
            note(&mut ctx, f.position, r);
        }
    }
    let mut labels: Vec<(Point, f64, Vec<String>)> = Vec::new();
    for d in sorted(&b.devices, |d| &d.id) {
        if b.device_level(d) != Some(level) {
            continue;
        }
        let Some((layer, name, shapes, sys)) = device_block(&d.kind) else {
            continue;
        };
        if !wanted(sys) {
            continue;
        }
        let r = reach(&shapes);
        shown.push((name, shapes.clone()));
        insert(ctx.view, layer, name, shapes, d.position, 0.0);
        note(&mut ctx, d.position, r);
        if let DeviceKind::Diffuser { litres_per_s, .. } = d.kind {
            labels.push((d.position, r, vec![format!("{litres_per_s:.0} L/s")]));
        }
    }
    let ground = b
        .levels
        .iter()
        .map(|l| l.elevation)
        .fold(f64::INFINITY, f64::min);
    for e in sorted(&b.equipment, |e| &e.id) {
        if e.level != level {
            continue;
        }
        let Some((layer, name, shapes, r, sys)) = equipment_block(&e.kind) else {
            continue;
        };
        if !wanted(sys) {
            continue;
        }
        let at = [e.position[0], e.position[1]];
        shown.push((name, shapes.clone()));
        insert(ctx.view, layer, name, shapes, at, e.rotation_deg);
        note(&mut ctx, at, r);
        let mut lines = vec![e.id.clone()];
        let levels_of = match data.chambers.iter().find(|c| c.id == e.id) {
            Some(c) => Some((c.cover_m, c.invert_m)),
            None => match e.kind {
                EquipmentKind::InspectionChamber { depth_m } if ground.is_finite() => {
                    Some((ground, ground - depth_m))
                }
                EquipmentKind::Manhole if ground.is_finite() => Some((ground, ground - 0.9)),
                _ => None,
            },
        };
        if let Some((cover, invert)) = levels_of {
            lines.push(format!("CL {cover:+.2} IL {invert:+.2}"));
        }
        labels.push((at, r, lines));
    }
    let mut seen: Vec<Point> = Vec::new();
    for r in &risers {
        if seen.iter().any(|p| distance(*p, r.at) < 0.25) {
            continue;
        }
        seen.push(r.at);
        ensure_layer(ctx.view, "X-RISER", 0.25, LineType::Continuous);
        ctx.view.push("X-RISER", circle(r.at, 0.15));
        ctx.view.push("X-RISER", circle(r.at, 0.05));
        note(&mut ctx, r.at, 0.16);
        if !r.label.is_empty() {
            labels.push((r.at, 0.16, vec![r.label.clone()]));
        }
    }
    // Fall arrows and run labels, longest runs first.
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by(|a, c| {
        length_of(&runs[*c].pts)
            .total_cmp(&length_of(&runs[*a].pts))
            .then(a.cmp(c))
    });
    let mut placed: Vec<(SystemKind, String, Point)> = Vec::new();
    for i in order {
        let r = &runs[i];
        let len = length_of(&r.pts);
        if r.kind.is_gravity() && len > 1.2 {
            let flow_down = (r.z0 - r.z1).abs() < 1e-3 || r.z0 > r.z1;
            let (li, _) = r
                .pts
                .windows(2)
                .enumerate()
                .map(|(i, p)| (i, distance(p[0], p[1])))
                .fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
            let (a, c) = (r.pts[li], r.pts[li + 1]);
            let d = unit(angle(sub(c, a)));
            let dir = if flow_down { d } else { mul(d, -1.0) };
            // Flow is towards the outlet, the first node of a gravity run.
            let dir = if (r.z0 - r.z1).abs() < 1e-3 {
                mul(d, -1.0)
            } else {
                dir
            };
            let at = add(a, mul(sub(c, a), 0.5));
            let size = 2.4 * mm;
            let tip = add(at, mul(dir, size / 2.0));
            arrow(ctx.view, tip, dir, size);
            ctx.placer.hard.push(grow([at; 2], size));
        }
        let mut text_value = format!("{}{}", r.label, fall_text(r));
        if text_value.is_empty() {
            continue;
        }
        if r.width.is_none() && r.kind == SystemKind::Condensate {
            text_value = text_value.replace(" uPVC", "");
        }
        let mid = r.pts[r.pts.len() / 2];
        if placed
            .iter()
            .any(|(k, t, p)| *k == r.kind && *t == text_value && distance(*p, mid) < REPEAT_M)
        {
            continue;
        }
        let inside = r.width.is_some_and(|w| w >= 2.6 * LABEL_MM * mm);
        if let Some(p) = ctx.label_run(r, &text_value, inside) {
            placed.push((r.kind, text_value, p));
        }
    }
    for (at, r, lines) in labels {
        ctx.label_point(at, r, &lines);
    }
    legend(&mut view, kinds, &runs, &shown, &risers, scale);
    Ok(view)
}

/// Legend and the preliminary note, to the right of the drawing.
fn legend(
    view: &mut View,
    kinds: &[SystemKind],
    runs: &[Run],
    shown: &[(&'static str, Vec<Shape>)],
    risers: &[Riser],
    scale: u32,
) {
    let mm = f64::from(scale) / 1000.0;
    let [lo, hi] = crate::plan::bounds(view.entities.iter().flat_map(|e| match &e.shape {
        Shape::Polyline { points, .. } => points.clone(),
        Shape::Circle { centre, radius } => {
            vec![sub(*centre, [*radius; 2]), add(*centre, [*radius; 2])]
        }
        Shape::Text(t) => {
            let r = text_rect(t);
            vec![r[0], r[1]]
        }
        Shape::Insert { at, .. } => vec![*at],
        _ => Vec::new(),
    }));
    if !finite(lo) {
        return;
    }
    let x = hi[0] + 6.0 * mm;
    let mut y = hi[1];
    let h = 2.0 * mm;
    let row = 5.0 * mm;
    view.push("X-LABL", text([x, y], 2.6 * mm, Align::Left, "LEGEND"));
    y -= row * 1.3;
    let row_text = |view: &mut View, y: f64, s: &str| {
        view.push(
            "X-LABL",
            text([x + 16.0 * mm, y - 0.7 * mm], h, Align::Left, s),
        );
    };
    for s in SPECS.iter().filter(|s| kinds.contains(&s.kind)) {
        let present = runs.iter().any(|r| r.kind == s.kind)
            || (s.kind == SystemKind::Lighting && kinds.contains(&SystemKind::Lighting));
        if !present {
            continue;
        }
        let duct = matches!(s.kind, SystemKind::HvacSupply | SystemKind::HvacReturn);
        if duct {
            view.line(s.layer, [x, y + 1.2 * mm], [x + 12.0 * mm, y + 1.2 * mm]);
            view.line(s.layer, [x, y - 1.2 * mm], [x + 12.0 * mm, y - 1.2 * mm]);
        } else {
            view.line(s.layer, [x, y], [x + 12.0 * mm, y]);
        }
        row_text(view, y, s.name);
        y -= row;
    }
    let mut names: Vec<&str> = shown.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    names.dedup();
    for n in names {
        let Some((_, shapes)) = shown.iter().find(|(m, _)| *m == n) else {
            continue;
        };
        ensure_layer(view, "X-LEGEND", 0.18, LineType::Continuous);
        view.blocks.entry(n.into()).or_insert(Block {
            shapes: shapes.clone(),
        });
        view.push(
            "X-LEGEND",
            Shape::Insert {
                block: n.into(),
                at: [x + 6.0 * mm, y],
                rotation_deg: 0.0,
            },
        );
        row_text(view, y, symbol_name(n));
        y -= row;
    }
    if !risers.is_empty() {
        ensure_layer(view, "X-RISER", 0.25, LineType::Continuous);
        view.push("X-RISER", circle([x + 6.0 * mm, y], 0.15));
        row_text(view, y, "Riser or shaft, id beside");
        y -= row;
    }
    y -= row * 0.5;
    for line in [
        "Preliminary: requires MEP engineer",
        "design and stamp",
        "Routes are diagrammatic.",
    ] {
        view.push("X-LABL", text([x, y], 1.9 * mm, Align::Left, line));
        y -= 4.0 * mm;
    }
    debug_assert!(SERVICES_NOTE.starts_with("Preliminary"));
}

fn symbol_name(block: &str) -> &'static str {
    match block {
        "WC" => "WC",
        "BASIN" => "Basin",
        "SHOWER" => "Shower",
        "SINK" => "Kitchen sink",
        "BATH" => "Bath",
        "SHATTAF" => "Shattaf",
        "FIXTURE" => "Other fixture or floor drain",
        "LIGHT" => "Light",
        "SWITCH" => "Switch",
        "EMERG" => "Emergency light",
        "SOCKET" => "Socket",
        "ISOLATOR" => "Isolator",
        "DATA" => "Data point",
        "SMOKE" => "Smoke detector",
        "HEAT" => "Heat detector",
        "CALLPT" => "Manual call point",
        "SOUNDER" => "Sounder",
        "FAN" => "Extract fan",
        "STAT" => "Thermostat",
        "DIFFUSER" => "Supply diffuser, L/s",
        "GRILLE" => "Return grille, L/s",
        "DB" => "Distribution board",
        "METER" => "Meter",
        "TANK" => "Water tank",
        "PUMP" => "Pump",
        "HEATER" => "Water heater",
        "SOLAR" => "Solar water heater",
        "ACIN" => "Indoor unit",
        "ACOUT" => "Outdoor unit",
        "CHAMBER" => "Inspection chamber, CL cover IL invert",
        "FACP" => "Fire alarm panel",
        "ELV" => "ELV rack",
        "SOAKAWAY" => "Soakaway",
        _ => "Symbol",
    }
}
