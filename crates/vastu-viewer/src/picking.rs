use glam::{DMat4, DVec3};
use std::collections::BTreeMap;
use vastu_mesh::{Aabb, Scene};

use crate::Error;

/// The closest triangle hit along a world-space ray.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Scene node id.
    pub node: String,
    /// Placement index within that node.
    pub instance: usize,
    /// Triangle index within the mesh.
    pub triangle: usize,
    /// Hit location in world metres.
    pub point: [f64; 3],
    /// Distance from the ray origin in metres.
    pub distance: f64,
}

/// Find the closest triangle hit, testing placed bounds before mesh triangles.
///
/// The input scene should have passed viewer validation. Transparent texels are
/// treated as part of the underlying triangle for measurement.
pub fn pick(scene: &Scene, origin: [f64; 3], direction: [f64; 3]) -> Result<Option<Hit>, Error> {
    let origin = DVec3::from(origin);
    let ray = DVec3::from(direction)
        .try_normalize()
        .filter(|_| origin.is_finite())
        .ok_or_else(|| {
            Error::Invalid(
                "picking ray needs a finite origin and a finite nonzero direction".into(),
            )
        })?;
    let mut closest = f64::INFINITY;
    let mut hit = None;
    let mut bounds = BTreeMap::new();
    for node in &scene.nodes {
        let mesh = scene.meshes.get(&node.mesh).ok_or_else(|| {
            Error::Invalid(format!("node {:?}: missing mesh {:?}", node.id, node.mesh))
        })?;
        let bounds = *bounds.entry(&node.mesh).or_insert_with(|| mesh.bounds());
        for (instance, transform) in node.instances.iter().enumerate() {
            let inv = DMat4::from_cols_array_2d(&transform.cols).inverse();
            if !inv.is_finite() {
                return Err(Error::Invalid(format!(
                    "node {:?}: singular instance",
                    node.id
                )));
            }
            // Retaining the transformed ray's length preserves its world metre parameter.
            let local_o = inv.transform_point3(origin);
            let local_d = inv.transform_vector3(ray);
            if !intersects(bounds, local_o, local_d, closest) {
                continue;
            }
            for (triangle, indices) in mesh.indices.chunks(3).enumerate() {
                let vertex = |i: usize| {
                    indices
                        .get(i)
                        .and_then(|&i| mesh.positions.get(i as usize))
                        .copied()
                        .map(DVec3::from)
                };
                let (Some(a), Some(b), Some(c)) = (vertex(0), vertex(1), vertex(2)) else {
                    return Err(Error::Invalid(format!(
                        "mesh {:?}: bad triangle {triangle}",
                        node.mesh
                    )));
                };
                if let Some(t) = intersect_triangle(local_o, local_d, a, b, c)
                    && t < closest
                {
                    closest = t;
                    hit = Some(Hit {
                        node: node.id.clone(),
                        instance,
                        triangle,
                        point: (origin + ray * t).into(),
                        distance: t,
                    });
                }
            }
        }
    }
    Ok(hit)
}

fn intersects(bounds: Aabb, o: DVec3, d: DVec3, mut far: f64) -> bool {
    let mut near = 0.0_f64;
    for i in 0..3 {
        if d[i] == 0. {
            if o[i] < bounds.min[i] || o[i] > bounds.max[i] {
                return false;
            }
        } else {
            let a = (bounds.min[i] - o[i]) / d[i];
            let b = (bounds.max[i] - o[i]) / d[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
    }
    true
}

/// Möller and Trumbore, Fast, Minimum Storage Ray-Triangle Intersection (1997).
fn intersect_triangle(o: DVec3, d: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let ab = b - a;
    let ac = c - a;
    let p = d.cross(ac);
    let det = ab.dot(p);
    if det.abs() <= 1e-12 * ab.length() * ac.length() * d.length() {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = d.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0. && v >= 0. && u + v <= 1. && t >= 0.).then_some(t)
}
