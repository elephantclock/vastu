use std::collections::BTreeMap;

use crate::{DrawError, invalid};

/// Cartesian 2D point. Distances are metres in a view and millimetres on paper.
pub type Point = [f64; 2];

/// Built-in stroke patterns with physical paper-space spacing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineType {
    /// Continuous line.
    #[default]
    Continuous,
    /// Regular dashed line.
    Dashed,
    /// Alternating long and short dashes.
    Centre,
}

impl LineType {
    pub(crate) fn dash_mm(self) -> &'static [f64] {
        match self {
            Self::Continuous => &[],
            Self::Dashed => &[2.0, 1.0],
            Self::Centre => &[4.0, 1.0, 0.6, 1.0],
        }
    }
}

/// Discipline layer style. Black is used for all strokes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Physical pen width in millimetres.
    pub weight_mm: f64,
    /// Stroke pattern.
    pub line_type: LineType,
}

/// Hatch fill plotted with constant paper-space spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hatch {
    /// Solid black poche.
    Solid,
    /// Forward diagonal lines for structure.
    Structure,
    /// Backward diagonal lines for insulation.
    Insulation,
}

/// Horizontal justification at a text baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Origin is at the beginning of the text.
    Left,
    /// Text is centred at the origin.
    Centre,
}

/// Single-line lettering with a height measured at uppercase characters.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Baseline anchor.
    pub at: Point,
    /// Cap height.
    pub height: f64,
    /// Counter-clockwise rotation from +X in degrees.
    pub rotation_deg: f64,
    /// Baseline justification.
    pub align: Align,
    /// Text content. SVG and PDF transliterate characters outside the font.
    pub value: String,
}

/// A linear dimension between two points in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimension {
    /// First measured point.
    pub from: Point,
    /// Second measured point.
    pub to: Point,
    /// Signed perpendicular offset of the dimension line, positive left of the segment.
    pub offset: f64,
    /// Letter height in model metres.
    pub text_height: f64,
}

impl Dimension {
    /// Measured length in metres.
    pub fn length(&self) -> f64 {
        distance(self.from, self.to)
    }

    /// Dimension label in millimetres, rounded to the nearest millimetre.
    pub fn label(&self) -> String {
        format!("{:.0}", self.length() * 1000.0)
    }
}

/// A schedule with headings and ordered rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Table heading.
    pub title: String,
    /// Column headings.
    pub columns: Vec<String>,
    /// Cells, one vector per row.
    pub rows: Vec<Vec<String>>,
}

/// Ordered vector primitives. Hatch boundaries consist of an exterior followed by holes.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A straight-edged path.
    Polyline {
        /// Ordered vertices.
        points: Vec<Point>,
        /// Connect last vertex to first.
        closed: bool,
    },
    /// A circular arc.
    Arc {
        /// Centre point.
        centre: Point,
        /// Radius.
        radius: f64,
        /// Starting angle in degrees from +X.
        start_deg: f64,
        /// Signed sweep in degrees. Positive is counter-clockwise.
        sweep_deg: f64,
    },
    /// A complete circle.
    Circle {
        /// Centre point.
        centre: Point,
        /// Radius.
        radius: f64,
    },
    /// Filled polygon with optional holes.
    Hatch {
        /// Open rings of vertices, exterior followed by any interior rings.
        rings: Vec<Vec<Point>>,
        /// Fill pattern.
        pattern: Hatch,
    },
    /// Single-line text.
    Text(Text),
    /// Linear dimension.
    Dimension(Dimension),
    /// Placed instance of a named block.
    Insert {
        /// Block key from the view's block dictionary.
        block: String,
        /// Insertion point.
        at: Point,
        /// Counter-clockwise rotation from +X in degrees.
        rotation_deg: f64,
    },
    /// Table with explicit column widths.
    Table {
        /// Top-left corner of the table heading.
        at: Point,
        /// Table data.
        table: Table,
        /// Width of each column.
        widths: Vec<f64>,
        /// Height of each row, including headings.
        row_height: f64,
        /// Cap height of table text.
        text_height: f64,
    },
}

/// A primitive and the layer that controls its pen style.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    /// Layer key from the view's layer dictionary.
    pub layer: String,
    /// Geometry or annotation.
    pub shape: Shape,
}

/// Reusable symbol with block-local coordinates. Block shapes use the insertion layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Ordered block geometry. Blocks contain polylines, circles, and arcs.
    pub shapes: Vec<Shape>,
}

/// A view's model-space entities and their definitions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Named discipline layers, sorted by name.
    pub layers: BTreeMap<String, Style>,
    /// Block definitions, sorted by name.
    pub blocks: BTreeMap<String, Block>,
    /// Paint order, back to front.
    pub entities: Vec<Entity>,
}

pub(crate) const EPS: f64 = 1e-8;

pub(crate) fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

pub(crate) fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn mul(a: Point, factor: f64) -> Point {
    [a[0] * factor, a[1] * factor]
}

pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub(crate) fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub(crate) fn left(a: Point) -> Point {
    [-a[1], a[0]]
}

pub(crate) fn angle(a: Point) -> f64 {
    vastu_math::atan2(a[1], a[0]).to_degrees()
}

pub(crate) fn unit(angle: f64) -> Point {
    let (s, c) = vastu_math::sin_cos(angle.to_radians());
    [c, s]
}

pub(crate) fn rotate(p: Point, deg: f64) -> Point {
    let u = unit(deg);
    sub(mul(u, p[0]), mul(left(u), -p[1]))
}

pub(crate) fn distance(a: Point, b: Point) -> f64 {
    let d = sub(a, b);
    vastu_math::hypot(d[0], d[1])
}

pub(crate) fn positive(n: f64) -> bool {
    n.is_finite() && n > EPS
}

pub(crate) fn finite(p: Point) -> bool {
    p.into_iter().all(f64::is_finite)
}

pub(crate) fn text(at: Point, height: f64, align: Align, value: impl Into<String>) -> Shape {
    Shape::Text(Text {
        at,
        height,
        rotation_deg: 0.0,
        align,
        value: value.into(),
    })
}

pub(crate) fn path(points: impl Into<Vec<Point>>, closed: bool) -> Shape {
    Shape::Polyline {
        points: points.into(),
        closed,
    }
}

pub(crate) fn rect(lo: Point, hi: Point) -> [Point; 4] {
    [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
}

pub(crate) fn paper_unit(scale: u32) -> Result<f64, DrawError> {
    if scale == 0 {
        return Err(invalid(
            "scale",
            "scale is zero",
            "use a positive denominator",
        ));
    }
    Ok(f64::from(scale) / 1000.0)
}

impl View {
    pub(crate) fn push(&mut self, layer: &str, shape: Shape) {
        self.layers.entry(layer.into()).or_insert_with(|| {
            let (weight_mm, line_type) = match layer {
                "A-WALL" | "A-SECT" => (0.40, LineType::Continuous),
                "A-WALL-FNSH" | "A-WALL-HATCH" | "A-ANNO-GRID" => (0.13, LineType::Continuous),
                "A-STAIR-CUT" | "A-GLAZ-OVER" | "A-DOOR-OVER" => (0.18, LineType::Dashed),
                "A-ANNO-DATM" | "A-STAIR-WALK" => (0.18, LineType::Centre),
                "S-COL" | "S-REBAR" => (0.35, LineType::Continuous),
                "S-FTNG" | "S-CONC" => (0.30, LineType::Continuous),
                "S-BEAM" => (0.25, LineType::Continuous),
                "S-BEAM-GND" | "S-SITE" | "S-COVER" => (0.15, LineType::Dashed),
                "S-GRID" => (0.13, LineType::Centre),
                "S-SLAB" | "S-ANNO" => (0.13, LineType::Continuous),
                _ => (0.20, LineType::Continuous),
            };
            Style {
                weight_mm,
                line_type,
            }
        });
        self.entities.push(Entity {
            layer: layer.into(),
            shape,
        });
    }

    pub(crate) fn line(&mut self, layer: &str, a: Point, b: Point) {
        if distance(a, b) > EPS {
            self.push(layer, path([a, b], false));
        }
    }
}
