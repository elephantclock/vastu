use glam::DVec3;
use serde::{Deserialize, Serialize};
use vastu_mesh::{Aabb, Mesh};

/// The intersection of a named cutter with one of its host solids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpeningVolume {
    /// Canonical cutter path, including face, placement and reveal suffixes.
    pub id: String,
    /// Exact solid part cut by this intersection.
    pub host: String,
    /// Bounds of the removed volume, in world coordinates.
    pub bounds: Aabb,
    /// Maximum span of the removed volume along the facade tangent.
    pub clear_width: f64,
    /// Vertical span of the removed volume.
    pub clear_height: f64,
}

impl OpeningVolume {
    pub(crate) fn from_intersection(id: &str, host: &str, mesh: &Mesh, tangent: [f64; 3]) -> Self {
        let bounds = mesh.bounds();
        let tangent = DVec3::from(tangent).normalize();
        let origin = DVec3::from(mesh.positions[0]);
        let (min, max) = mesh
            .positions
            .iter()
            .fold((0_f64, 0_f64), |(min, max), &p| {
                let x = tangent.dot(DVec3::from(p) - origin);
                (min.min(x), max.max(x))
            });
        Self {
            id: id.into(),
            host: host.into(),
            bounds,
            clear_width: max - min,
            clear_height: bounds.size()[2],
        }
    }
}

// Building cutters span the complete wall thickness in its local frame.
// Preserve the tangent-space clear width even for a rotated host.
pub(crate) fn building_openings(b: &vastu_bim::Building) -> Vec<OpeningVolume> {
    let doors = b
        .doors
        .iter()
        .map(|d| (&d.id, &d.wall, d.offset, d.width, 0., d.height));
    let windows = b
        .windows
        .iter()
        .map(|w| (&w.id, &w.wall, w.offset, w.width, w.sill, w.height));
    doors
        .chain(windows)
        .map(|(id, wall, x, width, sill, height)| {
            let w = b
                .walls
                .iter()
                .find(|w| w.id == *wall)
                .expect("compiled host");
            let l = b
                .levels
                .iter()
                .find(|l| l.id == w.level)
                .expect("compiled level");
            let t = b
                .wall_types
                .iter()
                .find(|t| t.id == w.wall_type)
                .expect("compiled wall type");
            let [dx, dy] = w.direction();
            let mut bounds = Aabb::EMPTY;
            for u in [x - width / 2., x + width / 2.] {
                let [px, py] = w.point_at(u);
                for v in [-t.thickness() / 2., t.thickness() / 2.] {
                    for z in [sill, sill + height] {
                        bounds.expand([px - dy * v, py + dx * v, l.elevation + w.base_offset + z]);
                    }
                }
            }
            OpeningVolume {
                id: format!("wall/{wall}/openings/{id}"),
                host: format!("wall/{wall}"),
                bounds,
                clear_width: width,
                clear_height: height,
            }
        })
        .collect()
}
