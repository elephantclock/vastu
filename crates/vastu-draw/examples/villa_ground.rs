//! UAE villa ground-floor programme from BUILDINGS.md §7.
//! Run with `cargo run -p vastu-draw --example villa_ground`.

mod common;

use vastu_bim::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    common::emit(&villa(), vastu_draw::Paper::A2, 50, "villa-ground")
}

fn villa() -> Building {
    let mut b = Building {
        id: "villa_ground".into(),
        name: "Courtyard villa".into(),
        levels: vec![
            Level {
                id: "ground".into(),
                name: "Ground floor".into(),
                elevation: 0.0,
                height: 3.6,
            },
            Level {
                id: "first".into(),
                name: "First floor".into(),
                elevation: 3.6,
                height: 3.6,
            },
        ],
        stairs: vec![Stair {
            id: "main_stair".into(),
            from_level: "ground".into(),
            to_level: "first".into(),
            kind: StairKind::DogLeg,
            origin: [12.9, 4.9],
            direction_deg: 90.0,
            width: 1.0,
            risers: 18,
            going: 0.27,
            landing_depth: 1.0,
            material: "Concrete".into(),
        }],
        ..Building::default()
    };
    let layer = |material: &str, thickness, function| Layer {
        material: material.into(),
        thickness,
        function,
    };
    b.wall_types.push(WallType {
        id: "ext".into(),
        name: "Insulated masonry".into(),
        external: true,
        layers: vec![
            layer("Render", 0.02, LayerFunction::Finish),
            layer("Block", 0.20, LayerFunction::Structure),
            layer("Insulation", 0.05, LayerFunction::Insulation),
            layer("Plaster", 0.015, LayerFunction::Finish),
        ],
    });
    b.wall_types.push(WallType {
        id: "part".into(),
        name: "Partition".into(),
        external: false,
        layers: vec![
            layer("Plaster", 0.015, LayerFunction::Finish),
            layer("Block", 0.12, LayerFunction::Structure),
            layer("Plaster", 0.015, LayerFunction::Finish),
        ],
    });
    let outline = vec![[0.0, 0.0], [18.0, 0.0], [18.0, 14.0], [0.0, 14.0]];
    for (i, id) in ["south", "east", "north", "west"].into_iter().enumerate() {
        b.walls
            .push(wall(id, "ext", outline[i], outline[(i + 1) % 4]));
    }
    let bands = [
        (
            0.0,
            4.4,
            vec![
                ("majlis", "Majlis", RoomUse::Majlis, 4.7),
                ("guest_wc", "Guest WC", RoomUse::Wc, 6.5),
                ("entry", "Entrance hall", RoomUse::Entrance, 10.4),
                ("guest", "Guest bedroom", RoomUse::Bedroom, 15.6),
                ("guest_bath", "Guest bath", RoomUse::Bathroom, 18.0),
            ],
        ),
        (
            4.4,
            9.0,
            vec![
                ("family", "Family living", RoomUse::Family, 6.5),
                ("dining", "Dining", RoomUse::Dining, 10.4),
                ("stair", "Stair hall", RoomUse::Stair, 13.9),
                ("store", "Store", RoomUse::Store, 15.6),
                ("laundry", "Laundry", RoomUse::Laundry, 18.0),
            ],
        ),
        (
            9.0,
            14.0,
            vec![
                ("kitchen", "Kitchen", RoomUse::Kitchen, 6.5),
                ("pantry", "Pantry", RoomUse::Pantry, 8.5),
                ("maid", "Maid's room", RoomUse::MaidRoom, 13.9),
                ("maid_bath", "Maid's bath", RoomUse::Bathroom, 18.0),
            ],
        ),
    ];
    b.walls
        .push(wall("south_spine", "part", [0.0, 4.4], [18.0, 4.4]));
    b.walls
        .push(wall("north_spine", "part", [0.0, 9.0], [18.0, 9.0]));
    for (band, (y0, y1, rooms)) in bands.into_iter().enumerate() {
        let mut x0 = 0.0;
        for (id, name, use_, x1) in rooms {
            let perimeter = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            b.rooms.push(Room {
                id: id.into(),
                level: "ground".into(),
                name: name.into(),
                room_use: use_,
                boundary: perimeter,
                ceiling_height: Some(3.3),
                floor_finish: Some("Porcelain".into()),
            });
            if x1 < 18.0 {
                let partition = format!("{id}_east");
                b.walls.push(wall(&partition, "part", [x1, y0], [x1, y1]));
                b.doors.push(door(id, &partition, 1.05, None));
            }
            if band != 1 {
                let spine = if band == 0 {
                    "south_spine"
                } else {
                    "north_spine"
                };
                b.doors.push(door(
                    &format!("{id}_entry"),
                    spine,
                    (x0 + x1) / 2.0,
                    Some(id),
                ));
            }
            b.devices.push(Device {
                id: format!("{id}_light"),
                room: Some(id.into()),
                level: None,
                kind: DeviceKind::Light { watts: 16.0 },
                position: [(x0 + x1) / 2.0, y1 - 0.65],
                height: 3.3,
                load_w: 16.0,
            });
            x0 = x1;
        }
    }
    b.doors.push(door("main", "south", 8.4, Some("entry")));
    for (id, host, x, width) in [
        ("majlis", "south", 2.7, 2.1),
        ("guest", "south", 13.0, 2.0),
        ("family", "west", 7.6, 1.8),
        ("kitchen", "north", 15.5, 2.2),
        ("maid", "north", 7.1, 1.6),
        ("laundry", "east", 6.7, 1.2),
    ] {
        b.windows.push(Window {
            id: id.into(),
            wall: host.into(),
            offset: x,
            width,
            height: 1.35,
            sill: 0.85,
            operation: WindowOperation::Sliding,
            panes: 2,
            frame_material: "Aluminium".into(),
            glazing: "Double".into(),
        });
    }
    for (id, room, kind, p) in [
        ("guest_wc", "guest_wc", FixtureKind::Wc, [5.8, 0.7]),
        (
            "guest_wc_basin",
            "guest_wc",
            FixtureKind::Basin,
            [5.05, 1.4],
        ),
        ("guest_bath_wc", "guest_bath", FixtureKind::Wc, [17.35, 0.8]),
        (
            "guest_shower",
            "guest_bath",
            FixtureKind::Shower,
            [17.25, 3.35],
        ),
        (
            "guest_spray",
            "guest_bath",
            FixtureKind::Shattaf,
            [17.8, 1.0],
        ),
        ("maid_basin", "maid_bath", FixtureKind::Basin, [14.6, 13.4]),
        (
            "maid_bath",
            "maid_bath",
            FixtureKind::Bathtub,
            [17.0, 12.45],
        ),
        ("sink", "kitchen", FixtureKind::KitchenSink, [3.6, 13.5]),
    ] {
        b.fixtures.push(Fixture {
            id: id.into(),
            room: room.into(),
            kind,
            position: p,
            rotation_deg: 0.0,
            connections: vec![],
        });
    }
    b.devices.extend([
        Device {
            id: "family_socket".into(),
            room: Some("family".into()),
            level: None,
            kind: DeviceKind::Socket { amps: 13, gangs: 2 },
            position: [0.25, 7.8],
            height: 0.35,
            load_w: 300.0,
        },
        Device {
            id: "entry_switch".into(),
            room: Some("entry".into()),
            level: None,
            kind: DeviceKind::Switch {
                gangs: 2,
                two_way: false,
            },
            position: [9.0, 0.26],
            height: 1.1,
            load_w: 0.0,
        },
    ]);
    for (id, top) in [("ground", 0.0), ("ceiling", 3.6)] {
        b.slabs.push(Slab {
            id: id.into(),
            level: "ground".into(),
            outline: outline.clone(),
            holes: vec![],
            thickness: 0.24,
            top,
            material: "Concrete".into(),
            on_grade: false,
        });
    }
    b
}

fn wall(id: &str, kind: &str, start: P2, end: P2) -> Wall {
    Wall {
        id: id.into(),
        level: "ground".into(),
        wall_type: kind.into(),
        start,
        end,
        height: None,
        base_offset: 0.0,
    }
}

fn door(id: &str, wall: &str, offset: f64, room: Option<&str>) -> Door {
    Door {
        id: id.into(),
        wall: wall.into(),
        offset,
        width: 0.90,
        height: 2.10,
        operation: DoorOperation::SingleLeft,
        opens_into: room.map(String::from),
        frame_material: "Timber".into(),
        leaf_material: "Timber".into(),
        fire_rating_min: None,
    }
}
