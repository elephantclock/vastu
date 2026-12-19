//! Autodesk AutoCAD 2013 DXF Reference, chapters 1–4 and 6–7.
//! <https://images.autodesk.com/adsk/files/autocad_2013_pdf_dxf_reference_enu.pdf>

use std::fmt::{Display, Write};

use crate::ir::{Align, Hatch, LineType, Point, left, mul, unit};
use crate::{DrawError, Sheet};

use super::{Geometry, hatch_spec, page};

/// Encode a sheet as ASCII AutoCAD R2013 DXF. Model space uses metres at the sheet's
/// nominal scale. Single-scale views therefore retain real-world dimensions in CAD.
/// Viewports at other scales preserve their plotted relationship to the sheet.
pub fn dxf(sheet: &Sheet) -> Result<String, DrawError> {
    let page = page(sheet)?;
    let factor = f64::from(sheet.info.scale) / 1000.0;
    let mut dxf = Dxf {
        output: String::new(),
        next_handle: 0x10,
    };
    let model = "*Model_Space";
    let paper = "*Paper_Space";
    let model_record = dxf.handle();
    let paper_record = dxf.handle();
    let root = dxf.handle();
    let layouts = dxf.handle();
    let model_layout = dxf.handle();
    let paper_layout = dxf.handle();

    dxf.section("HEADER");
    dxf.pairs(&[
        (9, "$ACADVER"),
        (1, "AC1027"),
        (9, "$DWGCODEPAGE"),
        (3, "ANSI_1252"),
        (9, "$HANDSEED"),
        (5, "__HANDSEED__"),
        (9, "$INSUNITS"),
        (70, "6"),
        (9, "$MEASUREMENT"),
        (70, "1"),
        (9, "$LWDISPLAY"),
        (290, "1"),
        (9, "$TILEMODE"),
        (70, "1"),
    ]);
    dxf.pair(9, "$EXTMIN");
    dxf.xyz(10, [0.0, 0.0]);
    dxf.pair(9, "$EXTMAX");
    dxf.xyz(10, mul(page.size, factor));
    dxf.pair(0, "ENDSEC");

    dxf.section("CLASSES");
    dxf.pair(0, "ENDSEC");
    dxf.section("TABLES");
    let viewport = dxf.table("VPORT", 1);
    dxf.record("VPORT", &viewport, "AcDbViewportTableRecord", "*Active");
    dxf.point(10, [0.0, 0.0]);
    dxf.point(11, [1.0, 1.0]);
    dxf.point(12, mul(page.size, factor / 2.0));
    dxf.pair(41, page.size[0] / page.size[1]);
    dxf.pair(40, page.size[1] * factor * 1.1);
    dxf.pair(0, "ENDTAB");

    let ltype = dxf.table("LTYPE", 5);
    for (name, pattern) in [
        ("ByBlock", LineType::Continuous),
        ("ByLayer", LineType::Continuous),
        ("Continuous", LineType::Continuous),
        ("Dashed", LineType::Dashed),
        ("Centre", LineType::Centre),
    ] {
        dxf.record("LTYPE", &ltype, "AcDbLinetypeTableRecord", name);
        dxf.pair(3, name);
        dxf.pair(72, 65);
        let dash = pattern.dash_mm();
        dxf.pair(73, dash.len());
        dxf.pair(40, dash.iter().sum::<f64>() * factor);
        for (i, value) in dash.iter().enumerate() {
            dxf.pair(
                49,
                if i % 2 == 1 {
                    -value * factor
                } else {
                    value * factor
                },
            );
            dxf.pair(74, 0);
        }
    }
    dxf.pair(0, "ENDTAB");

    let layer = dxf.table(
        "LAYER",
        page.layers.len() + usize::from(!page.layers.contains_key("0")),
    );
    for (name, style) in &page.layers {
        dxf.layer(
            name,
            &layer,
            line_type(style.line_type),
            lineweight(style.weight_mm),
        );
    }
    if !page.layers.contains_key("0") {
        dxf.layer("0", &layer, "Continuous", -3);
    }
    dxf.pair(0, "ENDTAB");

    let style = dxf.table("STYLE", 1);
    dxf.record("STYLE", &style, "AcDbTextStyleTableRecord", "Standard");
    dxf.pairs(&[
        (40, "0"),
        (41, "1"),
        (50, "0"),
        (71, "0"),
        (42, "0.2"),
        (3, "txt.shx"),
        (4, ""),
    ]);
    dxf.pair(0, "ENDTAB");
    let app = dxf.table("APPID", 1);
    dxf.record("APPID", &app, "AcDbRegAppTableRecord", "ACAD");
    dxf.pair(0, "ENDTAB");
    for name in ["VIEW", "UCS", "DIMSTYLE"] {
        dxf.table(name, 0);
        dxf.pair(0, "ENDTAB");
    }
    let records = dxf.table("BLOCK_RECORD", page.blocks.len() + 2);
    dxf.block_record(&model_record, &records, model, &model_layout);
    dxf.block_record(&paper_record, &records, paper, &paper_layout);
    let mut symbol_records = Vec::new();
    for name in page.blocks.keys() {
        let handle = dxf.handle();
        dxf.block_record(&handle, &records, name, "0");
        symbol_records.push(handle);
    }
    dxf.pair(0, "ENDTAB");
    dxf.pair(0, "ENDSEC");

    dxf.section("BLOCKS");
    for (name, record) in [(model, &model_record), (paper, &paper_record)] {
        dxf.block_begin(name, record);
        dxf.block_end(record);
    }
    for ((name, shapes), record) in page.blocks.iter().zip(symbol_records) {
        dxf.block_begin(name, &record);
        for shape in shapes {
            dxf.geometry(shape, &record, "0", 1.0);
        }
        dxf.block_end(&record);
    }
    dxf.pair(0, "ENDSEC");

    dxf.section("ENTITIES");
    for item in page.items {
        dxf.geometry(&item.geometry, &model_record, &item.layer, factor);
    }
    dxf.pair(0, "ENDSEC");

    dxf.section("OBJECTS");
    dxf.dictionary(&root, "0");
    dxf.pairs(&[(3, "ACAD_LAYOUT"), (350, &layouts)]);
    dxf.dictionary(&layouts, &root);
    dxf.pairs(&[
        (3, "Model"),
        (350, &model_layout),
        (3, "Layout1"),
        (350, &paper_layout),
    ]);
    dxf.layout(&model_layout, &layouts, &model_record, "Model", 0);
    dxf.layout(&paper_layout, &layouts, &paper_record, "Layout1", 1);
    dxf.pair(0, "ENDSEC");
    dxf.pair(0, "EOF");
    Ok(dxf
        .output
        .replacen("__HANDSEED__", &format!("{:X}", dxf.next_handle), 1))
}

struct Dxf {
    output: String,
    next_handle: u64,
}

impl Dxf {
    fn pair(&mut self, code: u16, value: impl Display) {
        writeln!(self.output, "{code}\n{value}").unwrap();
    }

    fn pairs(&mut self, pairs: &[(u16, &str)]) {
        for (code, value) in pairs {
            self.pair(*code, value);
        }
    }

    fn point(&mut self, code: u16, [x, y]: Point) {
        self.pair(code, format_args!("{x:.10}"));
        self.pair(code + 10, format_args!("{y:.10}"));
    }

    fn xyz(&mut self, code: u16, p: Point) {
        self.point(code, p);
        self.pair(code + 20, 0);
    }

    fn handle(&mut self) -> String {
        let h = format!("{:X}", self.next_handle);
        self.next_handle += 1;
        h
    }

    fn section(&mut self, name: &str) {
        self.pairs(&[(0, "SECTION"), (2, name)]);
    }

    fn table(&mut self, name: &str, entries: usize) -> String {
        let h = self.handle();
        self.pairs(&[
            (0, "TABLE"),
            (2, name),
            (5, &h),
            (330, "0"),
            (100, "AcDbSymbolTable"),
        ]);
        if name == "DIMSTYLE" {
            self.pair(100, "AcDbDimStyleTable");
        }
        self.pair(70, entries);
        h
    }

    fn record(&mut self, kind: &str, owner: &str, subclass: &str, name: &str) {
        let h = self.handle();
        self.pairs(&[
            (0, kind),
            (5, &h),
            (330, owner),
            (100, "AcDbSymbolTableRecord"),
            (100, subclass),
            (2, name),
        ]);
        if kind != "BLOCK_RECORD" {
            self.pair(70, 0);
        }
    }

    fn layer(&mut self, name: &str, table: &str, ltype: &str, weight: i32) {
        self.record("LAYER", table, "AcDbLayerTableRecord", name);
        self.pairs(&[(62, "7"), (6, ltype), (290, "1")]);
        self.pair(370, weight);
    }

    fn block_record(&mut self, h: &str, table: &str, name: &str, layout: &str) {
        self.pairs(&[
            (0, "BLOCK_RECORD"),
            (5, h),
            (330, table),
            (100, "AcDbSymbolTableRecord"),
            (100, "AcDbBlockTableRecord"),
            (2, name),
            (340, layout),
            (70, "6"),
            (280, "1"),
            (281, "0"),
        ]);
    }

    fn entity(&mut self, kind: &str, owner: &str, layer: &str, subclass: &str) {
        let h = self.handle();
        self.pairs(&[
            (0, kind),
            (5, &h),
            (330, owner),
            (100, "AcDbEntity"),
            (8, layer),
            (100, subclass),
        ]);
    }

    fn block_begin(&mut self, name: &str, owner: &str) {
        self.entity("BLOCK", owner, "0", "AcDbBlockBegin");
        self.pairs(&[(2, name), (70, "0")]);
        self.xyz(10, [0.0; 2]);
        self.pairs(&[(3, name), (1, "")]);
    }

    fn block_end(&mut self, owner: &str) {
        self.entity("ENDBLK", owner, "0", "AcDbBlockEnd");
    }

    fn dictionary(&mut self, handle: &str, owner: &str) {
        self.pairs(&[
            (0, "DICTIONARY"),
            (5, handle),
            (330, owner),
            (100, "AcDbDictionary"),
            (281, "1"),
        ]);
    }

    fn layout(&mut self, handle: &str, dictionary: &str, record: &str, name: &str, order: u8) {
        self.pairs(&[
            (0, "LAYOUT"),
            (5, handle),
            (330, dictionary),
            (100, "AcDbPlotSettings"),
            (1, ""),
            (2, "none_device"),
            (4, ""),
            (6, ""),
            (70, "0"),
            (72, "1"),
            (74, "0"),
            (100, "AcDbLayout"),
            (1, name),
            (70, "1"),
        ]);
        self.pair(71, order);
        self.point(10, [0.0; 2]);
        self.point(11, [420.0, 297.0]);
        for code in [12, 14, 15, 13] {
            self.xyz(code, [0.0; 2]);
        }
        self.pairs(&[
            (146, "0"),
            (16, "1"),
            (26, "0"),
            (36, "0"),
            (17, "0"),
            (27, "1"),
            (37, "0"),
            (76, "0"),
            (330, record),
        ]);
    }

    fn geometry(&mut self, shape: &Geometry, owner: &str, layer: &str, factor: f64) {
        let p = |p| mul(p, factor);
        match shape {
            Geometry::Polyline(points, closed) => {
                self.entity("LWPOLYLINE", owner, layer, "AcDbPolyline");
                self.pair(90, points.len());
                self.pair(70, if *closed { 129 } else { 128 });
                for &point in points {
                    self.point(10, p(point));
                }
            }
            Geometry::Arc {
                centre,
                radius,
                start,
                sweep,
            } => {
                self.entity("ARC", owner, layer, "AcDbCircle");
                self.xyz(10, p(*centre));
                self.pair(40, radius * factor);
                self.pair(100, "AcDbArc");
                let end = start + sweep;
                let (a, b) = if *sweep >= 0.0 {
                    (*start, end)
                } else {
                    (end, *start)
                };
                self.pair(50, a.rem_euclid(360.0));
                self.pair(51, b.rem_euclid(360.0));
            }
            Geometry::Circle(centre, radius) => {
                self.entity("CIRCLE", owner, layer, "AcDbCircle");
                self.xyz(10, p(*centre));
                self.pair(40, radius * factor);
            }
            Geometry::Text(text) => {
                self.entity("TEXT", owner, layer, "AcDbText");
                self.xyz(10, p(text.at));
                self.pair(40, text.height * factor);
                self.pair(1, ascii(&text.value));
                self.pair(50, text.rotation_deg.rem_euclid(360.0));
                self.pair(7, "Standard");
                if text.align == Align::Centre {
                    self.pair(72, 1);
                    self.xyz(11, p(text.at));
                }
                self.pairs(&[(100, "AcDbText"), (73, "0")]);
            }
            Geometry::Insert { block, map } => {
                self.entity("INSERT", owner, layer, "AcDbBlockReference");
                self.pair(2, block);
                self.xyz(10, p(map.at));
                for code in [41, 42, 43] {
                    self.pair(code, map.factor * factor);
                }
                self.pair(50, map.rotation.rem_euclid(360.0));
            }
            Geometry::Hatch(rings, pattern) => self.hatch(rings, *pattern, owner, layer, factor),
        }
    }

    fn hatch(
        &mut self,
        rings: &[Vec<Point>],
        pattern: Hatch,
        owner: &str,
        layer: &str,
        factor: f64,
    ) {
        let solid = pattern == Hatch::Solid;
        self.entity("HATCH", owner, layer, "AcDbHatch");
        self.xyz(10, [0.0; 2]);
        self.pairs(&[
            (210, "0"),
            (220, "0"),
            (230, "1"),
            (2, if solid { "SOLID" } else { "USER" }),
        ]);
        self.pair(70, u8::from(solid));
        self.pair(71, 0);
        self.pair(91, rings.len());
        for (i, ring) in rings.iter().enumerate() {
            self.pair(92, if i == 0 { 3 } else { 2 });
            self.pairs(&[(72, "0"), (73, "1")]);
            self.pair(93, ring.len());
            for &point in ring {
                self.point(10, mul(point, factor));
            }
            self.pair(97, 0);
        }
        self.pair(75, 0);
        self.pair(76, u8::from(solid));
        if !solid {
            let (angle, step) = hatch_spec(pattern);
            let [dx, dy] = mul(left(unit(angle)), step * factor);
            self.pairs(&[(52, "0"), (41, "1"), (77, "0"), (78, "1")]);
            self.pair(53, angle);
            self.pairs(&[(43, "0"), (44, "0")]);
            self.pair(45, dx);
            self.pair(46, dy);
            self.pair(79, 0);
        }
        self.pair(98, 0);
    }
}

fn line_type(line_type: LineType) -> &'static str {
    match line_type {
        LineType::Continuous => "Continuous",
        LineType::Dashed => "Dashed",
        LineType::Centre => "Centre",
    }
}

fn lineweight(mm: f64) -> i32 {
    [
        0_i32, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140,
        158, 200, 211,
    ]
    .into_iter()
    .min_by(|a, b| {
        (f64::from(*a) - 100.0 * mm)
            .abs()
            .total_cmp(&(f64::from(*b) - 100.0 * mm).abs())
    })
    .expect("lineweight table is nonempty")
}

fn ascii(value: &str) -> String {
    let mut encoded = String::new();
    for c in value.chars() {
        if c.is_ascii() && c != '\\' && c != '%' {
            encoded.push(c);
        } else {
            for code in c.encode_utf16(&mut [0; 2]) {
                write!(encoded, "\\U+{code:04X}").unwrap();
            }
        }
    }
    encoded
}
