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
