//! Class A return leg for the fire alarm detection circuit (practice).
//!
//! The router builds the outgoing tree. The return runs from the farthest detector back to
//! the panel on a second route: a copy of the routing space with the outgoing cells blocked
//! (shaft cells stay open, as they are the only way between floors, and the ends are freed).
//! The leg is stored as segment `loop_return` of the system.

use crate::checks::polyline;
use crate::space::{BLOCK, SHAFT, Space};
use crate::{Finding, router};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{Building, Id, Node, NodeKind, P3, RulePack, Segment, System};

fn path(sys: &System, from: &str, to: &str) -> Option<(Vec<P3>, f64)> {
    let mut best: BTreeMap<&str, (f64, Vec<P3>)> = BTreeMap::new();
    let start = sys.nodes.iter().find(|n| n.id == from)?.position;
    best.insert(from, (0.0, vec![start]));
    let mut stack = vec![from];
    while let Some(n) = stack.pop() {
        let (d, pts) = best[n].clone();
        for seg in &sys.segments {
            let (m, rev) = if seg.from == n {
                (seg.to.as_str(), false)
            } else if seg.to == n {
                (seg.from.as_str(), true)
            } else {
                continue;
            };
            if best.contains_key(m) {
                continue;
            }
            let mut line = polyline(sys, seg)?;
            if rev {
                line.reverse();
            }
            let l: f64 = line
                .windows(2)
                .map(|w| {
                    ((w[1][0] - w[0][0]).powi(2)
                        + (w[1][1] - w[0][1]).powi(2)
                        + (w[1][2] - w[0][2]).powi(2))
                    .sqrt()
                })
                .sum();
            let mut p = pts.clone();
            p.extend(line.iter().skip(1).copied());
            best.insert(m, (d + l, p));
            stack.push(m);
        }
    }
    best.get(to).map(|(d, p)| (p.clone(), *d))
}

/// Add the return leg to a routed fire alarm system.
pub(crate) fn add_return(
    b: &Building,
    space: &Space,
    pack: &RulePack,
    system: &mut System,
    occupied: Option<&crate::occupancy::Mask>,
    findings: &mut Vec<Finding>,
) {
    let Some(src) = system
        .nodes
        .iter()
        .find(|n| matches!(n.kind, NodeKind::Source { .. }))
        .cloned()
    else {
        return;
    };
    // Farthest terminal along the tree.
    let far = system
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Terminal { .. }))
        .filter_map(|n| path(system, &src.id, &n.id).map(|(_, d)| (d, n.clone())))
        .fold(None::<(f64, Node)>, |a, x| match a {
            Some(a) if a.0 >= x.0 => Some(a),
            _ => Some(x),
        });
    let Some((_, target)) = far else { return };
    let NodeKind::Terminal { element } = &target.kind else {
        return;
    };
    // Block the outgoing cells in a copy of the space.
    let mut sp = space.clone();
    let mut mask: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mark = |p: P3, grow: i64, set: &mut BTreeSet<(usize, usize)>, add: bool| {
        for (pi, pl) in sp.planes.iter().enumerate() {
            if p[2] < pl.lo - 0.02 || p[2] > pl.hi + 0.02 {
                continue;
            }
            let (gi, gj) = (crate::space::lattice(p[0]), crate::space::lattice(p[1]));
            for dj in -grow..=grow {
                for di in -grow..=grow {
                    if let Some(c) = pl.cell(gi + di, gj + dj) {
                        if add && pl.cells[c] & SHAFT == 0 {
                            set.insert((pi, c));
                        } else if !add {
                            set.remove(&(pi, c));
                        }
                    }
                }
            }
        }
    };
    for seg in &system.segments {
        let Some(p) = polyline(system, seg) else {
            continue;
        };
        for w in p.windows(2) {
            let n = (((w[1][0] - w[0][0]).abs() + (w[1][1] - w[0][1]).abs()) / 0.1).ceil() as usize;
            for i in 0..=n.max(1) {
                let t = i as f64 / n.max(1) as f64;
                let q = [
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                    w[0][2] + (w[1][2] - w[0][2]) * t,
                ];
                mark(q, 0, &mut mask, true);
            }
        }
    }
    for end in [src.position, target.position] {
        mark(end, 6, &mut mask, false);
    }
    for (pi, c) in mask {
        sp.planes[pi].cells[c] |= BLOCK;
    }
    let mut tmp = System {
        id: system.id.clone(),
        kind: system.kind,
        name: system.name.clone(),
        nodes: vec![src.clone()],
        segments: vec![],
        auto: true,
        terminals: vec![],
    };
    let mut ignore = Vec::new();
    router::route(
        b,
        &sp,
        pack,
        &mut tmp,
        std::slice::from_ref(element),
        occupied,
        &mut ignore,
    );
    let Some((pts, _)) = path(&tmp, &src.id, &target.id) else {
        findings.push(Finding::new(
            &vastu_core::FIR_LOOP,
            &system.id,
            &target.id,
            "no second route back to the panel: the detection circuit stays a tree".into(),
        ));
        return;
    };
    // Offset the return 5 cm in plan so its prisms never coincide with the outgoing run
    // (the 3D build needs closed, non-overlapping shells).
    let mid: Vec<P3> = pts[1..pts.len().saturating_sub(1)]
        .iter()
        .rev()
        .map(|p| [p[0] + 0.05, p[1] + 0.05, p[2]])
        .collect();
    let id: Id = "loop_return".into();
    system.segments.push(Segment {
        id,
        from: target.id.clone(),
        to: src.id.clone(),
        route: mid,
        size: None,
        material: crate::material(system.kind, pack),
    });
}
