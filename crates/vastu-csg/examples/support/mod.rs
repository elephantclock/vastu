use vastu_csg::Cutter;
use vastu_mesh::Mesh;

// Extrude a counter-clockwise convex XZ outline along +Y.
pub fn prism([l, r]: [f64; 2], y: [f64; 2], [b, t]: [f64; 2], rise: f64) -> Mesh {
    let mut outline = vec![(l, b), (r, b), (r, t)];
    if rise > 0. {
        outline.push(((l + r) / 2., t + rise));
    }
    outline.push((l, t));
    let n = outline.len() as u32;
    let mut m = Mesh::default();
    for depth in y {
        m.positions
            .extend(outline.iter().map(|&(x, z)| [x, depth, z]));
    }
    for i in 1..n - 1 {
        m.indices.extend([0, i, i + 1, n, n + i + 1, n + i]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.indices.extend([i, n + i, n + j, i, n + j, j]);
    }
    m
}

pub fn arcade() -> (Mesh, Vec<Cutter>) {
    let wall = prism([0., 60.], [0., 1.], [0., 5.], 0.);
    let cutters = (0..40)
        .map(|i| {
            let x = 0.25 + i as f64 * 1.5;
            Cutter {
                id: format!("arch_{i}"),
                mesh: prism([x, x + 1.], [-1., 2.], [0.5, 3.], 1.),
            }
        })
        .collect();
    (wall, cutters)
}
