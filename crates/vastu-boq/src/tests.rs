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
            on_grade: false,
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
    // Header rows, one blank row, the column heading, items and notes.
    assert_eq!(rows, q.header.len() + 1 + 1 + q.items.len() + q.notes.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// One bay: 4 columns 0.3 x 0.4 from -1.0 to 3.0, 4 pads 1.5 x 1.5 x 0.5 founded at -1.5,
/// ground beams 0.25 x 0.4 (top -0.1) and floor beams 0.3 x 0.5 around a 6 x 4 m bay with
/// a 200 mm first-floor slab. Ground level 0.
fn one_bay() -> Building {
    let corners: [P2; 4] = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]];
    let level = |id: &str, e: f64| Level {
        id: id.into(),
        name: id.into(),
        elevation: e,
        height: 3.0,
    };
    let conc = |element, grade: &str| ConcreteSpec {
        element,
        grade: grade.into(),
        fck_mpa: 35.0,
        cover_mm: 40.0,
        exposure: String::new(),
        source: "test".into(),
        status: ValueStatus::Practice,
    };
    let beam = |id: String, kind, level: &str, i: usize, top: f64, b: f64, h: f64| Beam {
        id,
        kind,
        level: level.into(),
        start: corners[i],
        end: corners[(i + 1) % 4],
        top,
        b,
        h,
        supports: vec![],
    };
    let mut beams = vec![];
    for i in 0..4 {
        beams.push(beam(
            format!("gb{i}"),
            BeamKind::Ground,
            "g",
            i,
            -0.1,
            0.25,
            0.4,
        ));
        beams.push(beam(
            format!("fb{i}"),
            BeamKind::Floor,
            "f",
            i,
            3.0,
            0.3,
            0.5,
        ));
    }
    let mut st = Structure {
        materials: StructuralMaterials {
            concrete: vec![
                conc(ElementClass::Foundation, "C40"),
                conc(ElementClass::GroundBeam, "C40"),
                conc(ElementClass::Column, "C35"),
                conc(ElementClass::Beam, "C35"),
                conc(ElementClass::Slab, "C35"),
            ],
            steel_main_fy_mpa: DesignValue::new(500.0, "test", ValueStatus::Practice),
            ..Default::default()
        },
        beams,
        ..Default::default()
    };
    for (i, c) in corners.iter().enumerate() {
        st.columns.push(Column {
            id: format!("c{i}"),
            line: format!("c{i}"),
            level: "g".into(),
            at: *c,
            grid: None,
            base: -1.0,
            top: 3.0,
            section: Section::Rect { b: 0.3, h: 0.4 },
            rotation_deg: 0.0,
        });
        st.footings.push(Footing {
            id: format!("f{i}"),
            shape: FootingShape::Isolated { l: 1.5, w: 1.5 },
            at: *c,
            thickness: 0.5,
            bottom: -1.5,
            supports: vec![format!("c{i}")],
        });
        for (mark, d, n, len) in [("m", 16, 8, 3000), ("l", 8, 20, 1200)] {
            st.rebar.push(RebarSet {
                mark: format!("c{i}-{mark}"),
                host: format!("c{i}"),
                diameter_mm: d,
                shape_code: "00".into(),
                count: n,
                spacing_mm: None,
                cut_length_mm: len,
                layer: "main".into(),
            });
        }
    }
    st.slabs.push(SlabDesign {
        id: "sd".into(),
        slab: "sf".into(),
        panel: None,
        span_direction: SpanDirection::TwoWay,
        short_span: 4.0,
        long_span: 6.0,
        required_thickness: 0.15,
        thickness: 0.2,
    });
    Building {
        id: "bay".into(),
        name: "bay".into(),
        levels: vec![level("g", 0.0), level("f", 3.0)],
        slabs: vec![Slab {
            id: "sf".into(),
            level: "f".into(),
            outline: corners.to_vec(),
            holes: vec![],
            thickness: 0.2,
            top: 0.0,
            material: "concrete".into(),
            on_grade: false,
        }],
        structure: Some(st),
        ..Default::default()
    }
}

fn total(q: &Boq, section: &str, needle: &str) -> f64 {
    let rows: Vec<_> = q
        .items
        .iter()
        .filter(|i| i.section == section && i.description.contains(needle))
        .collect();
    assert_eq!(rows.len(), 1, "{section} / {needle}: {rows:?}");
    rows[0].quantity
}

#[test]
fn one_bay_structure_quantities_by_hand() {
    let q = quantities(&one_bay());
    // pit 2.1 x 2.1 x (1.5 + 0.05) = 6.8355 m3, four pits
    assert_eq!(total(&q, "Excavation", "working space"), 27.342);
    // 1.7 x 1.7 x 0.05 = 0.1445 m3 x 4
    assert_eq!(total(&q, "Blinding", "Blinding"), 0.578);
    assert_eq!(total(&q, "Structural concrete", "C40, footings"), 4.5);
    assert_eq!(total(&q, "Structural concrete", "C40, ground beams"), 2.0);
    assert_eq!(total(&q, "Structural concrete", "C35, columns"), 1.92);
    // 20 m x 0.3 x (0.5 - 0.2 slab)
    assert_eq!(total(&q, "Structural concrete", "C35, beams"), 1.8);
    assert_eq!(total(&q, "Structural concrete", "C35, slabs"), 4.8);
    // 96 m of 16 mm at 1.5783 kg/m and 96 m of 8 mm at 0.3946 kg/m
    let k16 = total(&q, "Reinforcement", "16 mm");
    let k8 = total(&q, "Reinforcement", "8 mm");
    assert!((k16 - 96.0 * 1.57837).abs() < 0.01, "{k16}");
    assert!((k8 - 96.0 * 0.394593).abs() < 0.01, "{k8}");
    assert_eq!(total(&q, "Formwork", "footing sides"), 12.0);
    assert_eq!(total(&q, "Formwork", "ground beam"), 21.0);
    assert_eq!(total(&q, "Formwork", "columns"), 22.4);
    assert_eq!(total(&q, "Formwork", "to beam sides"), 18.0);
    assert_eq!(total(&q, "Formwork", "slab soffits"), 24.0);
    assert_eq!(total(&q, "Formwork", "slab edges"), 4.0);
    assert_eq!(total(&q, "Waterproofing below grade", "footing"), 21.0);
    // ground beams: 0.4 m below ground (top at -0.1 is below ground level 0)
    assert_eq!(total(&q, "Waterproofing below grade", "ground beam"), 16.0);
    assert_eq!(total(&q, "Waterproofing below grade", "columns"), 5.6);
    assert!(q.notes.iter().any(|n| n.contains("working space 0.3 m")));
    // deterministic and exported
    assert_eq!(to_csv(&q), to_csv(&quantities(&one_bay())));
}

#[test]
fn no_structure_adds_no_structural_sections() {
    let q = quantities(&small());
    assert!(!q.items.iter().any(|i| i.section == "Excavation"));
}

#[test]
fn villa_structure_totals_are_plausible() {
    use std::fs;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/build.toml");
    let model = vastu_schema::validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap())
        .unwrap();
    let cache = std::env::temp_dir().join(format!("vastu-boq-villa-t-{}", std::process::id()));
    let b = vastu_build::build(
        vastu_build::plan(&model, root.join("examples/villa")),
        vastu_build::BuildOptions {
            jobs: 1,
            cache_dir: cache.clone(),
            ..Default::default()
        },
    )
    .building
    .unwrap();
    let q = quantities(&b);
    let sum = |section: &str, unit: &str| -> f64 {
        q.items
            .iter()
            .filter(|i| i.section == section && i.unit == unit)
            .map(|i| i.quantity)
            .sum()
    };
    for s in structural::SECTION_NAMES {
        assert!(q.items.iter().any(|i| i.section == s), "{s} missing");
    }
    let (concrete, steel) = (sum("Structural concrete", "m3"), sum("Reinforcement", "kg"));
    // GFA to the exterior face of exterior walls (AD-PL-042), per level with rooms: the
    // villa's storeys are rectangles, so the external walls' extent plus half their
    // thickness each side.
    let gfa: f64 = b
        .levels
        .iter()
        .filter_map(|l| {
            // External walls around the level's rooms (fences on the site level are not).
            let rooms: Vec<[f64; 2]> = b
                .rooms
                .iter()
                .filter(|r| r.level == l.id)
                .flat_map(|r| r.boundary.iter().copied())
                .collect();
            let near = |p: [f64; 2]| {
                rooms
                    .iter()
                    .any(|q| (q[0] - p[0]).abs() < 0.01 && (q[1] - p[1]).abs() < 0.01)
            };
            let ext: Vec<_> = b
                .walls
                .iter()
                .filter(|w| {
                    w.level == l.id
                        && near(w.start)
                        && b.wall_types
                            .iter()
                            .any(|t| t.id == w.wall_type && t.external)
                })
                .collect();
            let t = ext.iter().map(|w| {
                b.wall_types
                    .iter()
                    .find(|t| t.id == w.wall_type)
                    .unwrap()
                    .thickness()
            });
            let half = t.fold(0.0, f64::max) / 2.0;
            let pts: Vec<[f64; 2]> = ext.iter().flat_map(|w| [w.start, w.end]).collect();
            let (x0, x1) = pts
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
            let (y0, y1) = pts
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
            (!pts.is_empty()).then_some((x1 - x0 + 2.0 * half) * (y1 - y0 + 2.0 * half))
        })
        .sum();
    // 681 m2: ground and first 280 each, service 48, annex 40.5, roof stair head 19.5,
    // utility 13.
    assert!((gfa - 681.0).abs() < 1.0, "GFA {gfa} m2");
    // Practice benchmarks for RC-frame villas (not requirements): 0.35 to 0.5 m3 of
    // structural concrete per m2 GFA including foundations; the villa is about 0.49.
    let per_m2 = concrete / gfa;
    assert!((0.35..=0.50).contains(&per_m2), "concrete {per_m2} m3/m2");
    // Steel: the 100 to 150 kg/m3 benchmark is a gross figure (laps at every joint, chairs,
    // wastage, consultants' standard bar choices). This preliminary gravity-only design
    // bills net cut lengths and most slab and pad area is at minimum steel, so it sits
    // near 85 kg/m3; the band below brackets that, not the benchmark.
    let ratio = steel / concrete;
    assert!((80.0..150.0).contains(&ratio), "steel {ratio} kg/m3");
    assert_eq!(to_csv(&q), to_csv(&quantities(&b)));
    let _ = fs::remove_dir_all(cache);
}

#[test]
fn header_carries_project_revision_status_and_date() {
    let mut b = small();
    b.name = "Dar".into();
    b.project = vastu_bim::Project {
        revision: Some("B".into()),
        status: vastu_bim::ProjectStatus::ForReview,
        date: Some("2026-12-20".into()),
        revisions: vec![vastu_bim::Revision {
            id: "B".into(),
            date: "2026-12-20".into(),
            note: "Structure added".into(),
        }],
    };
    let q = quantities(&b);
    assert_eq!(
        q.header,
        [
            "Project: Dar",
            "Revision: B",
            "Status: For review",
            "Date: 2026-12-20",
            "Issue B: 2026-12-20: Structure added"
        ]
    );
    let csv = to_csv(&q);
    assert!(csv.starts_with("ref,section,description,unit,quantity,source_ids\n"));
    assert!(csv.contains("PROJECT,,Revision: B,,,\n"));
    assert!(csv.contains("PROJECT,,Status: For review,,,\n"));
    let sheet = sheet_xml(&q);
    assert!(sheet.starts_with(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t xml:space=\"preserve\">PROJECT</t></is></c><c r=\"C1\""
    ));
    assert!(sheet.contains("Status: For review"));
}

// ---- services (w23-svc-ifc-boq) ---------------------------------------------------------

fn seg(
    id: &str,
    from: &str,
    to: &str,
    route: Vec<P3>,
    size: Option<SegmentSize>,
    m: &str,
) -> Segment {
    Segment {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        route,
        size,
        material: m.into(),
    }
}

fn node(id: &str, p: P3, kind: NodeKind) -> Node {
    Node {
        id: id.into(),
        position: p,
        kind,
    }
}

/// Hot water tee: source -> j (5 m, DN25) -> a (2 m, DN20) and -> b (3 m + 2 m with one bend, DN20).
fn with_services() -> Building {
    let mut b = small();
    let pipe = |n: f64| Some(SegmentSize::Pipe { nominal_mm: n });
    b.systems.push(System {
        id: "hw".into(),
        kind: SystemKind::HotWater,
        name: "HW".into(),
        nodes: vec![
            node(
                "src",
                [0.0, 0.0, 1.0],
                NodeKind::Source {
                    element: "f1".into(),
                },
            ),
            node("j", [5.0, 0.0, 1.0], NodeKind::Junction),
            node(
                "a",
                [7.0, 0.0, 1.0],
                NodeKind::Terminal {
                    element: "f2".into(),
                },
            ),
            node("b", [7.0, 3.0, 1.0], NodeKind::Cap),
        ],
        segments: vec![
            seg("s1", "src", "j", vec![], pipe(25.0), "pp_r"),
            seg("s2", "j", "a", vec![], pipe(20.0), "pp_r"),
            seg(
                "s3",
                "j",
                "b",
                vec![[5.0, 3.0, 1.0], [5.0, 3.0, 1.0]],
                pipe(20.0),
                "pp_r",
            ),
        ],
        auto: false,
        terminals: vec![],
    });
    b.systems.push(System {
        id: "sa".into(),
        kind: SystemKind::HvacSupply,
        name: "SA".into(),
        nodes: vec![
            node("p", [0.0, 0.0, 2.5], NodeKind::Junction),
            node("q", [4.0, 0.0, 2.5], NodeKind::Cap),
        ],
        segments: vec![seg(
            "d1",
            "p",
            "q",
            vec![],
            Some(SegmentSize::Duct {
                width_mm: 300.0,
                height_mm: 200.0,
            }),
            "galvanised_steel",
        )],
        auto: false,
        terminals: vec![],
    });
    b.circuits.push(Circuit {
        id: "c1".into(),
        board: "db".into(),
        way: 1,
        purpose: CircuitPurpose::Lighting,
        protective_device_a: 10,
        devices: vec!["x".into(), "y".into()],
        cable: Some(SegmentSize::Cable {
            cores: 3,
            csa_mm2: 1.5,
        }),
        route: vec![[0.0, 0.0, 2.5], [10.0, 0.0, 2.5]],
    });
    b
}

#[test]
fn services_sections_by_hand() {
    let q = quantities(&with_services());
    let pipe25 = find(&q, "Services: pipework", "25 mm, system hw", "m");
    assert_eq!(pipe25.quantity, 5.0);
    let pipe20 = find(&q, "Services: pipework", "20 mm, system hw", "m");
    assert_eq!(pipe20.quantity, 7.0);
    // the duplicated route point does not add a zero piece or a bend
    let bends = find(&q, "Services: pipe fittings", "Pipe bend pp_r, 20 mm", "nr");
    assert_eq!(bends.quantity, 1.0);
    let tees = find(&q, "Services: pipe fittings", "Pipe tee", "nr");
    assert_eq!(tees.quantity, 1.0);
    assert_eq!(
        find(
            &q,
            "Services: insulation",
            "hot water pipe pp_r, 20 mm",
            "m"
        )
        .quantity,
        7.0
    );
    assert_eq!(
        find(
            &q,
            "Services: ductwork",
            "300 x 200 mm, system sa, length",
            "m"
        )
        .quantity,
        4.0
    );
    assert_eq!(
        find(&q, "Services: ductwork", "sheet area", "m2").quantity,
        4.0
    );
    assert_eq!(
        find(&q, "Services: cabling", "route length", "m").quantity,
        10.0
    );
    // 1.5 m board tail + 2 x 0.5 m drops
    assert_eq!(
        find(&q, "Services: cabling", "allowance for board tail", "m").quantity,
        2.5
    );
    assert_eq!(find(&q, "Services: cabling", "waste", "m").quantity, 1.25);
    assert_eq!(
        find(&q, "Services: containment", "final circuit", "m").quantity,
        10.0
    );
    assert_eq!(
        find(
            &q,
            "Services: terminals and equipment",
            "source on hw",
            "nr"
        )
        .quantity,
        1.0
    );
    assert!(
        q.notes
            .iter()
            .any(|n| n.contains("Preliminary: requires MEP engineer"))
    );
}

#[test]
fn services_do_not_move_other_references() {
    let plain = quantities(&small());
    let svc = quantities(&with_services());
    // existing sections keep their references; services sections come after all others
    for (a, b) in plain.items.iter().zip(&svc.items) {
        assert_eq!(a.reference, b.reference);
    }
    assert!(
        plain
            .items
            .iter()
            .all(|i| !i.section.starts_with("Services"))
    );
    assert_eq!(quantities(&with_services()), svc);
}
