//! Structural members as solids: `column/<id>`, `beam/<id>`, `footing/<id>`.
//! Positions come from the preliminary design (`vastu-structure`); members stop short of
//! slab tops and sit inside walls where the layout allows, so no faces coincide.
//! Columns and floor or roof beams are shown as built, plastered like the walls they sit
//! in (column nibs and beam downstands read as finished surfaces); footings and ground
//! beams below grade are bare concrete.
use super::{Output, Result, prism};
use vastu_bim::{self as bim, P2};

const CONCRETE: &str = "concrete";
const FINISHED: &str = "plaster";

fn rotate(p: P2, deg: f64) -> P2 {
    let (s, c) = vastu_math::sin_cos(deg.to_radians());
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

fn outline(at: P2, section: &bim::Section, deg: f64) -> Vec<P2> {
    let local: Vec<P2> = match *section {
        bim::Section::Rect { b, h } => vec![
            [-b / 2.0, -h / 2.0],
            [b / 2.0, -h / 2.0],
            [b / 2.0, h / 2.0],
            [-b / 2.0, h / 2.0],
        ],
        bim::Section::Circle { d } => (0..16)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 16.0;
                [d / 2.0 * vastu_math::cos(a), d / 2.0 * vastu_math::sin(a)]
            })
            .collect(),
    };
    local
        .into_iter()
        .map(|p| {
            let q = rotate(p, deg);
            [at[0] + q[0], at[1] + q[1]]
        })
        .collect()
}

pub(super) fn column(out: &mut Output, c: &bim::Column, id: &str) -> Result<()> {
    let mesh = prism(
        &outline(c.at, &c.section, c.rotation_deg),
        c.base,
        c.top,
        FINISHED,
    )?;
    out.add(id, mesh, vastu_mesh::Transform::IDENTITY)
}

/// Plan rectangle of width `w` along the segment `a`–`b`.
fn band(a: P2, b: P2, w: f64) -> Vec<P2> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    let n = [-dy / l * w / 2.0, dx / l * w / 2.0];
    vec![
        [a[0] - n[0], a[1] - n[1]],
        [b[0] - n[0], b[1] - n[1]],
        [b[0] + n[0], b[1] + n[1]],
        [a[0] + n[0], a[1] + n[1]],
    ]
}

pub(super) fn beam(out: &mut Output, m: &bim::Beam, id: &str) -> Result<()> {
    let material = if m.kind == bim::BeamKind::Ground {
        CONCRETE
    } else {
        FINISHED
    };
    let mesh = prism(&band(m.start, m.end, m.b), m.top - m.h, m.top, material)?;
    out.add(id, mesh, vastu_mesh::Transform::IDENTITY)
}

pub(super) fn footing(out: &mut Output, f: &bim::Footing, id: &str) -> Result<()> {
    let (z0, z1) = (f.bottom, f.bottom + f.thickness);
    let identity = vastu_mesh::Transform::IDENTITY;
    match &f.shape {
        bim::FootingShape::Isolated { l, w } | bim::FootingShape::Combined { l, w } => {
            let r = bim::Section::Rect { b: *l, h: *w };
            out.add(
                id,
                prism(&outline(f.at, &r, 0.0), z0, z1, CONCRETE)?,
                identity,
            )
        }
        bim::FootingShape::Strip { path, width } => {
            for (i, p) in path.windows(2).enumerate() {
                let part = format!("{id}_{}", i + 1);
                out.add(
                    &part,
                    prism(&band(p[0], p[1], *width), z0, z1, CONCRETE)?,
                    identity,
                )?;
            }
            Ok(())
        }
        bim::FootingShape::Raft { outline } => {
            let mut o = outline.clone();
            if bim::polygon_area(&o) < 0.0 {
                o.reverse();
            }
            out.add(id, prism(&o, z0, z1, CONCRETE)?, identity)
        }
    }
}
