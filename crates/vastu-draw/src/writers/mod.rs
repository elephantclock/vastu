mod dxf;
mod pdf;
mod svg;

pub use dxf::dxf;
pub use pdf::pdf;
pub use svg::svg;

use std::collections::BTreeMap;

use crate::font;
use crate::ir::*;
use crate::model::{checked_polygon, require};
use crate::plan;
use crate::sheet::{Sheet, Viewport};
use crate::{DrawError, invalid};

#[derive(Clone, Copy)]
pub(crate) struct Map {
    pub origin: Point,
    pub at: Point,
    pub factor: f64,
    pub rotation: f64,
}

impl Map {
    const IDENTITY: Self = Self {
        origin: [0.0; 2],
        at: [0.0; 2],
        factor: 1.0,
        rotation: 0.0,
    };

    fn point(self, p: Point) -> Point {
        add(
            self.at,
            mul(rotate(sub(p, self.origin), self.rotation), self.factor),
        )
    }
}

#[derive(Clone)]
enum Geometry {
    Polyline(Vec<Point>, bool),
    Arc {
        centre: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Circle(Point, f64),
    Hatch(Vec<Vec<Point>>, Hatch),
    Text(Text),
    Insert {
        block: String,
        map: Map,
    },
}

#[derive(Clone)]
struct Item {
    layer: String,
    style: Style,
    geometry: Geometry,
}

type Blocks = BTreeMap<String, Vec<Geometry>>;

struct Page {
    size: Point,
    layers: BTreeMap<String, Style>,
    blocks: Blocks,
    items: Vec<Item>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

fn line(a: Point, b: Point) -> Geometry {
    Geometry::Polyline(vec![a, b], false)
}

fn geometry(shape: &Shape, map: Map, location: &str) -> Result<Geometry, DrawError> {
    let bad = || {
        invalid(
            location,
            "invalid or degenerate drawing primitive",
            "use finite coordinates, positive sizes and enough distinct vertices",
        )
    };
    let output = match shape {
        Shape::Polyline { points, closed } => {
            if points.len() < if *closed { 3 } else { 2 }
                || !points.iter().copied().all(finite)
                || !points.windows(2).any(|w| distance(w[0], w[1]) > EPS)
            {
                return Err(bad());
            }
            Geometry::Polyline(points.iter().map(|p| map.point(*p)).collect(), *closed)
        }
        Shape::Arc {
            centre,
            radius,
            start_deg,
            sweep_deg,
        } => {
            if !finite(*centre)
                || !positive(*radius)
                || !start_deg.is_finite()
                || !positive(sweep_deg.abs())
                || sweep_deg.abs() >= 360.0
            {
                return Err(bad());
            }
            Geometry::Arc {
                centre: map.point(*centre),
                radius: radius * map.factor,
                start: start_deg.rem_euclid(360.0) + map.rotation,
                sweep: *sweep_deg,
            }
        }
        Shape::Circle { centre, radius } => {
            if !finite(*centre) || !positive(*radius) {
                return Err(bad());
            }
            Geometry::Circle(map.point(*centre), radius * map.factor)
        }
        Shape::Hatch { rings, pattern } => {
            let Some((outer, holes)) = rings.split_first() else {
                return Err(bad());
            };
            checked_polygon(location, outer, holes)?;
            Geometry::Hatch(
                rings
                    .iter()
                    .map(|r| r.iter().map(|p| map.point(*p)).collect())
                    .collect(),
                *pattern,
            )
        }
        Shape::Text(t) => {
            if !finite(t.at)
                || !positive(t.height)
                || !t.rotation_deg.is_finite()
                || t.value.chars().any(char::is_control)
            {
                return Err(bad());
            }
            Geometry::Text(Text {
                at: map.point(t.at),
                height: t.height * map.factor,
                rotation_deg: t.rotation_deg + map.rotation,
                align: t.align,
                value: t.value.clone(),
            })
        }
        _ => {
            return Err(invalid(
                location,
                "unsupported primitive in a symbol block",
                "use polylines, arcs or circles in symbols",
            ));
        }
    };
    Ok(output)
}

fn view_shapes(viewport: &Viewport, index: usize) -> Result<(Blocks, Vec<Item>), DrawError> {
    let view = &viewport.view;
    let map = viewport.map()?;
    let prefix = |name| format!("V{index}_{name}");
    let mut blocks = BTreeMap::new();
    for (name, block) in &view.blocks {
        require(
            valid_name(name) && !block.shapes.is_empty(),
            name,
            "invalid or empty block",
            "use a simple ASCII symbol name and include symbol geometry",
        )?;
        let mut shapes = Vec::new();
        for shape in &block.shapes {
            require(
                matches!(
                    shape,
                    Shape::Polyline { .. } | Shape::Arc { .. } | Shape::Circle { .. }
                ),
                name,
                "unsupported shape in block",
                "use polylines, arcs or circles in symbols",
            )?;
            shapes.push(geometry(shape, Map::IDENTITY, name)?);
        }
        blocks.insert(prefix(name), shapes);
    }
    for (layer, style) in &view.layers {
        require(
            valid_name(layer) && positive(style.weight_mm) && style.weight_mm <= 2.11,
            layer,
            "invalid layer name or lineweight",
            "use an ASCII layer name and a pen width from 0 to 2.11 mm",
        )?;
    }
    let mut items = Vec::new();
    for entity in &view.entities {
        let location = entity.layer.as_str();
        let style = *view.layers.get(location).ok_or_else(|| {
            invalid(
                location,
                "missing layer definition",
                "declare the entity's layer in the view",
            )
        })?;
        let mut add = |geometry| {
            items.push(Item {
                layer: entity.layer.clone(),
                style,
                geometry,
            })
        };
        match &entity.shape {
            Shape::Dimension(d) => {
                require(
                    finite(d.from)
                        && finite(d.to)
                        && positive(d.length())
                        && d.offset.is_finite()
                        && positive(d.text_height),
                    location,
                    "invalid dimension",
                    "provide distinct finite endpoints and positive text height",
                )?;
                dimension(d, map, &mut add);
            }
            Shape::Table {
                at,
                table,
                widths,
                row_height,
                text_height,
            } => {
                let specs = TableLayout {
                    at: *at,
                    widths,
                    row_height: *row_height,
                    text_height: *text_height,
                    map,
                };
                table_items(table, specs, location, &mut add)?;
            }
            Shape::Insert {
                block,
                at,
                rotation_deg,
            } => {
                require(
                    view.blocks.contains_key(block) && finite(*at) && rotation_deg.is_finite(),
                    location,
                    "invalid block insertion",
                    "reference a declared block and use a finite placement",
                )?;
                add(Geometry::Insert {
                    block: prefix(block),
                    map: Map {
                        origin: [0.0; 2],
                        at: map.point(*at),
                        factor: map.factor,
                        rotation: map.rotation + rotation_deg,
                    },
                });
            }
            primitive => add(geometry(primitive, map, location)?),
        }
    }
    Ok((blocks, items))
}

fn place(g: &Geometry, map: Map) -> Geometry {
    match g {
        Geometry::Polyline(points, closed) => {
            Geometry::Polyline(points.iter().map(|p| map.point(*p)).collect(), *closed)
        }
        Geometry::Arc {
            centre,
            radius,
            start,
            sweep,
        } => Geometry::Arc {
            centre: map.point(*centre),
            radius: radius * map.factor,
            start: start + map.rotation,
            sweep: *sweep,
        },
        Geometry::Circle(c, r) => Geometry::Circle(map.point(*c), r * map.factor),
        _ => unreachable!("only geometric primitives are legal in blocks"),
    }
}

fn expand<'a>(items: &'a [Item], blocks: &'a Blocks) -> impl Iterator<Item = Item> + 'a {
    items.iter().flat_map(|item| {
        if let Geometry::Insert { block, map } = &item.geometry {
            blocks[block]
                .iter()
                .map(|g| Item {
                    layer: item.layer.clone(),
                    style: item.style,
                    geometry: place(g, *map),
                })
                .collect()
        } else {
            vec![item.clone()]
        }
    })
}

fn bounds(items: &[Item], blocks: &Blocks) -> Result<[Point; 2], DrawError> {
    let points = expand(items, blocks).flat_map(|item| {
        let points = match item.geometry {
            Geometry::Polyline(p, _) => p,
            Geometry::Hatch(rings, _) => rings.into_iter().flatten().collect(),
            Geometry::Circle(c, r) => vec![sub(c, [r; 2]), add(c, [r; 2])],
            Geometry::Arc {
                centre,
                radius,
                start,
                sweep,
            } => {
                let (low, delta) = if sweep > 0.0 {
                    (start, sweep)
                } else {
                    (start + sweep, -sweep)
                };
                [0.0, 90.0, 180.0, 270.0]
                    .into_iter()
                    .filter(|a| (a - low).rem_euclid(360.0) <= delta)
                    .chain([start, start + sweep])
                    .map(|a| add(centre, mul(unit(a), radius)))
                    .collect()
            }
            Geometry::Text(t) => font::strokes(&t).into_iter().flatten().collect(),
            Geometry::Insert { .. } => unreachable!("expanded above"),
        };
        points.into_iter().flat_map(move |p| {
            let r = item.style.weight_mm / 2.0;
            [sub(p, [r; 2]), add(p, [r; 2])]
        })
    });
    let [lo, hi] = plan::bounds(points);
    require(
        finite(lo) && finite(hi),
        "viewport",
        "empty drawing or nonfinite extent",
        "include valid visible geometry and use reasonable coordinate magnitudes",
    )?;
    Ok([lo, hi])
}

pub(crate) fn viewport_bounds(viewport: &Viewport) -> Result<[Point; 2], DrawError> {
    let (blocks, items) = view_shapes(viewport, 0)?;
    bounds(&items, &blocks)
}

fn page(sheet: &Sheet) -> Result<Page, DrawError> {
    require(
        !sheet.viewports.is_empty(),
        &sheet.info.id,
        "empty sheet",
        "add at least one viewport",
    )?;
    let (title, top) = sheet.title_block()?;
    let mut layers = title.layers.clone();
    let viewport = Viewport {
        view: title,
        scale: 1000,
        model_origin: [0.0; 2],
        paper_origin_mm: [0.0; 2],
    };
    let (mut blocks, mut items) = view_shapes(&viewport, 0)?;
    for (index, viewport) in sheet.viewports.iter().enumerate() {
        let (symbols, shapes) = view_shapes(viewport, index + 1)?;
        sheet.check_content(bounds(&shapes, &symbols)?, top)?;
        blocks.extend(symbols);
        items.extend(shapes);
        for (name, style) in &viewport.view.layers {
            require(
                layers.get(name).is_none_or(|existing| existing == style),
                name,
                "conflicting styles for one sheet layer",
                "use consistent styles for shared layer names",
            )?;
            layers.insert(name.clone(), *style);
        }
    }
    Ok(Page {
        size: sheet.info.paper.size_mm(sheet.info.orientation),
        layers,
        blocks,
        items,
    })
}

fn dimension(d: &Dimension, map: Map, push: &mut impl FnMut(Geometry)) {
    let u = mul(sub(d.to, d.from), 1.0 / d.length());
    let n = left(u);
    let offset = mul(n, d.offset);
    let sign = if d.offset < 0.0 { -1.0 } else { 1.0 };
    let tick = mul(add(u, n), 0.44 * d.text_height);
    let a = add(d.from, offset);
    let b = add(d.to, offset);
    let label = d.label();
    let outside = d.length() < font::width(&label, d.text_height) + d.text_height;
    push(line(map.point(a), map.point(b)));
    for (measured, end) in [(d.from, a), (d.to, b)] {
        let gap = mul(n, (0.30 * d.text_height).min(d.offset.abs() / 2.0) * sign);
        push(line(
            map.point(add(measured, gap)),
            map.point(add(end, mul(n, 0.6 * d.text_height * sign))),
        ));
        push(line(map.point(sub(end, tick)), map.point(add(end, tick))));
    }
    let rotation = (angle(u) + 90.0).rem_euclid(180.0) - 90.0;
    let above = left(unit(rotation));
    let mid = if outside {
        add(
            b,
            mul(u, d.text_height + font::width(&label, d.text_height) / 2.0),
        )
    } else {
        mul(add(a, b), 0.5)
    };
    push(Geometry::Text(Text {
        at: map.point(add(mid, mul(above, 0.45 * d.text_height))),
        height: d.text_height * map.factor,
        rotation_deg: rotation,
        align: Align::Centre,
        value: label,
    }));
}

struct TableLayout<'a> {
    at: Point,
    widths: &'a [f64],
    row_height: f64,
    text_height: f64,
    map: Map,
}

fn table_items(
    table: &Table,
    specs: TableLayout<'_>,
    location: &str,
    push: &mut impl FnMut(Geometry),
) -> Result<(), DrawError> {
    let TableLayout {
        at,
        widths,
        row_height,
        text_height,
        map,
    } = specs;
    let columns = table.columns.len();
    require(
        columns > 0
            && widths.len() == columns
            && widths.iter().copied().all(positive)
            && table.rows.iter().all(|r| r.len() == columns)
            && finite(at)
            && positive(row_height)
            && positive(text_height)
            && row_height > 1.3 * text_height,
        location,
        "invalid table layout",
        "match widths and row lengths to columns and leave space for text",
    )?;
    let label =
        |at, size, value: &str| geometry(&text(at, size, Align::Left, value), map, location);
    push(label(
        add(at, [0.0, -text_height * 1.15]),
        text_height * 1.15,
        &table.title,
    )?);
    let top = at[1] - row_height;
    let bottom = top - (table.rows.len() + 1) as f64 * row_height;
    let end = at[0] + widths.iter().sum::<f64>();
    let mut x = at[0];
    push(line(map.point([x, top]), map.point([x, bottom])));
    for w in widths {
        x += w;
        push(line(map.point([x, top]), map.point([x, bottom])));
    }
    for (i, row) in std::iter::once(&table.columns)
        .chain(&table.rows)
        .enumerate()
    {
        let y = top - i as f64 * row_height;
        push(line(map.point([at[0], y]), map.point([end, y])));
        let mut x = at[0];
        for (cell, w) in row.iter().zip(widths) {
            require(
                font::width(cell, text_height) + text_height <= *w + EPS,
                location,
                "table cell exceeds column width",
                "increase the column width or shorten the label",
            )?;
            push(label(
                [x + 0.5 * text_height, y - (row_height + text_height) / 2.0],
                text_height,
                cell,
            )?);
            x += w;
        }
    }
    push(line(map.point([at[0], bottom]), map.point([end, bottom])));
    Ok(())
}

fn hatch_spec(pattern: Hatch) -> (f64, f64) {
    match pattern {
        Hatch::Structure => (45.0, 1.8),
        Hatch::Insulation => (135.0, 1.35),
        Hatch::Solid => unreachable!("solid fills have no line pattern"),
    }
}

/// Clip parallel scan lines using even/odd intersections and a half-open edge rule.
/// See Foley et al., Computer Graphics: Principles and Practice, 2nd ed., §3.6.
fn hatch_lines(rings: &[Vec<Point>], pattern: Hatch) -> Vec<[Point; 2]> {
    let (angle, step) = hatch_spec(pattern);
    let direction = unit(angle);
    let normal = left(direction);
    let [lo, hi] = rings
        .iter()
        .flatten()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], &p| {
            let t = dot(p, normal);
            [a.min(t), b.max(t)]
        });
    let mut lines = Vec::new();
    for index in (lo / step).ceil() as i32..=(hi / step).floor() as i32 {
        let y = f64::from(index) * step;
        let mut xs = Vec::new();
        for ring in rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (ya, yb) = (dot(a, normal), dot(b, normal));
                if (ya > y) != (yb > y) {
                    xs.push(dot(add(a, mul(sub(b, a), (y - ya) / (yb - ya))), direction));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        let point = |x| add(mul(direction, x), mul(normal, y));
        lines.extend(
            xs.as_chunks::<2>()
                .0
                .iter()
                .filter(|p| p[1] - p[0] > EPS)
                .map(|p| [point(p[0]), point(p[1])]),
        );
    }
    lines
}
