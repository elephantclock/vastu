use super::*;
use vastu_mesh::Transform;

// Same orthographic side viewport for both LODs. Count each pixel only once.
fn coverage(mesh: &Mesh, scale: f64, axis: usize) -> f64 {
    let mut pixels = [[false; 128]; 128];
    for &[i, j, k] in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [i, j, k].map(|i| {
            let p = mesh.positions[i as usize];
            DVec2::new(p[axis] * scale + 64., p[2] * scale)
        });
        let min = a.min(b).min(c).as_uvec2();
        let max = a.max(b).max(c).as_uvec2();
        let side = |a: DVec2, b: DVec2, p| (b - a).perp_dot(p - a);
        let area = side(a, b, c);
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let p = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                let sides = [side(a, b, p), side(b, c, p), side(c, a, p)];
                if area != 0. && sides.iter().all(|s| s * area >= 0.) {
                    pixels[y as usize][x as usize] = true;
                }
            }
        }
    }
    pixels.into_iter().flatten().filter(|&p| p).count() as f64
}

#[test]
fn lod_invariants() {
    use Species::*;
    let material = impostor_material("crown.png".into());
    assert!(material.double_sided && material.alpha_cutoff == Some(0.5));
    for (species, budgets) in [
        (Cypress, [40000, 17000, 5000, 6]),
        (Broadleaf, [60000, 24000, 7200, 6]),
        (Palm, [6000, 2500, 800, 6]),
        (Shrub, [5000, 2100, 650, 6]),
    ] {
        for seed in [0, 1, 47, u64::MAX] {
            let lods = tree_mesh(species, seed, Lod::Detailed).lods;
            assert_eq!(lods, tree_mesh(species, seed, Lod::Detailed).lods);
            assert_eq!(lods.len(), 4);
            assert_eq!(lods[2..], tree_mesh(species, seed, Lod::Coarse).lods);
            for m in &lods[..3] {
                assert_eq!(m.triangle_slots.len(), m.triangle_count());
                assert_eq!(m.material_slots[0], "bark");
                assert!(m.triangle_slots.contains(&1));
            }
            for (m, budget) in lods.iter().zip(budgets) {
                assert!((1..=budget).contains(&m.triangle_count()));
                for &[a, b, c] in m.indices.as_chunks::<3>().0 {
                    let [a, b, c] = [a, b, c].map(|i| DVec3::from(m.positions[i as usize]));
                    assert!((b - a).cross(c - a).length() > 0.);
                }
            }
            assert_eq!(lods[3].material_slots, ["foliage_impostor"]);
            assert_eq!(lods[3].uvs.len(), 12);
            let ratio =
                |i: usize| lods[i].triangle_count() as f64 / lods[0].triangle_count() as f64;
            assert!((0.36..0.44).contains(&ratio(1)));
            assert!((0.10..0.15).contains(&ratio(2)));
            let scale = if matches!(species, Shrub) { 40. } else { 11. };
            for axis in 0..2 {
                let fill = coverage(&lods[2], scale, axis) / coverage(&lods[0], scale, axis);
                assert!((fill - 1.).abs() <= 0.15, "{species:?} {fill}");
            }
        }
    }
}

#[test]
fn path_and_terrain() {
    let path = [[0., 0.], [3., 0.], [3., 5.]];
    let row = along_path(&path, 2., 1., true, 0., [0.8, 1.2], 42).unwrap();
    assert_eq!(row.len(), 10);
    let grounded = on_terrain(row.clone(), |x, y| x + y).unwrap();
    for (i, t) in grounded.iter().enumerate() {
        let [x, y] = [[0., 0.], [2., 0.], [3., 1.], [3., 3.], [3., 5.]][i / 2];
        let side = if i % 2 == 0 { 1. } else { -1. };
        let (x, y) = if i < 4 { (x, y + side) } else { (x - side, y) };
        assert_eq!(t.cols[3], [x, y, x + y, 1.]);
        assert!((0.8..=1.2).contains(&t.cols[2][2]));
    }
    assert!(on_terrain(row, |_, _| f64::NAN).is_err());
}

const GARDEN: [[f64; 2]; 6] = [[0., 0.], [8., 0.], [8., 3.], [3., 3.], [3., 8.], [0., 8.]];

#[test]
fn poisson_spacing_and_containment() {
    let xy = |t: &Transform| DVec2::new(t.cols[3][0], t.cols[3][1]);
    for seed in 0..5 {
        let row = poisson_in_polygon(&GARDEN, 0.8, seed).unwrap();
        assert_eq!(row, poisson_in_polygon(&GARDEN, 0.8, seed).unwrap());
        assert!(row.len() > 30);
        for (i, p) in row.iter().map(xy).enumerate() {
            assert!(p.min_element() >= 0. && p.max_element() <= 8. && p.min_element() <= 3.);
            assert!(row[..i].iter().all(|q| xy(q).distance(p) >= 0.8));
        }
    }
}

#[test]
fn grid_and_exclusions() {
    let grid = grid_in_polygon(&GARDEN, 1.).unwrap();
    assert_eq!(grid.len(), 56);
    let cut = vec![[0., 0.], [3., 0.], [3., 3.], [0., 3.]];
    assert_eq!(exclude(grid, &[cut]).unwrap().len(), 40);
    let square = [[0., 0.], [0.3, 0.], [0.3, 0.3], [0., 0.3]];
    assert_eq!(grid_in_polygon(&square, 0.1).unwrap().len(), 16);
}

#[test]
fn invalid_layouts() {
    let path = &GARDEN[..2];
    assert!(along_path(path, 1., 0., true, 0., [1.; 2], 0).is_err());
    assert!(along_path(path, 1., 0., false, 0., [2., 1.], 0).is_err());
    assert!(along_path(path, 1., 0., false, -1., [1.; 2], 0).is_err());
    assert!(grid_in_polygon(&[[0., 1.], [1., 0.], [1., 1.]], 2.).is_err());
    assert!(grid_in_polygon(&GARDEN, 0.).is_err());
    assert!(poisson_in_polygon(&[[0., 0.], [2., 2.], [2., 0.], [0., 2.]], 1., 42).is_err());
    assert!(along_path(&[[0.; 2]; 2], 1., 0., false, 0., [1.; 2], 0).is_err());
}

#[test]
fn smooth_normals_and_render_precision() {
    for species in [
        Species::Cypress,
        Species::Broadleaf,
        Species::Palm,
        Species::Shrub,
    ] {
        for seed in [0, 1, 47, u64::MAX] {
            let lods = tree_mesh(species, seed, Lod::Detailed).lods;
            assert_eq!(lods[1..], tree_mesh(species, seed, Lod::Medium).lods);
            assert_eq!(lods[3..], tree_mesh(species, seed, Lod::Impostor).lods);
            for mesh in lods {
                assert_eq!(mesh.normals.len(), mesh.vertex_count());
                for &n in &mesh.normals {
                    assert!((glam::Vec3::from(n).length() - 1.).abs() < 1e-6);
                }
                for tri in mesh.indices.as_chunks::<3>().0 {
                    let [a, b, c] = tri.map(|i| DVec3::from(mesh.positions[i as usize]).as_vec3());
                    assert!((b - a).cross(c - a).try_normalize().is_some());
                }
                if matches!(species, Species::Broadleaf) {
                    assert!((10.0..=14.0).contains(&mesh.bounds().size()[2]));
                }
            }
        }
    }
}

// Intersect triangle edges with the horizontal plane, including clumps.
// Measuring nearby vertices instead would miss the silhouette between rings.
fn section_width(mesh: &Mesh, z: f64, direction: DVec2) -> f64 {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| DVec3::from(mesh.positions[i as usize]));
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if (p.z > z) != (q.z > z) {
                let hit = p.lerp(q, (z - p.z) / (q.z - p.z));
                let x = direction.dot(hit.truncate());
                min = min.min(x);
                max = max.max(x);
            }
        }
    }
    max - min
}

#[test]
fn cypress_silhouette_follows_flame() {
    for seed in [0, 47, u64::MAX] {
        let lods = tree_mesh(Species::Cypress, seed, Lod::Detailed).lods;
        for mesh in &lods[..3] {
            for (position, normal) in mesh.positions.iter().zip(&mesh.normals) {
                let radial = DVec3::from(*position).truncate();
                // Exclude the cap centres and the tip on the tree axis.
                if let Some(dir) = radial.try_normalize() {
                    let n = glam::Vec3::from(*normal).as_dvec3();
                    assert!(dir.dot(n.truncate()) > 0.7, "{position:?}: {normal:?}");
                }
            }
            for t in [0.1_f64, 0.3, 0.5, 0.7, 0.9] {
                let diameter = 3.5 * (PI * (0.12 + 0.88 * t)).sin().powf(0.8) * (1. - t).powf(0.35);
                for dir in [DVec2::X, DVec2::Y, DVec2::from_angle(0.7)] {
                    let width = section_width(mesh, 0.5 + 10. * t, dir);
                    assert!(
                        (width / diameter - 1.).abs() <= 0.1,
                        "{seed} {t}: {width} vs {diameter}"
                    );
                }
            }
        }
    }
}
