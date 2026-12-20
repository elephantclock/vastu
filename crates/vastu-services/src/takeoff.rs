//! Shared take-off of a service network: straight pieces and fittings. The IFC export and the
//! bill of quantities both read it, so their counts agree.
//!
//! Piece rule: a segment runs `from` node, then its `route` points, then `to` node; each pair of
//! consecutive distinct points is one straight piece. Fitting rule: a bend at every interior
//! route point or two-segment node where the direction changes by more than 5 degrees, and
//! `degree - 2` tees at every node where three or more segments meet. Cables get no fittings.
//!
//! Preliminary: requires MEP engineer design and stamp. Not for construction: requires review
//! and stamp by a licensed engineer.

use std::collections::BTreeMap;
use vastu_bim::{P3, Segment, SegmentSize, System};

/// Minimum change of direction that counts as a bend, degrees.
pub const BEND_MIN_DEG: f64 = 5.0;

/// `cos(BEND_MIN_DEG)`, a constant so no platform libm is called.
const COS_BEND_MIN: f64 = 0.996_194_698_091_745_5;

/// One straight run between two points.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Segment id.
    pub segment: String,
    /// Position along the segment, from 0.
    pub index: usize,
    pub a: P3,
    pub b: P3,
}

impl Piece {
    pub fn length(&self) -> f64 {
        dist(self.a, self.b)
    }
}

/// Bend or tee.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FittingKind {
    Bend,
    Tee,
}

/// A fitting at a point of the network.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitting {
    /// Stable id, `<system>:<node or segment>:<n>`.
    pub id: String,
    pub kind: FittingKind,
    pub at: P3,
    /// Largest size among the segments meeting here.
    pub size: Option<SegmentSize>,
    pub segments: Vec<String>,
}

fn dist(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Distinct consecutive points of a polyline as straight pieces `(a, b)`.
pub fn polyline_pieces(points: &[P3]) -> Vec<(P3, P3)> {
    let mut out = vec![];
    let mut last: Option<P3> = None;
    for &p in points {
        if let Some(l) = last {
            if dist(l, p) > 1e-6 {
                out.push((l, p));
                last = Some(p);
            }
        } else {
            last = Some(p);
        }
    }
    out
}

/// All points of a segment in order, or `None` when an end node is missing.
pub fn segment_points(sys: &System, seg: &Segment) -> Option<Vec<P3>> {
    let a = sys.nodes.iter().find(|n| n.id == seg.from)?.position;
    let b = sys.nodes.iter().find(|n| n.id == seg.to)?.position;
    let mut v = vec![a];
    v.extend(seg.route.iter().copied());
    v.push(b);
    Some(v)
}

/// Straight pieces of every segment of `sys`, in segment order.
pub fn pieces(sys: &System) -> Vec<Piece> {
    let mut out = vec![];
    for seg in &sys.segments {
        let Some(pts) = segment_points(sys, seg) else {
            continue;
        };
        for (i, (a, b)) in polyline_pieces(&pts).into_iter().enumerate() {
            out.push(Piece {
                segment: seg.id.clone(),
                index: i,
                a,
                b,
            });
        }
    }
    out
}

fn unit(a: P3, b: P3) -> [f64; 3] {
    let l = dist(a, b).max(1e-12);
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l]
}

fn bends_at(dir_in: [f64; 3], dir_out: [f64; 3]) -> bool {
    let dot = dir_in[0] * dir_out[0] + dir_in[1] * dir_out[1] + dir_in[2] * dir_out[2];
    dot < COS_BEND_MIN
}

/// Nominal size used to compare sizes (mm of the larger side).
pub fn size_mm(s: &SegmentSize) -> f64 {
    match s {
        SegmentSize::Pipe { nominal_mm } => *nominal_mm,
        SegmentSize::Cable { csa_mm2, .. } => *csa_mm2,
        SegmentSize::Duct {
            width_mm,
            height_mm,
        } => width_mm.max(*height_mm),
        SegmentSize::RoundDuct { diameter_mm } => *diameter_mm,
    }
}

fn larger(a: Option<SegmentSize>, b: &Option<SegmentSize>) -> Option<SegmentSize> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if size_mm(y) > size_mm(&x) {
            y.clone()
        } else {
            x
        }),
        (None, y) => y.clone(),
        (x, None) => x,
    }
}

/// Fittings of a pipe or duct network (not for cables). Deterministic order: by segment
/// order for interior bends, then by node id for node fittings.
pub fn fittings(sys: &System) -> Vec<Fitting> {
    let mut out = vec![];
    // Interior route bends.
    for seg in &sys.segments {
        let Some(pts) = segment_points(sys, seg) else {
            continue;
        };
        let ps = polyline_pieces(&pts);
        for (k, w) in ps.windows(2).enumerate() {
            if bends_at(unit(w[0].0, w[0].1), unit(w[1].0, w[1].1)) {
                out.push(Fitting {
                    id: format!("{}:{}:{}", sys.id, seg.id, k),
                    kind: FittingKind::Bend,
                    at: w[0].1,
                    size: seg.size.clone(),
                    segments: vec![seg.id.clone()],
                });
            }
        }
    }
    // Node fittings. Each incident segment contributes its outgoing direction.
    let mut inc: BTreeMap<&str, Vec<(&Segment, [f64; 3])>> = BTreeMap::new();
    for seg in &sys.segments {
        let Some(pts) = segment_points(sys, seg) else {
            continue;
        };
        let ps = polyline_pieces(&pts);
        let (Some(first), Some(last)) = (ps.first(), ps.last()) else {
            continue;
        };
        inc.entry(seg.from.as_str())
            .or_default()
            .push((seg, unit(first.0, first.1)));
        inc.entry(seg.to.as_str())
            .or_default()
            .push((seg, unit(last.1, last.0)));
    }
    for (node, list) in inc {
        let Some(n) = sys.nodes.iter().find(|n| n.id == node) else {
            continue;
        };
        let size = list.iter().fold(None, |acc, (s, _)| larger(acc, &s.size));
        let segments: Vec<String> = list.iter().map(|(s, _)| s.id.clone()).collect();
        match list.len() {
            0 | 1 => {}
            2 => {
                // Both directions point away from the node; a straight run is opposite.
                let (a, b) = (list[0].1, list[1].1);
                let straight = [-a[0], -a[1], -a[2]];
                if bends_at(straight, b) {
                    out.push(Fitting {
                        id: format!("{}:{}:0", sys.id, node),
                        kind: FittingKind::Bend,
                        at: n.position,
                        size,
                        segments,
                    });
                }
            }
            d => {
                for k in 0..d - 2 {
                    out.push(Fitting {
                        id: format!("{}:{}:{}", sys.id, node, k),
                        kind: FittingKind::Tee,
                        at: n.position,
                        size: size.clone(),
                        segments: segments.clone(),
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_points_make_no_piece_and_collinear_points_no_bend() {
        let pts = [
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 0., 0.],
            [2., 0., 0.],
            [2., 1., 0.],
        ];
        let p = polyline_pieces(&pts);
        assert_eq!(p.len(), 3);
        let bends = p
            .windows(2)
            .filter(|w| bends_at(unit(w[0].0, w[0].1), unit(w[1].0, w[1].1)))
            .count();
        assert_eq!(bends, 1); // the collinear join is not a bend; the corner at (2,0) is
    }
}
