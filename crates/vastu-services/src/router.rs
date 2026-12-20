//! The shared deterministic orthogonal router.
//!
//! Algorithm (one system at a time):
//! 1. Every source and terminal is snapped to the nearest free cell of the plane its runs
//!    use (see [`crate::space`]): supply, power, data and vents run in the ceiling void of the
//!    element's level, drainage and rainwater in the void below its floor (below the slab on
//!    grade), condensate in its own ceiling void, site items and buried runs below ground.
//! 2. Terminals are taken nearest-source first (drainage: inspection chambers first). Each is
//!    joined to the nearest point of the network grown so far by a Dijkstra search (A* with a
//!    zero heuristic, since the target is a set) over (plane, cell, heading) states with
//!    integer costs: 10 per 100 mm step, 30 per bend, 100 to enter a wall band (walls are
//!    crossed only at right angles; running inside a wall is not allowed), 50 per storey in
//!    a shaft and 300 for a riser in an external wall of an on-grade level. Ties break on the
//!    state number (plane order, then row-major cell, then heading), so the result does not
//!    depend on the platform. Growing from the existing network makes every system a tree
//!    (a forest with one tree per source when it has several sources).
//! 3. Vertical moves happen only in shafts whose purpose admits the system kind, in
//!    external-wall risers of on-grade levels, and as drops at sources and terminals.
//!    Gravity systems may only move down a shaft on their way from a terminal to the outlet.
//! 4. Runs take a z per plane: a lane below the beam soffits per system kind (cables highest,
//!    then refrigerant, cold, hot, vent), so services do not overlap; gravity runs start at
//!    their outlet (chamber invert, bottom of the void) and rise away from it at the
//!    rule-pack minimum fall (soil fall where the run carries a WC, waste fall otherwise).
//! 5. The grown tree is written as nodes (elements, junctions where runs branch, a riser
//!    node per plane a vertical run touches) and segments with bend points.

use crate::occupancy::{E_V, E_X, E_Y, Mask, W_X, W_Y};
use crate::space::{
    self, BLOCK, CELL, EXTERNAL, Plane, PlaneKind, SHAFT, Space, WALL_ANY, WALL_X, WALL_Y,
};
use crate::{Finding, connection_point, drainage};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use vastu_bim::{Building, Id, Node, NodeKind, P3, RulePack, Segment, System, SystemKind};

const STEP: u32 = 10;
const BEND: u32 = 30;
const WALL: u32 = 100;
const RISE: u32 = 50;
const ENTRY: u32 = 300;
/// Step that would overlap another service or a column (w24-svc-coord occupancy).
const OVERLAP: u32 = 5000;
/// Step inside the clearance to another service.
const NEAR: u32 = 200;
/// Extra cost accepted to meet the network at a clear cell.
const DETOUR: u32 = 600;
const NONE: u32 = u32::MAX;
const DIRS: [(i64, i64); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

struct Vertex {
    plane: usize,
    cell: usize,
    parent: Option<usize>,
    /// The edge to the parent is vertical; the shaft it uses (None: wall riser).
    rise: Option<Option<u16>>,
}

struct Hang {
    vertex: usize,
    element: Id,
    at: P3,
    source: bool,
    soil: bool,
    /// A drainage chamber the run passes through: it sits at the run's invert.
    chamber: bool,
}

struct Router<'a> {
    space: &'a Space,
    /// Occupancy flags per global cell (`crate::occupancy`), if coordinated.
    mask: Option<Vec<u8>>,
    own: Option<&'a std::collections::BTreeMap<Id, Vec<(usize, u8)>>>,
    kind: SystemKind,
    gravity: bool,
    vertices: Vec<Vertex>,
    hangs: Vec<Hang>,
    /// Vertex index + 1 per global cell (0: not in the network).
    tree: Vec<u32>,
    dist: Vec<u32>,
    prev: Vec<u32>,
    stamp: Vec<u32>,
    generation: u32,
    /// Children per vertex, and whether an element hangs on it.
    kids: Vec<u32>,
    hung: Vec<bool>,
}

/// Route one auto system in place: replace its nodes (keeping the sources) and segments.
pub(crate) fn route(
    b: &Building,
    space: &Space,
    pack: &RulePack,
    system: &mut System,
    terminals: &[Id],
    mask: Option<&Mask>,
    findings: &mut Vec<Finding>,
) {
    let kind = system.kind;
    let mut r = Router {
        space,
        mask: mask.map(|m| m.bits.clone()),
        own: mask.map(|m| &m.own),
        kind,
        gravity: kind.is_gravity(),
        vertices: Vec::new(),
        hangs: Vec::new(),
        tree: vec![0; space.cells],
        dist: vec![NONE; space.cells * 5],
        prev: vec![NONE; space.cells * 5],
        stamp: vec![0; space.cells * 5],
        generation: 0,
        kids: Vec::new(),
        hung: Vec::new(),
    };
    let mut sources: Vec<Node> = system
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Source { .. }))
        .cloned()
        .collect();
    let mut unrouted = Vec::new();
    for n in &mut sources {
        let NodeKind::Source { element } = &n.kind else {
            continue;
        };
        if let Some(e) = b.equipment.iter().find(|e| &e.id == element)
            && let Some(z) = drainage::invert(b, &e.kind)
        {
            n.position[2] = z;
        }
        let level = connection_point(b, element, kind).map(|(l, _)| l);
        match level.and_then(|l| r.snap(b, &l, n.position)) {
            Some((plane, cell)) => {
                let v = r
                    .vertex_at(plane, cell)
                    .unwrap_or_else(|| r.add(plane, cell, None, None));
                r.hung[v] = true;
                r.hangs.push(Hang {
                    vertex: v,
                    element: element.clone(),
                    at: n.position,
                    source: true,
                    soil: false,
                    chamber: false,
                });
            }
            None => unrouted.push(element.clone()),
        }
    }
    // Nearest-source first; drainage chambers before fixtures so branches meet at them.
    // Plumbing and drainage (RAK-193): foul drainage joins the ground floor first, so no
    // ground-floor branch can hang below the foot of an upper stack.
    let lowest = terminals
        .iter()
        .filter_map(|t| connection_point(b, t, kind).map(|(_, at)| at[2]))
        .fold(f64::INFINITY, f64::min);
    let mut order: Vec<(u8, u8, u64, &Id, Id, P3)> = Vec::new();
    for t in terminals {
        let Some((level, at)) = connection_point(b, t, kind) else {
            unrouted.push(t.clone());
            continue;
        };
        let chamber = b
            .equipment
            .iter()
            .any(|e| &e.id == t && drainage::is_chamber(&e.kind));
        let d = sources
            .iter()
            .map(|s| {
                let p = s.position;
                (sq(p[0] - at[0]) + sq(p[1] - at[1]) + sq(p[2] - at[2])).sqrt()
            })
            .fold(f64::INFINITY, f64::min);
        let d = if d.is_finite() {
            (d * 1000.0) as u64
        } else {
            u64::MAX
        };
        let upper = kind == SystemKind::Drainage && at[2] > lowest + 2.0;
        order.push((u8::from(!chamber), u8::from(upper), d, t, level, at));
    }
    order.sort_by(|a, c| (a.0, a.1, a.2, a.3).cmp(&(c.0, c.1, c.2, c.3)));
    let mut terminal_nodes = Vec::new();
    for (chamber, _, _, id, level, at) in order {
        let chamber = chamber == 0;
        terminal_nodes.push(Node {
            id: id.clone(),
            position: at,
            kind: NodeKind::Terminal {
                element: id.clone(),
            },
        });
        let soil = b
            .fixtures
            .iter()
            .any(|f| &f.id == id && drainage::is_soil(&f.kind));
        // Runs ending at this terminal are not compared with the new run.
        let patch: Vec<(usize, u8)> = r.own.and_then(|o| o.get(id)).cloned().unwrap_or_default();
        let mut saved = Vec::with_capacity(patch.len());
        if let Some(m) = r.mask.as_mut() {
            for &(c, v) in &patch {
                saved.push((c, m[c]));
                m[c] = v;
            }
        }
        let joined = r
            .snap(b, &level, at)
            .and_then(|(plane, cell)| r.join(plane, cell));
        if let Some(m) = r.mask.as_mut() {
            for (c, v) in saved {
                m[c] = v;
            }
        }
        match joined {
            Some(v) => {
                r.hung[v] = true;
                r.hangs.push(Hang {
                    vertex: v,
                    element: id.clone(),
                    at,
                    source: false,
                    soil,
                    chamber,
                });
            }
            None => unrouted.push(id.clone()),
        }
    }
    for id in &unrouted {
        findings.push(Finding::new(
            &vastu_core::SVC_UNCONNECTED,
            &system.id,
            id,
            format!(
                "{id} cannot be routed to a source of {}: no admissible path (add a shaft or riser, or route it explicitly)",
                system.id
            ),
        ));
    }
    let (nodes, segments, inverts) = r.emit(pack, &crate::material(kind, pack));
    // A chamber on the network sits at the invert of the run through it.
    for n in &mut terminal_nodes {
        if let Some(z) = inverts.get(&n.id) {
            n.position[2] = *z;
        }
    }
    system.nodes = sources;
    system.nodes.extend(terminal_nodes);
    system.nodes.extend(nodes);
    system.segments = segments;
}

/// Lane below the top of a plane for each kind, metres (buried and roof runs).
fn lane(kind: SystemKind) -> f64 {
    use SystemKind::*;
    match kind {
        Power | Lighting => 0.03,
        Data => 0.05,
        FireAlarm => 0.07,
        Refrigerant => 0.11,
        ColdWater => 0.17,
        HotWater => 0.23,
        Vent => 0.29,
        HvacSupply | HvacReturn => 0.15,
        Drainage | Rainwater | Condensate => 0.0,
    }
}

/// Deepest duct the ceiling-void lane is set for (practice), metres: ducts hang tight under
/// the beam soffits down to this depth.
pub(crate) const DUCT_BAND: f64 = 0.3;

/// z of a pressure system's horizontal runs in a plane (w24-svc-coord); for gravity
/// systems the height their fall starts from.
///
/// Ceiling voids 0.45 m deep or more are banded from the sizes the villa sizing gives
/// (practice): ducts tight under the soffits (centre `DUCT_BAND / 2` below the top), vents
/// with the drains at the top, then two pipe lanes (cold water, transfer and condensate
/// above; hot water and refrigerant below) and cables on a tray band just above the
/// ceiling. Shallower voids spread the same order over their depth. Buried and roof runs
/// keep a lane per kind below the top of the plane.
pub(crate) fn lane_z(p: &Plane, kind: SystemKind) -> f64 {
    use SystemKind::*;
    if p.kind != PlaneKind::Void {
        return (p.hi - lane(kind)).max(p.lo);
    }
    let depth = p.hi - p.lo;
    let z = if depth >= 0.45 {
        match kind {
            HvacSupply | HvacReturn => p.hi - DUCT_BAND / 2.0,
            Vent | Drainage | Rainwater => p.hi - 0.05,
            ColdWater | Condensate => p.lo + 0.135,
            HotWater | Refrigerant => p.lo + 0.075,
            Power | Lighting | Data | FireAlarm => p.lo + 0.02,
        }
    } else {
        // Shallow void: spread the lanes over the whole depth (ducts on the centre line).
        let f = match kind {
            HvacSupply | HvacReturn => 0.5,
            Vent | Drainage | Rainwater => 0.9,
            ColdWater | Condensate => 0.65,
            HotWater | Refrigerant => 0.4,
            Power | Lighting | Data | FireAlarm => 0.12,
        };
        p.lo + f * depth
    };
    z.clamp(p.lo, p.hi)
}

impl Router<'_> {
    fn locate(&self, global: usize) -> (usize, usize) {
        let p = self
            .space
            .planes
            .iter()
            .rposition(|p| p.offset <= global)
            .expect("cell belongs to a plane");
        (p, global - self.space.planes[p].offset)
    }

    fn passable(&self, plane: usize, cell: usize) -> bool {
        let p = &self.space.planes[plane];
        let f = p.cells[cell];
        if f & BLOCK != 0 {
            return false;
        }
        if f & SHAFT != 0 {
            let s = &self.space.shafts[p.shaft[cell] as usize - 1];
            return space::admits(s.purpose, self.kind);
        }
        true
    }

    fn vertex_at(&self, plane: usize, cell: usize) -> Option<usize> {
        let t = self.tree[self.space.planes[plane].offset + cell];
        (t != 0).then(|| t as usize - 1)
    }

    fn add(
        &mut self,
        plane: usize,
        cell: usize,
        parent: Option<usize>,
        rise: Option<Option<u16>>,
    ) -> usize {
        let v = self.vertices.len();
        self.vertices.push(Vertex {
            plane,
            cell,
            parent,
            rise,
        });
        self.tree[self.space.planes[plane].offset + cell] = v as u32 + 1;
        self.kids.push(0);
        self.hung.push(false);
        if let Some(q) = parent {
            self.kids[q] += 1;
        }
        v
    }

    /// The stretch of network from `v` up to the nearest branch, hang or source is clear of
    /// other services (a branch at `v` would make it a segment of its own).
    fn stretch_clear(&self, v: usize) -> bool {
        let Some(m) = self.mask.as_ref() else {
            return true;
        };
        let mut at = Some(v);
        while let Some(u) = at {
            let x = &self.vertices[u];
            if m[self.space.planes[x.plane].offset + x.cell] & (E_X | E_Y | E_V) != 0 {
                return false;
            }
            if u != v && (self.kids[u] > 1 || self.hung[u]) {
                return true;
            }
            at = x.parent;
        }
        true
    }

    /// Plane and nearest free cell (preferring cells outside walls) for an element.
    fn snap(&self, b: &Building, level: &str, at: P3) -> Option<(usize, usize)> {
        let plane = self.space.plane_for(b, level, [at[0], at[1]], self.kind);
        let p = &self.space.planes[plane];
        let (gi, gj) = (space::lattice(at[0]), space::lattice(at[1]));
        // Coordination (w24-svc-coord): a cell within 0.3 m where the run would not overlap
        // another service is preferred, since the drop to the element starts there.
        if let Some(m) = &self.mask {
            let mut clear: Option<(i64, usize)> = None;
            for dj in -3..=3i64 {
                for di in -3..=3i64 {
                    let Some(c) = p.cell(gi + di, gj + dj) else {
                        continue;
                    };
                    if !self.passable(plane, c)
                        || p.cells[c] & (WALL_X | WALL_Y | WALL_ANY) != 0
                        || m[p.offset + c] & (E_X | E_Y | E_V) != 0
                    {
                        continue;
                    }
                    // The elbow from the cell to the element must not pass another drop.
                    let [cx, cy] = p.centre(c);
                    let steps = (((cx - at[0]).powi(2) + (cy - at[1]).powi(2)).sqrt() / 0.05).ceil()
                        as usize;
                    if (1..steps).any(|k| {
                        let t = k as f64 / steps as f64;
                        let (x, y) = (cx + (at[0] - cx) * t, cy + (at[1] - cy) * t);
                        p.cell(space::lattice(x), space::lattice(y))
                            .is_some_and(|q| q != c && m[p.offset + q] & E_V != 0)
                    }) {
                        continue;
                    }
                    let key = (di * di + dj * dj, c);
                    if clear.is_none_or(|b| key < b) {
                        clear = Some(key);
                    }
                }
            }
            if let Some((_, c)) = clear {
                return Some((plane, c));
            }
        }
        let mut best: Option<(bool, i64, usize)> = None;
        for r in 0..=10i64 {
            for dj in -r..=r {
                for di in -r..=r {
                    if di.abs().max(dj.abs()) != r {
                        continue;
                    }
                    let Some(c) = p.cell(gi + di, gj + dj) else {
                        continue;
                    };
                    if !self.passable(plane, c) {
                        continue;
                    }
                    let wall = p.cells[c] & (WALL_X | WALL_Y | WALL_ANY) != 0;
                    let key = (wall, di * di + dj * dj, c);
                    if best.is_none_or(|b| key < b) {
                        best = Some(key);
                    }
                }
            }
            if best.is_some_and(|(wall, d, _)| !wall && d <= r * r) {
                break;
            }
        }
        best.map(|(_, _, c)| (plane, c))
    }

    /// Join a terminal cell to the network; returns its vertex.
    fn join(&mut self, plane: usize, cell: usize) -> Option<usize> {
        if self.vertices.is_empty() {
            return None;
        }
        if let Some(v) = self.vertex_at(plane, cell) {
            return Some(v);
        }
        self.generation += 1;
        let g = self.generation;
        let start = (self.space.planes[plane].offset + cell) * 5 + 4;
        let mut heap = BinaryHeap::new();
        self.stamp[start] = g;
        self.dist[start] = 0;
        self.prev[start] = NONE;
        heap.push(Reverse((0u32, start as u32)));
        let mut hit = None;
        let mut fallback: Option<(u32, usize)> = None;
        let mut next = Vec::with_capacity(8);
        while let Some(Reverse((d, s))) = heap.pop() {
            let s = s as usize;
            if self.stamp[s] != g || self.dist[s] != d {
                continue;
            }
            if fallback.is_some_and(|(fd, _)| d > fd + DETOUR) {
                break;
            }
            if self.tree[s / 5] != 0 {
                // Coordination (w24-svc-coord): meet the network where it is clear of other
                // services, if that costs little more. Where it is not clear it passes them
                // only because it ends at a terminal they share, and a branch there would
                // leave the run before the branch in conflict.
                let clear = self.stretch_clear(self.tree[s / 5] as usize - 1);
                if clear {
                    hit = Some(s);
                    break;
                }
                if fallback.is_none() {
                    fallback = Some((d, s));
                }
                continue;
            }
            next.clear();
            self.moves(s, &mut next);
            for &(t, cost) in &next {
                let nd = d + cost;
                if self.stamp[t] != g || nd < self.dist[t] {
                    self.stamp[t] = g;
                    self.dist[t] = nd;
                    self.prev[t] = s as u32;
                    heap.push(Reverse((nd, t as u32)));
                }
            }
        }
        let mut s = hit.or(fallback.map(|(_, s)| s))?;
        let mut parent = self.tree[s / 5] as usize - 1;
        let mut child = self.prev[s];
        while child != NONE {
            let c = child as usize;
            let (cp, cc) = self.locate(c / 5);
            let (pp, _) = self.locate(s / 5);
            let rise = (cp != pp).then(|| {
                let p = &self.space.planes[cp];
                (p.cells[cc] & SHAFT != 0).then_some(p.shaft[cc])
            });
            parent = self.add(cp, cc, Some(parent), rise);
            s = c;
            child = self.prev[c];
        }
        Some(parent)
    }

    /// Successor states of `s` with their costs.
    fn moves(&self, s: usize, out: &mut Vec<(usize, u32)>) {
        let (pi, c) = self.locate(s / 5);
        let heading = s % 5;
        let p = &self.space.planes[pi];
        let here = p.cells[c];
        let (gi, gj) = p.global(c);
        for (d, (di, dj)) in DIRS.iter().enumerate() {
            let Some(n) = p.cell(gi + di, gj + dj) else {
                continue;
            };
            if !self.passable(pi, n) {
                continue;
            }
            let f = p.cells[n];
            // Cross walls at right angles only: no moves along a wall band.
            if (d < 2 && f & WALL_X != 0) || (d >= 2 && f & WALL_Y != 0) {
                continue;
            }
            let mut cost = STEP;
            let walls = WALL_X | WALL_Y | WALL_ANY;
            if f & walls != 0 && here & walls == 0 {
                cost += WALL;
            }
            if heading < 4 && heading != d {
                cost += BEND;
            }
            // Shaft cells are kept for risers: running across a shaft costs extra.
            if f & SHAFT != 0 && here & SHAFT != 0 {
                cost += NEAR;
            }
            if let Some(m) = &self.mask {
                let bits = m[p.offset + n];
                let (e, w) = if d < 2 { (E_X, W_X) } else { (E_Y, W_Y) };
                if bits & e != 0 {
                    cost += OVERLAP;
                } else if bits & w != 0 {
                    cost += NEAR;
                }
            }
            out.push(((p.offset + n) * 5 + d, cost));
        }
        // Vertical moves: shafts and external-wall risers.
        let mut rise = |q: usize, cost: u32| {
            let target = &self.space.planes[q];
            if self.gravity && target.height > p.height {
                return;
            }
            if let Some(n) = target.cell(gi, gj)
                && self.passable(q, n)
            {
                // A riser passes every service between the two planes' lanes.
                let hit = self
                    .mask
                    .as_ref()
                    .is_some_and(|m| m[target.offset + n] & E_V != 0 || m[p.offset + c] & E_V != 0);
                out.push((
                    (target.offset + n) * 5 + 4,
                    cost + if hit { OVERLAP } else { 0 },
                ));
            }
        };
        if here & SHAFT != 0 {
            let shaft = &self.space.shafts[p.shaft[c] as usize - 1];
            if let Some(k) = shaft.planes.iter().position(|&x| x == pi) {
                if k > 0 {
                    rise(shaft.planes[k - 1], RISE);
                }
                if let Some(&q) = shaft.planes.get(k + 1) {
                    rise(q, RISE);
                }
            }
        }
        if p.on_grade && here & EXTERNAL != 0 {
            rise(self.space.ground, ENTRY);
        }
        if pi == self.space.ground && !self.gravity {
            for (q, plane) in self.space.planes.iter().enumerate() {
                if plane.on_grade
                    && plane
                        .cell(gi, gj)
                        .is_some_and(|n| plane.cells[n] & EXTERNAL != 0)
                {
                    rise(q, ENTRY);
                }
            }
        }
    }

    /// Write the grown network as nodes and segments.
    fn emit(
        &self,
        pack: &RulePack,
        material: &str,
    ) -> (Vec<Node>, Vec<Segment>, std::collections::BTreeMap<Id, f64>) {
        let n = self.vertices.len();
        let mut children = vec![Vec::new(); n];
        for (v, x) in self.vertices.iter().enumerate() {
            if let Some(p) = x.parent {
                children[p].push(v);
            }
        }
        let mut hangs_at = vec![Vec::new(); n];
        for (h, x) in self.hangs.iter().enumerate() {
            hangs_at[x.vertex].push(h);
        }
        // Soil runs: the subtree holds a WC.
        let mut soil = vec![false; n];
        for v in (0..n).rev() {
            soil[v] |= hangs_at[v].iter().any(|&h| self.hangs[h].soil);
            if let Some(p) = self.vertices[v].parent {
                soil[p] |= soil[v];
            }
        }
        let z = self.heights(&soil, pack);
        let pos = |v: usize| {
            let x = &self.vertices[v];
            let [px, py] = self.space.planes[x.plane].centre(x.cell);
            [px, py, z[v]]
        };
        let vertical = |v: usize| {
            self.vertices[v].rise.is_some()
                || children[v].iter().any(|&c| self.vertices[c].rise.is_some())
        };
        let degree = |v: usize| {
            children[v].len() + usize::from(self.vertices[v].parent.is_some()) + hangs_at[v].len()
        };
        let mut nodes = Vec::new();
        let mut segments = Vec::new();
        let mut node_of = vec![None::<Id>; n];
        let (mut junctions, mut risers) = (0, 0);
        // Chambers sit at the run's invert, continuing its fall.
        let fall = |h: &Hang| {
            if self.gravity {
                crate::min_fall(self.kind, h.soil, pack).unwrap_or(0.0)
            } else {
                0.0
            }
        };
        let flat = |h: &Hang, v: usize| {
            let p = pos(v);
            ((sq(h.at[0] - p[0]) + sq(h.at[1] - p[1])).sqrt(), p[2])
        };
        let inverts: std::collections::BTreeMap<Id, f64> = self
            .hangs
            .iter()
            .filter(|h| h.chamber)
            .map(|h| {
                let (d, z) = flat(h, h.vertex);
                (h.element.clone(), z + fall(h) * d)
            })
            .collect();
        let at_of = |h: &Hang| {
            let mut at = h.at;
            if let Some(z) = inverts.get(&h.element) {
                at[2] = *z;
            }
            at
        };
        let ends: std::collections::BTreeMap<Id, P3> = self
            .hangs
            .iter()
            .map(|h| (h.element.clone(), at_of(h)))
            .collect();
        let segment =
            |from: &Id, to: &Id, route: Vec<P3>, segments: &mut Vec<Segment>, nodes: &[Node]| {
                let at = |id: &Id| {
                    ends.get(id)
                        .copied()
                        .or_else(|| nodes.iter().find(|n| &n.id == id).map(|n| n.position))
                };
                segments.push(Segment {
                    id: format!("s{}", segments.len() + 1),
                    from: from.clone(),
                    to: to.clone(),
                    route: simplify(at(from), route, at(to)),
                    size: None,
                    material: material.into(),
                });
            };
        // The horizontal leg between a cell centre and the element above or below it; gravity
        // legs keep their fall (rising towards terminals, falling towards the outlet).
        let elbow = |h: &Hang, v: usize| {
            let (d, z) = flat(h, v);
            let sign = if h.source { -1.0 } else { 1.0 };
            [h.at[0], h.at[1], z + sign * fall(h) * d]
        };
        // Work items: (from node, route so far, vertex, hang we came from).
        let mut stack: Vec<(Id, Vec<P3>, usize, Option<usize>)> = Vec::new();
        for (h, x) in self.hangs.iter().enumerate().rev() {
            // A source with nothing to feed has no network.
            if x.source && self.vertices[x.vertex].parent.is_none() && degree(x.vertex) > 1 {
                stack.push((
                    x.element.clone(),
                    vec![elbow(x, x.vertex)],
                    x.vertex,
                    Some(h),
                ));
            }
        }
        let mut done = vec![false; self.hangs.len()];
        while let Some((from, mut route, mut v, mut came)) = stack.pop() {
            loop {
                route.push(pos(v));
                let others: Vec<usize> = hangs_at[v]
                    .iter()
                    .copied()
                    .filter(|&h| Some(h) != came && !done[h])
                    .collect();
                if let Some(h) = came {
                    done[h] = true;
                }
                if degree(v) != 2 || vertical(v) {
                    let id = node_of[v].clone().unwrap_or_else(|| {
                        let (kind, id) = if vertical(v) {
                            risers += 1;
                            let shaft = self.vertices[v]
                                .rise
                                .or_else(|| children[v].iter().find_map(|&c| self.vertices[c].rise))
                                .flatten()
                                .map(|s| self.space.shafts[s as usize - 1].id.clone());
                            (NodeKind::Riser { shaft }, format!("r{risers}"))
                        } else {
                            junctions += 1;
                            (NodeKind::Junction, format!("j{junctions}"))
                        };
                        nodes.push(Node {
                            id: id.clone(),
                            position: pos(v),
                            kind,
                        });
                        id
                    });
                    node_of[v] = Some(id.clone());
                    route.pop();
                    segment(
                        &from,
                        &id,
                        std::mem::take(&mut route),
                        &mut segments,
                        &nodes,
                    );
                    for h in others {
                        done[h] = true;
                        let x = &self.hangs[h];
                        segment(&id, &x.element, vec![elbow(x, v)], &mut segments, &nodes);
                    }
                    for &c in children[v].iter().rev() {
                        stack.push((id.clone(), Vec::new(), c, None));
                    }
                    break;
                }
                came = None;
                if let Some(&c) = children[v].first() {
                    v = c;
                    continue;
                }
                if let Some(&h) = others.first() {
                    done[h] = true;
                    let x = &self.hangs[h];
                    route.push(elbow(x, v));
                    segment(
                        &from,
                        &x.element,
                        std::mem::take(&mut route),
                        &mut segments,
                        &nodes,
                    );
                }
                break;
            }
        }
        (nodes, segments, inverts)
    }

    /// z of every vertex. Pressure systems take a lane below the top of their plane.
    /// Gravity systems run as high as their plane allows (below the beam soffits, or at the
    /// least cover below ground) and fall from every terminal towards the outlet at the
    /// rule-pack minimum; where branches meet, the deeper one governs. Runs are held inside
    /// the plane; a run that cannot fall there is reported by the checks. The outlet takes
    /// what arrives (a backdrop into a deeper chamber is allowed).
    fn heights(&self, soil: &[bool], pack: &RulePack) -> Vec<f64> {
        let n = self.vertices.len();
        let mut z = vec![f64::INFINITY; n];
        if !self.gravity {
            for (v, x) in self.vertices.iter().enumerate() {
                z[v] = lane_z(&self.space.planes[x.plane], self.kind);
            }
            return z;
        }
        let fall = |soil: bool| crate::min_fall(self.kind, soil, pack).unwrap_or(0.01);
        for h in self.hangs.iter().filter(|h| !h.source && !h.chamber) {
            let x = &self.vertices[h.vertex];
            let [cx, cy] = self.space.planes[x.plane].centre(x.cell);
            let d = (sq(h.at[0] - cx) + sq(h.at[1] - cy)).sqrt();
            z[h.vertex] = z[h.vertex].min(h.at[2] - fall(h.soil) * d);
        }
        for v in (0..n).rev() {
            let x = &self.vertices[v];
            let p = &self.space.planes[x.plane];
            let (cap, floor) = if p.kind == PlaneKind::Ground {
                (self.space.drain_top, f64::NEG_INFINITY)
            } else if self.kind == SystemKind::Condensate && p.kind == PlaneKind::Void {
                // Condensate drops to the pipe lanes, clear of the ducts (w24-svc-coord).
                (lane_z(p, SystemKind::Condensate), p.lo)
            } else {
                (p.hi, p.lo)
            };
            z[v] = z[v].min(cap).max(floor);
            if let Some(q) = x.parent {
                let arrive = if x.rise.is_some() {
                    z[v]
                } else {
                    z[v] - fall(soil[v]) * CELL
                };
                z[q] = z[q].min(arrive);
            }
        }
        z
    }
}

/// Drop repeated points and interior points of straight runs, including points in line
/// with the segment's end nodes.
fn simplify(from: Option<P3>, route: Vec<P3>, to: Option<P3>) -> Vec<P3> {
    let mut clean: Vec<P3> = from.into_iter().collect();
    for p in route.into_iter().chain(to) {
        if clean.last().is_some_and(|q| same(*q, p)) {
            continue;
        }
        if clean.len() >= 2 && collinear(clean[clean.len() - 2], clean[clean.len() - 1], p) {
            clean.pop();
        }
        clean.push(p);
    }
    if from.is_some() && !clean.is_empty() {
        clean.remove(0);
    }
    if to.is_some() {
        clean.pop();
    }
    clean
}

fn same(a: P3, b: P3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// `b` lies on the straight line from `a` to `c` and between them.
fn collinear(a: P3, b: P3, c: P3) -> bool {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let w = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
    let cross = [
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ];
    let dot = u[0] * w[0] + u[1] * w[1] + u[2] * w[2];
    cross.iter().all(|x| x.abs() < 1e-9) && dot > 0.0
}

fn sq(x: f64) -> f64 {
    x * x
}
