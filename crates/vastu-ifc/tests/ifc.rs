use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::*;
use vastu_ifc::{IfcError, IfcOptions, NOT_FOR_CONSTRUCTION, write_ifc};

fn level(id: &str, elevation: f64) -> Level {
    Level {
        id: id.into(),
        name: format!("{id} floor"),
        elevation,
        height: 3.2,
    }
}

fn wall(id: &str, start: P2, end: P2) -> Wall {
    Wall {
        id: id.into(),
        level: "ground".into(),
        wall_type: "ext".into(),
        start,
        end,
        height: None,
        base_offset: 0.0,
    }
}

/// A 6 m × 4 m two-storey box with one of each exported element kind.
fn small() -> Building {
    let outline = vec![[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]];
    let mut b = Building {
        id: "box".into(),
        name: "Test box".into(),
        levels: vec![level("ground", 0.0), level("first", 3.2)],
        wall_types: vec![WallType {
            id: "ext".into(),
            name: "Block 200".into(),
            external: true,
            layers: vec![
                Layer {
                    material: "Render".into(),
                    thickness: 0.02,
                    function: LayerFunction::Finish,
                },
                Layer {
                    material: "Block".into(),
                    thickness: 0.2,
                    function: LayerFunction::Structure,
                },
            ],
        }],
        ..Default::default()
    };
    for (i, id) in ["s", "e", "n", "w"].into_iter().enumerate() {
        b.walls.push(wall(id, outline[i], outline[(i + 1) % 4]));
    }
    b.rooms.push(Room {
        id: "maid".into(),
        level: "ground".into(),
        name: "Maid's room é".into(),
        room_use: RoomUse::MaidRoom,
        boundary: outline.clone(),
        ceiling_height: Some(3.0),
        floor_finish: None,
    });
    b.doors.push(Door {
        id: "d1".into(),
        wall: "s".into(),
        offset: 2.0,
        width: 0.9,
        height: 2.1,
        operation: DoorOperation::Pocket,
        opens_into: None,
        frame_material: "Timber".into(),
        leaf_material: "Timber".into(),
        fire_rating_min: None,
    });
    b.windows.push(Window {
        id: "w1".into(),
        wall: "n".into(),
        offset: 3.0,
        width: 1.2,
        height: 1.2,
        sill: 0.9,
        operation: WindowOperation::Casement,
        panes: 2,
        frame_material: "Aluminium".into(),
        glazing: "Double".into(),
    });
    b.slabs.push(Slab {
        id: "floor".into(),
        level: "first".into(),
        outline: outline.clone(),
        holes: vec![vec![[4.0, 1.0], [5.5, 1.0], [5.5, 3.5], [4.0, 3.5]]],
        thickness: 0.2,
        top: 0.0,
        material: "Concrete".into(),
        on_grade: false,
    });
    b.roofs.push(Roof {
        id: "roof".into(),
        level: "first".into(),
        outline,
        thickness: 0.05,
        kind: RoofKind::Flat {
            fall: 0.01,
            parapet_height: 1.0,
        },
        material: "Membrane".into(),
    });
    b.stairs.push(Stair {
        id: "st".into(),
        from_level: "ground".into(),
        to_level: "first".into(),
        kind: StairKind::DogLeg,
        origin: [4.75, 1.0],
        direction_deg: 90.0,
        width: 0.7,
        risers: 18,
        going: 0.28,
        landing_depth: 1.0,
        material: "Concrete".into(),
    });
    for (id, kind) in [
        ("wc", FixtureKind::Wc),
        ("drain", FixtureKind::FloorDrain),
        ("dw", FixtureKind::Dishwasher),
    ] {
        b.fixtures.push(Fixture {
            id: id.into(),
            room: "maid".into(),
            kind,
            position: [1.0, 1.0],
            rotation_deg: 90.0,
            connections: vec![],
        });
    }
    for (id, kind) in [
        ("so", DeviceKind::Socket { amps: 13, gangs: 2 }),
        ("li", DeviceKind::Light { watts: 10.0 }),
        (
            "sw",
            DeviceKind::Switch {
                gangs: 1,
                two_way: false,
            },
        ),
        ("sd", DeviceKind::SmokeDetector),
    ] {
        b.devices.push(Device {
            id: id.into(),
            room: Some("maid".into()),
            level: None,
            kind,
            position: [2.0, 0.2],
            height: 1.0,
            load_w: 0.0,
        });
    }
    b
}

/// Parsed DATA section: (id, entity, argument text).
fn entities(text: &str) -> Vec<(u32, String, String)> {
    let data = text
        .split_once("\nDATA;\n")
        .and_then(|(_, rest)| rest.split_once("ENDSEC;\nEND-ISO-10303-21;\n"))
        .expect("DATA section and trailer")
        .0;
    data.lines()
        .map(|line| {
            let (id, rest) = line.split_once('=').expect("#n=");
            let id = id.strip_prefix('#').unwrap().parse().unwrap();
            let (name, args) = rest.split_once('(').expect("ENTITY(");
            assert!(args.ends_with(");"), "{line}");
            (id, name.into(), args[..args.len() - 2].into())
        })
        .collect()
}

/// Splits the text outside string literals, returning (references, balanced, first arg).
fn scan(args: &str) -> (Vec<u32>, bool, String) {
    let (mut refs, mut depth, mut ok) = (vec![], 0_i32, true);
    let mut in_string = false;
    let bytes = args.as_bytes();
    let mut i = 0;
    let mut first = None;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 1;
                } else {
                    in_string = false;
                }
            }
        } else {
            match c {
                b'\'' => in_string = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    ok &= depth >= 0;
                }
                b',' if depth == 0 && first.is_none() => first = Some(i),
                b'#' => {
                    let digits: String = args[i + 1..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    refs.push(digits.parse().unwrap());
                }
                _ => {}
            }
        }
        i += 1;
    }
    let first = args[..first.unwrap_or(args.len())].to_string();
    (refs, ok && depth == 0 && !in_string, first)
}

fn check_syntax(text: &str) -> BTreeMap<String, usize> {
    assert!(text.starts_with("ISO-10303-21;\nHEADER;\n"));
    assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
    assert!(text.contains(NOT_FOR_CONSTRUCTION));
    let ents = entities(text);
    let defined: BTreeSet<u32> = ents.iter().map(|e| e.0).collect();
    assert_eq!(defined.len(), ents.len(), "instance names are unique");
    let mut counts = BTreeMap::new();
    let mut guids = BTreeSet::new();
    for (id, name, args) in &ents {
        assert!(
            name.starts_with("IFC")
                && name
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        );
        let (refs, balanced, first) = scan(args);
        assert!(balanced, "#{id} unbalanced: {args}");
        for r in refs {
            assert!(defined.contains(&r), "#{id} references undefined #{r}");
        }
        let g = first.trim_matches('\'');
        if first.len() == 24 && first.starts_with('\'') && g.len() == 22 {
            assert!(matches!(g.as_bytes()[0], b'0'..=b'3'), "{g}");
            assert!(
                g.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$')
            );
            assert!(guids.insert(g.to_string()), "duplicate GlobalId {g}");
        }
        *counts.entry(name.clone()).or_insert(0) += 1;
    }
    let rooted: usize = counts
        .iter()
        .filter(|(n, _)| {
            n.starts_with("IFCREL")
                || matches!(
                    n.as_str(),
                    "IFCPROJECT"
                        | "IFCSITE"
                        | "IFCBUILDING"
                        | "IFCBUILDINGSTOREY"
                        | "IFCSPACE"
                        | "IFCWALL"
                        | "IFCWALLTYPE"
                        | "IFCSLAB"
                        | "IFCCOLUMN"
                        | "IFCBEAM"
                        | "IFCFOOTING"
                        | "IFCGRID"
                        | "IFCROOF"
                        | "IFCSTAIR"
                        | "IFCDOOR"
                        | "IFCWINDOW"
                        | "IFCOPENINGELEMENT"
                        | "IFCPROPERTYSET"
                        | "IFCELEMENTQUANTITY"
                        | "IFCSANITARYTERMINAL"
                        | "IFCWASTETERMINAL"
                        | "IFCELECTRICAPPLIANCE"
                        | "IFCOUTLET"
                        | "IFCLIGHTFIXTURE"
                        | "IFCSWITCHINGDEVICE"
                        | "IFCSENSOR"
                        | "IFCFAN"
                        | "IFCAIRTERMINAL"
                        | "IFCALARM"
                )
        })
        .map(|(_, c)| c)
        .sum();
    assert_eq!(guids.len(), rooted, "every rooted entity has a GlobalId");
    counts
}

#[test]
fn output_is_deterministic() {
    let b = small();
    let a = write_ifc(&b, &IfcOptions::default()).unwrap();
    assert_eq!(a, write_ifc(&b, &IfcOptions::default()).unwrap());
    let other = IfcOptions {
        timestamp: "2026-12-19T00:00:00".into(),
        ..Default::default()
    };
    let c = write_ifc(&b, &other).unwrap();
    assert_ne!(a, c);
    assert_eq!(
        a.split_once("DATA;").unwrap().1,
        c.split_once("DATA;").unwrap().1
    );
}

#[test]
fn entity_counts_for_small_building() {
    let text = write_ifc(&small(), &IfcOptions::default()).unwrap();
    // Kept for the external validator (see the w11-ifc report).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ifc-smoke");
    let _ =
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("small.ifc"), &text));
    let n = check_syntax(&text);
    let count = |e: &str| n.get(e).copied().unwrap_or(0);
    for (entity, expected) in [
        ("IFCPROJECT", 1),
        ("IFCSITE", 1),
        ("IFCBUILDING", 1),
        ("IFCBUILDINGSTOREY", 2),
        ("IFCSPACE", 1),
        ("IFCWALL", 4 + 4), // four walls and four parapets
        ("IFCWALLTYPE", 1),
        ("IFCMATERIALLAYERSETUSAGE", 1),
        ("IFCMATERIALLAYER", 2),
        ("IFCOPENINGELEMENT", 2),
        ("IFCRELVOIDSELEMENT", 2),
        ("IFCRELFILLSELEMENT", 2),
        ("IFCDOOR", 1),
        ("IFCWINDOW", 1),
        ("IFCSLAB", 2), // floor and roof deck
        ("IFCARBITRARYPROFILEDEFWITHVOIDS", 2),
        ("IFCROOF", 1),
        ("IFCSTAIR", 1),
        ("IFCSANITARYTERMINAL", 1),
        ("IFCWASTETERMINAL", 1),
        ("IFCELECTRICAPPLIANCE", 1),
        ("IFCOUTLET", 1),
        ("IFCLIGHTFIXTURE", 1),
        ("IFCSWITCHINGDEVICE", 1),
        ("IFCSENSOR", 1),
        ("IFCPROPERTYSET", 1),
        ("IFCELEMENTQUANTITY", 1),
        ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 2),
        ("IFCRELREFERENCEDINSPATIALSTRUCTURE", 1),
        // project-site, site-building, building-storeys, storey-spaces, roof parts
        ("IFCRELAGGREGATES", 5),
        ("IFCSIUNIT", 4),
    ] {
        assert_eq!(count(entity), expected, "{entity}");
    }
    assert!(text.contains("'Maid''s room \\X2\\00E9\\X0\\'"));
    assert!(text.contains(".USERDEFINED.,'POCKET'"));
    assert!(
        text.contains("IFCMATERIALLAYERSETUSAGE(") && text.contains(".AXIS2.,.NEGATIVE.,0.11,$")
    );
    assert!(text.contains("IFCQUANTITYAREA('GrossFloorArea',$,$,24.,$)"));
    assert!(text.contains(".HALF_TURN_STAIR."));
}

#[test]
fn invalid_input_is_reported_with_code() {
    let mut b = small();
    b.walls[0].wall_type = "missing".into();
    let e = write_ifc(&b, &IfcOptions::default()).unwrap_err();
    assert_eq!(e.code().code, "E-IFC-001");
    assert!(matches!(&e, IfcError::Invalid { element, .. } if element == "s"));

    let mut b = small();
    b.doors[0].width = f64::NAN;
    assert!(write_ifc(&b, &IfcOptions::default()).is_err());

    let mut b = small();
    b.windows[0].offset = f64::INFINITY;
    let e = write_ifc(&b, &IfcOptions::default()).unwrap_err();
    assert!(e.to_string().contains("finite"), "{e}");

    let mut b = small();
    b.fixtures[1].id = "wc".into();
    assert!(write_ifc(&b, &IfcOptions::default()).is_err());

    let mut b = small();
    b.walls[1].end = b.walls[1].start;
    assert!(write_ifc(&b, &IfcOptions::default()).is_err());
}

#[test]
fn villa_exports_cleanly() {
    use std::{fs, path::Path};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/build.toml");
    let model = vastu_schema::validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap())
        .unwrap();
    let cache = std::env::temp_dir().join(format!("vastu-ifc-villa-{}", std::process::id()));
    let out = vastu_build::build(
        vastu_build::plan(&model, root.join("examples/villa")),
        vastu_build::BuildOptions {
            jobs: 1,
            cache_dir: cache.clone(),
            ..Default::default()
        },
    );
    let b = out.building.unwrap();
    let text = write_ifc(&b, &IfcOptions::default()).unwrap();
    let n = check_syntax(&text);
    assert_eq!(n["IFCBUILDINGSTOREY"], b.levels.len());
    assert_eq!(n["IFCSPACE"], b.rooms.len());
    assert_eq!(n["IFCDOOR"], b.doors.len());
    assert_eq!(n["IFCWINDOW"], b.windows.len());
    assert_eq!(n["IFCOPENINGELEMENT"], b.doors.len() + b.windows.len());
    assert_eq!(n["IFCSTAIR"], b.stairs.len());
    let st = b.structure.as_ref().expect("villa has a structure");
    assert_eq!(n["IFCCOLUMN"], st.columns.len());
    assert_eq!(n["IFCBEAM"], st.beams.len());
    assert_eq!(n["IFCFOOTING"], st.footings.len());
    assert_eq!(n["IFCGRID"], 1);
    assert_eq!(n["IFCGRIDAXIS"], st.grid.len());
    assert!(text.contains("Pset_VastuReinforcement"));
    assert!(text.contains(".BASESLAB."));
    assert!(n["IFCWALL"] >= b.walls.len());
    assert_eq!(text, write_ifc(&b, &IfcOptions::default()).unwrap());
    let _ = fs::remove_dir_all(cache);
}

#[test]
fn one_bay_structure_in_ifc() {
    use vastu_bim::*;
    let mut b = small();
    b.site = Some(Site {
        plot: vec![[-5.0, -5.0], [15.0, -5.0], [15.0, 12.0], [-5.0, 12.0]],
        plot_number: Some("P1".into()),
        ground_level: 4.35,
        ..Default::default()
    });
    let col = |id: &str, at: P2| Column {
        id: id.into(),
        line: id.into(),
        level: "first".into(),
        at,
        grid: None,
        base: 3.2,
        top: 6.4,
        section: Section::Rect { b: 0.3, h: 0.4 },
        rotation_deg: 90.0,
    };
    b.structure = Some(Structure {
        grid: vec![
            GridAxis {
                name: "A".into(),
                direction: GridDirection::X,
                offset: 0.0,
            },
            GridAxis {
                name: "1".into(),
                direction: GridDirection::Y,
                offset: 0.0,
            },
        ],
        columns: vec![col("c1", [0.0, 0.0]), col("c2", [6.0, 0.0])],
        beams: vec![Beam {
            id: "b1".into(),
            kind: BeamKind::Floor,
            level: "first".into(),
            start: [0.0, 0.0],
            end: [6.0, 0.0],
            top: 6.4,
            b: 0.3,
            h: 0.5,
            supports: vec![],
        }],
        footings: vec![
            Footing {
                id: "f1".into(),
                shape: FootingShape::Isolated { l: 1.6, w: 1.6 },
                at: [0.0, 0.0],
                thickness: 0.5,
                bottom: -1.5,
                supports: vec!["c1".into()],
            },
            Footing {
                id: "f2".into(),
                shape: FootingShape::Strip {
                    path: vec![[0.0, 0.0], [6.0, 0.0]],
                    width: 0.8,
                },
                at: [0.0, 0.0],
                thickness: 0.4,
                bottom: -1.5,
                supports: vec![],
            },
        ],
        rebar: vec![RebarSet {
            mark: "c1-b1".into(),
            host: "c1".into(),
            diameter_mm: 16,
            shape_code: "00".into(),
            count: 8,
            spacing_mm: None,
            cut_length_mm: 3000,
            layer: "main".into(),
        }],
        ..Default::default()
    });
    let text = write_ifc(&b, &IfcOptions::default()).unwrap();
    let n = check_syntax(&text);
    assert_eq!(n["IFCCOLUMN"], 2);
    assert_eq!(n["IFCBEAM"], 1);
    assert_eq!(n["IFCFOOTING"], 2);
    assert!(text.contains(".PAD_FOOTING.") && text.contains(".STRIP_FOOTING."));
    assert!(text.contains("'P1'") && text.contains(",4.35,'P1'"));
    // 8 x 3.0 m of 16 mm bar = 24 m x 1.5783 kg/m = 37.88 kg
    assert!(
        text.contains("IFCREAL(37.88"),
        "{}",
        text.lines()
            .find(|l| l.contains("TotalMassKg"))
            .unwrap_or("")
    );
    assert_eq!(text, write_ifc(&b, &IfcOptions::default()).unwrap());
    // a reinforcement host that is not a member is rejected
    b.structure.as_mut().unwrap().rebar[0].host = "nope".into();
    assert!(write_ifc(&b, &IfcOptions::default()).is_err());
}
