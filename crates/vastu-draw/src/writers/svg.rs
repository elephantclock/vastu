use std::fmt::Write;

use crate::font;
use crate::ir::{Hatch, Point, add, mul, unit};
use crate::{DrawError, Sheet};

use super::{Geometry, expand, hatch_lines, page};

/// Encode one sheet as standalone SVG with millimetre dimensions and vector lettering.
pub fn svg(sheet: &Sheet) -> Result<String, DrawError> {
    let page = page(sheet)?;
    let [w, h] = page.size;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<title>{}</title>\n<rect width=\"{w}\" height=\"{h}\" fill=\"white\"/>\n<g transform=\"translate(0 {h}) scale(1 -1)\" fill=\"none\" stroke=\"black\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n",
        xml(&sheet.info.title)
    );
    for item in expand(&page.items, &page.blocks) {
        write!(
            out,
            "<g class=\"{}\" stroke-width=\"{}\"",
            item.layer, item.style.weight_mm
        )
        .unwrap();
        let dash = item.style.line_type.dash_mm();
        if !dash.is_empty() {
            let dash = dash
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            write!(out, " stroke-dasharray=\"{dash}\"").unwrap();
        }
        match item.geometry {
            Geometry::Text(t) => {
                writeln!(
                    out,
                    " aria-label=\"{}\" stroke-dasharray=\"none\">",
                    xml(&t.value)
                )
                .unwrap();
                for stroke in font::strokes(&t) {
                    polyline(&mut out, &[stroke], false, false);
                }
            }
            g => {
                out.push_str(">\n");
                match g {
                    Geometry::Polyline(p, closed) => polyline(&mut out, &[p], closed, false),
                    Geometry::Circle([x, y], r) => {
                        writeln!(out, "<circle cx=\"{x:.6}\" cy=\"{y:.6}\" r=\"{r:.6}\"/>").unwrap()
                    }
                    Geometry::Arc {
                        centre,
                        radius,
                        start,
                        sweep,
                    } => {
                        let [x, y] = add(centre, mul(unit(start), radius));
                        let [a, b] = add(centre, mul(unit(start + sweep), radius));
                        let large = u8::from(sweep.abs() > 180.0);
                        let ccw = u8::from(sweep > 0.0);
                        writeln!(out, "<path d=\"M{x:.6} {y:.6} A{radius:.6} {radius:.6} 0 {large} {ccw} {a:.6} {b:.6}\"/>").unwrap();
                    }
                    Geometry::Hatch(rings, Hatch::Solid) => polyline(&mut out, &rings, true, true),
                    Geometry::Hatch(rings, pattern) => {
                        for pair in hatch_lines(&rings, pattern) {
                            polyline(&mut out, &[pair.to_vec()], false, false);
                        }
                    }
                    _ => unreachable!("handled before drawing primitives"),
                }
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n</svg>\n");
    Ok(out)
}

fn polyline(out: &mut String, paths: &[Vec<Point>], closed: bool, fill: bool) {
    out.push_str("<path d=\"");
    for points in paths {
        for (i, [x, y]) in points.iter().enumerate() {
            let command = if i == 0 { 'M' } else { 'L' };
            write!(out, "{command}{x:.6} {y:.6} ").unwrap();
        }
        if closed {
            out.push_str("Z ");
        }
    }
    out.push('"');
    if fill {
        out.push_str(" fill=\"black\" fill-rule=\"evenodd\" stroke=\"none\"");
    }
    out.push_str("/>\n");
}

fn xml(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}
