//! Bill of quantities from a [`vastu_bim::Building`].
//!
//! Conventions (also stated in the output rows):
//! - Wall areas use centreline lengths; no deduction or addition is made at wall junctions
//!   or corners. Net area = length x height - hosted door and window openings (never below 0).
//!   Wall height is `Wall::height`, else the level's floor-to-floor height.
//! - Each wall layer is measured at the net wall area; structure layers also get a volume.
//! - Room floor and ceiling areas are the gross centreline areas (`Room::gross_area`).
//! - Skirting = room perimeter minus the width of doors that open into the room.
//!   Balconies, terraces, roofs and stair rooms get floor finish but no ceiling or skirting.
//! - Pitched roof area = plan area / cos(pitch); flat roof area = plan area.
//! - Slab area is net of holes; volume = net area x thickness.
//!
//! Quantities are estimates. Not for tender without QS review. Not for construction:
//! requires review and stamp by a licensed engineer.

mod services;
mod structural;

use std::collections::BTreeMap;
use vastu_bim::{
    Building, Device, DeviceKind, Equipment, EquipmentKind, FixtureKind, LayerFunction, RoofKind,
    Room, RoomUse, polygon_area,
};

pub use services::{CABLE_BOARD_TAIL_M, CABLE_DEVICE_TAIL_M, CABLE_WASTE, CONTAINMENT_FACTOR};
pub use structural::{BLINDING_PROJECTION, BLINDING_THICKNESS, WORKING_SPACE, bar_kg_per_m};

pub const QUANTITY_DISCLAIMER: &str = "Quantities are estimates; not for tender without QS review.";
pub const ENGINEERING_DISCLAIMER: &str =
    "Not for construction: requires review and stamp by a licensed engineer";

/// One line of the bill.
#[derive(Clone, Debug, PartialEq)]
pub struct BoqItem {
    pub reference: String,
    pub section: String,
    pub description: String,
    pub unit: String,
    /// Rounded to 3 decimal places.
    pub quantity: f64,
    /// Sorted ids of the model elements the line was measured from.
    pub sources: Vec<String>,
}

/// The whole bill: items in section order plus note rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Boq {
    pub items: Vec<BoqItem>,
    pub notes: Vec<String>,
    /// Project, revision, status, date and issue history from the world file. Written as
    /// `PROJECT` rows below the items in CSV and as rows above the table in XLSX.
    pub header: Vec<String>,
}

const SECTIONS: [&str; 13] = [
    "Summary",
    "Substructure/Slabs",
    "Walls",
    "Doors",
    "Windows",
    "Floor finishes",
    "Skirting",
    "Ceilings",
    "Roof",
    "Stairs",
    "Sanitary fixtures",
    "Electrical devices",
    "Equipment",
];

#[derive(Default)]
struct Acc {
    qty: f64,
    src: Vec<String>,
}

type Group = BTreeMap<(String, String), Acc>; // (sort key, description) -> total

fn add(g: &mut Group, key: &str, desc: String, qty: f64, src: &str) {
    let a = g.entry((key.to_owned(), desc)).or_default();
    a.qty += qty;
    a.src.push(src.to_owned());
}

fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

fn mm(v: f64) -> String {
    format!("{}", (v * 1000.0).round() as i64)
}

fn room_has_ceiling(r: &Room) -> bool {
    !matches!(
        r.room_use,
        RoomUse::Balcony | RoomUse::Terrace | RoomUse::Roof | RoomUse::Stair
    )
}

fn fixture_name(k: &FixtureKind) -> String {
    match k {
        FixtureKind::Other(s) => format!("Fixture: {s}"),
        k => format!("Fixture: {k:?}"),
    }
}

fn device_name(d: &Device) -> String {
    match &d.kind {
        DeviceKind::Socket { amps, gangs } => format!("Socket outlet {amps} A, {gangs} gang"),
        DeviceKind::Switch { gangs, two_way } => format!(
            "Switch, {gangs} gang{}",
            if *two_way { ", two-way" } else { "" }
        ),
        DeviceKind::Light { watts } => format!("Light point {watts} W"),
        DeviceKind::Isolator { amps } => format!("Isolator {amps} A"),
        DeviceKind::DataPoint => "Data point".into(),
        DeviceKind::SmokeDetector => "Smoke detector".into(),
        DeviceKind::HeatDetector => "Heat detector".into(),
        DeviceKind::ManualCallPoint => "Manual call point".into(),
        DeviceKind::Sounder => "Fire alarm sounder".into(),
        DeviceKind::ExtractFan { litres_per_s } => format!("Extract fan {litres_per_s} L/s"),
        DeviceKind::Diffuser {
            supply,
            litres_per_s,
        } => format!(
            "{} {litres_per_s} L/s",
            if *supply {
                "Supply diffuser"
            } else {
                "Return grille"
            }
        ),
        DeviceKind::Thermostat => "Thermostat".into(),
        DeviceKind::EmergencyLight => "Emergency luminaire".into(),
        DeviceKind::Other { name } => format!("Device: {name}"),
    }
}

fn equipment_name(e: &Equipment) -> String {
    match &e.kind {
        EquipmentKind::DistributionBoard {
            ways,
            main_rating_a,
        } => {
            format!("Distribution board {ways} way, {main_rating_a} A main")
        }
        EquipmentKind::Meter => "Meter".into(),
        EquipmentKind::WaterTank { litres } => format!("Water tank {litres} L"),
        EquipmentKind::Pump { kw } => format!("Pump {kw} kW"),
        EquipmentKind::WaterHeater { litres, kw } => format!("Water heater {litres} L, {kw} kW"),
        EquipmentKind::AcIndoor { cooling_kw } => format!("AC indoor unit {cooling_kw} kW cooling"),
        EquipmentKind::AcOutdoor { cooling_kw } => {
            format!("AC outdoor unit {cooling_kw} kW cooling")
        }
        EquipmentKind::Manhole => "Manhole".into(),
        EquipmentKind::FireAlarmPanel => "Fire alarm control panel".into(),
        EquipmentKind::InspectionChamber { depth_m } => {
            format!("Inspection chamber, {depth_m} m deep")
        }
        EquipmentKind::SolarWaterHeater { litres } => format!("Solar water heater {litres} L"),
        EquipmentKind::ElvRack => "ELV rack".into(),
        EquipmentKind::Other { name } => format!("Equipment: {name}"),
    }
}

/// Measure the building. Deterministic: sorted groups, sorted source ids, no clocks.
pub fn quantities(b: &Building) -> Boq {
    let level_h = |id: &str| b.levels.iter().find(|l| l.id == id).map(|l| l.height);
    let mut rows: Vec<(usize, String, &'static str, f64, Vec<String>)> = Vec::new();
    let mut push = |s: usize, d: String, u: &'static str, q: f64, src: Vec<String>| {
        rows.push((s, d, u, q, src));
    };
    fn flush(
        g: Group,
        s: usize,
        unit: &'static str,
        push: &mut impl FnMut(usize, String, &'static str, f64, Vec<String>),
    ) {
        for ((_, d), a) in g {
            push(s, d, unit, a.qty, a.src);
        }
    }

    // Summary: gross floor area per level (sum of room gross areas, centreline basis)
    let mut gfa = Group::new();
    for r in &b.rooms {
        let d = format!(
            "GFA level {}, sum of room gross areas (centreline basis)",
            r.level
        );
        add(&mut gfa, &r.level, d, r.gross_area(), &r.id);
    }
    flush(gfa, 0, "m2", &mut push);

    // Slabs
    let (mut sa, mut sv) = (Group::new(), Group::new());
    for s in &b.slabs {
        let holes: f64 = s.holes.iter().map(|h| polygon_area(h).abs()).sum();
        let area = (polygon_area(&s.outline).abs() - holes).max(0.0);
        let key = format!("{}|{}", s.level, s.material);
        let d = format!(
            "Slab {} mm {} at level {}, net of holes",
            mm(s.thickness),
            s.material,
            s.level
        );
        add(&mut sa, &key, d.clone(), area, &s.id);
        add(
            &mut sv,
            &key,
            format!("{d} (volume)"),
            area * s.thickness,
            &s.id,
        );
    }
    flush(sa, 1, "m2", &mut push);
    flush(sv, 1, "m3", &mut push);

    // Walls
    let net_by_wall: BTreeMap<&str, f64> = b
        .walls
        .iter()
        .map(|w| {
            let h = w.height.or_else(|| level_h(&w.level)).unwrap_or(0.0);
            let open: f64 = b
                .doors
                .iter()
                .filter(|d| d.wall == w.id)
                .map(|d| d.width * d.height)
                .chain(
                    b.windows
                        .iter()
                        .filter(|x| x.wall == w.id)
                        .map(|x| x.width * x.height),
                )
                .sum();
            (w.id.as_str(), (w.length() * h - open).max(0.0))
        })
        .collect();
    let (mut wa, mut wv) = (Group::new(), Group::new());
    for w in &b.walls {
        let net = net_by_wall[w.id.as_str()];
        let Some(t) = b.wall_types.iter().find(|t| t.id == w.wall_type) else {
            add(
                &mut wa,
                &format!("{}|~", w.wall_type),
                format!(
                    "Wall type {} (undefined), net area, centreline lengths, no junction deduction",
                    w.wall_type
                ),
                net,
                &w.id,
            );
            continue;
        };
        for (i, l) in t.layers.iter().enumerate() {
            let key = format!("{}|{}|{:03}", t.id, w.level, i);
            let d = format!(
                "Wall {} at level {} layer {} {} mm {} ({:?}), net area, centreline lengths, no junction deduction",
                t.id,
                w.level,
                i + 1,
                mm(l.thickness),
                l.material,
                l.function
            );
            add(&mut wa, &key, d.clone(), net, &w.id);
            if l.function == LayerFunction::Structure {
                add(
                    &mut wv,
                    &key,
                    format!(
                        "Wall {} at level {} structure layer {} {} mm {}, volume of net area",
                        t.id,
                        w.level,
                        i + 1,
                        mm(l.thickness),
                        l.material
                    ),
                    net * l.thickness,
                    &w.id,
                );
            }
        }
    }
    flush(wa, 2, "m2", &mut push);
    flush(wv, 2, "m3", &mut push);

    // Doors and windows
    let mut g = Group::new();
    for d in &b.doors {
        let desc = format!(
            "Door {}x{} mm, {:?}, frame {}, leaf {}{}",
            mm(d.width),
            mm(d.height),
            d.operation,
            d.frame_material,
            d.leaf_material,
            d.fire_rating_min
                .map(|f| format!(", fire rated {f} min"))
                .unwrap_or_default()
        );
        add(&mut g, &desc, desc.clone(), 1.0, &d.id);
    }
    flush(g, 3, "nr", &mut push);
    let mut g = Group::new();
    for w in &b.windows {
        let desc = format!(
            "Window {}x{} mm, sill {} mm, {:?}, {} panes, frame {}, glazing {}",
            mm(w.width),
            mm(w.height),
            mm(w.sill),
            w.operation,
            w.panes,
            w.frame_material,
            w.glazing
        );
        add(&mut g, &desc, desc.clone(), 1.0, &w.id);
    }
    flush(g, 4, "nr", &mut push);

    // Floor finishes, skirting, ceilings
    let (mut ff, mut sk, mut ce) = (Group::new(), Group::new(), Group::new());
    for r in &b.rooms {
        if let Some(m) = &r.floor_finish {
            let d = format!("Floor finish {m}, gross room area to wall centrelines");
            add(&mut ff, m, d, r.gross_area(), &r.id);
            if room_has_ceiling(r) {
                let n = r.boundary.len();
                let per: f64 = (0..n)
                    .map(|i| {
                        let (p, q) = (r.boundary[i], r.boundary[(i + 1) % n]);
                        ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt()
                    })
                    .sum();
                let doors: f64 = b
                    .doors
                    .iter()
                    .filter(|d| d.opens_into.as_deref() == Some(r.id.as_str()))
                    .map(|d| d.width)
                    .sum();
                let d = format!(
                    "Skirting to {m} floors, room perimeter at centrelines less door widths"
                );
                add(&mut sk, m, d, (per - doors).max(0.0), &r.id);
            }
        }
        if room_has_ceiling(r) {
            add(
                &mut ce,
                "c",
                "Ceiling, gross room area to wall centrelines".into(),
                r.gross_area(),
                &r.id,
            );
        }
    }
    flush(ff, 5, "m2", &mut push);
    flush(sk, 6, "m", &mut push);
    flush(ce, 7, "m2", &mut push);

    // Roofs
    let mut g = Group::new();
    for r in &b.roofs {
        let plan = polygon_area(&r.outline).abs();
        let (area, kind) = match &r.kind {
            RoofKind::Flat { .. } => (plan, "flat".to_owned()),
            RoofKind::Pitched { pitch_deg, .. } => (
                plan / vastu_math::cos(pitch_deg.to_radians()),
                format!("pitched {pitch_deg} deg"),
            ),
        };
        let d = format!(
            "Roof {kind}, {} mm {}, surface area (pitched: plan area / cos pitch)",
            mm(r.thickness),
            r.material
        );
        add(&mut g, &d, d.clone(), area, &r.id);
    }
    flush(g, 8, "m2", &mut push);

    // Stairs
    for s in &b.stairs {
        push(
            9,
            format!(
                "Stair {:?} {} to {}, {} mm wide, {}, {} risers",
                s.kind,
                s.from_level,
                s.to_level,
                mm(s.width),
                s.material,
                s.risers
            ),
            "nr",
            1.0,
            vec![s.id.clone()],
        );
    }
    let risers: u32 = b.stairs.iter().map(|s| s.risers).sum();
    if !b.stairs.is_empty() {
        push(
            9,
            "Stair risers, total".into(),
            "nr",
            risers as f64,
            b.stairs.iter().map(|s| s.id.clone()).collect(),
        );
    }

    // Services
    let mut g = Group::new();
    for f in &b.fixtures {
        let d = fixture_name(&f.kind);
        add(&mut g, &d, d.clone(), 1.0, &f.id);
    }
    flush(g, 10, "nr", &mut push);
    let mut g = Group::new();
    for x in &b.devices {
        let d = device_name(x);
        add(&mut g, &d, d.clone(), 1.0, &x.id);
    }
    flush(g, 11, "nr", &mut push);
    let mut g = Group::new();
    for e in &b.equipment {
        let d = equipment_name(e);
        add(&mut g, &d, d.clone(), 1.0, &e.id);
    }
    flush(g, 12, "nr", &mut push);

    // Number rows within each section (stable sort keeps the emission order).
    for (i, d, u, q, src) in structural::rows(b) {
        rows.push((SECTIONS.len() + i, d, u, q, src));
    }
    let svc_base = SECTIONS.len() + structural::SECTION_NAMES.len();
    for (i, d, u, q, src) in services::rows(b) {
        rows.push((svc_base + i, d, u, q, src));
    }
    rows.sort_by_key(|r| r.0);
    let mut counts = [0usize; 13 + structural::SECTION_NAMES.len() + services::SECTION_NAMES.len()];
    let items = rows
        .into_iter()
        .map(|(s, description, unit, q, mut src)| {
            counts[s] += 1;
            src.sort();
            src.dedup();
            BoqItem {
                reference: format!("S{:02}.{:03}", s + 1, counts[s]),
                section: if s < SECTIONS.len() {
                    SECTIONS[s]
                } else if s < svc_base {
                    structural::SECTION_NAMES[s - SECTIONS.len()]
                } else {
                    services::SECTION_NAMES[s - svc_base]
                }
                .to_owned(),
                description,
                unit: unit.to_owned(),
                quantity: round3(q),
                sources: src,
            }
        })
        .collect();
    let mut notes = vec![QUANTITY_DISCLAIMER.into(), ENGINEERING_DISCLAIMER.into()];
    if b.structure.is_some() {
        notes.extend(structural::notes());
    }
    if !b.systems.is_empty() || !b.circuits.is_empty() {
        notes.extend(services::notes());
    }
    Boq {
        items,
        notes,
        header: b.header_lines(None),
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Header row plus items plus note rows. LF line endings, 3 dp quantities.
pub fn to_csv(boq: &Boq) -> String {
    let mut out = String::from("ref,section,description,unit,quantity,source_ids\n");
    for i in &boq.items {
        out += &format!(
            "{},{},{},{},{:.3},{}\n",
            csv_field(&i.reference),
            csv_field(&i.section),
            csv_field(&i.description),
            csv_field(&i.unit),
            i.quantity,
            csv_field(&i.sources.join(";"))
        );
    }
    for n in &boq.notes {
        out += &format!("NOTE,,{},,,\n", csv_field(n));
    }
    for h in &boq.header {
        out += &format!("PROJECT,,{},,,\n", csv_field(h));
    }
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn col(i: usize) -> char {
    (b'A' + i as u8) as char
}

fn sheet_xml(boq: &Boq) -> String {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    let text = |r: usize, c: usize, s: &str| {
        format!(
            "<c r=\"{}{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            col(c),
            r,
            xml_escape(s)
        )
    };
    let mut r = 0;
    for line in &boq.header {
        r += 1;
        x += &format!(
            "<row r=\"{r}\">{}{}</row>",
            text(r, 0, "PROJECT"),
            text(r, 2, line)
        );
    }
    if !boq.header.is_empty() {
        r += 1;
        x += &format!("<row r=\"{r}\"/>");
    }
    r += 1;
    x += &format!("<row r=\"{r}\">");
    for (c, h) in [
        "ref",
        "section",
        "description",
        "unit",
        "quantity",
        "source_ids",
    ]
    .iter()
    .enumerate()
    {
        x += &text(r, c, h);
    }
    x += "</row>";
    for i in &boq.items {
        r += 1;
        x += &format!("<row r=\"{r}\">");
        x += &text(r, 0, &i.reference);
        x += &text(r, 1, &i.section);
        x += &text(r, 2, &i.description);
        x += &text(r, 3, &i.unit);
        x += &format!("<c r=\"E{r}\"><v>{:.3}</v></c>", i.quantity);
        x += &text(r, 5, &i.sources.join(";"));
        x += "</row>";
    }
    for n in &boq.notes {
        r += 1;
        x += &format!("<row r=\"{r}\">");
        x += &text(r, 0, "NOTE");
        x += &text(r, 2, n);
        x += "</row>";
    }
    x + "</sheetData></worksheet>"
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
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

/// Zip with stored entries and a fixed timestamp (1980-01-01) so output is reproducible.
fn zip_stored(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        let n = name.as_bytes();
        let mut common = Vec::new();
        common.extend(20u16.to_le_bytes()); // version needed
        common.extend(0u16.to_le_bytes()); // flags
        common.extend(0u16.to_le_bytes()); // stored
        common.extend(0u16.to_le_bytes()); // time
        common.extend(0x21u16.to_le_bytes()); // date 1980-01-01
        common.extend(crc.to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((n.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes()); // extra
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(&common);
        out.extend(n);
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes()); // version made by
        central.extend(&common[..]);
        central.extend(0u16.to_le_bytes()); // comment
        central.extend(0u16.to_le_bytes()); // disk
        central.extend(0u16.to_le_bytes()); // internal attrs
        central.extend(0u32.to_le_bytes()); // external attrs
        central.extend(off.to_le_bytes());
        central.extend(n);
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

/// Minimal XLSX workbook with one sheet "BOQ" (inline strings, numeric quantities).
pub fn to_xlsx(boq: &Boq) -> Vec<u8> {
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let wb = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"BOQ\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
    let wbrels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>";
    zip_stored(&[
        ("[Content_Types].xml", ct.as_bytes().to_vec()),
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("xl/workbook.xml", wb.as_bytes().to_vec()),
        ("xl/_rels/workbook.xml.rels", wbrels.as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml", sheet_xml(boq).into_bytes()),
    ])
}

#[cfg(test)]
mod tests;
