//! Shared occupancy for coordinated routing (w24-svc-coord).
//!
//! Systems are routed one at a time in a fixed priority order ([`priority`]: gravity
//! drainage and its vents first since they have the least freedom, then ducts, large pipes, small pipes,
//! refrigerant and cables; ties by id). Every routed system is written into an
//! [`Occupancy`]: its legs swept at their sized section, sampled every 50 mm, with their
//! z range. Systems not routed yet are present as their drops (a vertical column at every
//! source and terminal they will connect), so early systems keep clear of later drops.
//!
//! Before a system is routed, [`Occupancy::mask`] turns the occupancy into per-cell
//! flags for that system at its own lane heights, using the same pairing and clearance
//! rules as the clash check ([`crate::clash`]): runs of one system, electrical runs among
//! themselves and runs meeting at a shared element near that element are not compared.
//! The router adds a large cost for a step that would overlap another service or pass
//! through a column or footing at the run's section size (`E` flags), and a smaller cost
//! for a step inside the clearance (`W` flags). Costs, not blocks, so every terminal stays
//! reachable; the clash check reports what remains.

use crate::clash::{Class, class, section};
use crate::space::{CELL, Plane, PlaneKind, SHAFT, Space, lattice, members};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{Building, Id, NodeKind, P2, P3, RulePack, Structure, System, SystemKind};

/// Step along x would overlap another service or a column.
pub(crate) const E_X: u8 = 1;
/// Step along y would overlap another service or a column.
pub(crate) const E_Y: u8 = 2;
/// Step along x would be inside the clearance to another service.
pub(crate) const W_X: u8 = 4;
/// Step along y would be inside the clearance to another service.
pub(crate) const W_Y: u8 = 8;
/// A vertical run through this cell would overlap another service or a column.
pub(crate) const E_V: u8 = 16;

/// Distance from a shared terminal within which runs that end there are not compared with
/// the run joining it (the clash check exempts the two segments that end at it), metres.
const SHARED: f64 = 0.6;
/// The same near a source the system leaves from (the run starts at its own connection
/// point, which may differ from where others meet the element), metres.
const SHARED_SOURCE: f64 = 0.3;
/// Sample spacing of horizontal legs, metres.
const SAMPLE: f64 = 0.05;
const NONE: u32 = u32::MAX;

/// Routing order: gravity drainage first (least freedom), then ducts, large pipes, small
/// pipes, refrigerant, cables.
pub(crate) fn priority(kind: SystemKind) -> u8 {
    use SystemKind::*;
    match kind {
        Drainage => 0,
        Rainwater => 1,
        Condensate => 2,
        Vent => 3,
        HvacSupply => 4,
        HvacReturn => 5,
        ColdWater => 6,
        HotWater => 7,
        Refrigerant => 8,
        Power | Lighting => 9,
        Data => 10,
        FireAlarm => 11,
    }
}

/// Provisional outside radius of a system's runs while it is routed (its sizes come after
/// routing), metres: the largest section the villa sizing gives for the kind (practice).
pub(crate) fn provisional_radius(kind: SystemKind) -> f64 {
    use SystemKind::*;
    match kind {
        Drainage => 0.055,
        Rainwater => 0.0825,
        Condensate => 0.0138,
        // 250 x 300 mm duct, equivalent round.
        HvacSupply | HvacReturn => 0.137,
        Vent => 0.0413,
        ColdWater => 0.022,
        HotWater => 0.0138,
        Refrigerant => 0.0087,
        Power | Lighting | Data | FireAlarm => 0.0125,
    }
}

#[derive(Clone, Copy)]
struct Entry {
    owner: usize,
    class: Class,
    duct: bool,
    r: f64,
    x: f64,
    y: f64,
    z0: f64,
    z1: f64,
    /// 0: along x, 1: along y, 2: vertical, 3: other.
    dir: u8,
    ends: [u32; 2],
}

/// What a system being routed looks like to the occupancy.
pub(crate) struct Profile {
    pub owner: usize,
    pub kind: SystemKind,
    pub r: f64,
    /// Elements the system connects (its sources and terminals).
    pub elements: Vec<Id>,
    /// Its sources and where it connects to them: runs meeting there are not compared
    /// within [`SHARED_SOURCE`] of that point.
    pub sources: Vec<(Id, P2)>,
}

/// Router flags for one system: `bits` per global cell, and for each terminal element the
/// cells whose flags change while that terminal is joined (runs ending at the terminal are
/// not compared with the new run, as in the clash check).
pub(crate) struct Mask {
    pub bits: Vec<u8>,
    pub own: BTreeMap<Id, Vec<(usize, u8)>>,
}

/// Swept services already placed (or reserved as drops), see the module docs.
pub(crate) struct Occupancy {
    entries: Vec<Entry>,
    ids: BTreeMap<Id, u32>,
    at: Vec<P2>,
    clr_pipe: f64,
    clr_duct: f64,
    clr_elec: f64,
}

/// z range of a system's horizontal runs in a plane: its lane for pressure systems, the band
/// gravity runs fall through otherwise.
pub(crate) fn band(space: &Space, p: &Plane, kind: SystemKind) -> (f64, f64) {
    if !kind.is_gravity() {
        let z = crate::router::lane_z(p, kind);
        return (z, z);
    }
    match p.kind {
        PlaneKind::Ground => (p.lo, space.drain_top),
        PlaneKind::Void if kind == SystemKind::Condensate => {
            let top = crate::router::lane_z(p, SystemKind::ColdWater);
            ((top - 0.15).max(p.lo), top)
        }
        PlaneKind::Void => ((p.hi - 0.25).max(p.lo), p.hi),
        PlaneKind::Roof => (p.lo, p.hi),
    }
}

impl Occupancy {
    pub fn new(pack: &RulePack) -> Self {
        Self {
            entries: Vec::new(),
            ids: BTreeMap::new(),
            at: Vec::new(),
            clr_pipe: pack.value_or("services.clash.clearance_pipe", 0.025),
            clr_duct: pack.value_or("services.clash.clearance_duct", 0.05),
            clr_elec: pack.value_or("services.clash.elec_water_parallel", 0.15),
        }
    }

    fn intern(&mut self, id: &str, xy: Option<P2>) -> u32 {
        if let Some(&i) = self.ids.get(id) {
            return i;
        }
        let i = self.at.len() as u32;
        self.ids.insert(id.into(), i);
        self.at.push(xy.unwrap_or([f64::NAN, f64::NAN]));
        i
    }

    /// Reserve the drop of every element a system not routed yet will connect.
    pub fn reserve(
        &mut self,
        b: &Building,
        space: &Space,
        owner: usize,
        kind: SystemKind,
        elements: &[Id],
    ) {
        let r = provisional_radius(kind);
        for id in elements {
            let Some((level, at)) = crate::connection_point(b, id, kind) else {
                continue;
            };
            let p = &space.planes[space.plane_for(b, &level, [at[0], at[1]], kind)];
            let (lo, hi) = band(space, p, kind);
            let e = self.intern(id, Some([at[0], at[1]]));
            self.entries.push(Entry {
                owner,
                class: class(kind),
                duct: duct(kind),
                r,
                x: at[0],
                y: at[1],
                z0: at[2].min(lo),
                z1: at[2].max(hi),
                dir: 2,
                ends: [e, NONE],
            });
        }
    }

    /// Forget everything an owner placed or reserved.
    pub fn clear(&mut self, owner: usize) {
        self.entries.retain(|e| e.owner != owner);
    }

    /// Place a routed (and, where possible, sized) system.
    pub fn paint(&mut self, owner: usize, s: &System) {
        for g in &s.segments {
            let Some(pts) = crate::checks::polyline(s, g) else {
                continue;
            };
            let mut ends = [NONE, NONE];
            for (k, id) in [&g.from, &g.to].into_iter().enumerate() {
                if let Some(n) = s.nodes.iter().find(|n| &n.id == id)
                    && let NodeKind::Terminal { element } | NodeKind::Source { element } = &n.kind
                {
                    ends[k] = self.intern(element, Some([n.position[0], n.position[1]]));
                }
            }
            let r = section(g.size.as_ref(), s.kind).radius();
            self.legs(owner, s.kind, r, &pts, ends);
        }
    }

    /// Place a cable walk or any polyline of one owner.
    fn legs(&mut self, owner: usize, kind: SystemKind, r: f64, pts: &[P3], ends: [u32; 2]) {
        let base = Entry {
            owner,
            class: class(kind),
            duct: duct(kind),
            r,
            x: 0.0,
            y: 0.0,
            z0: 0.0,
            z1: 0.0,
            dir: 2,
            ends,
        };
        for w in pts.windows(2) {
            let (a, c) = (w[0], w[1]);
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let plan = (dx * dx + dy * dy).sqrt();
            if plan < 1e-6 {
                self.entries.push(Entry {
                    x: a[0],
                    y: a[1],
                    z0: a[2].min(c[2]),
                    z1: a[2].max(c[2]),
                    ..base
                });
                continue;
            }
            let dir = if dy.abs() < 1e-6 {
                0
            } else if dx.abs() < 1e-6 {
                1
            } else {
                3
            };
            let n = (plan / SAMPLE).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let z = a[2] + (c[2] - a[2]) * t;
                self.entries.push(Entry {
                    x: a[0] + dx * t,
                    y: a[1] + dy * t,
                    z0: z,
                    z1: z,
                    dir,
                    ..base
                });
            }
        }
    }

    /// Per-cell flags (`E_*`, `W_*`) for routing `prof` at its lane heights.
    pub fn mask(&self, space: &Space, structure: Option<&Structure>, prof: &Profile) -> Mask {
        let mut mask = vec![0u8; space.cells];
        let own: BTreeSet<u32> = prof
            .elements
            .iter()
            .filter_map(|id| self.ids.get(id).copied())
            .collect();
        let sources: BTreeMap<u32, P2> = prof
            .sources
            .iter()
            .filter_map(|(id, at)| self.ids.get(id).map(|&k| (k, *at)))
            .collect();
        // Flags of runs ending at one of this system's terminals, per cell.
        let mut shared_cells: BTreeMap<usize, Vec<([u32; 2], u8)>> = BTreeMap::new();
        let pclass = class(prof.kind);
        let pduct = duct(prof.kind);
        let bands: Vec<(f64, f64)> = space
            .planes
            .iter()
            .map(|p| band(space, p, prof.kind))
            .collect();
        for e in &self.entries {
            if e.owner == prof.owner
                || (e.class == Class::Electrical && pclass == Class::Electrical)
            {
                continue;
            }
            let at_source = e.ends.iter().any(|k| {
                sources.get(k).is_some_and(|p| {
                    ((p[0] - e.x).powi(2) + (p[1] - e.y).powi(2)).sqrt() < SHARED_SOURCE
                })
            });
            if at_source {
                continue;
            }
            // Exempt while joining a terminal only near that terminal.
            let mut ends = [NONE, NONE];
            for (slot, &k) in ends.iter_mut().zip(&e.ends) {
                if k != NONE && own.contains(&k) {
                    let p = self.at[k as usize];
                    if ((p[0] - e.x).powi(2) + (p[1] - e.y).powi(2)).sqrt() < SHARED {
                        *slot = k;
                    }
                }
            }
            let shared = ends.iter().any(|&k| k != NONE);
            let base = if e.duct || pduct {
                self.clr_duct
            } else {
                self.clr_pipe
            };
            let ew = matches!(
                (e.class, pclass),
                (Class::Electrical, Class::Water) | (Class::Water, Class::Electrical)
            );
            let hard = e.r + prof.r;
            for (pi, p) in space.planes.iter().enumerate() {
                let (zl, zh) = bands[pi];
                let dz = (e.z0 - zh).max(zl - e.z1).max(0.0);
                let reach = hard + if ew { self.clr_elec.max(base) } else { base };
                // Buried gravity runs sit up to the least cover, above the plane's lanes.
                let top = if pi == space.ground {
                    p.hi.max(space.drain_top)
                } else {
                    p.hi
                };
                let in_plane = e.z1 >= p.lo - hard && e.z0 <= top + hard;
                if dz >= reach && !in_plane {
                    continue;
                }
                let (gi, gj) = (lattice(e.x), lattice(e.y));
                let k = (reach / CELL).ceil() as i64 + 1;
                for dj in -k..=k {
                    for di in -k..=k {
                        let Some(c) = p.cell(gi + di, gj + dj) else {
                            continue;
                        };
                        let [cx, cy] = p.centre(c);
                        let mut bits = 0u8;
                        for m in 0..2u8 {
                            let need = if ew && e.dir == m {
                                self.clr_elec
                            } else {
                                base
                            };
                            let tot = hard + need;
                            if dz >= tot {
                                continue;
                            }
                            let (ax, ay) = if m == 0 {
                                (((e.x - cx).abs() - CELL / 2.0).max(0.0), (e.y - cy).abs())
                            } else {
                                ((e.x - cx).abs(), ((e.y - cy).abs() - CELL / 2.0).max(0.0))
                            };
                            let d2 = ax * ax + ay * ay;
                            if dz < hard && d2 < hard * hard - dz * dz {
                                bits |= if m == 0 { E_X } else { E_Y };
                            } else if d2 < tot * tot - dz * dz {
                                bits |= if m == 0 { W_X } else { W_Y };
                            }
                        }
                        if in_plane {
                            let d2 = (e.x - cx).powi(2) + (e.y - cy).powi(2);
                            if d2 < hard * hard {
                                bits |= E_V;
                            }
                        }
                        if bits == 0 {
                            continue;
                        }
                        if shared {
                            shared_cells
                                .entry(p.offset + c)
                                .or_default()
                                .push((ends, bits));
                        } else {
                            mask[p.offset + c] |= bits;
                        }
                    }
                }
            }
        }
        // Ducts keep their sweep off the shafts, which the pipes and cables rise in later.
        if pduct {
            let k = ((prof.r + self.clr_duct) / CELL).ceil() as i64;
            for p in &space.planes {
                for c in 0..p.cells.len() {
                    if p.cells[c] & SHAFT == 0 {
                        continue;
                    }
                    let (gi, gj) = p.global(c);
                    for dj in -k..=k {
                        for di in -k..=k {
                            if let Some(n) = p.cell(gi + di, gj + dj) {
                                mask[p.offset + n] |= E_X | E_Y;
                            }
                        }
                    }
                }
            }
        }
        // Columns and footings at the run's section size (the space blocks only cells
        // within 50 mm of them).
        if let Some(st) = structure {
            let r = prof.r + 0.01;
            for (id, rect, z0, z1) in members(st) {
                let footing = st.footings.iter().any(|f| f.id == id);
                for (pi, p) in space.planes.iter().enumerate() {
                    let ground = pi == space.ground;
                    if (footing && !ground) || (!footing && !(z0 < p.hi && z1 > p.lo)) {
                        continue;
                    }
                    let (zl, zh) = bands[pi];
                    let vertical_only = zh + prof.r < z0 || zl - prof.r > z1;
                    for gj in lattice(rect[1] - r - CELL)..=lattice(rect[3] + r + CELL) {
                        for gi in lattice(rect[0] - r - CELL)..=lattice(rect[2] + r + CELL) {
                            let Some(c) = p.cell(gi, gj) else { continue };
                            let [cx, cy] = p.centre(c);
                            let gap = |hx: f64, hy: f64| {
                                let dx = (rect[0] - (cx + hx)).max((cx - hx) - rect[2]).max(0.0);
                                let dy = (rect[1] - (cy + hy)).max((cy - hy) - rect[3]).max(0.0);
                                dx * dx + dy * dy
                            };
                            let mut bits = 0u8;
                            if !vertical_only {
                                if gap(CELL / 2.0, 0.0) < r * r {
                                    bits |= E_X;
                                }
                                if gap(0.0, CELL / 2.0) < r * r {
                                    bits |= E_Y;
                                }
                            }
                            if gap(0.0, 0.0) < r * r {
                                bits |= E_V;
                            }
                            mask[p.offset + c] |= bits;
                        }
                    }
                }
            }
        }
        let names: BTreeMap<u32, &Id> = self.ids.iter().map(|(k, &v)| (v, k)).collect();
        let mut by_end: BTreeMap<Id, Vec<(usize, u8)>> = BTreeMap::new();
        for (&c, list) in &shared_cells {
            let ends: BTreeSet<u32> = list
                .iter()
                .flat_map(|(e, _)| e.iter().copied())
                .filter(|k| own.contains(k))
                .collect();
            for k in ends {
                let without = list
                    .iter()
                    .filter(|(e, _)| !e.contains(&k))
                    .fold(mask[c], |a, (_, b)| a | b);
                by_end
                    .entry(names[&k].clone())
                    .or_default()
                    .push((c, without));
            }
            mask[c] = list.iter().fold(mask[c], |a, (_, b)| a | b);
        }
        Mask {
            bits: mask,
            own: by_end,
        }
    }
}

fn duct(kind: SystemKind) -> bool {
    matches!(kind, SystemKind::HvacSupply | SystemKind::HvacReturn)
}
