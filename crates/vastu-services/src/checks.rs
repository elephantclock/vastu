//! Generic network checks for any service system, routed or explicit.
//!
//! | Code | Check |
//! |---|---|
//! | W-SVC-001 | every terminal is connected to a source |
//! | E-SVC-002 | supply, power and drainage networks are trees (no loops) |
//! | W-SVC-003 | no caps and no dangling junctions or risers |
//! | W-SVC-004 | gravity runs fall towards the outlet at the rule-pack minimum or more |
//! | E-SVC-005 | no run passes through a column or footing |
//! | E-SVC-006 | no run or node lies outside the plot |
//! | W-SVC-007 | each connected part holds exactly one source |
//! | W-SVC-008 | ceiling voids used by auto-routed systems are deep enough |
//!
//! Results are advisory (preliminary, not a code check) and never fail a build.

use crate::space::{inside, members};
use crate::{Finding, PRELIMINARY, min_fall, must_be_tree};
use serde::Serialize;
use std::collections::BTreeMap;
use vastu_bim::{Building, NodeKind, P3, RulePack, System};
use vastu_core::{
    SVC_FALL, SVC_LOOP, SVC_OPEN_END, SVC_PLOT, SVC_SOURCES, SVC_STRUCTURE, SVC_UNCONNECTED,
};

/// Totals of one system for reports.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub system: String,
    pub kind: vastu_bim::SystemKind,
    pub sources: usize,
    pub terminals: usize,
    pub nodes: usize,
    pub segments: usize,
    /// Total run length along routes, metres.
    pub length_m: f64,
    pub status: &'static str,
}

/// Polyline of a segment: from-node, bend points, to-node.
pub fn polyline(s: &System, seg: &vastu_bim::Segment) -> Option<Vec<P3>> {
    let at = |id: &str| s.nodes.iter().find(|n| n.id == id).map(|n| n.position);
    let mut pts = vec![at(&seg.from)?];
    pts.extend(seg.route.iter().copied());
    pts.push(at(&seg.to)?);
    Some(pts)
}

/// Length of a polyline, metres (public for the worker documents, w23-svc-clash).
pub fn length(pts: &[P3]) -> f64 {
    pts.windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .sum()
}

/// One summary row per system, in model order.
pub fn summary(b: &Building) -> Vec<Summary> {
    b.systems
        .iter()
        .map(|s| Summary {
            system: s.id.clone(),
            kind: s.kind,
            sources: s.sources().count(),
            terminals: s
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, NodeKind::Terminal { .. }))
                .count(),
            nodes: s.nodes.len(),
            segments: s.segments.len(),
            length_m: (s
                .segments
                .iter()
                .filter_map(|g| polyline(s, g))
                .map(|p| length(&p))
                .sum::<f64>()
                * 1000.0)
                .round()
                / 1000.0
                + 0.0,
            status: PRELIMINARY,
        })
        .collect()
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Segment `a`-`b` meets the box (Liang-Barsky clipping on three axes).
fn hits(a: P3, b: P3, lo: P3, hi: P3) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for k in 0..3 {
        let d = b[k] - a[k];
        if d.abs() < 1e-12 {
            if a[k] <= lo[k] || a[k] >= hi[k] {
                return false;
            }
            continue;
        }
        let (mut u, mut v) = ((lo[k] - a[k]) / d, (hi[k] - a[k]) / d);
        if u > v {
            std::mem::swap(&mut u, &mut v);
        }
        t0 = t0.max(u);
        t1 = t1.min(v);
        if t0 >= t1 {
            return false;
        }
    }
    true
}

/// Run every network check on every system of the building.
pub fn check(b: &Building, pack: &RulePack) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut space = None;
    if b.systems.iter().any(|s| s.auto) {
        // Void depths, as the router sees them (W-SVC-008).
        space = Some(crate::space::Space::new(
            b,
            b.structure.as_ref(),
            pack,
            &mut out,
        ));
    }
    // --- HVAC block (w22-hvac) ---
    out.extend(crate::hvac::check_with(b, pack, space.as_ref()));
    // --- end HVAC block ---
    let obstacles = b.structure.as_ref().map(members).unwrap_or_default();
    let plot = b
        .site
        .as_ref()
        .map(|s| s.plot.clone())
        .filter(|p| p.len() >= 3);
    for s in &b.systems {
        let index: BTreeMap<&str, usize> = s
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut parent: Vec<usize> = (0..s.nodes.len()).collect();
        let mut degree = vec![0usize; s.nodes.len()];
        for g in &s.segments {
            let (Some(&a), Some(&c)) = (index.get(g.from.as_str()), index.get(g.to.as_str()))
            else {
                continue;
            };
            degree[a] += 1;
            degree[c] += 1;
            let (ra, rc) = (find(&mut parent, a), find(&mut parent, c));
            if ra == rc {
                if must_be_tree(s.kind) {
                    out.push(Finding::new(
                        &SVC_LOOP,
                        &s.id,
                        &g.id,
                        format!("segment {} closes a loop in {}", g.id, s.id),
                    ));
                }
            } else {
                parent[ra] = rc;
            }
        }
        let mut sources: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, n) in s.nodes.iter().enumerate() {
            if matches!(n.kind, NodeKind::Source { .. }) {
                let root = find(&mut parent, i);
                sources.entry(root).or_default().push(i);
            }
        }
        for (i, n) in s.nodes.iter().enumerate() {
            let root = find(&mut parent, i);
            match &n.kind {
                NodeKind::Terminal { element } => {
                    if degree[i] == 0 || !sources.contains_key(&root) {
                        out.push(Finding::new(
                            &SVC_UNCONNECTED,
                            &s.id,
                            element,
                            format!("{element} is not connected to a source of {}", s.id),
                        ));
                    }
                }
                NodeKind::Cap => out.push(Finding::new(
                    &SVC_OPEN_END,
                    &s.id,
                    &n.id,
                    format!("{} is an open end (cap) of {}", n.id, s.id),
                )),
                NodeKind::Junction | NodeKind::Riser { .. } if degree[i] <= 1 => {
                    out.push(Finding::new(
                        &SVC_OPEN_END,
                        &s.id,
                        &n.id,
                        format!("{} ends a run of {} without serving anything", n.id, s.id),
                    ));
                }
                _ => {}
            }
        }
        for list in sources.values().filter(|l| l.len() > 1) {
            let names: Vec<&str> = list.iter().map(|&i| s.nodes[i].id.as_str()).collect();
            out.push(Finding::new(
                &SVC_SOURCES,
                &s.id,
                names[1],
                format!(
                    "one part of {} holds several sources: {}",
                    s.id,
                    names.join(", ")
                ),
            ));
        }
        let fall = min_fall(s.kind, false, pack);
        for g in &s.segments {
            let Some(pts) = polyline(s, g) else { continue };
            if let Some(min) = fall {
                // Segments run from the outlet side, so z must rise along them.
                let worst = pts
                    .windows(2)
                    .filter_map(|w| {
                        let l = (sq(w[1][0] - w[0][0]) + sq(w[1][1] - w[0][1])).sqrt();
                        let dz = w[1][2] - w[0][2];
                        (l > 1e-6 && dz.abs() < l).then_some(dz / l)
                    })
                    .fold(f64::INFINITY, f64::min);
                // The run must arrive at or above its outlet (a backdrop is fine).
                let outlet = s
                    .nodes
                    .iter()
                    .any(|n| n.id == g.from && matches!(n.kind, NodeKind::Source { .. }));
                let below = outlet && pts.len() > 1 && pts[1][2] < pts[0][2] - 1e-6;
                if below {
                    out.push(Finding::new(
                        &SVC_FALL,
                        &s.id,
                        &g.id,
                        format!(
                            "segment {} of {} arrives {:.3} m below its outlet {}",
                            g.id,
                            s.id,
                            pts[0][2] - pts[1][2],
                            g.from
                        ),
                    ));
                } else if worst < min - 1e-6 {
                    out.push(Finding::new(
                        &SVC_FALL,
                        &s.id,
                        &g.id,
                        format!(
                            "segment {} of {} falls at {:.4} towards its outlet; the minimum is {:.4}",
                            g.id, s.id, worst, min
                        ),
                    ));
                }
            }
            'legs: for w in pts.windows(2) {
                for (id, r, z0, z1) in &obstacles {
                    let e = 0.01;
                    if hits(
                        w[0],
                        w[1],
                        [r[0] + e, r[1] + e, z0 + e],
                        [r[2] - e, r[3] - e, z1 - e],
                    ) {
                        out.push(Finding::new(
                            &SVC_STRUCTURE,
                            &s.id,
                            &g.id,
                            format!("segment {} of {} passes through {id}", g.id, s.id),
                        ));
                        break 'legs;
                    }
                }
            }
            if let Some(poly) = &plot
                && let Some(p) = pts.iter().find(|p| !inside(poly, [p[0], p[1]]))
            {
                out.push(Finding::new(
                    &SVC_PLOT,
                    &s.id,
                    &g.id,
                    format!(
                        "segment {} of {} leaves the plot at ({:.2}, {:.2})",
                        g.id, s.id, p[0], p[1]
                    ),
                ));
            }
        }
    }
    // Plumbing and drainage sizing and checks (w22).
    out.extend(crate::plumbing::analyse(b, &b.systems, pack).findings);
    out.extend(crate::drainage::analyse(b, &b.systems, pack).findings);
    // Electrical and fire alarm design checks (w22-electrical): E/W-ELE-*, E/W-FIR-*.
    if !b.circuits.is_empty() {
        out.extend(crate::electrical::analyze(b, pack).findings);
    }
    out.extend(crate::fire::report(b, pack).findings);
    // Clashes and sleeves (w23-svc-clash): E/W-CLS-*.
    out.extend(crate::clash::analyse(b, pack).findings());
    out
}

fn sq(x: f64) -> f64 {
    x * x
}
