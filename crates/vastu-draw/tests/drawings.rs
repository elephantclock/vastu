#![allow(clippy::disallowed_methods)] // test-only expectations; build code uses vastu_math
//! Generator, writer and format tests for `vastu-draw` using the two-room sample building.

#[path = "../examples/common/house.rs"]
mod house;

use std::collections::BTreeMap;

use vastu_bim::{Building, Compass, Door, Level, Roof, RoofKind, Stair, StairKind};
use vastu_draw::{
    Align, Orientation, Paper, ScheduleKind, Shape, Sheet, SheetInfo, View, dxf, elevation, pdf,
    plan, schedule, section, svg,
};

fn info(paper: Paper, scale: u32) -> SheetInfo {
    SheetInfo {
        project: "Two-room house".into(),
        title: "Ground floor plan".into(),
        id: "A101".into(),
        scale,
        paper,
        orientation: Orientation::Landscape,
        date: "2026-12-19".into(),
        revision: "P01".into(),
        status: String::new(),
        revisions: vec![],
        unverified_rules: vec!["Clearances need verification".into()],
        notes: vec![],
    }
}

fn ground_plan(building: &Building) -> View {
    plan(building, "ground", 1.2, 50, None).expect("plan")
}

fn texts(view: &View, layer: &str) -> Vec<(String, vastu_draw::Text)> {
    view.entities
        .iter()
        .filter(|e| e.layer == layer)
        .filter_map(|e| match &e.shape {
            Shape::Text(t) => Some((t.value.clone(), t.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn every_generator_is_deterministic() {
    let b = house::two_room();
    assert_eq!(ground_plan(&b), ground_plan(&b));
    assert_eq!(
        plan(&b, "ground", 1.2, 50, Some(1.0)).unwrap(),
        plan(&b, "ground", 1.2, 50, Some(1.0)).unwrap()
    );
    let (from, to) = ([-0.5, 2.25], [7.5, 2.25]);
    assert_eq!(
        section(&b, from, to, 50).unwrap(),
        section(&b, from, to, 50).unwrap()
    );
    for facing in [Compass::North, Compass::East, Compass::South, Compass::West] {
        assert_eq!(
            elevation(&b, facing, 50).unwrap(),
            elevation(&b, facing, 50).unwrap()
        );
    }
    for kind in [
        ScheduleKind::Rooms,
        ScheduleKind::Doors,
        ScheduleKind::Windows,
        ScheduleKind::Fixtures,
        ScheduleKind::Devices,
    ] {
        assert_eq!(schedule(&b, kind).unwrap(), schedule(&b, kind).unwrap());
    }
    let sheet = || Sheet::new(info(Paper::A3, 50), ground_plan(&b)).unwrap();
    assert_eq!(svg(&sheet()).unwrap(), svg(&sheet()).unwrap());
    assert_eq!(dxf(&sheet()).unwrap(), dxf(&sheet()).unwrap());
    assert_eq!(pdf(&[sheet()]).unwrap(), pdf(&[sheet()]).unwrap());
}

#[test]
fn dimension_text_matches_geometry() {
    let b = house::two_room();
    let view = ground_plan(&b);
    let mut labels = Vec::new();
    for entity in &view.entities {
        if let Shape::Dimension(d) = &entity.shape {
            let dx = d.to[0] - d.from[0];
            let dy = d.to[1] - d.from[1];
            let millimetres = (dx.hypot(dy) * 1000.0).round();
            assert_eq!(d.label(), format!("{millimetres:.0}"));
            labels.push(d.label());
        }
    }
    // Overall chain on the south and east, opening chain pieces, internal room spans.
    for expected in ["7000", "4500", "1600", "900", "2400", "4600"] {
        assert!(labels.iter().any(|l| l == expected), "missing {expected}");
    }
    // The DXF writer exposes the same text as TEXT entities on the dimension layer.
    let sheet = Sheet::new(info(Paper::A3, 50), view).unwrap();
    let doc = Dxf::parse(&dxf(&sheet).unwrap());
    let dim_text: Vec<_> = doc
        .entities
        .iter()
        .filter(|e| e.kind == "TEXT" && e.layer == "A-ANNO-DIMS")
        .map(|e| e.value(1).to_owned())
        .collect();
    for label in labels {
        assert!(dim_text.contains(&label), "DXF lacks dimension {label}");
    }
}

#[test]
fn door_swing_radius_equals_door_width() {
    let b = house::two_room();
    let view = ground_plan(&b);
    let door: &Door = &b.doors[0];
    let arcs: Vec<_> = view
        .entities
        .iter()
        .filter(|e| e.layer == "A-DOOR")
        .filter_map(|e| match e.shape {
            Shape::Arc {
                radius, sweep_deg, ..
            } => Some((radius, sweep_deg)),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    assert!((arcs[0].0 - door.width).abs() < 1e-9);
    assert!((arcs[0].1.abs() - 90.0).abs() < 1e-9);
    // And in the DXF the ARC radius (group 40) survives at model scale.
    let sheet = Sheet::new(info(Paper::A3, 50), view).unwrap();
    let doc = Dxf::parse(&dxf(&sheet).unwrap());
    let radii: Vec<f64> = doc
        .entities
        .iter()
        .filter(|e| e.kind == "ARC" && e.layer == "A-DOOR")
        .map(|e| e.value(40).parse().unwrap())
        .collect();
    assert_eq!(radii.len(), 1);
    assert!((radii[0] - door.width).abs() < 1e-6, "{radii:?}");
}

#[test]
fn room_tag_area_equals_gross_area() {
    let b = house::two_room();
    let view = ground_plan(&b);
    let tags = texts(&view, "A-AREA-IDEN");
    for room in &b.rooms {
        let area = format!("{:.2} m²", room.gross_area());
        assert!(
            tags.iter().any(|(v, _)| v.contains(&area)),
            "no tag with {area} for {}",
            room.id
        );
        assert!(tags.iter().any(|(v, _)| v == &room.name));
        assert!(tags.iter().any(|(v, _)| v.contains("CH 2.75 m")));
    }
}

#[test]
fn room_tags_do_not_overlap() {
    let b = house::two_room();
    let view = ground_plan(&b);
    let boxes: Vec<[f64; 4]> = texts(&view, "A-AREA-IDEN")
        .iter()
        .map(|(v, t)| {
            let w = 0.5 * t.height * v.chars().count() as f64;
            assert_eq!(t.align, Align::Centre);
            [
                t.at[0] - w / 2.0,
                t.at[1],
                t.at[0] + w / 2.0,
                t.at[1] + t.height,
            ]
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
            assert!(apart, "tag boxes overlap: {a:?} {b:?}");
        }
    }
}

#[test]
fn pdf_pages_and_media_boxes_follow_paper_size() {
    let b = house::two_room();
    let papers = [Paper::A4, Paper::A3, Paper::A2, Paper::A1, Paper::A0];
    let sheets: Vec<_> = papers
        .iter()
        .map(|p| Sheet::new(info(*p, 100), ground_plan_at(&b, 100)).unwrap())
        .collect();
    let bytes = pdf(&sheets).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with("%PDF-"));
    assert_eq!(text.matches("/Type /Page ").count(), papers.len());
    assert!(text.contains(&format!("/Count {}", papers.len())));
    let boxes: Vec<Vec<f64>> = text
        .split("/MediaBox [")
        .skip(1)
        .map(|rest| {
            rest.split(']')
                .next()
                .unwrap()
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(boxes.len(), papers.len());
    for (paper, mb) in papers.iter().zip(&boxes) {
        let [w, h] = paper.size_mm(Orientation::Landscape);
        let points = |mm: f64| mm / 25.4 * 72.0;
        assert_eq!(&mb[..2], &[0.0, 0.0]);
        assert!((mb[2] - points(w)).abs() < 0.01, "{paper:?} {mb:?}");
        assert!((mb[3] - points(h)).abs() < 0.01, "{paper:?} {mb:?}");
    }
}

fn ground_plan_at(building: &Building, scale: u32) -> View {
    plan(building, "ground", 1.2, scale, None).expect("plan")
}

#[test]
fn dxf_parses_back_with_layers_and_entities() {
    let b = house::two_room();
    let sheet = Sheet::new(info(Paper::A3, 50), ground_plan(&b)).unwrap();
    let doc = Dxf::parse(&dxf(&sheet).unwrap());
    assert_eq!(doc.version, "AC1027");
    for layer in [
        "A-WALL",
        "A-WALL-HATCH",
        "A-DOOR",
        "A-GLAZ",
        "A-ANNO-DIMS",
        "A-AREA-IDEN",
        "P-SANR",
        "E-LITE",
    ] {
        assert!(doc.layers.iter().any(|l| l == layer), "layer {layer}");
    }
    let count = |kind: &str| doc.entities.iter().filter(|e| e.kind == kind).count();
    assert!(count("LWPOLYLINE") > 50);
    assert_eq!(count("ARC"), 1);
    assert_eq!(count("INSERT"), 3); // WC, basin, light
    assert!(count("HATCH") >= 4);
    assert!(count("CIRCLE") <= 5);
    assert!(count("TEXT") > 20);
    // Every entity layer is declared and every INSERT references a BLOCK.
    for e in &doc.entities {
        assert!(
            doc.layers.contains(&e.layer),
            "undeclared layer {}",
            e.layer
        );
        if e.kind == "INSERT" {
            assert!(
                doc.blocks.contains(&e.value(2).to_owned()),
                "block {}",
                e.value(2)
            );
        }
    }
    for name in ["WC", "BASIN", "LIGHT"] {
        assert!(doc.blocks.iter().any(|b| b.ends_with(name)), "block {name}");
    }
    assert!(doc.ended);
}

#[test]
fn svg_is_well_formed() {
    let b = house::two_room();
    let (from, to) = ([-0.5, 2.25], [7.5, 2.25]);
    let views = [
        ground_plan(&b),
        section(&b, from, to, 50).unwrap(),
        elevation(&b, Compass::South, 50).unwrap(),
    ];
    for view in views {
        let sheet = Sheet::new(info(Paper::A3, 50), view).unwrap();
        well_formed(&svg(&sheet).unwrap());
    }
    let table = Sheet::with_table(
        info(Paper::A3, 50),
        schedule(&b, ScheduleKind::Rooms).unwrap(),
    )
    .unwrap();
    well_formed(&svg(&table).unwrap());
}

#[test]
fn schedules_list_every_element() {
    let b = house::two_room();
    assert_eq!(
        schedule(&b, ScheduleKind::Rooms).unwrap().rows.len(),
        b.rooms.len()
    );
    assert_eq!(
        schedule(&b, ScheduleKind::Doors).unwrap().rows.len(),
        b.doors.len()
    );
    assert_eq!(
        schedule(&b, ScheduleKind::Windows).unwrap().rows.len(),
        b.windows.len()
    );
    assert_eq!(
        schedule(&b, ScheduleKind::Fixtures).unwrap().rows.len(),
        b.fixtures.len()
    );
}

#[test]
fn invalid_inputs_return_coded_errors() {
    let b = house::two_room();
    let err = plan(&b, "missing", 1.2, 50, None).unwrap_err().to_string();
    assert!(err.starts_with("E-DRAW-"), "{err}");
    let err = plan(&b, "ground", 99.0, 50, None).unwrap_err().to_string();
    assert!(err.starts_with("E-DRAW-"), "{err}");
    // A plan at 1:1 cannot fit an A4 sheet.
    let err = Sheet::new(info(Paper::A4, 1), ground_plan_at(&b, 1)).unwrap_err();
    assert!(err.to_string().starts_with("E-DRAW-003"), "{err}");
}

fn with_roof(parapet_height: f64) -> Building {
    let mut b = house::two_room();
    b.levels.push(Level {
        id: "roof".into(),
        name: "Roof".into(),
        elevation: 3.0,
        height: 3.0,
    });
    b.roofs.push(Roof {
        id: "roof".into(),
        level: "roof".into(),
        outline: vec![[0.0, 0.0], [7.0, 0.0], [7.0, 4.5], [0.0, 4.5]],
        thickness: 0.1,
        kind: RoofKind::Flat {
            fall: 0.01,
            parapet_height,
        },
        material: "Membrane".into(),
    });
    b
}

fn points(view: &View, layer: &str) -> Vec<[f64; 2]> {
    view.entities
        .iter()
        .filter(|e| e.layer == layer)
        .flat_map(|e| match &e.shape {
            Shape::Polyline { points, .. } => points.clone(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn parapet_is_drawn_in_roof_plan_and_elevation() {
    let b = with_roof(1.1);
    let view = plan(&b, "roof", 1.2, 50, None).expect("roof plan");
    let hatch = view
        .entities
        .iter()
        .find_map(|e| match &e.shape {
            Shape::Hatch { rings, .. } => Some(rings.clone()),
            _ => None,
        })
        .expect("parapet hatch");
    assert_eq!(hatch.len(), 2, "outline and inner edge");
    let width = |r: &Vec<[f64; 2]>| {
        r.iter().map(|p| p[0]).fold(f64::MIN, f64::max)
            - r.iter().map(|p| p[0]).fold(f64::MAX, f64::min)
    };
    assert!((width(&hatch[0]) - 7.0).abs() < 1e-9);
    assert!((width(&hatch[1]) - 6.6).abs() < 1e-9, "0.2 m thick parapet");
    for facing in [Compass::South, Compass::East] {
        let view = elevation(&b, facing, 50).expect("elevation");
        let top = points(&view, "A-WALL")
            .iter()
            .map(|p| p[1])
            .fold(f64::MIN, f64::max);
        assert!((top - 4.1).abs() < 1e-6, "{facing:?}: parapet top {top}");
    }
    let cut = section(&b, [-1.0, 2.25], [8.0, 2.25], 50).expect("section");
    let top = points(&cut, "A-SECT")
        .iter()
        .map(|p| p[1])
        .fold(f64::MIN, f64::max);
    assert!((top - 4.1).abs() < 1e-6, "section parapet top {top}");
}

#[test]
fn nearer_wall_hides_farther_openings_in_elevation() {
    let mut b = house::two_room();
    let glazing = |b: &Building| {
        let view = elevation(b, Compass::South, 50).expect("elevation");
        view.entities.iter().filter(|e| e.layer == "A-GLAZ").count()
    };
    assert!(glazing(&b) > 0, "south window visible");
    let mut screen = b.walls[0].clone();
    screen.id = "screen".into();
    screen.start = [0.5, -5.0];
    screen.end = [6.5, -5.0];
    b.walls.push(screen);
    assert_eq!(glazing(&b), 0, "window is behind the nearer wall");
}

#[test]
fn section_across_a_stair_well_succeeds() {
    let mut b = with_roof(0.0);
    b.stairs.push(Stair {
        id: "stair".into(),
        from_level: "ground".into(),
        to_level: "roof".into(),
        kind: StairKind::Straight,
        origin: [1.0, 1.0],
        direction_deg: 90.0,
        width: 1.0,
        risers: 16,
        going: 0.25,
        landing_depth: 0.0,
        material: "Concrete".into(),
    });
    let cut = section(&b, [8.0, 2.0], [-1.0, 2.0], 50).expect("section through stair");
    assert!(cut.entities.iter().any(|e| e.layer == "A-STAIR"));
    for e in &cut.entities {
        if let Shape::Hatch { rings, .. } = &e.shape {
            assert!(rings.iter().all(|r| r.len() >= 3));
        }
    }
}

/// Minimal XML well-formedness check: balanced tags, quoted attributes, escaped text.
fn well_formed(xml: &str) {
    let mut stack: Vec<&str> = Vec::new();
    let mut rest = xml;
    let mut roots = 0;
    while let Some(open) = rest.find('<') {
        assert!(!rest[..open].contains('>'), "stray '>' in text");
        assert!(
            !rest[..open].contains('&')
                || rest[..open].matches('&').count() == rest[..open].matches(';').count()
        );
        let close = rest[open..].find('>').expect("unterminated tag") + open;
        let tag = &rest[open + 1..close];
        assert_eq!(
            tag.matches('"').count() % 2,
            0,
            "unbalanced quotes in <{tag}>"
        );
        if tag.starts_with('?') {
        } else if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(stack.pop(), Some(name.trim()), "mismatched </{name}>");
        } else {
            let name = tag.split([' ', '/']).next().unwrap();
            assert!(!name.is_empty());
            if stack.is_empty() {
                roots += 1;
            }
            if !tag.ends_with('/') {
                stack.push(name);
            }
        }
        rest = &rest[close + 1..];
    }
    assert!(stack.is_empty(), "unclosed {stack:?}");
    assert_eq!(roots, 1);
}

struct Entity {
    kind: String,
    layer: String,
    codes: Vec<(i32, String)>,
}

impl Entity {
    fn value(&self, code: i32) -> &str {
        &self
            .codes
            .iter()
            .find(|(c, _)| *c == code)
            .expect("group code")
            .1
    }
}

#[derive(Default)]
struct Dxf {
    version: String,
    layers: Vec<String>,
    blocks: Vec<String>,
    entities: Vec<Entity>,
    ended: bool,
}

impl Dxf {
    /// Parse ASCII DXF group-code/value pairs into layers, blocks and ENTITIES records.
    fn parse(text: &str) -> Self {
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len() % 2, 0, "odd number of lines");
        let pairs: Vec<(i32, String)> = lines
            .chunks(2)
            .map(|c| {
                (
                    c[0].trim().parse().expect("group code"),
                    c[1].trim().to_owned(),
                )
            })
            .collect();
        let mut doc = Dxf::default();
        let mut section = String::new();
        let mut table = String::new();
        let mut current: Option<Entity> = None;
        let mut records: BTreeMap<&str, usize> = BTreeMap::new();
        let mut i = 0;
        while i < pairs.len() {
            let (code, value) = &pairs[i];
            if *code == 0 {
                if let Some(e) = current.take() {
                    doc.entities.push(e);
                }
                match value.as_str() {
                    "SECTION" => {
                        section = pairs[i + 1].1.clone();
                        i += 1;
                    }
                    "ENDSEC" => section.clear(),
                    "EOF" => doc.ended = true,
                    "TABLE" => table = pairs[i + 1].1.clone(),
                    "ENDTAB" => table.clear(),
                    "LAYER" if section == "TABLES" && table == "LAYER" => {
                        let name = pairs[i..].iter().find(|p| p.0 == 2).unwrap();
                        doc.layers.push(name.1.clone());
                    }
                    "BLOCK" if section == "BLOCKS" => {
                        let name = pairs[i..].iter().find(|p| p.0 == 2).unwrap();
                        doc.blocks.push(name.1.clone());
                    }
                    kind if section == "ENTITIES" => {
                        *records.entry("n").or_default() += 1;
                        current = Some(Entity {
                            kind: kind.to_owned(),
                            layer: String::new(),
                            codes: Vec::new(),
                        });
                    }
                    _ => {}
                }
            } else if section == "HEADER" && *code == 1 && doc.version.is_empty() {
                doc.version = value.clone();
            } else if let Some(e) = current.as_mut() {
                if *code == 8 {
                    e.layer = value.clone();
                }
                e.codes.push((*code, value.clone()));
            }
            i += 1;
        }
        doc
    }
}
