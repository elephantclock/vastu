use std::collections::BTreeSet;

use glam::DVec3;
use vastu_mesh::{Aabb, Transform};

use super::*;

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

fn solid(id: &str, mesh: &Mesh) {
    assert!(is_watertight(mesh), "open mesh at {id}");
    assert!(signed_volume(mesh) > 0., "inverted mesh at {id}");
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| DVec3::from(mesh.positions[i as usize]));
        let n = (b - a).cross(c - a);
        assert!(n.length() > 0., "degenerate triangle at {id}");
        for &i in tri {
            if let Some(normal) = mesh.normals.get(i as usize) {
                assert!(
                    n.dot(DVec3::from(normal.map(f64::from))) > 0.,
                    "normal at {id}"
                );
            }
        }
    }
}

fn check(built: &Built) -> Aabb {
    let mut ids = BTreeSet::new();
    let mut bounds = Aabb::EMPTY;
    for p in &built.parts {
        assert!(ids.insert(&p.id), "duplicate {}", p.id);
        solid(&p.id, &p.mesh);
        assert_eq!(p.mesh.vertex_count(), p.mesh.normals.len());
        assert_eq!(p.mesh.vertex_count(), p.mesh.uvs.len());
        let slot = if p.id.ends_with("/finial") {
            "gold"
        } else {
            "marble"
        };
        assert_eq!(p.mesh.material_slots, [slot]);
        bounds = bounds.union(&p.mesh.bounds());
    }
    for cutter in &built.cutters {
        assert!(ids.insert(&cutter.id), "duplicate {}", cutter.id);
        solid(&cutter.id, &cutter.mesh);
        assert!(
            built
                .parts
                .iter()
                .any(|p| p.id == cutter.target_part && p.cut)
        );
    }
    bounds
}

fn plinth() -> BoxParams {
    BoxParams {
        id: "plinth".into(),
        material: "marble".into(),
        size: [95.5, 95.5, 7.],
        position: [0.; 3],
        rotation_z: 0.,
    }
}

fn arches() -> OpeningSpec {
    OpeningSpec {
        id: "arches".into(),
        kind: OpeningKind::PointedArch,
        face: FaceSel::All,
        width: 2.6,
        z0: 1.6,
        spring: 4.4,
        depth: [-1., 0.45],
        array: Some(OpeningArray {
            count: 21,
            spacing: 4.2,
        }),
        offsets: vec![],
        levels: vec![],
        frame_steps: vec![],
        hood: None,
    }
}

fn hall() -> OctagonHallParams {
    OctagonHallParams {
        id: "mausoleum".into(),
        material: "marble".into(),
        half_width: 28.5,
        chamfer: 12.,
        z0: 7.,
        height: 26.,
        pishtaq: Some(PishtaqParams {
            faces: FaceSel::Cardinal,
            width: 24.,
            height: 31.5,
            projection: 0.6,
        }),
    }
}

fn iwan() -> OpeningSpec {
    OpeningSpec {
        id: "iwan".into(),
        face: FaceSel::Cardinal,
        width: 16.,
        z0: 8.,
        spring: 22.,
        depth: [-2., 5.],
        array: None,
        frame_steps: vec![
            FrameStep {
                width: 17.4,
                depth: 0.25,
            },
            FrameStep {
                width: 16.7,
                depth: 0.48,
            },
        ],
        hood: Some(Hood {
            radius: Some(6.6),
            center_depth: Some(3.),
        }),
        ..arches()
    }
}

fn chhatri() -> KioskParams {
    KioskParams {
        id: "chhatri".into(),
        material: "marble".into(),
        position: [3., -1., 7.],
        columns: 8,
        radius: 3.7,
        height: 4.4,
        dome: Profile::Onion,
        dome_height: 6.3,
        finial: true,
    }
}

fn minaret() -> TowerParams {
    TowerParams {
        id: "minaret_ne".into(),
        material: "marble".into(),
        position: [43., 43., 7.],
        base_radius: 3.1,
        top_radius: 2.35,
        height: 32.,
        balconies: vec![16., 27., 39.],
        segments: 48,
        cap: None,
    }
}

#[test]
fn plinth_has_four_rotated_rows_crossing_the_faces() -> Result<()> {
    let p = plinth();
    let spec = arches();
    let mut built = build_box_structure(&p)?;
    built.cutters = openings(&p, &spec)?;
    assert_eq!(check(&built).size(), p.size);
    assert_eq!(built.cutters.len(), 84);
    let apex = spec.spring + spec.width * 3_f64.sqrt() / 2.;
    for (i, row) in built.cutters.as_chunks::<21>().0.iter().enumerate() {
        let rotate = Transform::rotation_z_deg(i as f64 * 90.);
        let axis = (i + 1) % 2;
        let plane = [-47.75, 47.75, 47.75, -47.75][i];
        for (j, cutter) in row.iter().enumerate() {
            let b = cutter.mesh.bounds();
            assert!(b.min[axis] < plane && b.max[axis] > plane);
            assert!(cutter.applies_to(&built.parts[0]));
            near(b.min[2], spec.z0);
            near(b.max[2], apex);
            let south = &built.cutters[j].mesh;
            near(south.bounds().min[0], (j as f64 - 10.) * 4.2 - 1.3);
            near(south.bounds().min[1], -48.75);
            near(south.bounds().max[1], -47.3);
            assert_eq!(south.indices, cutter.mesh.indices);
            for (&a, &b) in south.positions.iter().zip(&cutter.mesh.positions) {
                assert!(DVec3::from(rotate.apply_point(a)).distance(b.into()) < 1e-9);
            }
        }
    }
    Ok(())
}

#[test]
fn hall_footprint_and_projection() -> Result<()> {
    let p = hall();
    let built = build_octagon_hall(&p)?;
    let bounds = check(&built);
    assert_eq!(built.parts.len(), 5);
    for axis in 0..2 {
        near(bounds.max[axis], 29.1);
        near(bounds.min[axis], -29.1);
    }
    near(bounds.max[2], 38.5);
    let body = &built.parts[0].mesh;
    assert_eq!(body.bounds().size(), [57., 57., 26.]);
    let a = [28.5, 16.5, 7.];
    let b = [16.5, 28.5, 7.];
    assert!(body.indices.as_chunks::<3>().0.iter().any(|tri| {
        let corners = tri.map(|i| body.positions[i as usize]);
        corners.contains(&a) && corners.contains(&b)
    }));
    near(DVec3::from(a).distance(b.into()), 12. * 2_f64.sqrt());
    near(signed_volume(body), (57. * 57. - 2. * 12. * 12.) * 26.);
    for portal in &built.parts[1..] {
        near(signed_volume(&portal.mesh), 24. * 31.5 * 0.6);
    }
    Ok(())
}

#[test]
fn iwans_share_portal_and_body_but_reveals_only_cut_portal() -> Result<()> {
    let p = hall();
    let mut built = build_octagon_hall(&p)?;
    built.cutters = openings(&p, &iwan())?;
    check(&built);
    assert_eq!(built.cutters.len(), 16);
    for (i, face) in ["south", "east", "north", "west"].iter().enumerate() {
        let cuts = &built.cutters[i * 4..i * 4 + 4];
        for (cut, tail) in cuts.iter().zip(["", "/step1", "/step2", "/hood"]) {
            assert_eq!(cut.id, format!("mausoleum/openings/iwan/{face}{tail}"));
            assert_eq!(cut.target_part, "mausoleum");
            assert!(cut.applies_to(&built.parts[i + 1]));
        }
        let hood = &cuts[3].mesh;
        assert!(hood.positions.iter().all(|p| p[2] >= 22. - 0.001));
        near(hood.bounds().min[2], 22.);
        near(hood.bounds().max[2], 28.6);
        let expected = 2. * std::f64::consts::PI * 6.6_f64.powi(3) / 3.;
        assert!((signed_volume(hood) / expected - 1.).abs() < 0.005);
        assert!(cuts[0].applies_to(&built.parts[0]));
        assert!(!cuts[1].applies_to(&built.parts[0]));
        assert!(!cuts[2].applies_to(&built.parts[0]));
        assert!(cuts[3].applies_to(&built.parts[0]));
    }
    let south = &built.cutters[..4];
    for (cut, (width, end)) in south.iter().zip([(16., 5.), (17.4, 0.25), (16.7, 0.48)]) {
        let b = cut.mesh.bounds();
        near(b.min[2], 8.);
        near(b.size()[0], width);
        near(b.min[1], -31.1);
        near(b.max[1], -29.1 + end);
    }
    near(south[3].mesh.bounds().min[1], -29.1 + 3. - 6.6);
    Ok(())
}

#[test]
fn offsets_levels_and_default_hood_follow_the_unprojected_face() -> Result<()> {
    let p = hall();
    let spec = OpeningSpec {
        kind: OpeningKind::RoundArch,
        id: "side_alcoves".into(),
        face: FaceSel::Cardinal,
        offsets: vec![-14.3, 14.3],
        levels: vec![0., 11.],
        width: 3.6,
        z0: 9.,
        spring: 17.,
        depth: [-1., 2.2],
        hood: Some(Hood::default()),
        array: None,
        ..arches()
    };
    let mut built = build_octagon_hall(&p)?;
    built.cutters = openings(&p, &spec)?;
    check(&built);
    assert_eq!(built.cutters.len(), 32);
    for (i, pair) in built.cutters[..8].as_chunks::<2>().0.iter().enumerate() {
        let dz = spec.levels[i / 2];
        let x = spec.offsets[i % 2];
        let b = pair[0].mesh.bounds();
        near(b.min[0], x - 1.8);
        near(b.min[1], -29.5);
        near(b.min[2], 9. + dz);
        near(b.max[2], 18.8 + dz);
        let hood = pair[1].mesh.bounds();
        near(hood.min[0], x - 1.8);
        near(hood.min[1], -28.5 + 1.1 - 1.8);
        near(hood.min[2], 17. + dz);
    }
    Ok(())
}

#[test]
fn all_chamfers_and_world_angle_selection() -> Result<()> {
    let mut p = hall();
    p.pishtaq.as_mut().unwrap().faces = FaceSel::All;
    let mut built = build_octagon_hall(&p)?;
    assert_eq!(built.parts.len(), 9);
    let mut spec = OpeningSpec {
        kind: OpeningKind::Rect,
        array: None,
        z0: 9.,
        spring: 14.,
        ..arches()
    };
    built.cutters = openings(&p, &spec)?;
    assert_eq!(built.cutters.len(), 8);
    check(&built);
    spec.face = FaceSel::Named(Face::Ne);
    let ne = openings(&p, &spec)?;
    spec.face = FaceSel::Angle(45.);
    assert_eq!(ne, openings(&p, &spec)?);
    assert_eq!(ne[0].id, "mausoleum/openings/arches/ne");
    let distances = ne[0]
        .mesh
        .positions
        .iter()
        .map(|[x, y, _]| (x + y - 45.) / 2_f64.sqrt());
    for distance in distances {
        assert!((distance - 1.6).abs() < 1e-9 || (distance - 0.15).abs() < 1e-9);
    }
    let mut block = plinth();
    block.position = [3., 9., 8.];
    block.rotation_z = 31.;
    spec.face = FaceSel::Angle(31.);
    let east = openings(&block, &spec)?;
    assert_eq!(east[0].id, "plinth/openings/arches/east");
    near(east[0].mesh.bounds().max[2], 14.);
    near(signed_volume(&east[0].mesh), 2.6 * 5. * 1.45);
    assert!(east[0].applies_to(&build_box_structure(&block)?.parts[0]));
    Ok(())
}

#[test]
fn taper_balcony_stations_and_cap_heights() -> Result<()> {
    let mut p = minaret();
    let tower = build_tower(&p)?;
    near(check(&tower).max[2], 39.);
    assert_eq!(tower.parts.len(), 7);
    for (i, pair) in tower.parts[1..].as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(pair[0].id, format!("minaret_ne/balcony/{}", i + 1));
        let top = p.balconies[i];
        let radius = 3.1 + (2.35 - 3.1) * (top - 7.) / 32. + 0.9;
        let slab = pair[0].mesh.bounds();
        near(slab.max[0] - 43., radius);
        near(slab.size()[2], 0.35);
        near(slab.max[2], top - 0.75);
        let parapet = &pair[1].mesh;
        near(parapet.bounds().min[2], slab.max[2]);
        near(parapet.bounds().max[2], top);
        for &[x, y, _] in &parapet.positions {
            let r = (x - 43.).hypot(y - 43.);
            assert!((r - radius).abs() < 1e-9 || (r - radius + 0.12).abs() < 1e-9);
        }
    }
    p.cap = Some(chhatri());
    let capped = build_tower(&p)?;
    let b = check(&capped);
    near(b.max[2], 39. + 4.4 + 6.3 * 1.2);
    let base = &capped.parts[7];
    assert_eq!(base.id, "minaret_ne/cap/base");
    near(base.mesh.bounds().min[2], 39.);
    near(base.mesh.bounds().max[0], 43. + 3.7 * 1.12);
    Ok(())
}

#[test]
fn onion_and_gold_finial() -> Result<()> {
    let mut p = chhatri();
    let built = build_kiosk(&p)?;
    assert_eq!(built.parts.len(), p.columns + 4);
    let top = 7. + 4.4 + 6.3;
    near(check(&built).max[2], top + 6.3 * 0.2);
    for column in &built.parts[1..=p.columns] {
        let b = column.mesh.bounds();
        let x = (b.min[0] + b.max[0]) / 2. - 3.;
        let y = (b.min[1] + b.max[1]) / 2. + 1.;
        near(x.hypot(y), p.radius);
    }
    let dome = &built.parts[p.columns + 2];
    assert_eq!(dome.id, "chhatri/dome");
    near(dome.mesh.bounds().min[2], 11.4);
    near(dome.mesh.bounds().max[2], top);
    let finial = built.parts.last().unwrap();
    near(finial.mesh.bounds().min[2], top);
    assert_eq!(finial.mesh.material_slots, ["gold"]);
    p.finial = false;
    p.dome = Profile::KioskDome;
    near(check(&build_kiosk(&p)?).max[2], top);
    Ok(())
}

#[test]
fn mirror_minarets_across_both_axes() -> Result<()> {
    let ne = build_tower(&minaret())?;
    let towers = mirror(&ne, ["x", "y"])?;
    assert_eq!(towers, mirror(&ne, ["y", "x"])?);
    check(&towers);
    let mut centres = vec![];
    for (i, tower) in towers.parts.chunks_exact(ne.parts.len()).enumerate() {
        let shaft = &tower[0];
        assert_eq!(
            shaft.id,
            format!("minaret_ne{}", ["", "_mx", "_my", "_mxy"][i])
        );
        let b = shaft.mesh.bounds();
        let centre = (DVec3::from(b.min) + DVec3::from(b.max)) / 2.;
        near(centre.x, if i & 1 == 0 { 43. } else { -43. });
        near(centre.y, if i & 2 == 0 { 43. } else { -43. });
        centres.push(centre);
    }
    assert_eq!(centres.len(), 4);
    assert!((centres[0].distance(centres[3]) - 121.622).abs() < 1e-3);
    Ok(())
}

#[test]
fn modifiers_transform_and_retarget_each_cutter() -> Result<()> {
    let p = BoxParams {
        position: [10., 0., 0.],
        size: [4., 4., 7.],
        ..plinth()
    };
    let spec = OpeningSpec {
        kind: OpeningKind::Rect,
        face: FaceSel::Named(Face::South),
        array: None,
        ..arches()
    };
    let mut original = build_box_structure(&p)?;
    original.cutters = openings(&p, &spec)?;
    let mirrored = mirror(&original, ["x"])?;
    let row = array(&original, 3, ArrayStep::Spacing([3., 6., 9.]))?;
    let radial = array(&original, 4, ArrayStep::Angle(90.))?;
    for built in [&mirrored, &row, &radial] {
        check(built);
        assert_eq!(built.cutters.len(), built.parts.len());
        for (p, c) in built.parts.iter().zip(&built.cutters) {
            assert!(c.applies_to(p));
            assert_eq!(c.id, format!("{}/openings/arches/south", p.id));
            assert_eq!(c.target_part, p.id);
        }
        assert!(!built.cutters[1].applies_to(&original.parts[0]));
    }
    assert_eq!(row.parts[2].mesh.bounds().min, [14., 10., 18.]);
    near(radial.parts[1].mesh.bounds().max[1], 12.);
    near(radial.cutters[1].mesh.bounds().max[0], 3.);
    near(mirrored.parts[1].mesh.bounds().min[0], -12.);
    Ok(())
}

#[test]
fn mitered_wall_and_crenellation() -> Result<()> {
    let mut p = WallParams {
        id: "rampart".into(),
        material: "marble".into(),
        path: vec![[0., 0.], [10., 0.], [10., 6.]],
        height: 4.,
        thickness: 2.,
        crenellation: Some(Crenellation {
            merlon_width: 1.,
            gap: 1.,
            height: 0.75,
        }),
    };
    let wall = build_wall(&p)?;
    let bounds = check(&wall);
    assert_eq!(bounds.min, [0., -1., 0.]);
    assert_eq!(bounds.max, [11., 6., 4.75]);
    assert_eq!(wall.parts.len(), 1 + 5 + 3);
    let body = &wall.parts[0].mesh;
    near(signed_volume(body), 16. * 2. * 4.);
    assert!(body.positions.contains(&[9., 1., 0.]));
    assert!(body.positions.contains(&[11., -1., 4.]));
    for merlon in &wall.parts[1..] {
        near(merlon.mesh.bounds().min[2], 4.);
        near(signed_volume(&merlon.mesh), 1.5);
    }
    p.crenellation = None;
    p.path.extend([[0., 6.], [0., 0.]]);
    for _ in 0..2 {
        let circuit = build_wall(&p)?;
        check(&circuit);
        near(
            signed_volume(&circuit.parts[0].mesh),
            (12. * 8. - 8. * 4.) * 4.,
        );
        p.path.reverse();
    }
    Ok(())
}

#[test]
fn concave_prism_and_stair_volume_under_rotation() -> Result<()> {
    let mut p = PrismParams {
        id: "elbow".into(),
        material: "marble".into(),
        outline: vec![[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 3.], [0., 3.]],
        depth: 5.,
        position: [-2., 5., 3.],
        rotation: 0.,
    };
    for n in 1..=20 {
        p.rotation = n as f64 * 17.;
        let prism = build_prism_structure(&p)?;
        near(check(&prism).min[2], 3.);
        near(signed_volume(&prism.parts[0].mesh), 30.);
        let stairs = build_stairs(&StairsParams {
            id: "stairs".into(),
            material: p.material.clone(),
            position: p.position,
            width: 2.4,
            rise: 0.18,
            run: 0.35,
            count: n,
            rotation: p.rotation,
        })?;
        let b = check(&stairs);
        near(b.min[2], 3.);
        near(b.max[2], 3. + 0.18 * n as f64);
        near(
            signed_volume(&stairs.parts[0].mesh),
            2.4 * 0.18 * 0.35 * (n * (n + 1) / 2) as f64,
        );
    }
    Ok(())
}

#[test]
fn miter_area_is_independent_of_turn_angle_and_direction() -> Result<()> {
    for degrees in (-135..=135).step_by(15) {
        let (s, c) = (degrees as f64).to_radians().sin_cos();
        let p = WallParams {
            id: "wall".into(),
            material: "marble".into(),
            path: vec![[-10., 0.], [0., 0.], [10. * c, 10. * s]],
            thickness: 0.6,
            height: 2.7,
            crenellation: None,
        };
        let wall = build_wall(&p)?;
        check(&wall);
        near(signed_volume(&wall.parts[0].mesh), 20. * 0.6 * 2.7);
    }
    Ok(())
}

#[test]
fn invalid_structure_inputs_and_degenerate_solids_are_located() {
    let mut block = plinth();
    block.size[2] = -1.;
    let error = build_box_structure(&block).unwrap_err();
    assert!(matches!(error, ArchError::Geometry { .. }));
    let diagnostic = error.to_string();
    assert!(diagnostic.contains("plinth"));
    assert!(diagnostic.contains("E-GEOM-004"));
    assert!(diagnostic.contains("height") || diagnostic.contains("depth"));

    let crossing = PrismParams {
        id: "bow".into(),
        material: "marble".into(),
        outline: vec![[0., 0.], [4., 4.], [4., 0.], [0., 4.]],
        depth: 1.,
        position: [0.; 3],
        rotation: 0.,
    };
    assert!(matches!(
        build_prism_structure(&crossing),
        Err(ArchError::Geometry {
            source: GeomError::SelfIntersectingOutline,
            ..
        })
    ));
    let mut octagon = hall();
    octagon.chamfer = octagon.half_width;
    assert!(build_octagon_hall(&octagon).is_err());
    octagon = hall();
    octagon.pishtaq.as_mut().unwrap().projection = 0.;
    assert!(
        build_octagon_hall(&octagon)
            .unwrap_err()
            .to_string()
            .contains("mausoleum/pishtaq")
    );
    let mut kiosk = chhatri();
    kiosk.columns = 2;
    assert!(build_kiosk(&kiosk).is_err());
    let mut tower = minaret();
    tower.balconies = vec![40.];
    assert!(
        build_tower(&tower)
            .unwrap_err()
            .to_string()
            .contains("minaret_ne/balcony/1")
    );
    tower.balconies = vec![12., 12.5];
    assert!(build_tower(&tower).is_err());
    tower.segments = usize::MAX;
    assert!(build_tower(&tower).is_err());
    assert!(
        build_stairs(&StairsParams {
            id: "steps".into(),
            material: "marble".into(),
            position: [0.; 3],
            width: 2.,
            rise: 0.2,
            run: 0.3,
            count: 0,
            rotation: 0.,
        })
        .is_err()
    );
    assert!(
        build_box_structure(&BoxParams {
            material: String::new(),
            ..plinth()
        })
        .is_err()
    );
    assert!(
        build_box_structure(&BoxParams {
            id: "a/b".into(),
            ..plinth()
        })
        .is_err()
    );
}

#[test]
fn invalid_wall_paths_and_unusable_battlements() {
    for path in [
        vec![],
        vec![[0., 0.], [1., 0.], [1., 0.]],
        vec![[0., 0.], [1., 0.], [0.5, 0.]],
        vec![[0., 0.], [0.1, 0.], [0.1, 4.]],
        vec![[0., 0.], [4., 4.], [0., 4.], [4., 0.]],
    ] {
        let wall = WallParams {
            id: "wall".into(),
            material: "marble".into(),
            path,
            height: 2.,
            thickness: 1.,
            crenellation: None,
        };
        assert!(build_wall(&wall).is_err());
    }
    let wall = WallParams {
        id: "wall".into(),
        material: "marble".into(),
        path: vec![[0., 0.], [4., 0.]],
        height: 2.,
        thickness: 1.,
        crenellation: Some(Crenellation {
            merlon_width: 5.,
            gap: 0.5,
            height: 0.25,
        }),
    };
    assert!(build_wall(&wall).is_err());
}

#[test]
fn invalid_openings_have_actionable_errors() {
    let mut malformed_step = iwan();
    malformed_step.frame_steps[1].depth = 0.1;
    let error = openings(&hall(), &malformed_step).unwrap_err();
    assert!(matches!(error, ArchError::Invalid { .. }));
    let diagnostic = error.to_string();
    assert!(diagnostic.contains("E-GEOM-101"));
    assert!(diagnostic.contains("mausoleum/openings/iwan/step2"));
    assert!(diagnostic.contains("increase its depth"));
    for spec in [
        OpeningSpec {
            face: FaceSel::Named(Face::Nw),
            ..arches()
        },
        OpeningSpec {
            face: FaceSel::Angle(20.),
            ..arches()
        },
        OpeningSpec {
            z0: 10.,
            ..arches()
        },
        OpeningSpec {
            depth: [2., 2.],
            ..arches()
        },
        OpeningSpec {
            offsets: vec![f64::NAN],
            ..arches()
        },
        OpeningSpec {
            levels: vec![f64::INFINITY],
            ..arches()
        },
        OpeningSpec {
            hood: Some(Hood {
                radius: Some(-1.),
                center_depth: None,
            }),
            ..arches()
        },
        OpeningSpec {
            array: Some(OpeningArray {
                count: usize::MAX,
                spacing: 1.,
            }),
            ..arches()
        },
        OpeningSpec {
            array: Some(OpeningArray {
                count: 2,
                spacing: 0.,
            }),
            ..arches()
        },
    ] {
        assert!(openings(&plinth(), &spec).is_err());
    }
}

#[test]
fn modifiers_reject_invalid_copies_and_dangling_targets() -> Result<()> {
    let mut built = build_box_structure(&plinth())?;
    assert_eq!(
        mirror(&built, ["z"])?.parts[1].id,
        format!("{}_mz", built.parts[0].id)
    );
    assert!(mirror(&built, ["bad"]).is_err());
    assert!(mirror(&built, ["x", "x"]).is_err());
    assert!(array(&built, 0, ArrayStep::Angle(45.)).is_err());
    assert!(array(&built, 2, ArrayStep::Spacing([0.; 3])).is_err());
    assert!(array(&built, 2, ArrayStep::Angle(f64::NAN)).is_err());
    let mirrored = mirror(&built, ["x"])?;
    assert!(mirror(&mirrored, ["x"]).is_err());
    built.cutters = openings(
        &plinth(),
        &OpeningSpec {
            array: None,
            ..arches()
        },
    )?;
    built.cutters[0].target_part = "unknown".into();
    assert!(mirror(&built, ["x"]).is_err());
    built.cutters.clear();
    built.parts[0].mesh.indices[0] = u32::MAX;
    assert!(mirror(&built, ["y"]).is_err());
    Ok(())
}

#[test]
fn rotated_box_moves_the_entire_niche_with_its_frame() -> Result<()> {
    let mut block = plinth();
    let spec = OpeningSpec {
        face: FaceSel::Named(Face::South),
        array: None,
        offsets: vec![3.],
        hood: Some(Hood::default()),
        ..arches()
    };
    let original = openings(&block, &spec)?;
    block.rotation_z = 23.5;
    block.position = [10., -2., 0.];
    let transform =
        Transform::translation(block.position).mul(&Transform::rotation_z_deg(block.rotation_z));
    let rotated = openings(&block, &spec)?;
    for (before, after) in original.iter().zip(rotated) {
        assert_eq!(before.mesh.indices, after.mesh.indices);
        for (&point, actual) in before.mesh.positions.iter().zip(after.mesh.positions) {
            let expected = DVec3::from(transform.apply_point(point));
            assert!(expected.distance(actual.into()) < 1e-9);
        }
    }
    Ok(())
}
