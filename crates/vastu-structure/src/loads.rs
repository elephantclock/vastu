//! Gravity load take-down by tributary sampling.
//!
//! Each suspended slab is sampled on a 0.25 m grid. A cell carries the slab self weight,
//! the superimposed dead load and the live load of the room above it (roofs: accessible
//! or inaccessible roof load). Walls standing on the slab are sampled every 0.25 m, and
//! equipment with water (tanks, heaters) adds point loads. Each sample goes to the
//! nearest column ending under that slab (column take-down) and, separately, to the
//! nearest beam at that slab (beam design): a deterministic stand-in for tributary areas.
//! A slab with no columns under it (for example a stair-head cover on blockwork) passes
//! its load to the walls under it as a line load.
use crate::frame::{self, GAP, Storey};
use crate::geom;
use std::collections::BTreeMap;
use vastu_bim::{self as bim, Building, Loads, P2, RoomUse};

pub const CELL: f64 = 0.25;

/// Dead and live load, kN (or kN/m2, kN/m where stated).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dl {
    pub d: f64,
    pub l: f64,
}

impl Dl {
    pub fn add(&mut self, o: Dl) {
        self.d += o.d;
        self.l += o.l;
    }
    pub fn scaled(self, k: f64) -> Dl {
        Dl {
            d: self.d * k,
            l: self.l * k,
        }
    }
    pub fn service(self) -> f64 {
        self.d + self.l
    }
    pub fn uls(self, loads: &Loads) -> f64 {
        loads.dead_factor * self.d + loads.live_factor * self.l
    }
}

#[derive(Debug, Default)]
pub struct Demand {
    /// Load delivered at the top of each column segment, plus its self weight.
    pub own: BTreeMap<String, Dl>,
    /// Axial load in each column segment (its own and every segment above).
    pub axial: BTreeMap<String, Dl>,
    /// Total load on each beam (kN), including the downstand self weight.
    pub beam: BTreeMap<String, Dl>,
    /// Loads reaching footings directly: ground-floor walls and ground beams, per base segment.
    pub base: BTreeMap<String, Dl>,
    /// Slabs carried by walls instead of columns.
    pub wall_borne: Vec<String>,
}

pub fn live(loads: &Loads, u: &RoomUse) -> f64 {
    loads
        .live
        .iter()
        .find(|l| l.room_use == *u)
        .map_or(loads.default_live.value, |l| l.kn_m2)
}

/// Is slab `si` the floor of a storey (otherwise it is a roof)?
pub fn floor_of(storeys: &[Storey], si: usize) -> Option<usize> {
    (0..storeys.len()).find(|&k| storeys[k].floor == Some(si))
}

/// Suspended slabs: ceilings of storeys, highest first.
pub fn suspended(b: &Building, storeys: &[Storey]) -> Vec<usize> {
    let mut v: Vec<usize> = storeys.iter().filter_map(|s| s.ceiling).collect();
    v.sort_by(|&i, &j| {
        frame::slab_top(b, &b.slabs[j])
            .total_cmp(&frame::slab_top(b, &b.slabs[i]))
            .then(b.slabs[i].id.cmp(&b.slabs[j].id))
    });
    v.dedup();
    v
}

/// Uniform area load on a slab cell at `p` (kN/m2).
pub fn area_load(b: &Building, storeys: &[Storey], loads: &Loads, si: usize, p: P2) -> Dl {
    let s = &b.slabs[si];
    let self_weight = s.thickness * loads.concrete_density.value;
    match floor_of(storeys, si) {
        Some(k) => {
            let room = storeys[k]
                .rooms
                .iter()
                .map(|&r| &b.rooms[r])
                .find(|r| geom::inside(p, &r.boundary));
            Dl {
                d: self_weight + loads.superimposed_dead.value,
                l: room.map_or(loads.default_live.value, |r| live(loads, &r.room_use)),
            }
        }
        None => {
            let accessible = s.top.abs() < 0.05 && b.stairs.iter().any(|t| t.to_level == s.level);
            Dl {
                d: self_weight + loads.roof_superimposed_dead.value,
                l: if accessible {
                    live(loads, &RoomUse::Roof)
                } else {
                    loads.inaccessible_roof_live.value
                },
            }
        }
    }
}

fn near_slab(p: P2, s: &bim::Slab) -> bool {
    let n = s.outline.len();
    geom::inside(p, &s.outline)
        || (0..n).any(|i| geom::seg_dist(p, s.outline[i], s.outline[(i + 1) % n]) <= 0.3)
}

/// Columns whose top sits under slab `si`.
pub fn columns_under<'a>(b: &Building, st: &'a bim::Structure, si: usize) -> Vec<&'a bim::Column> {
    let s = &b.slabs[si];
    let z = frame::slab_top(b, s) - GAP;
    st.columns
        .iter()
        .filter(|c| (c.top - z).abs() < 0.05 && near_slab(c.at, s))
        .collect()
}

/// Beams carrying slab `si`.
pub fn beams_under<'a>(b: &Building, st: &'a bim::Structure, si: usize) -> Vec<&'a bim::Beam> {
    let s = &b.slabs[si];
    let z = frame::slab_top(b, s) - GAP;
    st.beams
        .iter()
        .filter(|m| {
            m.kind != bim::BeamKind::Ground
                && (m.top - z).abs() < 0.05
                && near_slab(geom::scale(geom::add(m.start, m.end), 0.5), s)
        })
        .collect()
}

fn samples(w: &frame::Seg, extra: Dl) -> Vec<(P2, Dl)> {
    let len = geom::dist(w.a, w.b);
    let n = (len / CELL).ceil().max(1.0) as usize;
    let each = Dl {
        d: w.kn_m * len / n as f64 + extra.d * len / n as f64,
        l: extra.l * len / n as f64,
    };
    (0..n)
        .map(|k| {
            let t = (k as f64 + 0.5) / n as f64;
            (geom::add(w.a, geom::scale(geom::sub(w.b, w.a), t)), each)
        })
        .collect()
}

fn nearest_point<'a, T>(items: &'a [T], p: P2, at: impl Fn(&T) -> f64) -> Option<&'a T> {
    let mut best: Option<(&T, f64)> = None;
    for it in items {
        let d = at(it);
        let _ = p;
        if best.is_none_or(|(_, bd)| d < bd - 1e-12) {
            best = Some((it, d));
        }
    }
    best.map(|(t, _)| t)
}

/// Equipment self weight carried by a slab, kN (water-filled where it holds water).
fn equipment_weight(e: &bim::Equipment) -> f64 {
    match &e.kind {
        bim::EquipmentKind::WaterTank { litres } => litres * 9.81 / 1000.0 * 1.1,
        bim::EquipmentKind::WaterHeater { litres, .. } => litres * 9.81 / 1000.0 * 1.2,
        bim::EquipmentKind::AcOutdoor { .. } => 1.0,
        bim::EquipmentKind::Pump { .. } => 0.5,
        _ => 0.0,
    }
}

/// Take loads down through slabs, beams and columns.
pub fn take_down(b: &Building, storeys: &[Storey], loads: &Loads, st: &bim::Structure) -> Demand {
    let mut dem = Demand::default();
    let gc = loads.concrete_density.value;
    // Extra line loads (per metre) on the walls of a storey, from wall-borne slabs above.
    let mut extra: BTreeMap<usize, Dl> = BTreeMap::new();
    for si in suspended(b, storeys) {
        let slab = &b.slabs[si];
        let cols = columns_under(b, st, si);
        let beams = beams_under(b, st, si);
        let mut points: Vec<(P2, Dl)> = vec![];
        let (lo, hi) = geom::bounds(&slab.outline);
        let (nx, ny) = (
            ((hi[0] - lo[0]) / CELL).ceil() as usize,
            ((hi[1] - lo[1]) / CELL).ceil() as usize,
        );
        for i in 0..nx {
            for j in 0..ny {
                let p = [
                    lo[0] + (i as f64 + 0.5) * CELL,
                    lo[1] + (j as f64 + 0.5) * CELL,
                ];
                if frame::on_slab(p, slab) {
                    points.push((p, area_load(b, storeys, loads, si, p).scaled(CELL * CELL)));
                }
            }
        }
        if let Some(k) = floor_of(storeys, si) {
            let e = extra.get(&k).copied().unwrap_or_default();
            for w in &storeys[k].walls {
                points.extend(samples(w, e));
            }
        }
        for e in &b.equipment {
            let p = [e.position[0], e.position[1]];
            if e.level == slab.level && slab.top.abs() < 0.05 && frame::on_slab(p, slab) {
                points.push((
                    p,
                    Dl {
                        d: equipment_weight(e),
                        l: 0.0,
                    },
                ));
            }
        }
        if cols.is_empty() {
            // Wall-borne slab: spread its load on the walls of the storey under it.
            if let Some(k) = (0..storeys.len()).find(|&k| storeys[k].ceiling == Some(si)) {
                let total = points.iter().fold(Dl::default(), |mut a, (_, x)| {
                    a.add(*x);
                    a
                });
                let len: f64 = storeys[k].walls.iter().map(|w| geom::dist(w.a, w.b)).sum();
                if len > 0.0 {
                    extra.entry(k).or_default().add(total.scaled(1.0 / len));
                }
            }
            dem.wall_borne.push(slab.id.clone());
            continue;
        }
        for (p, load) in &points {
            let c = nearest_point(&cols, *p, |c| geom::dist(c.at, *p)).expect("columns");
            dem.own.entry(c.id.clone()).or_default().add(*load);
            if let Some(m) = nearest_point(&beams, *p, |m| geom::seg_dist(*p, m.start, m.end)) {
                dem.beam.entry(m.id.clone()).or_default().add(*load);
            }
        }
        for m in &beams {
            let down = (m.h - slab.thickness).max(0.0);
            dem.beam.entry(m.id.clone()).or_default().add(Dl {
                d: m.b * down * m.span() * gc,
                l: 0.0,
            });
        }
    }
    // Column self weight and cumulative axial load per line.
    for c in &st.columns {
        let area = match c.section {
            bim::Section::Rect { b, h } => b * h,
            bim::Section::Circle { d } => std::f64::consts::PI * d * d / 4.0,
        };
        dem.own.entry(c.id.clone()).or_default().add(Dl {
            d: area * (c.top - c.base) * gc,
            l: 0.0,
        });
    }
    for c in &st.columns {
        let mut sum = Dl::default();
        for o in st
            .columns
            .iter()
            .filter(|o| o.line == c.line && o.base >= c.base - 1e-9)
        {
            sum.add(dem.own.get(&o.id).copied().unwrap_or_default());
        }
        dem.axial.insert(c.id.clone(), sum);
    }
    // Base storeys: ground-floor walls and ground beams go straight to the footings.
    let lowest: Vec<&bim::Column> = st
        .columns
        .iter()
        .filter(|c| {
            !st.columns
                .iter()
                .any(|o| o.line == c.line && o.base < c.base - 1e-9)
        })
        .collect();
    for s in storeys.iter().filter(|s| s.below.is_none()) {
        let base: Vec<&bim::Column> = lowest
            .iter()
            .copied()
            .filter(|c| c.level == s.level)
            .collect();
        let ground: Vec<&bim::Beam> = st
            .beams
            .iter()
            .filter(|m| m.kind == bim::BeamKind::Ground && m.level == s.level)
            .collect();
        let mut points: Vec<(P2, Dl)> = vec![];
        for w in &s.framed {
            points.extend(samples(w, Dl::default()));
        }
        for (p, load) in &points {
            if let Some(m) = nearest_point(&ground, *p, |m| geom::seg_dist(*p, m.start, m.end)) {
                dem.beam.entry(m.id.clone()).or_default().add(*load);
            }
        }
        for m in &ground {
            let w = frame::Seg {
                id: m.id.clone(),
                a: m.start,
                b: m.end,
                thickness: m.b,
                external: false,
                height: m.h,
                kn_m: m.b * m.h * gc,
            };
            let own = samples(&w, Dl::default());
            let total = own.iter().fold(0.0, |a, (_, x)| a + x.d);
            dem.beam
                .entry(m.id.clone())
                .or_default()
                .add(Dl { d: total, l: 0.0 });
            points.extend(own);
        }
        for (p, load) in points {
            if let Some(c) = nearest_point(&base, p, |c| geom::dist(c.at, p)) {
                dem.base.entry(c.id.clone()).or_default().add(load);
            }
        }
    }
    dem
}
