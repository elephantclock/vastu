use super::*;
use vastu_bim::*;

fn small() -> Building {
    let wall = |id: &str, a: P2, b: P2| Wall {
        id: id.into(),
        level: "g".into(),
        wall_type: "ext".into(),
        start: a,
        end: b,
        height: None,
        base_offset: 0.0,
    };
    Building {
        id: "t".into(),
        name: "t".into(),
        levels: vec![Level {
            id: "g".into(),
            name: "G".into(),
            elevation: 0.0,
            height: 3.0,
        }],
        wall_types: vec![WallType {
            id: "ext".into(),
            name: "ext".into(),
            external: true,
            layers: vec![
                Layer {
                    material: "block".into(),
                    thickness: 0.2,
                    function: LayerFunction::Structure,
                },
                Layer {
                    material: "plaster".into(),
                    thickness: 0.02,
                    function: LayerFunction::Finish,
                },
            ],
        }],
        walls: vec![
            wall("w1", [0.0, 0.0], [6.0, 0.0]),
            wall("w2", [6.0, 0.0], [6.0, 4.0]),
            wall("w3", [6.0, 4.0], [0.0, 4.0]),
            wall("w4", [0.0, 4.0], [0.0, 0.0]),
        ],
        rooms: vec![Room {
            id: "r".into(),
            level: "g".into(),
            name: "R".into(),
            room_use: RoomUse::Living,
            boundary: vec![[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
            ceiling_height: Some(2.8),
            floor_finish: Some("tile".into()),
        }],
        slabs: vec![Slab {
            id: "sl".into(),
            level: "g".into(),
            outline: vec![[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
            holes: vec![vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]]],
            thickness: 0.2,
            top: 0.0,
            material: "concrete".into(),
        }],
        doors: vec![Door {
            id: "d1".into(),
            wall: "w1".into(),
            offset: 1.0,
            width: 1.0,
            height: 2.1,
            operation: DoorOperation::SingleLeft,
            opens_into: Some("r".into()),
            frame_material: "wood".into(),
            leaf_material: "wood".into(),
            fire_rating_min: None,
        }],
        windows: vec![Window {
            id: "x1".into(),
            wall: "w2".into(),
            offset: 2.0,
            width: 1.5,
            height: 1.2,
            sill: 0.9,
            operation: WindowOperation::Fixed,
            panes: 1,
            frame_material: "alu".into(),
            glazing: "dgu".into(),
        }],
        fixtures: vec![
            Fixture {
                id: "f2".into(),
                room: "r".into(),
                kind: FixtureKind::Basin,
                position: [1.0, 1.0],
                rotation_deg: 0.0,
                connections: vec![],
            },
            Fixture {
                id: "f1".into(),
                room: "r".into(),
                kind: FixtureKind::Basin,
                position: [2.0, 1.0],
                rotation_deg: 0.0,
                connections: vec![],
            },
        ],
        stairs: vec![Stair {
            id: "st".into(),
            from_level: "g".into(),
            to_level: "g".into(),
            kind: StairKind::Straight,
            origin: [0.0, 0.0],
            direction_deg: 0.0,
            width: 1.0,
            risers: 18,
            going: 0.28,
            landing_depth: 1.0,
            material: "marble".into(),
        }],
        ..Default::default()
    }
}

fn find<'a>(b: &'a Boq, section: &str, needle: &str, unit: &str) -> &'a BoqItem {
    b.items
        .iter()
        .find(|i| i.section == section && i.description.contains(needle) && i.unit == unit)
        .unwrap_or_else(|| panic!("missing {section} {needle} {unit}"))
}

#[test]
fn hand_computed_quantities() {
    let b = small();
    let q = quantities(&b);
    // perimeter 20 m x 3 m = 60 m2 less door 2.1 and window 1.8 = 56.1
    let wall = find(&q, "Walls", "layer 1", "m2");
    assert_eq!(wall.quantity, 56.1);
    assert_eq!(find(&q, "Walls", "layer 2", "m2").quantity, 56.1);
    assert_eq!(find(&q, "Walls", "structure layer", "m3").quantity, 11.22);
    assert_eq!(wall.sources, ["w1", "w2", "w3", "w4"]);
    assert_eq!(
        find(&q, "Floor finishes", "tile", "m2").quantity,
        b.rooms[0].gross_area()
    );
    assert_eq!(find(&q, "Floor finishes", "tile", "m2").quantity, 24.0);
    assert_eq!(find(&q, "Ceilings", "Ceiling", "m2").quantity, 24.0);
    // skirting 20 m less 1.0 m door
    assert_eq!(find(&q, "Skirting", "tile", "m").quantity, 19.0);
    // slab 24 - 1 hole, volume x 0.2
    assert_eq!(find(&q, "Substructure/Slabs", "Slab", "m2").quantity, 23.0);
    assert_eq!(find(&q, "Substructure/Slabs", "volume", "m3").quantity, 4.6);
    assert_eq!(find(&q, "Doors", "Door", "nr").quantity, 1.0);
    assert_eq!(find(&q, "Windows", "Window", "nr").quantity, 1.0);
    let basin = find(&q, "Sanitary fixtures", "Basin", "nr");
    assert_eq!(basin.quantity, 2.0);
    assert_eq!(basin.sources, ["f1", "f2"]);
    assert_eq!(find(&q, "Stairs", "risers, total", "nr").quantity, 18.0);
    assert_eq!(q.items[0].reference, "S01.001");
    assert_eq!(find(&q, "Summary", "GFA level g", "m2").quantity, 24.0);
    assert!(
        q.notes
            .iter()
            .any(|n| n.contains("not for tender without QS review"))
    );
    assert!(
        q.notes
            .iter()
            .any(|n| n.starts_with("Not for construction"))
    );
}

#[test]
fn opening_deduction_never_negative_and_roof() {
    let mut b = small();
    b.doors[0].width = 10.0; // larger than wall w1
    b.roofs.push(Roof {
        id: "rf".into(),
        level: "g".into(),
        outline: vec![[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
        thickness: 0.15,
        kind: RoofKind::Pitched {
            pitch_deg: 60.0,
            ridge_direction: [1.0, 0.0],
        },
        material: "tile".into(),
    });
    let q = quantities(&b);
    // w1 area 18 - 21 clamps to 0 so total is 42 - 1.8
    assert_eq!(find(&q, "Walls", "layer 1", "m2").quantity, 40.2);
    assert_eq!(find(&q, "Roof", "pitched", "m2").quantity, 48.0);
}

#[test]
fn csv_is_deterministic_and_quoted() {
    let q = quantities(&small());
    let a = to_csv(&q);
    assert_eq!(a, to_csv(&quantities(&small())));
    assert!(a.starts_with("ref,section,description,unit,quantity,source_ids\n"));
    assert!(a.contains("\"Wall ext at level g layer 1 200 mm block (Structure), net area"));
    assert!(a.contains(",56.100,w1;w2;w3;w4\n"));
    assert!(a.contains("NOTE,,Quantities are estimates"));
    assert_eq!(to_xlsx(&q), to_xlsx(&quantities(&small())));
}

#[test]
fn crc32_check_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn xlsx_opens_with_python_zipfile() {
    let q = quantities(&small());
    let dir = std::env::temp_dir().join(format!("vastu-boq-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.xlsx");
    std::fs::write(&path, to_xlsx(&q)).unwrap();
    let script = "import sys,zipfile,xml.dom.minidom as m\nz=zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\nfor n in z.namelist(): m.parseString(z.read(n))\nprint(z.read('xl/worksheets/sheet1.xml').decode().count('<row '))";
    let Ok(out) = std::process::Command::new("python3")
        .args(["-I", "-c", script])
        .arg(&path)
        .output()
    else {
        return; // python3 unavailable
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: usize = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(rows, 1 + q.items.len() + q.notes.len());
    let _ = std::fs::remove_dir_all(&dir);
}
