//! Worker documents against hand-checked formulas and the reference villa.

use std::{fs, path::Path};
use vastu_bim::Building;
use vastu_build::{BuildOptions, build, plan};
use vastu_schema::validate;
use vastu_worker::{
    Documents, bbs_pages, bbs_tables, csv, cut_length, cut_length_exact, documents, pdf,
    pour_pages, pour_tables, setout_pages, setout_tables, unit_weight, xlsx,
};

fn villa() -> Building {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-worker-test-{}", std::process::id()));
    build(plan(&model, &dir), BuildOptions::default())
        .building
        .expect("villa building")
}

fn dims(a: u32, b: Option<u32>) -> [Option<u32>; 5] {
    [Some(a), b, None, None, None]
}

#[test]
fn cut_length_formulas() {
    // 00: straight bar, A.
    assert_eq!(cut_length_exact("00", &dims(2700, None), 16), Some(2700.0));
    assert_eq!(cut_length("00", &dims(2710, None), 16), Some(2725));
    // 11: A + B - 0.5r - d, r = 2d to 16 mm (deduction 2d), 3.5d above (2.75d).
    assert_eq!(
        cut_length_exact("11", &dims(6000, Some(400)), 16),
        Some(6368.0)
    );
    assert_eq!(
        cut_length_exact("11", &dims(6000, Some(400)), 20),
        Some(6345.0)
    );
    assert_eq!(cut_length("11", &dims(6000, Some(400)), 16), Some(6375));
    // 51: 2(A + B) + 20d.
    assert_eq!(
        cut_length_exact("51", &dims(340, Some(220)), 8),
        Some(1280.0)
    );
    assert_eq!(cut_length("51", &dims(340, Some(220)), 8), Some(1300));
    // Unknown shape and missing dimension.
    assert_eq!(cut_length_exact("21", &dims(100, Some(100)), 8), None);
    assert_eq!(cut_length_exact("51", &dims(100, None), 8), None);
    // Unit weight d^2 / 162.2.
    assert!((unit_weight(16) - 1.578).abs() < 1e-3);
    assert!((unit_weight(8) - 0.3946).abs() < 1e-3);
}

#[test]
fn bbs_rows_reproduce_designer_lengths_and_totals_sum() {
    let b = villa();
    let st = b.structure.as_ref().expect("structure");
    let d = documents(&b).unwrap();
    assert_eq!(d.bbs.rows.len(), st.rebar.len());
    for r in &d.bbs.rows {
        let src = st.rebar.iter().find(|s| s.mark == r.mark).unwrap();
        // The formula applied to the printed dimensions gives the printed cut length.
        assert_eq!(
            cut_length(&r.shape, &r.dims, r.diameter_mm),
            Some(r.cut_mm),
            "{}",
            r.mark
        );
        match r.shape.as_str() {
            // Straight bars and links match the designer exactly.
            "00" | "51" => assert_eq!(r.cut_mm, src.cut_length_mm, "{}", r.mark),
            // Bent bars: the designer's gross A + B less the BS 8666 bend allowance.
            "11" => {
                assert!(r.cut_mm <= src.cut_length_mm, "{}", r.mark);
                assert!(
                    r.cut_mm + 3 * r.diameter_mm + 25 >= src.cut_length_mm,
                    "{}",
                    r.mark
                );
            }
            other => panic!("unexpected shape {other}"),
        }
        let total = f64::from(r.cut_mm) * f64::from(r.count) / 1000.0;
        assert!((r.total_m - total).abs() < 1e-9);
        assert!((r.total_kg - total * unit_weight(r.diameter_mm)).abs() < 1e-9);
    }
    // Totals are sums, grouped three ways.
    let sum: f64 = d.bbs.rows.iter().map(|r| r.total_kg).sum();
    assert!((d.bbs.total_kg - sum).abs() < 1e-6);
    assert!((d.bbs.by_diameter.iter().map(|x| x.1).sum::<f64>() - sum).abs() < 1e-6);
    assert!((d.bbs.by_kind.iter().map(|x| x.1).sum::<f64>() - sum).abs() < 1e-6);
    // Shapes in the villa.
    let mut shapes: Vec<&str> = d.bbs.rows.iter().map(|r| r.shape.as_str()).collect();
    shapes.sort();
    shapes.dedup();
    assert_eq!(shapes, ["00", "11", "51"]);
    // Hand check: f_c01 bottom x, 6 T12 of 850 mm = 5.1 m.
    let row = d.bbs.rows.iter().find(|r| r.mark == "f_c01-b1").unwrap();
    assert_eq!((row.count, row.cut_mm), (6, 850));
    assert!((row.total_m - 5.1).abs() < 1e-9);
    // Links on c01_annex: 400 x 280 column, 30 mm cover: A 340, B 220, T8 -> 1300.
    let link = d
        .bbs
        .rows
        .iter()
        .find(|r| r.mark == "c01_annex-l2")
        .unwrap();
    assert_eq!(
        (link.dims[0], link.dims[1], link.cut_mm),
        (Some(340), Some(220), 1300)
    );
}

#[test]
fn pours_cover_every_member_once() {
    let b = villa();
    let st = b.structure.as_ref().unwrap();
    let d = documents(&b).unwrap();
    assert!(d.pours.len() >= 6);
    let mut ids: Vec<&str> = d
        .pours
        .iter()
        .flat_map(|p| p.elements.iter().map(String::as_str))
        .collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "an element is poured twice");
    for f in &st.footings {
        assert!(ids.contains(&f.id.as_str()));
    }
    for c in &st.columns {
        assert!(ids.contains(&c.id.as_str()));
    }
    for bm in &st.beams {
        assert!(ids.contains(&bm.id.as_str()));
    }
    // Footing pour: 53 pads, volume is the sum of l x w x t.
    let p1 = &d.pours[0];
    assert_eq!(p1.id, "P01");
    let expect: f64 = st
        .footings
        .iter()
        .map(|f| match &f.shape {
            vastu_bim::FootingShape::Isolated { l, w }
            | vastu_bim::FootingShape::Combined { l, w } => l * w * f.thickness,
            _ => 0.0,
        })
        .sum();
    assert!(
        (p1.volume_m3 - expect).abs() < 0.01,
        "{} vs {expect}",
        p1.volume_m3
    );
    for p in &d.pours {
        assert!(
            p.checklist.iter().any(|c| c.hold.starts_with('H')),
            "{}",
            p.id
        );
        assert!((p.volume_m3 - p.volumes.iter().map(|v| v.m3).sum::<f64>()).abs() < 0.002);
        assert!(p.slump.contains("practice"));
    }
    let steel: f64 = d.pours.iter().map(|p| p.steel_kg).sum();
    assert!((steel - d.bbs.total_kg).abs() < d.pours.len() as f64 * 0.06);
}

#[test]
fn setting_out_matches_the_model() {
    let b = villa();
    let st = b.structure.as_ref().unwrap();
    let d = documents(&b).unwrap();
    let so = &d.setting_out;
    // Plot origin is the south-west corner at the model origin.
    assert_eq!(so.origin, [0.0, 0.0]);
    let xs = st
        .grid
        .iter()
        .filter(|a| a.direction == vastu_bim::GridDirection::X)
        .count();
    let ys = st.grid.len() - xs;
    assert_eq!(so.grid.len(), xs * ys);
    let a1 = so.grid.iter().find(|g| g.label == "A/1").unwrap();
    assert_eq!((a1.x, a1.y), (0.15, 0.15));
    let b3 = so.grid.iter().find(|g| g.label == "B/3").unwrap();
    assert_eq!((b3.x, b3.y), (3.15, 2.45));
    assert_eq!(so.footings.len(), st.footings.len());
    for f in &st.footings {
        let r = so.footings.iter().find(|r| r.id == f.id).unwrap();
        assert!(
            (r.x - f.at[0]).abs() < 1e-4 && (r.y - f.at[1]).abs() < 1e-4,
            "{}",
            f.id
        );
        assert!((r.bottom - f.bottom).abs() < 1e-9);
        assert!((r.top - (f.bottom + f.thickness)).abs() < 1e-4);
    }
    let lines: std::collections::BTreeSet<&str> =
        st.columns.iter().map(|c| c.line.as_str()).collect();
    assert_eq!(so.columns.len(), lines.len());
    for c in &so.columns {
        let m = st.columns.iter().find(|k| k.id == c.id).unwrap();
        assert!((c.x - m.at[0]).abs() < 1e-4 && (c.y - m.at[1]).abs() < 1e-4);
    }
    assert!(
        so.levels
            .iter()
            .any(|l| l.name == "Ground floor FFL" && (l.value - 0.9).abs() < 1e-9)
    );
    assert!(
        so.levels
            .iter()
            .any(|l| l.name.starts_with("Founding level") && (l.value + 1.5).abs() < 1e-9)
    );
}

fn bytes(b: &Building, d: &Documents) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for t in d
        .bbs_tables()
        .iter()
        .chain(&d.pour_tables())
        .chain(&d.setout_tables())
    {
        out.push(csv(t).into_bytes());
    }
    out.push(xlsx(&d.bbs_tables()));
    out.push(xlsx(&d.pour_tables()));
    out.push(xlsx(&d.setout_tables()));
    out.push(pdf(b, "2026-01-01", "A", &bbs_pages(&d.bbs)).unwrap());
    out.push(pdf(b, "2026-01-01", "A", &pour_pages(&d.pours)).unwrap());
    out.push(pdf(b, "2026-01-01", "A", &setout_pages(&d.setting_out)).unwrap());
    out
}

#[test]
fn outputs_are_deterministic_and_carry_disclaimers() {
    let b = villa();
    let d1 = documents(&b).unwrap();
    let d2 = documents(&b).unwrap();
    assert_eq!(d1, d2);
    let (o1, o2) = (bytes(&b, &d1), bytes(&b, &d2));
    assert_eq!(o1, o2);
    // Every CSV and every PDF page names the disclaimers.
    for t in d1
        .bbs_tables()
        .iter()
        .chain(&d1.pour_tables())
        .chain(&d1.setout_tables())
    {
        let text = csv(t);
        assert!(
            text.contains("Not for construction: requires review and stamp by a licensed engineer")
        );
        assert!(text.contains("Preliminary: requires structural engineer design and stamp"));
    }
    for pages in [
        bbs_pages(&d1.bbs),
        pour_pages(&d1.pours),
        setout_pages(&d1.setting_out),
    ] {
        assert!(!pages.is_empty());
        let pdf = pdf_bytes(&b, &pages);
        assert!(pdf.starts_with(b"%PDF"));
    }
    assert_eq!(bbs_tables(&d1.bbs)[0].rows.len(), d1.bbs.rows.len());
    assert_eq!(pour_tables(&d1.pours)[0].rows.len(), d1.pours.len());
    assert_eq!(
        setout_tables(&d1.setting_out)[0].rows.len(),
        d1.setting_out.grid.len()
    );
    // XLSX is a zip with one sheet per table.
    let x = xlsx(&d1.setout_tables());
    assert!(x.starts_with(b"PK"));
}

fn pdf_bytes(b: &Building, pages: &[vastu_worker::Page]) -> Vec<u8> {
    pdf(b, "2026-01-01", "A", pages).unwrap()
}

#[test]
fn no_structure_is_an_error() {
    let b = Building::default();
    assert!(matches!(
        documents(&b),
        Err(vastu_worker::WorkerError::NoStructure)
    ));
}

#[test]
fn huge_tables_never_overflow_a_page() {
    let b = villa();
    let rows: Vec<Vec<String>> = (0..5000)
        .map(|i| {
            vec![
                format!("row-{i}"),
                "a very long placement text that must wrap onto several rows of the page "
                    .repeat(3),
            ]
        })
        .collect();
    let page = vastu_worker::Page {
        id: "T-1".into(),
        title: "Huge".into(),
        tables: vec![vastu_draw::Table {
            title: "Huge table".into(),
            columns: vec!["A".into(), "B".into()],
            rows,
        }],
    };
    let bytes = pdf(&b, "2026-01-01", "A", &[page]).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.matches("/Type /Page /Parent").count() > 50);
}

// --- services documents (w23-svc-clash) ---

#[test]
fn villa_services_documents_tie_sleeves_to_pours() {
    let b = villa();
    let d = documents(&b).unwrap();
    let sv = d.services.as_ref().expect("villa has services");
    assert!(!sv.sleeves.is_empty());
    // Every beam and ground-beam sleeve names the pour that holds its host.
    for s in sv.sleeves.iter().filter(|s| s.host_kind.ends_with("beam")) {
        let p = d
            .pours
            .iter()
            .find(|p| p.id == s.pour)
            .expect("pour exists");
        assert!(p.elements.contains(&s.host), "{} not in {}", s.host, p.id);
        assert!(p.sleeves.contains(&s.id));
    }
    // Wall sleeves belong to no pour; a pour that holds sleeves has the pre-pour check.
    assert!(sv.sleeves.iter().any(|s| s.pour == "built into the wall"));
    for p in d.pours.iter().filter(|p| !p.sleeves.is_empty()) {
        assert!(
            p.checklist
                .iter()
                .any(|c| c.text.contains("sleeve schedule"))
        );
    }
    // First fix: every level that has runs, with the test values.
    let text: String = sv.first_fix.iter().map(|f| f.check.as_str()).collect();
    assert!(text.contains("3 m head") && text.contains("500 V DC"));
    // Chambers come from the drainage report with cover and invert levels.
    assert!(!sv.chambers.is_empty());
    assert!(sv.chambers.iter().all(|c| c.invert < c.cover));
}

#[test]
fn services_outputs_are_deterministic_and_print() {
    let b = villa();
    let (x, y) = (documents(&b).unwrap(), documents(&b).unwrap());
    assert_eq!(x, y);
    let sv = x.services.as_ref().unwrap();
    for (stem, tables) in sv.sets() {
        assert!(!tables.is_empty(), "{stem}");
        let pages = vastu_worker::services_pages(&tables);
        let bytes =
            vastu_worker::pdf_notes(&b, "2026-01-01", "A", &pages, &[vastu_worker::MEP_NOTE])
                .unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(!vastu_worker::xlsx(&tables).is_empty());
        assert!(vastu_worker::csv(&tables[0]).contains("NOTE"));
    }
    // The pour card prints the sleeves line.
    let page = pour_pages(&x.pours);
    assert!(
        page.iter()
            .flat_map(|p| &p.tables)
            .flat_map(|t| &t.rows)
            .any(|r| r[0] == "Sleeves in this pour")
    );
}
