use geo::{BooleanOps, MultiPolygon, Polygon};
use vastu_bim::{Building, Compass, Level};

use crate::ir::*;
use crate::model::{
    Model, Opening, parapets, polygon, require, rings, slab_polygon, slice, sorted, union,
};
use crate::{DrawError, stairs};

/// Generate a vertical cut between two XY endpoints. The horizontal drawing axis runs
/// from `from` to `to`; vertical coordinates are global Z elevations in metres.
pub fn section(building: &Building, from: Point, to: Point, scale: u32) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let model = Model::new(building)?;
    let length = distance(from, to);
    require(
        finite(from) && finite(to) && positive(length),
        "section",
        "degenerate cut line",
        "use two distinct finite endpoints",
    )?;
    let d = mul(sub(to, from), 1.0 / length);
    let cut = |p: &Polygon<f64>| {
        slice(p, from, d).into_iter().filter_map(move |[a, b]| {
            let (a, b) = (a.max(0.0), b.min(length));
            (b - a > EPS).then_some([a, b])
        })
    };
    let mut wall_cuts = Vec::new();
    for host in model.walls.values().filter(|h| !h.is_site()) {
        let z = host.level.elevation;
        let [bottom, top] = host.heights();
        let axis = host.wall.direction();
        let openings: Vec<_> = host
            .openings
            .iter()
            .flat_map(|&opening| {
                let half = mul(left(axis), host.kind.thickness() / 2.0);
                let [a, b] = opening.span().map(|x| host.wall.point_at(x));
                let [lo, hi] = opening.heights();
                let footprint = polygon(&[sub(a, half), sub(b, half), add(b, half), add(a, half)]);
                cut(&footprint).map(move |[a, b]| polygon(&rect([a, z + lo], [b, z + hi])))
            })
            .collect();
        let wall: Vec<_> = cut(&polygon(&host.footprint()))
            .map(|[a, b]| polygon(&rect([a, z + bottom], [b, z + top])))
            .collect();
        wall_cuts.extend(union(&wall).difference(&union(&openings)).0);
    }
    for parapet in parapets(&model)? {
        let band = |ring: &[Point]| -> Vec<Polygon<f64>> {
            cut(&polygon(ring))
                .map(|[a, b]| polygon(&rect([a, parapet.base], [b, parapet.top])))
                .collect()
        };
        let hollow = union(&band(&parapet.inner));
        wall_cuts.extend(union(&band(&parapet.outer)).difference(&hollow).0);
    }
    let mut slab_cuts = Vec::new();
    for slab in sorted(&building.slabs, |s| &s.id) {
        let top = model.slab_top(slab);
        slab_cuts.extend(
            cut(&slab_polygon(slab))
                .map(|[a, b]| polygon(&rect([a, top - slab.thickness], [b, top]))),
        );
    }
    let mut stair_cuts = Vec::new();
    for stair in sorted(&building.stairs, |s| &s.id) {
        let z = model.levels[stair.from_level.as_str()].elevation;
        let rise = stair
            .riser_height(&building.levels)
            .expect("model validated stair");
        let parts = stairs::layout(stair);
        let mut cuts = Vec::new();
        for step in &parts.steps {
            let top = z + f64::from(step.index + 1) * rise;
            cuts.extend(
                cut(&polygon(&step.footprint()))
                    .map(|[a, b]| polygon(&rect([a, top - rise - 0.12], [b, top]))),
            );
        }
        if let Some(landing) = parts.landing {
            let top = z + f64::from(stair.risers.div_ceil(2)) * rise;
            cuts.extend(
                cut(&polygon(&landing)).map(|[a, b]| polygon(&rect([a, top - 0.12], [b, top]))),
            );
        }
        stair_cuts.extend(union(&cuts).0);
    }
    let walls = drop_slivers(union(&wall_cuts));
    let slabs = drop_slivers(union(&slab_cuts).difference(&walls));
    let stairs = drop_slivers(union(&stair_cuts).difference(&walls.union(&slabs)));
    require(
        !(walls.0.is_empty() && slabs.0.is_empty() && stairs.0.is_empty()),
        "section",
        "cut misses the building",
        "extend or move the cut line across walls, slabs or stairs",
    )?;
    let mut view = View::default();
    for (shapes, outline) in [(&walls, "A-SECT"), (&slabs, "A-SLAB"), (&stairs, "A-STAIR")] {
        for region in &shapes.0 {
            let rings = rings(region);
            view.push(
                "A-WALL-HATCH",
                Shape::Hatch {
                    rings: rings.clone(),
                    pattern: Hatch::Structure,
                },
            );
            for ring in rings {
                view.push(outline, path(ring, true));
            }
        }
    }
    datums(&mut view, model.levels.values().copied(), 0.0, length, mm);
    Ok(view)
}

/// Boolean differences leave hairline slivers (micrometres wide) where cut faces meet; they
/// are not drawable and are removed, along with sliver holes.
fn drop_slivers(areas: MultiPolygon<f64>) -> MultiPolygon<f64> {
    use geo::Area;
    const MIN_AREA: f64 = 1e-6;
    MultiPolygon::new(
        areas
            .0
            .into_iter()
            .filter(|p| p.unsigned_area() >= MIN_AREA)
            .map(|p| {
                let (exterior, holes) = p.into_inner();
                let holes = holes
                    .into_iter()
                    .filter(|h| Polygon::new(h.clone(), Vec::new()).unsigned_area() >= MIN_AREA)
                    .collect();
                Polygon::new(exterior, holes)
            })
            .collect(),
    )
}

fn datums<'a>(
    view: &mut View,
    levels: impl IntoIterator<Item = &'a Level>,
    left: f64,
    right: f64,
    mm: f64,
) {
    let mut levels: Vec<_> = levels.into_iter().collect();
    levels.sort_by(|a, b| {
        a.elevation
            .total_cmp(&b.elevation)
            .then_with(|| a.id.cmp(&b.id))
    });
    for level in levels {
        let z = level.elevation;
        view.line("A-ANNO-DATM", [left - 3.0 * mm, z], [right + 8.0 * mm, z]);
        let tip = [right + 8.0 * mm, z];
        view.push(
            "A-ANNO-DATM",
            path(
                [
                    tip,
                    add(tip, [1.5 * mm, 2.0 * mm]),
                    add(tip, [-1.5 * mm, 2.0 * mm]),
                ],
                true,
            ),
        );
        view.push(
            "A-ANNO-DATM",
            text(
                add(tip, [2.1 * mm, 0.6 * mm]),
                2.1 * mm,
                Align::Left,
                format!("{} {:+.3} m", level.name, z),
            ),
        );
    }
}

#[derive(Clone, Copy)]
struct Projection {
    right: Point,
    near: Point,
}

impl Projection {
    fn new(compass: Compass) -> Self {
        let near = match compass {
            Compass::North => [0.0, 1.0],
            Compass::East => [1.0, 0.0],
            Compass::South => [0.0, -1.0],
            Compass::West => [-1.0, 0.0],
        };
        Self {
            right: left(near),
            near,
        }
    }

    fn face(self, a: Point, b: Point, z: [f64; 2]) -> Option<Face> {
        let [a, b] = [a, b].map(|p| [dot(self.right, p), dot(self.near, p)]);
        let dx = b[0] - a[0];
        if dx.abs() <= EPS || z[1] - z[0] <= EPS {
            return None;
        }
        let slope = (b[1] - a[1]) / dx;
        Some(Face {
            x: [a[0].min(b[0]), a[0].max(b[0])],
            z,
            slope,
            intercept: a[1] - slope * a[0],
            openings: Vec::new(),
        })
    }
}

struct Face {
    x: [f64; 2],
    z: [f64; 2],
    slope: f64,
    intercept: f64,
    openings: Vec<(&'static str, Polygon<f64>)>,
}

impl Face {
    fn rect(&self, [a, b]: [f64; 2]) -> Polygon<f64> {
        polygon(&rect([a, self.z[0]], [b, self.z[1]]))
    }

    fn coplanar(&self, other: &Self) -> bool {
        (self.slope - other.slope).abs() <= EPS && (self.intercept - other.intercept).abs() <= EPS
    }

    fn occludes(&self, other: &Self) -> Option<Polygon<f64>> {
        let mut a = self.x[0].max(other.x[0]);
        let mut b = self.x[1].min(other.x[1]);
        let slope = self.slope - other.slope;
        let intercept = self.intercept - other.intercept;
        if self.z[1] <= other.z[0] || other.z[1] <= self.z[0] {
            return None;
        }
        if slope.abs() <= EPS {
            if intercept <= EPS {
                return None;
            }
        } else {
            let crossing = -intercept / slope;
            if slope > 0.0 {
                a = a.max(crossing);
            } else {
                b = b.min(crossing);
            }
        }
        (b - a > EPS).then(|| self.rect([a, b]))
    }
}

/// Generate an orthographic elevation as seen from the named compass direction.
/// Nearer wall and slab faces occlude farther ones, including behind openings.
pub fn elevation(building: &Building, facing: Compass, scale: u32) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let model = Model::new(building)?;
    let projection = Projection::new(facing);
    let mut faces = Vec::new();
    for host in model.walls.values().filter(|h| !h.is_site()) {
        let footprint = host.footprint();
        let z = host.level.elevation;
        let heights = host.heights().map(|h| z + h);
        for i in 0..4 {
            let a = footprint[i];
            let b = footprint[(i + 1) % 4];
            let Some(mut face) = projection.face(a, b, heights) else {
                continue;
            };
            if i % 2 == 0 {
                let offset = sub(
                    a,
                    if i == 0 {
                        host.wall.start
                    } else {
                        host.wall.end
                    },
                );
                for &opening in &host.openings {
                    let [u, v] = opening
                        .span()
                        .map(|x| dot(projection.right, add(host.wall.point_at(x), offset)));
                    if (v - u).abs() <= EPS {
                        continue;
                    }
                    let [bottom, top] = opening.heights().map(|h| z + h);
                    let box_ = polygon(&rect([u.min(v), bottom], [u.max(v), top]));
                    let layer = match opening {
                        Opening::Door(_) => "A-DOOR",
                        Opening::Window(_) => "A-GLAZ",
                    };
                    face.openings.push((layer, box_));
                }
            }
            faces.push(face);
        }
    }
    for slab in sorted(&building.slabs, |s| &s.id) {
        let top = model.slab_top(slab);
        for (&a, &b) in slab.outline.iter().zip(slab.outline.iter().cycle().skip(1)) {
            if let Some(face) = projection.face(a, b, [top - slab.thickness, top]) {
                faces.push(face);
            }
        }
    }
    for parapet in parapets(&model)? {
        let ring = &parapet.outer;
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if let Some(face) = projection.face(a, b, [parapet.base, parapet.top]) {
                faces.push(face);
            }
        }
    }
    require(
        !faces.is_empty(),
        "elevation",
        "no visible wall or slab faces",
        "add walls or slabs with nonzero extent",
    )?;
    let mut view = View::default();
    let mut planes: Vec<(&Face, Vec<Polygon<f64>>)> = Vec::new();
    let mut glazing = Vec::new();
    let mut doors = Vec::new();
    for face in &faces {
        let blockers: Vec<_> = faces
            .iter()
            .filter_map(|occluder| occluder.occludes(face))
            .collect();
        let visible = face.rect(face.x).difference(&union(&blockers));
        if visible.0.is_empty() {
            continue;
        }
        let plane = planes.iter_mut().find(|(p, _)| p.coplanar(face));
        if let Some((_, regions)) = plane {
            regions.extend(visible.0.iter().cloned());
        } else {
            planes.push((face, visible.0.clone()));
        }
        for (layer, opening) in &face.openings {
            let pieces = opening.intersection(&visible).0;
            if *layer == "A-GLAZ" {
                glazing.extend(pieces);
            } else {
                doors.extend(pieces);
            }
        }
    }
    let outline = union(
        &planes
            .iter()
            .flat_map(|(_, regions)| regions.iter().cloned())
            .collect::<Vec<_>>(),
    );
    for (_, regions) in planes {
        outlines(&mut view, "A-ELEV-EDGE", &union(&regions));
    }
    outlines(&mut view, "A-WALL", &outline);
    outlines(&mut view, "A-DOOR", &union(&doors));
    outlines(&mut view, "A-GLAZ", &union(&glazing));
    let left = faces.iter().map(|f| f.x[0]).fold(f64::INFINITY, f64::min);
    let right = faces
        .iter()
        .map(|f| f.x[1])
        .fold(f64::NEG_INFINITY, f64::max);
    datums(&mut view, model.levels.values().copied(), left, right, mm);
    Ok(view)
}

fn outlines(view: &mut View, layer: &str, areas: &MultiPolygon<f64>) {
    for region in &areas.0 {
        for ring in rings(region) {
            view.push(layer, path(ring, true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slivers_are_dropped_but_real_regions_kept() {
        let real = polygon(&rect([0.0, 0.0], [1.0, 1.0]));
        let sliver = polygon(&rect([2.0, 0.0], [2.000_000_015, 0.25]));
        let kept = drop_slivers(MultiPolygon::new(vec![real.clone(), sliver]));
        assert_eq!(kept.0, vec![real]);
    }
}
