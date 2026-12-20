//! Single-line diagrams and riser diagrams (w23). Schematic, not to scale; coordinates are
//! paper millimetres times the sheet's model unit. Preliminary: requires MEP engineer design
//! and stamp.

use std::collections::BTreeMap;

use vastu_bim::{Building, NodeKind, SegmentSize, System, SystemKind};

use crate::font;
use crate::ir::*;
use crate::services::{BoardData, ServicesData, cable_text};
use crate::svc_plan::{ensure_layer, spec};
use crate::{DrawError, invalid};

const TEXT: f64 = 1.8;
const PITCH: f64 = 4.4;
const COLUMN: f64 = 118.0;

fn rcd_short(rcd: &str) -> String {
    if rcd.contains("none") {
        return "no RCD".into();
    }
    let zone = rcd.split(' ').next().unwrap_or("");
    let zone = zone.rsplit('-').next().unwrap_or(zone).to_uppercase();
    let ma = rcd
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap_or("")
        .replace(' ', "");
    if zone.is_empty() || zone == "-" {
        "RCD -".into()
    } else {
        format!("{zone} {ma}")
    }
}

struct Sketch<'a> {
    view: &'a mut View,
    mm: f64,
}

impl Sketch<'_> {
    fn pt(&self, x: f64, y: f64) -> Point {
        [x * self.mm, -y * self.mm]
    }

    fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        let (a, b) = (self.pt(a.0, a.1), self.pt(b.0, b.1));
        self.view.line(layer, a, b);
    }

    fn text(&mut self, x: f64, y: f64, h: f64, s: impl Into<String>, align: Align) {
        let at = self.pt(x, y);
        self.view
            .push("EL-ANNO-TEXT", text(at, h * self.mm, align, s));
    }

    fn rect(&mut self, layer: &str, x: f64, y: f64, w: f64, h: f64) {
        let pts = rect(self.pt(x, y + h), self.pt(x + w, y));
        self.view.push(layer, path(pts, true));
    }
}

/// Draw one board column with its circuits. Returns its height in mm.
fn board_column(s: &mut Sketch<'_>, x: f64, y: f64, board: &BoardData) -> f64 {
    let bus = x + 8.0;
    let mut head = vec![format!(
        "{}  level {}  {} A incomer, {} ways",
        board.id.to_uppercase(),
        board.level,
        board.incomer_a,
        board.ways
    )];
    head.push(format!(
        "{} circuits, demand {:.1} A",
        board.circuits.len(),
        board.demand_a
    ));
    s.rect("EL-ONE-BOARD", x, y, COLUMN - 6.0, 14.0);
    for (i, l) in head.iter().enumerate() {
        s.text(
            x + 3.0,
            y + 5.0 + 5.0 * i as f64,
            TEXT,
            l.clone(),
            Align::Left,
        );
    }
    let top = y + 14.0;
    let last = top + 3.0 + PITCH * board.circuits.len() as f64;
    s.line("EL-ONE-BUS", (bus, top), (bus, last - PITCH * 0.5));
    for (i, c) in board.circuits.iter().enumerate() {
        let ry = top + 3.0 + PITCH * (i as f64 + 0.5);
        s.line("E-ONE", (bus, ry), (bus + 5.0, ry));
        s.rect("E-ONE", bus + 5.0, ry - 0.8, 2.6, 1.6);
        s.line("E-ONE", (bus + 7.6, ry), (bus + 9.6, ry));
        let name = c.id.strip_prefix("c_").unwrap_or(&c.id);
        s.text(
            bus + 10.6,
            ry - 0.6,
            TEXT,
            format!(
                "{} {}A {} {} {}",
                c.way,
                c.device_a,
                rcd_short(&c.rcd),
                c.cable,
                name
            ),
            Align::Left,
        );
    }
    last - y
}

fn ensure_one_line_layers(view: &mut View) {
    ensure_layer(view, "E-ONE", 0.25, LineType::Continuous);
    ensure_layer(view, "EL-ONE-BUS", 0.5, LineType::Continuous);
    ensure_layer(view, "EL-ONE-BOARD", 0.35, LineType::Continuous);
    ensure_layer(view, "EL-ANNO-TEXT", 0.13, LineType::Continuous);
}

fn board_rows(b: &BoardData) -> Table {
    Table {
        title: format!("Board schedule {}", b.id.to_uppercase()),
        columns: [
            "Way", "Circuit", "Purpose", "Device A", "RCD", "Cable", "Length m", "Load W",
            "Design A", "Devices",
        ]
        .map(String::from)
        .to_vec(),
        rows: b
            .circuits
            .iter()
            .map(|c| {
                vec![
                    c.way.to_string(),
                    c.id.clone(),
                    c.purpose.clone(),
                    c.device_a.to_string(),
                    c.rcd.clone(),
                    c.cable.clone(),
                    format!("{:.1}", c.length_m),
                    format!("{:.0}", c.connected_w),
                    format!("{:.1}", c.design_a),
                    c.devices.to_string(),
                ]
            })
            .collect(),
    }
}

/// Single-line diagram of the whole installation (`board = None`) or of one board with its
/// board schedule table.
pub(crate) fn single_line(
    b: &Building,
    board: Option<&str>,
    scale: u32,
    data: &ServicesData,
) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let boards = data.effective(b);
    let mut view = View::default();
    ensure_one_line_layers(&mut view);
    let note =
        "Schematic, not to scale. Ratings, cables and RCD groups from the preliminary design.";
    let mut s = Sketch {
        view: &mut view,
        mm,
    };
    let shown: Vec<&BoardData> = match board {
        None => boards.iter().collect(),
        Some(id) => {
            let one: Vec<_> = boards.iter().filter(|x| x.id == id).collect();
            if one.is_empty() {
                return Err(invalid(
                    id,
                    "unknown distribution board",
                    "name a distribution board equipment id",
                ));
            }
            one
        }
    };
    if shown.is_empty() {
        return Err(invalid(
            "single line",
            "the building has no distribution board",
            "add distribution boards and circuits",
        ));
    }
    let y0 = 0.0;
    let bus_y = y0 - 14.0;
    s.text(
        0.0,
        y0 - 42.0,
        2.6,
        "Incoming supply, 3 phase 400 V 50 Hz (utility connection)",
        Align::Left,
    );
    if board.is_none() {
        // Sub-main bus across all child boards, fed from the main board column.
        let n = shown.len();
        let first_child = shown.iter().position(|d| d.parent.is_some());
        s.line("EL-ONE-BUS", (8.0, y0 - 36.0), (8.0, y0));
        s.text(11.0, y0 - 30.0, TEXT, "Main incomer and meter", Align::Left);
        if let Some(fc) = first_child {
            let (x_a, x_b) = (8.0, COLUMN * (n - 1) as f64 + 8.0);
            s.line("EL-ONE-BUS", (x_a, bus_y), (x_b, bus_y));
            for (i, d) in shown.iter().enumerate().skip(fc) {
                let x = COLUMN * i as f64 + 8.0;
                s.line("E-ONE", (x, bus_y), (x, y0));
                if let Some((cable, len)) = &d.submain {
                    s.text(
                        x + 2.0,
                        bus_y + 5.0,
                        TEXT,
                        format!("{cable}, {len:.0} m"),
                        Align::Left,
                    );
                } else {
                    s.text(x + 2.0, bus_y + 5.0, TEXT, "Sub-main", Align::Left);
                }
            }
        }
    } else if let Some(d) = shown.first() {
        s.line("EL-ONE-BUS", (8.0, y0 - 36.0), (8.0, y0));
        let feed = match (&d.parent, &d.submain) {
            (Some(p), Some((cable, len))) => {
                format!("Sub-main from {} : {cable}, {len:.0} m", p.to_uppercase())
            }
            (Some(p), None) => format!("Sub-main from {}", p.to_uppercase()),
            _ => "Main incomer and meter".into(),
        };
        s.text(11.0, y0 - 30.0, TEXT, feed, Align::Left);
    }
    let mut height: f64 = 0.0;
    for (i, d) in shown.iter().enumerate() {
        let x = COLUMN * i as f64;
        height = height.max(board_column(&mut s, x, y0, d));
    }
    s.text(0.0, y0 + height + 8.0, TEXT, note, Align::Left);
    s.text(
        0.0,
        y0 + height + 13.0,
        TEXT,
        "Circuit line: way, device rating (MCB or RCBO), RCD group, cable, circuit id.",
        Align::Left,
    );
    if let (Some(_), Some(d)) = (board, shown.first()) {
        let table = board_rows(d);
        let row_height = 5.0 * mm;
        let text_height = TEXT * mm;
        let widths: Vec<f64> = table
            .columns
            .iter()
            .enumerate()
            .map(|(i, h)| {
                table
                    .rows
                    .iter()
                    .filter_map(|r| r.get(i))
                    .map(String::as_str)
                    .chain(std::iter::once(h.as_str()))
                    .map(|v| font::width(v, text_height))
                    .fold(0.0, f64::max)
                    + 4.0 * mm
            })
            .collect();
        view.push(
            "A-ANNO-TABL",
            Shape::Table {
                at: [(COLUMN + 10.0) * mm, 0.0],
                table,
                widths,
                row_height,
                text_height,
            },
        );
    }
    Ok(view)
}

struct Column {
    title: String,
    system: String,
    kind: SystemKind,
    nodes: Vec<String>,
    z: [f64; 2],
}

/// Vertical schematic of the risers of the given systems, one column per shaft.
pub(crate) fn riser_view(b: &Building, systems: &[&System], scale: u32) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let mut cols: Vec<Column> = Vec::new();
    for sys in systems {
        let mut groups: BTreeMap<String, Vec<&vastu_bim::Node>> = BTreeMap::new();
        for n in &sys.nodes {
            if let NodeKind::Riser { shaft } = &n.kind {
                let key = shaft.clone().unwrap_or_else(|| {
                    format!("riser at {:.1}, {:.1}", n.position[0], n.position[1])
                });
                groups.entry(key).or_default().push(n);
            }
        }
        for (key, nodes) in groups {
            let zs = nodes.iter().map(|n| n.position[2]);
            let z = [
                zs.clone().fold(f64::INFINITY, f64::min),
                zs.fold(f64::NEG_INFINITY, f64::max),
            ];
            cols.push(Column {
                title: key,
                system: sys.id.clone(),
                kind: sys.kind,
                nodes: nodes.iter().map(|n| n.id.clone()).collect(),
                z,
            });
        }
    }
    if cols.is_empty() {
        return Err(invalid(
            "riser diagram",
            "the selected systems have no risers",
            "route the system through a shaft or choose a system with risers",
        ));
    }
    let zmin = cols.iter().map(|c| c.z[0]).fold(f64::INFINITY, f64::min) - 0.4;
    let zmax = cols
        .iter()
        .map(|c| c.z[1])
        .fold(f64::NEG_INFINITY, f64::max)
        + 0.4;
    let f = (340.0 / (zmax - zmin)).min(45.0);
    let mut view = View::default();
    ensure_layer(&mut view, "X-FFL", 0.13, LineType::Centre);
    ensure_layer(&mut view, "EL-ANNO-TEXT", 0.13, LineType::Continuous);
    ensure_layer(&mut view, "X-LEAD", 0.09, LineType::Continuous);
    let mut s = Sketch {
        view: &mut view,
        mm,
    };
    let yz = |z: f64| (z - zmax) * f;
    // w24-svc-coord: closer columns when there are many, so an A0 sheet still holds them.
    let pitch = if cols.len() > 7 { 120.0 } else { 150.0 };
    let x_end = 70.0 + pitch * cols.len() as f64;
    let mut levels: Vec<_> = b.levels.iter().collect();
    levels.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
    for l in levels {
        if l.elevation < zmin - 0.2 || l.elevation > zmax {
            continue;
        }
        s.line("X-FFL", (0.0, yz(l.elevation)), (x_end, yz(l.elevation)));
        s.text(
            0.0,
            yz(l.elevation) + 1.2,
            TEXT,
            format!("FFL {:+.2}  {}", l.elevation, l.name),
            Align::Left,
        );
    }
    for (k, col) in cols.iter().enumerate() {
        let x = 70.0 + pitch * k as f64;
        let sp = spec(col.kind);
        ensure_layer(s.view, sp.layer, sp.weight.max(0.35), sp.line);
        s.line(sp.layer, (x, yz(col.z[0])), (x, yz(col.z[1])));
        s.text(
            x - 20.0,
            yz(zmax) + 6.0,
            2.4,
            format!("{}  ({})", col.title, col.system),
            Align::Left,
        );
        let system = systems.iter().find(|y| y.id == col.system);
        let Some(system) = system else { continue };
        let nodes: BTreeMap<&str, &vastu_bim::Node> =
            system.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut takeoffs: Vec<(f64, String)> = Vec::new();
        for seg in &system.segments {
            let size = seg.size.as_ref().map(cable_text).unwrap_or_default();
            let size = match seg.size {
                Some(SegmentSize::Pipe { .. }) => format!("{size} dia"),
                _ => size,
            };
            let (a_in, b_in) = (col.nodes.contains(&seg.from), col.nodes.contains(&seg.to));
            let (Some(na), Some(nb)) = (nodes.get(seg.from.as_str()), nodes.get(seg.to.as_str()))
            else {
                continue;
            };
            if a_in && b_in {
                let dz = (na.position[2] - nb.position[2]).abs();
                if dz > 0.4 && !size.is_empty() {
                    let zm = (na.position[2] + nb.position[2]) / 2.0;
                    let at = s.pt(x - 1.2, yz(zm));
                    s.view.push(
                        "EL-ANNO-TEXT",
                        Shape::Text(Text {
                            at,
                            height: TEXT * mm,
                            rotation_deg: 90.0,
                            align: Align::Centre,
                            value: size,
                        }),
                    );
                }
            } else if a_in != b_in {
                let (near, far) = if a_in { (na, nb) } else { (nb, na) };
                let to = match &far.kind {
                    NodeKind::Terminal { element } | NodeKind::Source { element } => {
                        element.clone()
                    }
                    _ => "branch".into(),
                };
                takeoffs.push((near.position[2], format!("{size} to {to}")));
            }
        }
        takeoffs.sort_by(|a, c| c.0.total_cmp(&a.0).then(a.1.cmp(&c.1)));
        takeoffs.dedup();
        let mut prev = f64::INFINITY;
        for (z, label) in takeoffs {
            let yt = yz(z);
            let ytext = yt.min(prev - 3.4);
            prev = ytext;
            let pts = [s.pt(x, yt), s.pt(x + 6.0, yt), s.pt(x + 10.0, ytext)];
            s.view.push("X-LEAD", path(pts, false));
            s.text(x + 11.0, ytext - 0.6, TEXT, label, Align::Left);
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::rcd_short;

    #[test]
    fn rcd_groups_print_short() {
        assert_eq!(rcd_short("db_ground-rcd1 (30 mA)"), "RCD1 30mA");
        assert_eq!(rcd_short("none (EL-045)"), "no RCD");
        assert_eq!(rcd_short("-"), "RCD -");
    }
}
