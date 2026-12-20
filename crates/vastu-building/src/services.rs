//! Service runs as solids, merged for rendering: one mesh per system per level, with node ids
//! `pipe/<system>/<level>`, `duct/<system>/<level>` and `cable/<system>/<level>` (cables of
//! the sub-main, data and fire alarm networks). Final circuits (w23-svc-clash) are drawn as
//! one merged mesh per level, `cable/circuits/<level>`: the retraced stretches of a cable
//! walk are drawn once, so a level adds one draw call however many circuits it holds. Each straight leg of a segment is a closed square or rectangular prism of
//! the segment's size (or a practice default), extended at both ends so bends close up. A
//! leg belongs to the highest level at or below its mid-height. Preliminary: requires MEP
//! engineer design and stamp.
use super::{Output, Result};
use std::collections::BTreeMap;
use vastu_bim::{Building, P3, SegmentSize, SystemKind};
use vastu_mesh::{Mesh, Transform};

/// Node prefix, material and default section (width, height) of a system kind, metres.
fn style(kind: SystemKind) -> (&'static str, &'static str, [f64; 2]) {
    use SystemKind::*;
    match kind {
        ColdWater => ("pipe", "svc_cold_water", [0.032; 2]),
        HotWater => ("pipe", "svc_hot_water", [0.032; 2]),
        Drainage => ("pipe", "svc_drainage", [0.11; 2]),
        Vent => ("pipe", "svc_vent", [0.075; 2]),
        Rainwater => ("pipe", "svc_rainwater", [0.11; 2]),
        Condensate => ("pipe", "svc_condensate", [0.032; 2]),
        Refrigerant => ("pipe", "svc_refrigerant", [0.04; 2]),
        HvacSupply | HvacReturn => ("duct", "svc_duct", [0.3, 0.2]),
        Power | Lighting => ("cable", "svc_power", [0.03; 2]),
        Data => ("cable", "svc_data", [0.02; 2]),
        FireAlarm => ("cable", "svc_fire_alarm", [0.02; 2]),
    }
}

fn section(size: &Option<SegmentSize>, default: [f64; 2]) -> [f64; 2] {
    match size {
        Some(SegmentSize::Pipe { nominal_mm }) => [nominal_mm / 1000.0; 2],
        Some(SegmentSize::RoundDuct { diameter_mm }) => [diameter_mm / 1000.0; 2],
        Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) => [width_mm / 1000.0, height_mm / 1000.0],
        _ => default,
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: P3) -> P3 {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}
fn along(p: P3, d: P3, s: f64) -> P3 {
    [p[0] + d[0] * s, p[1] + d[1] * s, p[2] + d[2] * s]
}

/// Append a closed prism from `a` to `b` with section `w` x `h`, ends extended by `ext`.
fn prism(m: &mut Mesh, a: P3, b: P3, [w, h]: [f64; 2], ext: f64) {
    let d = sub(b, a);
    if dot(d, d) < 1e-12 {
        return;
    }
    let d = unit(d);
    let up = if d[2].abs() > 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let s = unit(cross(d, up));
    let u = cross(s, d);
    let base = m.positions.len() as u32;
    for (end, t) in [(a, -ext), (b, ext)] {
        let c = along(end, d, t);
        for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            m.positions
                .push(along(along(c, s, i * w / 2.0), u, j * h / 2.0));
        }
    }
    // Quads (0..3 at a, 4..7 at b), wound outward for a right-handed (s, u, d) frame.
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let mut tris = Vec::new();
    for q in quads {
        tris.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    }
    // Keep the volume positive whatever the frame's handedness.
    let p = |i: u32| m.positions[(base + i) as usize];
    let volume: f64 = tris
        .chunks(3)
        .map(|t| dot(p(t[0]), cross(p(t[1]), p(t[2]))))
        .sum();
    if volume < 0.0 {
        for t in tris.chunks_mut(3) {
            t.swap(1, 2);
        }
    }
    m.indices.extend(tris.into_iter().map(|i| base + i));
}

pub(super) fn services(out: &mut Output, b: &Building) -> Result<()> {
    let mut levels: Vec<_> = b.levels.iter().collect();
    levels.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
    let Some(lowest) = levels.first() else {
        return Ok(());
    };
    let level_at = |z: f64| {
        levels
            .iter()
            .rev()
            .find(|l| l.elevation <= z + 0.01)
            .unwrap_or(lowest)
            .id
            .as_str()
    };
    let mut meshes: BTreeMap<String, Mesh> = BTreeMap::new();
    for s in &b.systems {
        let (prefix, material, default) = style(s.kind);
        let at = |id: &str| s.nodes.iter().find(|n| n.id == id).map(|n| n.position);
        for g in &s.segments {
            let (Some(from), Some(to)) = (at(&g.from), at(&g.to)) else {
                continue;
            };
            let size = section(&g.size, default);
            let mut pts = vec![from];
            pts.extend(g.route.iter().copied());
            pts.push(to);
            for w in pts.windows(2) {
                let key = format!("{prefix}/{}/{}", s.id, level_at((w[0][2] + w[1][2]) / 2.0));
                let m = meshes.entry(key).or_insert_with(|| Mesh {
                    material_slots: vec![material.into()],
                    ..Default::default()
                });
                // Slightly different sections per leg keep coincident corners of meeting
                // legs apart, so every merged mesh stays a set of closed shells.
                // (HVAC task: parallel line sets of one outdoor unit run on top of each other, so
                // the factor is spread by the golden ratio and never repeats.)
                let n = (m.positions.len() / 8) as f64;
                let k = 1.0 + 0.02 * (n * 0.618_033_988_749_895).fract();
                let size = [size[0] * k, size[1] * k];
                prism(m, w[0], w[1], size, 0.45 * size[0].max(size[1]));
            }
        }
    }
    // Final circuits (w23-svc-clash): one merged mesh per level, each unique leg once.
    let mut seen: std::collections::BTreeSet<[i64; 6]> = Default::default();
    for c in &b.circuits {
        let size = match &c.cable {
            Some(SegmentSize::Cable { csa_mm2, .. }) if *csa_mm2 > 16.0 => 0.04,
            _ => 0.025,
        };
        for w in c.route.windows(2) {
            let q = |p: P3| [0, 1, 2].map(|k| (p[k] * 1000.0).round() as i64);
            let (a, e) = (q(w[0]), q(w[1]));
            let key = if a <= e {
                [a[0], a[1], a[2], e[0], e[1], e[2]]
            } else {
                [e[0], e[1], e[2], a[0], a[1], a[2]]
            };
            if !seen.insert(key) {
                continue;
            }
            let key = format!("cable/circuits/{}", level_at((w[0][2] + w[1][2]) / 2.0));
            let m = meshes.entry(key).or_insert_with(|| Mesh {
                material_slots: vec!["svc_circuit".into()],
                ..Default::default()
            });
            // Hundreds of legs share one mesh: a whole-number step per leg keeps the corners of
            // legs that meet more than 1 micron apart (the verifier welds at that distance).
            let n = (m.positions.len() / 8) as u32;
            let k = 1.0 + 0.0001 * f64::from(n);
            prism(m, w[0], w[1], [size * k; 2], 0.45 * size * k);
        }
    }
    for (id, mesh) in meshes {
        if !mesh.indices.is_empty() {
            out.add(&id, mesh, Transform::IDENTITY)?;
        }
    }
    Ok(())
}
