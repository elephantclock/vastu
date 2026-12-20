//! Tables, CSV, XLSX and PDF writers for the worker documents.

use vastu_bim::Building;
use vastu_draw::{Orientation, Paper, Sheet, SheetInfo, Table};

use crate::{Bbs, DISCLAIMER, Documents, PRELIMINARY_NOTE, Pour, SettingOut, WorkerError};

/// One cell: text or a number with a fixed number of decimals.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// Text.
    Text(String),
    /// Number and decimals shown.
    Num(f64, u8),
}

impl Cell {
    /// The cell as printed in CSV and PDF.
    pub fn text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Num(v, d) => format!("{v:.*}", usize::from(*d)),
        }
    }
}

pub(crate) fn t(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

pub(crate) fn n(v: f64, d: u8) -> Cell {
    Cell::Num(v, d)
}

/// A sheet of rows: one CSV file, one workbook sheet, one or more PDF pages.
#[derive(Clone, Debug, PartialEq)]
pub struct TableDoc {
    /// File stem for CSV, e.g. "bbs" or "setting-out-grid".
    pub file: String,
    /// Workbook sheet name (at most 31 characters).
    pub sheet: String,
    /// Title printed above the table in the PDF.
    pub title: String,
    /// Column headings.
    pub columns: Vec<String>,
    /// Rows.
    pub rows: Vec<Vec<Cell>>,
}

/// One PDF page: tables stacked top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Page identifier, e.g. the BBS summary page.
    pub id: String,
    /// Page title.
    pub title: String,
    /// Tables on the page.
    pub tables: Vec<Table>,
}

const ROWS_PER_PAGE: usize = 30;

fn notes() -> [String; 2] {
    [DISCLAIMER.to_string(), PRELIMINARY_NOTE.to_string()]
}

impl TableDoc {
    pub(crate) fn pages(&self, prefix: &str, title: &str) -> Vec<Page> {
        let chunks: Vec<&[Vec<Cell>]> = if self.rows.is_empty() {
            vec![&[]]
        } else {
            self.rows.chunks(ROWS_PER_PAGE).collect()
        };
        let total = chunks.len();
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, rows)| Page {
                id: format!("{prefix}-{:02}", i + 1),
                title: format!("{title} (page {} of {total})", i + 1),
                tables: vec![Table {
                    title: self.title.clone(),
                    columns: self.columns.clone(),
                    rows: rows
                        .iter()
                        .map(|r| r.iter().map(Cell::text).collect())
                        .collect(),
                }],
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------
// Bar bending schedule
// ---------------------------------------------------------------------------------------

/// Bar bending schedule tables: the schedule and its summary.
pub fn bbs_tables(bbs: &Bbs) -> Vec<TableDoc> {
    let rows = bbs
        .rows
        .iter()
        .map(|r| {
            let mut row = vec![
                t(&r.mark),
                t(&r.member),
                t(&r.member_kind),
                t(&r.layer),
                n(f64::from(r.diameter_mm), 0),
                t(&r.shape),
            ];
            for d in r.dims {
                row.push(d.map_or_else(|| t(""), |v| n(f64::from(v), 0)));
            }
            row.extend([
                n(f64::from(r.cut_mm), 0),
                n(f64::from(r.count), 0),
                n(r.total_m, 3),
                n(r.unit_kg_m, 3),
                n(r.total_kg, 2),
            ]);
            row
        })
        .collect();
    let mut summary: Vec<Vec<Cell>> = Vec::new();
    for (d, kg) in &bbs.by_diameter {
        summary.push(vec![t("diameter"), t(format!("T{d}")), n(*kg, 1)]);
    }
    for (k, kg) in &bbs.by_kind {
        summary.push(vec![t("member kind"), t(k), n(*kg, 1)]);
    }
    summary.push(vec![t("all"), t("total"), n(bbs.total_kg, 1)]);
    vec![
        TableDoc {
            file: "bbs".into(),
            sheet: "BBS".into(),
            title: "Bar bending schedule (shape codes in the style of BS 8666; dimensions A to E in mm; unit weight d*d/162.2 kg/m)".into(),
            columns: [
                "Bar mark", "Member", "Kind", "Placement", "Dia", "Shape", "A", "B", "C", "D", "E",
                "Cut (mm)", "No.", "Total (m)", "kg/m", "Total (kg)",
            ]
            .map(String::from)
            .to_vec(),
            rows,
        },
        TableDoc {
            file: "bbs-summary".into(),
            sheet: "Summary".into(),
            title: "Reinforcement summary".into(),
            columns: ["Group", "Item", "Mass (kg)"].map(String::from).to_vec(),
            rows: summary,
        },
    ]
}

// ---------------------------------------------------------------------------------------
// Pour cards
// ---------------------------------------------------------------------------------------

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + w.len() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    lines.push(cur);
    lines
}

/// Pour card tables: pours, volumes, checklists and element lists.
pub fn pour_tables(pours: &[Pour]) -> Vec<TableDoc> {
    let mut summary = Vec::new();
    let mut volumes = Vec::new();
    let mut checks = Vec::new();
    let mut elements = Vec::new();
    for p in pours {
        summary.push(vec![
            t(&p.id),
            t(&p.title),
            t(&p.stage),
            n(p.elements.len() as f64, 0),
            n(p.volume_m3, 3),
            n(p.steel_kg, 1),
            t(&p.slump),
            t(p.sleeves.join(" ")),
        ]);
        for v in &p.volumes {
            volumes.push(vec![
                t(&p.id),
                t(&v.class),
                t(&v.grade),
                n(v.cover_mm, 0),
                t(&v.status),
                t(&v.exposure),
                n(v.m3, 3),
            ]);
        }
        for (i, c) in p.checklist.iter().enumerate() {
            checks.push(vec![
                t(&p.id),
                n((i + 1) as f64, 0),
                t(&c.hold),
                t(&c.text),
                t(&c.basis),
            ]);
        }
        for e in &p.elements {
            elements.push(vec![t(&p.id), t(e)]);
        }
    }
    let table = |file: &str, sheet: &str, title: &str, cols: &[&str], rows| TableDoc {
        file: file.into(),
        sheet: sheet.into(),
        title: title.into(),
        columns: cols.iter().map(|c| (*c).to_string()).collect(),
        rows,
    };
    vec![
        table(
            "pours",
            "Pours",
            "Pour cards (gross volumes, no deduction where members overlap)",
            &[
                "Pour",
                "Description",
                "Stage",
                "Elements",
                "Volume (m3)",
                "Steel (kg)",
                "Slump / target (practice)",
                "Sleeves in this pour",
            ],
            summary,
        ),
        table(
            "pour-concrete",
            "Concrete",
            "Concrete per pour",
            &[
                "Pour",
                "Class",
                "Grade",
                "Cover (mm)",
                "Status",
                "Exposure",
                "Volume (m3)",
            ],
            volumes,
        ),
        table(
            "pour-checklists",
            "Checklists",
            "Pre-pour checklists (hold points from VILLA-SPEC 3.4 to 3.6)",
            &["Pour", "No.", "Hold", "Check", "Basis"],
            checks,
        ),
        table(
            "pour-elements",
            "Elements",
            "Elements per pour",
            &["Pour", "Element"],
            elements,
        ),
    ]
}

/// One page per pour (card and checklist) followed by element-list pages for that pour.
pub fn pour_pages(pours: &[Pour]) -> Vec<Page> {
    let mut pages = Vec::new();
    for p in pours {
        let kv = |k: &str, v: String| vec![k.to_string(), v];
        let mut card = vec![
            kv("Description", p.title.clone()),
            kv("Stage", p.stage.clone()),
            kv(
                "Elements",
                format!("{} (listed on the following pages)", p.elements.len()),
            ),
            kv("Gross volume", format!("{:.3} m3", p.volume_m3)),
            kv(
                "Reinforcement",
                format!("{:.1} kg (bar bending schedule)", p.steel_kg),
            ),
            kv("Slump / target", p.slump.clone()),
            kv(
                "Sleeves in this pour",
                if p.sleeves.is_empty() {
                    "none".into()
                } else {
                    format!(
                        "{} ({}; see the sleeve schedule)",
                        p.sleeves.join(" "),
                        p.sleeves.len()
                    )
                },
            ),
        ];
        for v in &p.volumes {
            card.push(kv(
                &format!("{} concrete", v.class),
                format!(
                    "{} at {:.0} mm cover, {:.3} m3, values {}; {}",
                    v.grade, v.cover_mm, v.m3, v.status, v.exposure
                ),
            ));
        }
        let mut check_rows = Vec::new();
        for (i, c) in p.checklist.iter().enumerate() {
            let text = wrap(&c.text, 100);
            let basis = wrap(&c.basis, 60);
            for k in 0..text.len().max(basis.len()) {
                check_rows.push(vec![
                    if k == 0 {
                        format!("{}", i + 1)
                    } else {
                        String::new()
                    },
                    if k == 0 {
                        c.hold.clone()
                    } else {
                        String::new()
                    },
                    text.get(k).cloned().unwrap_or_default(),
                    basis.get(k).cloned().unwrap_or_default(),
                    if k == 0 { "[ ]".into() } else { String::new() },
                ]);
            }
        }
        let card: Vec<Vec<String>> = card
            .into_iter()
            .flat_map(|r| {
                let lines = wrap(&r[1], 120);
                lines
                    .into_iter()
                    .enumerate()
                    .map(|(k, l)| vec![if k == 0 { r[0].clone() } else { String::new() }, l])
                    .collect::<Vec<_>>()
            })
            .collect();
        pages.push(Page {
            id: format!("W-POUR-{}", p.id),
            title: format!("Pour card {}: {}", p.id, p.title),
            tables: vec![
                Table {
                    title: format!("Pour card {}", p.id),
                    columns: vec!["Item".into(), "Value".into()],
                    rows: card,
                },
                Table {
                    title: "Pre-pour checklist (hold points must be signed before the pour starts)"
                        .into(),
                    columns: ["No.", "Hold", "Check", "Basis", "Done"]
                        .map(String::from)
                        .to_vec(),
                    rows: check_rows,
                },
            ],
        });
        let lines: Vec<Vec<String>> = p
            .elements
            .chunks(8)
            .enumerate()
            .map(|(i, c)| vec![format!("{}", i * 8 + 1), c.join("  ")])
            .collect();
        let total = lines.len().div_ceil(ROWS_PER_PAGE).max(1);
        for (i, chunk) in lines.chunks(ROWS_PER_PAGE).enumerate() {
            pages.push(Page {
                id: format!("W-POUR-{}-E{}", p.id, i + 1),
                title: format!(
                    "Pour card {}: element list (page {} of {total})",
                    p.id,
                    i + 1
                ),
                tables: vec![Table {
                    title: format!("Elements poured together in {}", p.id),
                    columns: vec!["From".into(), "Element ids".into()],
                    rows: chunk.to_vec(),
                }],
            });
        }
    }
    pages
}

// ---------------------------------------------------------------------------------------
// Setting-out
// ---------------------------------------------------------------------------------------

/// Setting-out tables: grid, footings, columns and levels.
pub fn setout_tables(s: &SettingOut) -> Vec<TableDoc> {
    let grid = s
        .grid
        .iter()
        .map(|g| vec![t(&g.label), n(g.x, 3), n(g.y, 3), t(g.columns.join(" "))])
        .collect();
    let footings = s
        .footings
        .iter()
        .map(|f| {
            vec![
                t(&f.id),
                t(&f.size),
                n(f.x, 3),
                n(f.y, 3),
                t(&f.from_x_axis),
                t(&f.from_y_axis),
                n(f.bottom, 3),
                n(f.top, 3),
            ]
        })
        .collect();
    let columns = s
        .columns
        .iter()
        .map(|c| {
            vec![
                t(&c.id),
                t(&c.grid),
                n(c.x, 3),
                n(c.y, 3),
                n(c.base, 3),
                n(c.top, 3),
            ]
        })
        .collect();
    let mut levels: Vec<Vec<Cell>> = s
        .levels
        .iter()
        .map(|l| vec![t(&l.name), n(l.value, 3), t(&l.note)])
        .collect();
    for (i, p) in s.plot.iter().enumerate() {
        levels.push(vec![
            t(format!("Plot corner {}", i + 1)),
            t(""),
            t(format!("E {:.3}  N {:.3}", p[0], p[1])),
        ]);
    }
    let table = |file: &str, sheet: &str, title: String, cols: &[&str], rows| TableDoc {
        file: file.into(),
        sheet: sheet.into(),
        title,
        columns: cols.iter().map(|c| (*c).to_string()).collect(),
        rows,
    };
    let origin = format!(
        "Plot coordinates in metres from the plot south-west corner (model origin offset {:.3}, {:.3}); +E east, +N north.",
        s.origin[0], s.origin[1]
    );
    vec![
        table(
            "setting-out-grid",
            "Grid",
            format!("Grid intersections. {origin}"),
            &["Grid", "E (m)", "N (m)", "Column lines"],
            grid,
        ),
        table(
            "setting-out-footings",
            "Footings",
            format!("Footing centres. {origin}"),
            &[
                "Footing",
                "Size (mm)",
                "E (m)",
                "N (m)",
                "From x axis (m)",
                "From y axis (m)",
                "Underside (m)",
                "Top (m)",
            ],
            footings,
        ),
        table(
            "setting-out-columns",
            "Columns",
            format!("Column bases (lowest segment of each line). {origin}"),
            &["Column", "Grid", "E (m)", "N (m)", "Base (m)", "Top (m)"],
            columns,
        ),
        table(
            "setting-out-levels",
            "Levels",
            format!("Levels from the site datum ({}) and plot corners", s.datum),
            &["Level", "Value (m)", "Note"],
            levels,
        ),
    ]
}

/// Setting-out PDF pages.
pub fn setout_pages(s: &SettingOut) -> Vec<Page> {
    setout_tables(s)
        .iter()
        .flat_map(|d| {
            d.pages(
                &format!("W-SET-{}", d.sheet.to_uppercase()),
                &format!("Setting-out: {}", d.sheet),
            )
        })
        .collect()
}

/// BBS PDF pages.
pub fn bbs_pages(b: &Bbs) -> Vec<Page> {
    bbs_tables(b)
        .iter()
        .flat_map(|d| {
            d.pages(
                &format!("W-{}", d.sheet.to_uppercase()),
                &format!("Bar bending schedule: {}", d.sheet),
            )
        })
        .collect()
}

impl Documents {
    /// Bar bending schedule tables.
    pub fn bbs_tables(&self) -> Vec<TableDoc> {
        bbs_tables(&self.bbs)
    }
    /// Pour card tables.
    pub fn pour_tables(&self) -> Vec<TableDoc> {
        pour_tables(&self.pours)
    }
    /// Setting-out tables.
    pub fn setout_tables(&self) -> Vec<TableDoc> {
        setout_tables(&self.setting_out)
    }
}

// ---------------------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------------------

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// CSV text of one table, with disclaimers as NOTE rows at the end.
pub fn csv(d: &TableDoc) -> String {
    csv_with_header(d, &[])
}

/// Like [`csv`], with the project header lines (see `Building::header_lines`) as `PROJECT`
/// rows after the NOTE rows, so the column heading stays on the first line.
pub fn csv_with_header(d: &TableDoc, header: &[String]) -> String {
    let mut out = d
        .columns
        .iter()
        .map(|c| csv_field(c))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    for r in &d.rows {
        out += &r
            .iter()
            .map(|c| csv_field(&c.text()))
            .collect::<Vec<_>>()
            .join(",");
        out.push('\n');
    }
    for note in notes() {
        out += &format!("NOTE,{}\n", csv_field(&note));
    }
    for line in header {
        out += &format!("PROJECT,{}\n", csv_field(line));
    }
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn col_name(i: usize) -> String {
    let mut s = String::new();
    let mut i = i;
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s
}

fn sheet_xml(d: &TableDoc, header: &[String]) -> String {
    let text = |r: usize, c: usize, v: &str| {
        format!(
            "<c r=\"{}{}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
            col_name(c),
            r,
            xml_escape(v)
        )
    };
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    let mut r = 0;
    for line in header {
        r += 1;
        x += &format!(
            "<row r=\"{r}\">{}{}</row>",
            text(r, 0, "PROJECT"),
            text(r, 1, line)
        );
    }
    if !header.is_empty() {
        r += 1;
        x += &format!("<row r=\"{r}\"/>");
    }
    r += 1;
    x += &format!("<row r=\"{r}\">");
    for (c, h) in d.columns.iter().enumerate() {
        x += &text(r, c, h);
    }
    x += "</row>";
    for row in &d.rows {
        r += 1;
        x += &format!("<row r=\"{r}\">");
        for (c, cell) in row.iter().enumerate() {
            match cell {
                Cell::Text(s) => x += &text(r, c, s),
                Cell::Num(v, dec) => {
                    x += &format!(
                        "<c r=\"{}{}\"><v>{:.*}</v></c>",
                        col_name(c),
                        r,
                        usize::from(*dec),
                        v
                    );
                }
            }
        }
        x += "</row>";
    }
    for note in notes() {
        r += 1;
        x += &format!(
            "<row r=\"{r}\">{}{}</row>",
            text(r, 0, "NOTE"),
            text(r, 1, &note)
        );
    }
    x + "</sheetData></worksheet>"
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Zip with stored entries and a fixed timestamp so output is reproducible.
fn zip_stored(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        let nm = name.as_bytes();
        let mut common = Vec::new();
        common.extend(20u16.to_le_bytes());
        common.extend(0u16.to_le_bytes());
        common.extend(0u16.to_le_bytes());
        common.extend(0u16.to_le_bytes());
        common.extend(0x21u16.to_le_bytes());
        common.extend(crc.to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((nm.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(&common);
        out.extend(nm);
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(&common[..]);
        central.extend(0u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(0u32.to_le_bytes());
        central.extend(off.to_le_bytes());
        central.extend(nm);
    }
    let cd_off = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(cd_off.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// A workbook with one sheet per table. Disclaimers are NOTE rows at the end of each sheet.
pub fn xlsx(tables: &[TableDoc]) -> Vec<u8> {
    xlsx_with_header(tables, &[])
}

/// Like [`xlsx`], with the project header lines (see `Building::header_lines`) as rows above
/// the column headings of every sheet.
pub fn xlsx_with_header(tables: &[TableDoc], header: &[String]) -> Vec<u8> {
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let mut ct = format!(
        "{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>"
    );
    let mut wb = format!(
        "{head}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>"
    );
    let mut rels = format!(
        "{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"
    );
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, d) in tables.iter().enumerate() {
        let k = i + 1;
        ct += &format!(
            "<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        wb += &format!(
            "<sheet name=\"{}\" sheetId=\"{k}\" r:id=\"rId{k}\"/>",
            xml_escape(&d.sheet)
        );
        rels += &format!(
            "<Relationship Id=\"rId{k}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>"
        );
        files.push((
            format!("xl/worksheets/sheet{k}.xml"),
            sheet_xml(d, header).into_bytes(),
        ));
    }
    ct += "</Types>";
    wb += "</sheets></workbook>";
    rels += "</Relationships>";
    let root = format!(
        "{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let mut all = vec![
        ("[Content_Types].xml".to_string(), ct.into_bytes()),
        ("_rels/.rels".to_string(), root.into_bytes()),
        ("xl/workbook.xml".to_string(), wb.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), rels.into_bytes()),
    ];
    all.extend(files);
    zip_stored(&all)
}

/// Longest cell text printed on one line; longer cells continue on extra rows.
const MAX_CELL: usize = 60;

fn wrap_rows(t: &Table) -> Table {
    let mut rows = Vec::new();
    for r in &t.rows {
        let cells: Vec<Vec<String>> = r.iter().map(|c| wrap(c, MAX_CELL)).collect();
        for k in 0..cells.iter().map(Vec::len).max().unwrap_or(1) {
            rows.push(
                cells
                    .iter()
                    .map(|c| c.get(k).cloned().unwrap_or_default())
                    .collect(),
            );
        }
    }
    Table {
        title: t.title.clone(),
        columns: t.columns.clone(),
        rows,
    }
}

/// Lay a page out as a sheet; when it does not fit, split its tallest table in two and
/// retry, so no page can overflow however many rows there are.
fn fit(p: &Page, info: &SheetInfo, out: &mut Vec<Sheet>) -> Result<(), WorkerError> {
    let mut info = info.clone();
    info.id = p.id.clone();
    info.title = p.title.clone();
    match Sheet::with_tables(info.clone(), p.tables.clone()) {
        Ok(s) => {
            out.push(s);
            Ok(())
        }
        Err(e) => {
            let (k, longest) = p
                .tables
                .iter()
                .enumerate()
                .max_by_key(|(_, t)| t.rows.len())
                .map_or((0, 0), |(k, t)| (k, t.rows.len()));
            if longest < 2 {
                return Err(WorkerError::Layout {
                    page: p.id.clone(),
                    message: e.to_string(),
                });
            }
            let mut a = p.clone();
            let mut b = p.clone();
            let rest = a.tables[k].rows.split_off(longest / 2);
            b.tables[k].rows = rest;
            a.id = format!("{}a", p.id);
            b.id = format!("{}b", p.id);
            fit(&a, &info, out)?;
            fit(&b, &info, out)
        }
    }
}

/// A PDF with one A3 landscape sheet per page. The title block of every page carries the
/// engineering disclaimer and the preliminary-design note.
pub fn pdf(
    b: &Building,
    date: &str,
    revision: &str,
    pages: &[Page],
) -> Result<Vec<u8>, WorkerError> {
    pdf_notes(b, date, revision, pages, &[PRELIMINARY_NOTE])
}

/// [`pdf`] with the title block notes given (services documents add the MEP note).
pub fn pdf_notes(
    b: &Building,
    date: &str,
    revision: &str,
    pages: &[Page],
    notes: &[&str],
) -> Result<Vec<u8>, WorkerError> {
    let mut sheets = Vec::new();
    for p in pages {
        let info = SheetInfo {
            project: b.name.clone(),
            title: p.title.clone(),
            id: p.id.clone(),
            scale: 1,
            paper: Paper::A3,
            orientation: Orientation::Landscape,
            date: date.into(),
            revision: revision.into(),
            status: b.project.status.label().into(),
            revisions: b
                .project
                .revisions
                .iter()
                .map(|r| (r.id.clone(), r.date.clone(), r.note.clone()))
                .collect(),
            unverified_rules: Vec::new(),
            notes: notes.iter().map(|n| (*n).to_string()).collect(),
        };
        let wrapped = Page {
            id: p.id.clone(),
            title: p.title.clone(),
            tables: p.tables.iter().map(wrap_rows).collect(),
        };
        fit(&wrapped, &info, &mut sheets)?;
    }
    vastu_draw::pdf(&sheets).map_err(|e| WorkerError::Layout {
        page: "pdf".into(),
        message: e.to_string(),
    })
}
