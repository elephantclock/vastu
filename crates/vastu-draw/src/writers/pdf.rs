//! Minimal PDF writer following Adobe PDF Reference 1.7, §§3.4, 3.6 and 4.4.
//! <https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf>

use std::fmt::Write as _;
use std::io::Write as _;

use crate::font;
use crate::ir::{Hatch, Point, add, left, mul, sub, unit};
use crate::model::require;
use crate::{DrawError, Sheet};

use super::{Geometry, Page, expand, hatch_lines, page};

const POINTS_PER_MM: f64 = 72.0 / 25.4;

/// Encode a multi-page, true-scale PDF. The PDF contains paths for all lettering and requests
/// printing with page scaling disabled.
pub fn pdf(sheets: &[Sheet]) -> Result<Vec<u8>, DrawError> {
    require(
        !sheets.is_empty(),
        "PDF",
        "empty sheet set",
        "provide at least one sheet",
    )?;
    let pages: Vec<_> = sheets.iter().map(page).collect::<Result<_, _>>()?;
    let mut out = b"%PDF-1.6\n%\xC2\xB5\xC2\xB6\n".to_vec();
    let mut offsets = vec![0];
    let mut object = |data: &str| {
        let id = offsets.len();
        offsets.push(out.len());
        write!(out, "{id} 0 obj\n{data}\nendobj\n").unwrap();
    };
    object("<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /PrintScaling /None >> >>");
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    object(&format!(
        "<< /Type /Pages /Count {} /Kids [{kids}] >>",
        pages.len()
    ));
    for (i, page) in pages.iter().enumerate() {
        let content_id = 4 + 2 * i;
        let [w, h] = mul(page.size, POINTS_PER_MM);
        object(&format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.8} {h:.8}] /Resources << >> /Contents {content_id} 0 R >>"
        ));
        let stream = content(page);
        object(&format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let start = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", offsets.len()).unwrap();
    for offset in &offsets[1..] {
        writeln!(out, "{offset:010} 00000 n ").unwrap();
    }
    write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
        offsets.len()
    )
    .unwrap();
    Ok(out)
}

fn content(page: &Page) -> String {
    let mut out = format!("q\n{POINTS_PER_MM:.12} 0 0 {POINTS_PER_MM:.12} 0 0 cm\n1 J 1 j\n");
    for item in expand(&page.items, &page.blocks) {
        writeln!(out, "{:.6} w", item.style.weight_mm).unwrap();
        let dash = if matches!(item.geometry, Geometry::Text(_)) {
            &[]
        } else {
            item.style.line_type.dash_mm()
        };
        write!(out, "[").unwrap();
        for v in dash {
            write!(out, "{v} ").unwrap();
        }
        out.push_str("] 0 d\n");
        match item.geometry {
            Geometry::Polyline(points, closed) => {
                path(&mut out, &points, closed);
                out.push_str("S\n");
            }
            Geometry::Circle(centre, radius) => {
                arc(&mut out, centre, radius, 0.0, 360.0);
                out.push_str("h S\n");
            }
            Geometry::Arc {
                centre,
                radius,
                start,
                sweep,
            } => {
                arc(&mut out, centre, radius, start, sweep);
                out.push_str("S\n");
            }
            Geometry::Text(t) => {
                let strokes = font::strokes(&t);
                for stroke in &strokes {
                    path(&mut out, stroke, false);
                }
                if !strokes.is_empty() {
                    out.push_str("S\n");
                }
            }
            Geometry::Hatch(rings, Hatch::Solid) => {
                for ring in rings {
                    path(&mut out, &ring, true);
                }
                out.push_str("f*\n");
            }
            Geometry::Hatch(rings, pattern) => {
                let lines = hatch_lines(&rings, pattern);
                for line in &lines {
                    path(&mut out, line, false);
                }
                if !lines.is_empty() {
                    out.push_str("S\n");
                }
            }
            Geometry::Insert { .. } => unreachable!("expanded above"),
        }
    }
    out.push_str("Q\n");
    out
}

fn path(out: &mut String, points: &[Point], closed: bool) {
    for (i, [x, y]) in points.iter().enumerate() {
        let op = if i == 0 { 'm' } else { 'l' };
        writeln!(out, "{x:.6} {y:.6} {op}").unwrap();
    }
    if closed {
        out.push_str("h\n");
    }
}

/// Tangent-matched cubic approximation, split into spans no larger than a quadrant.
/// See L. Maisonobe, Drawing an elliptical arc using polylines, quadratic or cubic Bézier curves.
fn arc(out: &mut String, centre: Point, radius: f64, start: f64, sweep: f64) {
    let count = (sweep.abs() / 90.0).ceil() as usize;
    let step = sweep / count as f64;
    let k = 4.0 / 3.0 * vastu_math::tan(step.to_radians() / 4.0) * radius;
    let [x, y] = add(centre, mul(unit(start), radius));
    writeln!(out, "{x:.6} {y:.6} m").unwrap();
    for i in 0..count {
        let a = unit(start + i as f64 * step);
        let b = unit(start + (i + 1) as f64 * step);
        let p = add(centre, mul(a, radius));
        let q = add(centre, mul(b, radius));
        let [ax, ay] = add(p, mul(left(a), k));
        let [bx, by] = sub(q, mul(left(b), k));
        let [qx, qy] = q;
        writeln!(out, "{ax:.6} {ay:.6} {bx:.6} {by:.6} {qx:.6} {qy:.6} c").unwrap();
    }
}
