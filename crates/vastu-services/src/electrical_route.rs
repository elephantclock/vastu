//! Final-circuit cable routes: each [`Circuit`] is routed from its board to its devices with
//! the shared router (power lane in the ceiling void, drops in walls to device height).
//!
//! `Circuit.route` holds the cable *walk*: a depth-first walk of the routed tree that returns
//! to each branch point and stops at the last device. Retraced stretches repeat the same
//! points, so [`tree_edges`] recovers the tree (unique edges) and its lengths.

use crate::checks::polyline;
use crate::space::Space;
use crate::{Finding, router};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{Building, Circuit, Node, NodeKind, P3, RulePack, System, SystemKind};

/// Route every circuit. Unroutable devices become `W-ELE-006` findings.
pub(crate) fn route_circuits(
    b: &Building,
    space: &Space,
    pack: &RulePack,
    mask: Option<&crate::occupancy::Mask>,
    findings: &mut Vec<Finding>,
) -> Vec<Circuit> {
    let mut out = Vec::new();
    for c in &b.circuits {
        let mut c = c.clone();
        c.route = Vec::new();
        let Some((_, at)) = crate::connection_point(b, &c.board, SystemKind::Power) else {
            out.push(c);
            continue;
        };
        let mut sys = System {
            id: c.id.clone(),
            kind: SystemKind::Power,
            name: c.id.clone(),
            nodes: vec![Node {
                id: c.board.clone(),
                position: at,
                kind: NodeKind::Source {
                    element: c.board.clone(),
                },
            }],
            segments: vec![],
            auto: true,
            terminals: vec![],
        };
        let mut tmp = Vec::new();
        router::route(b, space, pack, &mut sys, &c.devices, mask, &mut tmp);
        for f in tmp {
            findings.push(Finding::new(
                &vastu_core::ELE_ROUTE,
                "power",
                &f.element,
                format!(
                    "{} of circuit {} cannot be routed from {}: add a shaft or riser",
                    f.element, c.id, c.board
                ),
            ));
        }
        c.route = walk(&sys);
        out.push(c);
    }
    out
}

/// Depth-first walk of a routed tree from its source.
fn walk(sys: &System) -> Vec<P3> {
    let Some(src) = sys.nodes.iter().find(|n| n.id_is_source()) else {
        return Vec::new();
    };
    let mut pts = vec![src.position];
    visit(sys, &src.id, None, true, &mut pts);
    pts
}

trait IsSource {
    fn id_is_source(&self) -> bool;
}
impl IsSource for Node {
    fn id_is_source(&self) -> bool {
        matches!(self.kind, NodeKind::Source { .. })
    }
}

fn visit(sys: &System, node: &str, from_seg: Option<&str>, last: bool, pts: &mut Vec<P3>) {
    let kids: Vec<_> = sys
        .segments
        .iter()
        .filter(|s| Some(s.id.as_str()) != from_seg && (s.from == node || s.to == node))
        .collect();
    for (i, s) in kids.iter().enumerate() {
        let Some(mut line) = polyline(sys, s) else {
            continue;
        };
        let next = if s.from == node {
            s.to.as_str()
        } else {
            line.reverse();
            s.from.as_str()
        };
        let last_child = last && i + 1 == kids.len();
        pts.extend(line.iter().skip(1).copied());
        visit(sys, next, Some(&s.id), last_child, pts);
        if !last_child {
            pts.extend(line.iter().rev().skip(1).copied());
        }
    }
}

type Key = [i64; 3];

fn key(p: P3) -> Key {
    [
        (p[0] * 1000.0).round() as i64,
        (p[1] * 1000.0).round() as i64,
        (p[2] * 1000.0).round() as i64,
    ]
}

/// Unique edges of a cable walk (a tree), as ordered point pairs in mm.
pub fn tree_edges(route: &[P3]) -> BTreeSet<(Key, Key)> {
    route
        .windows(2)
        .filter(|w| key(w[0]) != key(w[1]))
        .map(|w| {
            let (a, b) = (key(w[0]), key(w[1]));
            if a <= b { (a, b) } else { (b, a) }
        })
        .collect()
}

fn dist(a: Key, b: Key) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f64).sqrt() / 1000.0
}

/// Total cable length of the walk's tree and the length to its farthest point, metres.
pub fn lengths(route: &[P3]) -> (f64, f64) {
    let Some(&start) = route.first() else {
        return (0.0, 0.0);
    };
    let edges = tree_edges(route);
    let total: f64 = edges.iter().map(|&(a, b)| dist(a, b)).sum();
    let mut adj: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    for &(a, b) in &edges {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    let mut seen: BTreeMap<Key, f64> = BTreeMap::new();
    let s = key(start);
    seen.insert(s, 0.0);
    let mut stack = vec![s];
    while let Some(n) = stack.pop() {
        let d = seen[&n];
        for &m in adj.get(&n).map_or(&[][..], Vec::as_slice) {
            if let std::collections::btree_map::Entry::Vacant(v) = seen.entry(m) {
                v.insert(d + dist(n, m));
                stack.push(m);
            }
        }
    }
    let far = seen.values().copied().fold(0.0, f64::max);
    (total, far)
}

/// Length of lane two walks share (collinear horizontal overlap), metres.
pub fn shared_lane(a: &[P3], b: &[P3]) -> f64 {
    let ea = tree_edges(a);
    let eb = tree_edges(b);
    let mut sum = 0.0;
    for &(p, q) in &ea {
        for &(r, s) in &eb {
            sum += overlap((p, q), (r, s));
        }
    }
    sum
}

fn overlap((p, q): (Key, Key), (r, s): (Key, Key)) -> f64 {
    // Horizontal runs along the same axis line at the same height.
    for axis in 0..2 {
        let o = 1 - axis;
        if p[o] == q[o]
            && r[o] == s[o]
            && p[o] == r[o]
            && p[2] == q[2]
            && r[2] == s[2]
            && p[2] == r[2]
        {
            let (a0, a1) = (p[axis].min(q[axis]), p[axis].max(q[axis]));
            let (b0, b1) = (r[axis].min(s[axis]), r[axis].max(s[axis]));
            return (a1.min(b1) - a0.max(b0)).max(0) as f64 / 1000.0;
        }
    }
    0.0
}
