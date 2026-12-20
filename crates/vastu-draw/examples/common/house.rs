use vastu_bim::*;

pub fn two_room() -> Building {
    let level = "ground";
    let footprint = vec![[0.0, 0.0], [7.0, 0.0], [7.0, 4.5], [0.0, 4.5]];
    let build_up = |id: &str, external, thickness| WallType {
        id: id.into(),
        name: id.into(),
        external,
        layers: vec![
            Layer {
                material: "plaster".into(),
                thickness: 0.015,
                function: LayerFunction::Finish,
            },
            Layer {
                material: "block".into(),
                thickness,
                function: LayerFunction::Structure,
            },
            Layer {
                material: "board".into(),
                thickness: 0.04,
                function: LayerFunction::Insulation,
            },
            Layer {
                material: "plaster".into(),
                thickness: 0.015,
                function: LayerFunction::Finish,
            },
        ],
    };
    let wall = |id: &str, kind: &str, start, end| Wall {
        id: id.into(),
        level: level.into(),
        wall_type: kind.into(),
        start,
        end,
        height: None,
        base_offset: 0.0,
    };
    let room = |id: &str, name: &str, room_use, boundary| Room {
        id: id.into(),
        level: level.into(),
        name: name.into(),
        room_use,
        boundary,
        ceiling_height: Some(2.75),
        floor_finish: Some("Ceramic tile".into()),
    };
    let window = |id: &str, wall: &str, offset, width| Window {
        id: id.into(),
        wall: wall.into(),
        offset,
        width,
        height: 1.1,
        sill: 0.95,
        operation: WindowOperation::Sliding,
        panes: 2,
        frame_material: "Aluminium".into(),
        glazing: "Double".into(),
    };
    let fixture = |id: &str, kind, position, rotation_deg| Fixture {
        id: id.into(),
        room: "bath".into(),
        kind,
        position,
        rotation_deg,
        connections: Vec::new(),
    };
    Building {
        id: "two_room".into(),
        name: "Two-room house".into(),
        levels: vec![Level {
            id: level.into(),
            name: "Ground floor".into(),
            elevation: 0.0,
            height: 3.0,
        }],
        wall_types: vec![build_up("ext", true, 0.20), build_up("part", false, 0.10)],
        walls: vec![
            wall("south", "ext", footprint[0], footprint[1]),
            wall("east", "ext", footprint[1], footprint[2]),
            wall("north", "ext", footprint[2], footprint[3]),
            wall("west", "ext", footprint[3], footprint[0]),
            wall("partition", "part", [4.6, 0.0], [4.6, 4.5]),
        ],
        rooms: vec![
            room(
                "living",
                "Living room",
                RoomUse::Living,
                vec![[0.0, 0.0], [4.6, 0.0], [4.6, 4.5], [0.0, 4.5]],
            ),
            room(
                "bath",
                "Bathroom",
                RoomUse::Bathroom,
                vec![[4.6, 0.0], [7.0, 0.0], [7.0, 4.5], [4.6, 4.5]],
            ),
        ],
        doors: vec![Door {
            id: "01".into(),
            wall: "partition".into(),
            offset: 2.25,
            width: 0.90,
            height: 2.10,
            operation: DoorOperation::SingleLeft,
            opens_into: Some("bath".into()),
            frame_material: "Timber".into(),
            leaf_material: "Timber".into(),
            fire_rating_min: None,
        }],
        windows: vec![
            window("01", "south", 2.4, 1.6),
            window("02", "east", 2.25, 0.9),
        ],
        fixtures: vec![
            fixture("wc", FixtureKind::Wc, [6.35, 3.9], 0.0),
            fixture("basin", FixtureKind::Basin, [6.4, 0.8], 180.0),
        ],
        devices: vec![Device {
            id: "light".into(),
            room: Some("living".into()),
            level: None,
            kind: DeviceKind::Light { watts: 15.0 },
            position: [2.3, 3.5],
            height: 2.75,
            load_w: 15.0,
        }],
        slabs: vec![
            Slab {
                id: "ground".into(),
                level: level.into(),
                outline: footprint.clone(),
                holes: vec![],
                thickness: 0.20,
                top: 0.0,
                material: "Concrete".into(),
                on_grade: false,
            },
            Slab {
                id: "ceiling".into(),
                level: level.into(),
                outline: footprint,
                holes: vec![],
                thickness: 0.20,
                top: 3.0,
                material: "Concrete".into(),
                on_grade: false,
            },
        ],
        ..Building::default()
    }
}
