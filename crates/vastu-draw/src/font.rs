//! Hershey Roman Simplex glyphs, drawn by Dr. A. V. Hershey at the US National Bureau of Standards
//! and distributed in James Hurt format by the Usenet Font Consortium.
//! <https://github.com/kamalmostafa/hershey-fonts/tree/master/hershey-fonts>
//! The glyph-data redistribution terms and acknowledgements are in HERSHEY-LICENSE.
//! The included data is in James Hurt format. No library code is taken from the distribution.

use crate::ir::{Align, Point, Text, add, rotate};

const ROMAN: &str = include_str!("rowmans.jhf");
const CAP: f64 = 21.0;
const BASE: i16 = 9;

fn glyph(c: char) -> &'static [u8] {
    let index = (c as usize).saturating_sub(32);
    static GLYPHS: std::sync::LazyLock<Vec<&'static [u8]>> =
        std::sync::LazyLock::new(|| ROMAN.lines().map(|line| &line.as_bytes()[8..]).collect());
    GLYPHS
        .get(index)
        .copied()
        .unwrap_or(GLYPHS['?' as usize - 32])
}

fn code(b: u8) -> i16 {
    i16::from(b) - i16::from(b'R')
}

fn characters(value: &str) -> impl Iterator<Item = (char, f64, f64)> + '_ {
    value.chars().map(|c| match c {
        '²' => ('2', 0.62, 0.48),
        '³' => ('3', 0.62, 0.48),
        '°' => ('o', 0.55, 0.60),
        '−' | '–' | '—' => ('-', 1.0, 0.0),
        '×' => ('x', 1.0, 0.0),
        'ä' | 'à' | 'á' | 'â' | 'ã' => ('a', 1.0, 0.0),
        'é' | 'è' | 'ê' | 'ë' => ('e', 1.0, 0.0),
        'ö' | 'ò' | 'ó' | 'ô' => ('o', 1.0, 0.0),
        'ü' | 'ù' | 'ú' | 'û' => ('u', 1.0, 0.0),
        'ñ' => ('n', 1.0, 0.0),
        'ç' => ('c', 1.0, 0.0),
        ' '..='~' => (c, 1.0, 0.0),
        _ => ('?', 1.0, 0.0),
    })
}

pub(crate) fn width(value: &str, height: f64) -> f64 {
    characters(value)
        .map(|(c, scale, _)| {
            let g = glyph(c);
            f64::from(code(g[1]) - code(g[0])) * (height / CAP) * scale
        })
        .sum()
}

pub(crate) fn strokes(text: &Text) -> Vec<Vec<Point>> {
    let mut x = match text.align {
        Align::Left => 0.0,
        Align::Centre => -width(&text.value, text.height) / 2.0,
    };
    let mut paths = Vec::new();
    for (c, scale, rise) in characters(&text.value) {
        let g = glyph(c);
        let left = code(g[0]);
        let unit = text.height / CAP * scale;
        let mut stroke = Vec::new();
        for p in g[2..].as_chunks::<2>().0 {
            if p == b" R" {
                if !stroke.is_empty() {
                    paths.push(std::mem::take(&mut stroke));
                }
            } else {
                let point = [
                    x + f64::from(code(p[0]) - left) * unit,
                    f64::from(BASE - code(p[1])) * unit + text.height * rise,
                ];
                stroke.push(add(text.at, rotate(point, text.rotation_deg)));
            }
        }
        if !stroke.is_empty() {
            paths.push(stroke);
        }
        x += f64::from(code(g[1]) - left) * unit;
    }
    paths
}
