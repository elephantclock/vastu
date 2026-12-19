//! Bar bending schedule: one row per bar mark with BS 8666 style dimensions A..E.

use std::collections::BTreeMap;
use vastu_bim::{BeamKind, Building, ElementClass, Footing, RebarSet, Section, Structure};

use crate::WorkerError;

/// One scheduled bar mark.
#[derive(Clone, Debug, PartialEq)]
pub struct BarRow {
    /// Bar mark from the designer.
    pub mark: String,
    /// Member (host element id).
    pub member: String,
    /// Member kind: footing, column, beam, ground beam or slab.
    pub member_kind: String,
    /// Placement text from the designer.
    pub layer: String,
    /// Bar diameter, mm.
    pub diameter_mm: u32,
    /// BS 8666 shape code.
    pub shape: String,
    /// Dimensions A..E in mm; unused dimensions are `None`.
    pub dims: [Option<u32>; 5],
    /// Cut length of one bar, mm, rounded up to 25 mm.
    pub cut_mm: u32,
    /// Number of bars.
    pub count: u32,
    /// Total length, m.
    pub total_m: f64,
    /// Unit weight, kg/m.
    pub unit_kg_m: f64,
    /// Total weight, kg.
    pub total_kg: f64,
}

/// The schedule with totals.
#[derive(Clone, Debug, PartialEq)]
pub struct Bbs {
    /// Rows ordered by member kind, member id and designer order.
    pub rows: Vec<BarRow>,
    /// Total mass per diameter, kg, ascending diameter.
    pub by_diameter: Vec<(u32, f64)>,
    /// Total mass per member kind, kg.
    pub by_kind: Vec<(String, f64)>,
    /// Total mass, kg.
    pub total_kg: f64,
}

impl Bbs {
    /// Mass of the bars of one member, kg.
    pub fn member_kg(&self, member: &str) -> f64 {
        self.rows
            .iter()
            .filter(|r| r.member == member)
            .map(|r| r.total_kg)
            .sum()
    }
}

/// Unit weight of a round bar, kg/m: d^2 / 162.2 (d in mm).
pub fn unit_weight(d_mm: u32) -> f64 {
    f64::from(d_mm).powi(2) / 162.2
}

/// Exact cut length in mm from the shape code and dimensions (before rounding).
///
/// - `00` straight bar: `A`.
/// - `11` bar with one bend: `A + B - 0.5r - d`, `r` the bend's inner radius (mandrel 4d up
///   to 16 mm, 7d above).
/// - `51` closed link with hooks: `2(A + B) + 20d`.
pub fn cut_length_exact(shape: &str, dims: &[Option<u32>; 5], d: u32) -> Option<f64> {
    let a = f64::from(dims[0]?);
    let d = f64::from(d);
    match shape {
        "00" => Some(a),
        "11" => {
            let b = f64::from(dims[1]?);
            let r = if d <= 16.0 { 2.0 * d } else { 3.5 * d };
            Some(a + b - 0.5 * r - d)
        }
        "51" => {
            let b = f64::from(dims[1]?);
            Some(2.0 * (a + b) + 20.0 * d)
        }
        _ => None,
    }
}

/// Cut length rounded up to the next 25 mm, as scheduled.
pub fn cut_length(shape: &str, dims: &[Option<u32>; 5], d: u32) -> Option<u32> {
    cut_length_exact(shape, dims, d).map(|l| ((l / 25.0).ceil() * 25.0) as u32)
}

fn cover_mm(st: &Structure, class: ElementClass) -> f64 {
    st.materials
        .concrete
        .iter()
        .find(|c| c.element == class)
        .map_or(0.0, |c| c.cover_mm)
}

fn kind_of(st: &Structure, host: &str) -> (&'static str, u8) {
    if st.footings.iter().any(|f| f.id == host) {
        ("footing", 0)
    } else if let Some(b) = st.beams.iter().find(|b| b.id == host) {
        if b.kind == BeamKind::Ground {
            ("ground beam", 1)
        } else {
            ("beam", 3)
        }
    } else if st.columns.iter().any(|c| c.id == host) {
        ("column", 2)
    } else {
        ("slab", 4)
    }
}

fn footing_of<'a>(st: &'a Structure, column: &str) -> Option<&'a Footing> {
    st.footings
        .iter()
        .find(|f| f.supports.iter().any(|s| s == column))
}

/// Dimensions A..E for a designer rebar set, derived from the host geometry so that the
/// shape's formula reproduces the designer's cut length.
fn dimensions(st: &Structure, r: &RebarSet) -> Result<[Option<u32>; 5], WorkerError> {
    let d = r.diameter_mm;
    let cut = r.cut_length_mm;
    let mut dims = [None; 5];
    match r.shape_code.as_str() {
        "00" => dims[0] = Some(cut),
        "51" => {
            let (b, h, class) = if let Some(c) = st.columns.iter().find(|c| c.id == r.host) {
                match &c.section {
                    Section::Rect { b, h } => (*b, *h, ElementClass::Column),
                    Section::Circle { d } => (*d, *d, ElementClass::Column),
                }
            } else if let Some(bm) = st.beams.iter().find(|b| b.id == r.host) {
                let class = if bm.kind == BeamKind::Ground {
                    ElementClass::GroundBeam
                } else {
                    ElementClass::Beam
                };
                (bm.b, bm.h, class)
            } else {
                return Err(WorkerError::Shape {
                    mark: r.mark.clone(),
                    shape: "51 on a member that is not a column or beam".into(),
                });
            };
            let c = cover_mm(st, class);
            let a = (b * 1000.0 - 2.0 * c).round().max(0.0) as u32;
            let bb = (h * 1000.0 - 2.0 * c).round().max(0.0) as u32;
            dims[0] = Some(a);
            dims[1] = Some(bb);
            if cut_length("51", &dims, d) != Some(cut) {
                // Keep the designer's length: A stays, B absorbs the difference.
                let b2 = (f64::from(cut) / 2.0 - 10.0 * f64::from(d) - f64::from(a)).round();
                dims[1] = Some(b2.max(0.0) as u32);
            }
        }
        "11" => {
            let t = footing_of(st, &r.host).map_or(0.4, |f| f.thickness);
            let cover = cover_mm(st, ElementClass::Foundation);
            let b = (t * 1000.0 - cover + 12.0 * f64::from(d)).round().max(0.0) as u32;
            dims[1] = Some(b);
            // The designer's length is the gross A + B; A is the rest.
            dims[0] = Some(cut.saturating_sub(b));
        }
        other => {
            return Err(WorkerError::Shape {
                mark: r.mark.clone(),
                shape: other.into(),
            });
        }
    }
    Ok(dims)
}

pub(crate) fn bbs(b: &Building) -> Result<Bbs, WorkerError> {
    let st = b.structure.as_ref().ok_or(WorkerError::NoStructure)?;
    let mut rows = Vec::new();
    for (i, r) in st.rebar.iter().enumerate() {
        let dims = dimensions(st, r)?;
        let cut =
            cut_length(&r.shape_code, &dims, r.diameter_mm).ok_or_else(|| WorkerError::Shape {
                mark: r.mark.clone(),
                shape: r.shape_code.clone(),
            })?;
        let (kind, rank) = kind_of(st, &r.host);
        let total_m = f64::from(cut) * f64::from(r.count) / 1000.0;
        let unit = unit_weight(r.diameter_mm);
        rows.push((
            rank,
            r.host.clone(),
            i,
            BarRow {
                mark: r.mark.clone(),
                member: r.host.clone(),
                member_kind: kind.into(),
                layer: r.layer.clone(),
                diameter_mm: r.diameter_mm,
                shape: r.shape_code.clone(),
                dims,
                cut_mm: cut,
                count: r.count,
                total_m,
                unit_kg_m: unit,
                total_kg: total_m * unit,
            },
        ));
    }
    rows.sort_by(|a, b| (a.0, &a.1, a.2).cmp(&(b.0, &b.1, b.2)));
    let rows: Vec<BarRow> = rows.into_iter().map(|r| r.3).collect();
    let mut by_d: BTreeMap<u32, f64> = BTreeMap::new();
    let mut by_k: BTreeMap<String, f64> = BTreeMap::new();
    for r in &rows {
        *by_d.entry(r.diameter_mm).or_default() += r.total_kg;
        *by_k.entry(r.member_kind.clone()).or_default() += r.total_kg;
    }
    let total_kg = rows.iter().map(|r| r.total_kg).sum();
    Ok(Bbs {
        rows,
        by_diameter: by_d.into_iter().collect(),
        by_kind: by_k.into_iter().collect(),
        total_kg,
    })
}
