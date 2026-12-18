//! Boundary clipping by binary space partitioning, after Evan Wallace's
//! [CSG.js](https://evanw.github.io/csg.js/). Build only visited BSP branches.

use std::array::from_fn;

/// Signed distance tolerance in metres, also used to weld split edges.
pub(super) const EPS: f64 = 1e-9;
pub(super) type Point = [f64; 3];
pub(super) type Solid = Vec<Face>;

pub(super) fn sub(a: Point, b: Point) -> Point {
    from_fn(|i| a[i] - b[i])
}

pub(super) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: Point, b: Point) -> Point {
    from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}

#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub position: Point,
    pub uv: [f64; 2],
}

impl Vertex {
    pub fn mix(self, other: Self, t: f64) -> Self {
        let lerp = |a: f64, b: f64| a + (b - a) * t;
        Self {
            position: from_fn(|i| lerp(self.position[i], other.position[i])),
            uv: from_fn(|i| lerp(self.uv[i], other.uv[i])),
        }
    }
}

// Each split preserves convexity, the original unit normal and the material.
#[derive(Clone)]
pub(super) struct Face {
    pub vertices: Vec<Vertex>,
    pub normal: Point,
    pub slot: u16,
}

impl Face {
    pub fn edges(&self) -> impl Iterator<Item = (Vertex, Vertex)> + '_ {
        let corners = self.vertices.iter().copied();
        corners.clone().zip(corners.cycle().skip(1))
    }

    fn distance(&self, v: Vertex) -> f64 {
        dot(self.normal, sub(v.position, self.vertices[0].position))
    }

    fn split(&self, subject: Face) -> [Face; 2] {
        let mut front = vec![];
        let mut back = vec![];
        for (a, b) in subject.edges() {
            let (d, e) = (self.distance(a), self.distance(b));
            if d >= -EPS {
                front.push(a);
            }
            if d <= EPS {
                back.push(a);
            }
            if d.min(e) < -EPS && d.max(e) > EPS {
                let cut = a.mix(b, d / (d - e));
                front.push(cut);
                back.push(cut);
            }
        }
        [front, back].map(|vertices| Face {
            vertices,
            ..subject
        })
    }

    // Coplanar planes leave the BSP. A coplanar subject follows the side
    // sampled by an infinitesimal offset along its own normal.
    fn partition(&self, faces: Solid, offset: Option<Offset>) -> [Solid; 2] {
        let mut front = vec![];
        let mut back = vec![];
        for face in faces {
            let in_front = face.vertices.iter().any(|&v| self.distance(v) > EPS);
            let behind = face.vertices.iter().any(|&v| self.distance(v) < -EPS);
            match (in_front, behind) {
                (true, false) => front.push(face),
                (false, true) => back.push(face),
                (true, true) => {
                    let [outside, inside] = self.split(face);
                    front.push(outside);
                    back.push(inside);
                }
                (false, false) => {
                    let Some(side) = offset else { continue };
                    let aligned = dot(self.normal, face.normal) >= 0.0;
                    if aligned == (side == Offset::Outward) {
                        front.push(face);
                    } else {
                        back.push(face);
                    }
                }
            }
        }
        [front, back]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Offset {
    Outward,
    Inward,
}

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Outside,
    Inside,
}

fn clip(subject: Solid, against: &Solid, keep: Region, offset: Offset) -> Solid {
    let mut stack = vec![(subject, against.clone())];
    let mut kept = vec![];
    while let Some((faces, mut planes)) = stack.pop() {
        let plane = planes.swap_remove(planes.len() / 2);
        let pieces = plane.partition(faces, Some(offset));
        let children = plane.partition(planes, None);
        // At a leaf the front half-space is exterior, the back interior.
        let regions = [Region::Outside, Region::Inside];
        for ((part, child), region) in pieces.into_iter().zip(children).zip(regions) {
            if child.is_empty() {
                if region == keep {
                    kept.extend(part);
                }
            } else if !part.is_empty() {
                stack.push((part, child));
            }
        }
    }
    kept
}

#[derive(PartialEq)]
pub(super) enum Op {
    Union,
    Intersection,
    Difference,
}

/// Return the boundary in two parts so callers can identify which target
/// material was pierced before the cutter's faces become the reveal.
pub(super) fn parts(a: &Solid, b: &Solid, op: Op) -> (Solid, Solid) {
    use Offset::{Inward, Outward};
    use Region::{Inside, Outside};

    let (keep_a, side_a, keep_b) = match op {
        Op::Union => (Outside, Outward, Outside),
        Op::Intersection => (Inside, Inward, Inside),
        Op::Difference => (Outside, Inward, Inside),
    };
    // A owns coincident boundaries. Keep B only where *both* sides of
    // its surface pass the test, excluding either coplanar orientation.
    let left = clip(a.clone(), b, keep_a, side_a);
    let candidates = clip(b.clone(), a, keep_b, Outward);
    let mut right = clip(candidates, a, keep_b, Inward);
    if op == Op::Difference {
        for face in &mut right {
            face.vertices.reverse();
            face.normal = face.normal.map(|x| -x);
        }
    }
    (left, right)
}

pub(super) fn combine(a: &Solid, b: &Solid, op: Op) -> Solid {
    let (mut left, right) = parts(a, b, op);
    left.extend(right);
    left
}
