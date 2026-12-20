use super::*;
use bim::*;
use vastu_geom::{is_watertight, signed_volume};

fn model(lines: &[(P2, P2)]) -> Building {
    Building {
        levels: vec![Level {
            id: "g".into(),
            name: "Ground".into(),
            elevation: 0.,
            height: 3.,
        }],
        wall_types: vec![WallType {
            id: "t".into(),
            name: "Layered".into(),
            external: true,
            layers: vec![
                Layer {
                    material: "render".into(),
                    thickness: 0.02,
                    function: LayerFunction::Finish,
                },
                Layer {
                    material: "block".into(),
                    thickness: 0.18,
                    function: LayerFunction::Structure,
                },
            ],
        }],
        walls: lines
            .iter()
            .enumerate()
            .map(|(i, &(start, end))| Wall {
                id: i.to_string(),
                start,
                end,
                level: "g".into(),
                wall_type: "t".into(),
                height: None,
                base_offset: 0.,
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn mitres_and_butts_close_without_double_volume() {
    for (a, z, area) in [
        (([-4., 0.], [0., 0.]), ([0., 0.], [0., 3.]), 1.4),
        (([-4., 0.], [4., 0.]), ([0., 0.], [0., 3.]), 2.18),
        (([-4., 0.], [4., 0.]), ([0., -3.], [0., 3.]), 2.76),
    ] {
        for rotation in [0., 27., 90., 163.] {
            for flip in 0..4 {
                let mut lines = [a, z];
                for (i, (p, q)) in lines.iter_mut().enumerate() {
                    if flip & (1 << i) != 0 {
                        std::mem::swap(p, q);
                    }
                    for point in [p, q] {
                        *point = V::from(*point)
                            .rotate(V::from_angle(f64::to_radians(rotation)))
                            .into();
                    }
                }
                let scene = compile(&model(&lines), &vastu_material::library()).unwrap();
                let a = &scene.meshes["wall/0"];
                let b = &scene.meshes["wall/1"];
                assert!(is_watertight(a) && is_watertight(b));
                assert!((signed_volume(a) + signed_volume(b) - area * 3.).abs() < 1e-8);
                assert!(matches!(
                    vastu_csg::intersect(a, b),
                    Err(vastu_csg::CsgError::Volume(_))
                ));
            }
        }
    }
}

#[test]
fn full_thickness_voids_preserve_layered_reveals_and_joinery() {
    let mut b = model(&[([0., 0.], [8., 0.])]);
    b.doors.push(Door {
        id: "d".into(),
        wall: "0".into(),
        offset: 2.,
        width: 1.2,
        height: 2.3,
        operation: DoorOperation::Double,
        opens_into: None,
        frame_material: "wood".into(),
        leaf_material: "wood_door".into(),
        fire_rating_min: None,
    });
    b.windows.push(Window {
        id: "w".into(),
        wall: "0".into(),
        offset: 5.,
        width: 2.,
        height: 1.5,
        sill: 0.6,
        operation: WindowOperation::Sliding,
        panes: 3,
        frame_material: "aluminium".into(),
        glazing: "glass".into(),
    });
    let lib = vastu_material::library();
    let scene = compile(&b, &lib).unwrap();
    let wall = &scene.meshes["wall/0"];
    assert_eq!(wall.material_slots, ["render", "block"]);
    assert!((signed_volume(wall) - (24. - 1.2 * 2.3 - 3.) * 0.2).abs() < 1e-8);
    for x in [2., 5.] {
        let probe = block([x - 0.25, -0.4, 1.], [x + 0.25, 0.4, 1.5], "").unwrap();
        assert!(matches!(
            vastu_csg::intersect(wall, &probe),
            Err(vastu_csg::CsgError::Volume(_))
        ));
    }
    assert!(scene.meshes.contains_key("door/d/second"));
    assert_eq!(scene.meshes["window/w/pane_2"].material_slots, ["glass"]);
    assert!(scene.meshes.values().all(is_watertight));
    assert_eq!(scene, compile(&b, &lib).unwrap());
    for op in [
        DoorOperation::Sliding,
        DoorOperation::Pocket,
        DoorOperation::SingleRight,
    ] {
        b.doors[0].operation = op;
        let scene = compile(&b, &lib).unwrap();
        assert!(!scene.meshes.contains_key("door/d/second"));
        assert!(scene.meshes["door/d"].bounds().size()[1] > 0.04);
    }
}

#[test]
fn invalid_geometry_and_missing_material_are_located() {
    let mut b = model(&[([0., 0.], [2., 0.])]);
    let e = compile(&b, &Materials::new()).unwrap_err();
    assert_eq!(e.node, "wall/0");
    assert!(matches!(e.cause, Failure::Material(_)));
    b.walls[0].end = [0., 0.];
    assert!(compile(&b, &vastu_material::library()).is_err());
    let overlap = model(&[([0., 0.], [2., 0.]), ([1., 0.], [4., 0.])]);
    assert!(
        compile(&overlap, &vastu_material::library())
            .unwrap_err()
            .to_string()
            .contains("overlap")
    );
}

#[test]
fn slab_well_and_two_flights_land_at_the_specified_elevation() {
    let mut b = model(&[]);
    b.levels.push(Level {
        id: "f".into(),
        name: "First".into(),
        elevation: 3.,
        height: 3.,
    });
    b.slabs.push(Slab {
        id: "upper".into(),
        level: "f".into(),
        top: 0.,
        thickness: 0.25,
        material: "concrete".into(),
        on_grade: false,
        outline: vec![[0., 0.], [6., 0.], [6., 6.], [0., 6.]],
        holes: vec![vec![[1., 1.], [4., 1.], [4., 5.], [1., 5.]]],
    });
    b.stairs.push(Stair {
        id: "s".into(),
        from_level: "g".into(),
        to_level: "f".into(),
        origin: [3.2, 1.],
        direction_deg: 90.,
        width: 1.,
        risers: 18,
        going: 0.3,
        landing_depth: 1.1,
        kind: StairKind::DogLeg,
        material: "marble_floor".into(),
    });
    let scene = compile(&b, &vastu_material::library()).unwrap();
    assert!((signed_volume(&scene.meshes["slab/upper"]) - 6.).abs() < 1e-8);
    let final_step = scene.meshes["stair/s/tread_17"].bounds();
    assert!((final_step.min[1] - 1.).abs() < 1e-9);
    assert!((final_step.max[2] - 3.).abs() < 1e-9);
    let landing = scene.meshes["stair/s/landing"].bounds();
    assert_eq!(landing.max[2], 1.5);
    assert!((landing.size()[0] - 2.).abs() < 1e-9);
}

#[test]
fn door_leaves_and_joinery_never_intersect_the_host_wall() {
    let lib = vastu_material::library();
    for rotation in [0., 37.] {
        for op in [
            DoorOperation::SingleLeft,
            DoorOperation::SingleRight,
            DoorOperation::Double,
            DoorOperation::Sliding,
            DoorOperation::Pocket,
        ] {
            for opens_into in [None, Some("r")] {
                let mut b = model(&[([0., 0.], [8., 0.]), ([4., 0.], [4., 5.])]);
                b.rooms.push(Room {
                    id: "r".into(),
                    name: "R".into(),
                    level: "g".into(),
                    boundary: vec![[0., 0.], [4., 0.], [4., 5.], [0., 5.]],
                    room_use: RoomUse::Living,
                    ceiling_height: None,
                    floor_finish: None,
                });
                b.doors.push(Door {
                    id: "d".into(),
                    wall: "0".into(),
                    offset: 2.,
                    width: 1.0,
                    height: 2.1,
                    operation: op,
                    opens_into: opens_into.map(Into::into),
                    frame_material: "wood".into(),
                    leaf_material: "wood_door".into(),
                    fire_rating_min: None,
                });
                let turn = |p: &mut P2| {
                    *p = V::from(*p)
                        .rotate(V::from_angle(f64::to_radians(rotation)))
                        .into();
                };
                for w in &mut b.walls {
                    turn(&mut w.start);
                    turn(&mut w.end);
                }
                b.rooms[0].boundary.iter_mut().for_each(turn);
                b.windows.push(Window {
                    id: "w".into(),
                    wall: "0".into(),
                    offset: 6.,
                    width: 1.4,
                    height: 1.2,
                    sill: 0.9,
                    operation: WindowOperation::Sliding,
                    panes: 2,
                    frame_material: "aluminium".into(),
                    glazing: "glass".into(),
                });
                let scene = compile(&b, &lib).unwrap();
                let wall = &scene.meshes["wall/0"];
                for (name, mesh) in &scene.meshes {
                    if name.starts_with("door/d") || name.starts_with("window/w") {
                        assert!(
                            matches!(
                                vastu_csg::intersect(wall, mesh),
                                Err(vastu_csg::CsgError::Volume(_))
                            ),
                            "{name} intersects its wall for {op:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Routed services merge into one closed mesh per system and level; legs meeting at bends
/// and branches keep each shell watertight.
#[test]
fn service_runs_merge_per_system_and_level() {
    let mut b = model(&[([0., 0.], [4., 0.])]);
    b.levels.push(Level {
        id: "f".into(),
        name: "First".into(),
        elevation: 3.,
        height: 3.,
    });
    let node = |id: &str, position: P3, kind| bim::Node {
        id: id.into(),
        position,
        kind,
    };
    let seg = |id: &str, from: &str, to: &str, route: Vec<P3>| Segment {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        route,
        size: None,
        material: "pp_r".into(),
    };
    b.systems.push(System {
        id: "cw".into(),
        kind: SystemKind::ColdWater,
        name: "cw".into(),
        nodes: vec![
            node(
                "t",
                [0.5, 0.5, 5.5],
                NodeKind::Source {
                    element: "t".into(),
                },
            ),
            node("j", [2.0, 0.5, 2.6], NodeKind::Junction),
            node(
                "a",
                [3.0, 1.5, 0.5],
                NodeKind::Terminal {
                    element: "a".into(),
                },
            ),
            node(
                "c",
                [2.0, 1.8, 0.5],
                NodeKind::Terminal {
                    element: "c".into(),
                },
            ),
        ],
        segments: vec![
            seg("s1", "t", "j", vec![[0.5, 0.5, 2.6]]),
            seg("s2", "j", "a", vec![[3.0, 0.5, 2.6], [3.0, 1.5, 2.6]]),
            seg("s3", "j", "c", vec![[2.0, 1.8, 2.6]]),
        ],
        auto: true,
        terminals: vec![],
    });
    let scene = compile(&b, &vastu_material::library()).unwrap();
    let ids: Vec<_> = scene
        .meshes
        .keys()
        .filter(|k| k.starts_with("pipe/"))
        .collect();
    assert_eq!(ids, ["pipe/cw/f", "pipe/cw/g"]);
    for id in ids {
        let m = &scene.meshes[id];
        assert_eq!(m.material_slots, ["svc_cold_water"]);
        assert!(is_watertight(m) && signed_volume(m) > 0.);
    }
}
