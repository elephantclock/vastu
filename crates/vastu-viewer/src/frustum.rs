use glam::{Mat4, Vec3, Vec4};
use vastu_mesh::Aabb;

/// World-space plane tests for a WebGPU clip volume, including reverse-Z projection.
pub struct Frustum([Vec4; 6]);

impl Frustum {
    /// Extract the homogeneous planes for `-w <= x,y <= w` and `0 <= z <= w`.
    ///
    /// See Gribb and Hartmann, Fast Extraction of Viewing Frustum Planes from the World-View-Projection Matrix (2001).
    pub fn from_view_projection(view_projection: [[f32; 4]; 4]) -> Self {
        let rows = Mat4::from_cols_array_2d(&view_projection).transpose();
        let [x, y, z, w] = rows.to_cols_array_2d().map(Vec4::from);
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    /// Test a world-aligned box conservatively. Plane contact counts as visible.
    pub fn intersects(&self, center: Vec3, half_extent: Vec3) -> bool {
        self.0.iter().all(|plane| {
            let normal = plane.truncate();
            let position = normal.dot(center);
            let radius = normal.abs().dot(half_extent);
            // Scale the margin with the terms that may cancel near a plane.
            let rounding = 8. * f32::EPSILON * (position.abs() + plane.w.abs() + radius);
            position + plane.w + radius >= -rounding
        })
    }
}

/// Transform an AABB into the center and half extent of its enclosing world-space AABB.
///
/// The absolute matrix method follows Arvo, Transforming Axis-Aligned Bounding Boxes
/// (Graphics Gems, 1990).
pub fn placed_bounds(local: Aabb, model: [[f32; 4]; 4]) -> (Vec3, Vec3) {
    let model = Mat4::from_cols_array_2d(&model);
    let local_center = Vec3::from(std::array::from_fn(|i| {
        ((local.min[i] + local.max[i]) * 0.5) as f32
    }));
    let local_radius = Vec3::from(local.size().map(|v| (v * 0.5) as f32));
    let center = model.transform_point3(local_center);
    let radius = model.x_axis.truncate().abs() * local_radius.x
        + model.y_axis.truncate().abs() * local_radius.y
        + model.z_axis.truncate().abs() * local_radius.z;
    (center, radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DMat4;
    use vastu_mesh::Transform;

    #[test]
    fn frustum_checks_near_plane_sides_and_infinite_far_plane() {
        let clip = DMat4::perspective_infinite_reverse_rh(std::f64::consts::FRAC_PI_2, 1., 0.1);
        let frustum = Frustum::from_view_projection(clip.as_mat4().to_cols_array_2d());
        for distance in [1., 30., 1000., 50000.] {
            assert!(frustum.intersects(Vec3::new(0., 0., -distance), Vec3::splat(0.01)));
            assert!(
                !frustum.intersects(Vec3::new(2. * distance, 0., -distance), Vec3::splat(0.01))
            );
            assert!(
                frustum.intersects(Vec3::new(distance, distance, -distance), Vec3::splat(0.01))
            );
        }
        assert!(!frustum.intersects(Vec3::ZERO, Vec3::splat(0.01)));
        assert!(!frustum.intersects(Vec3::Z, Vec3::splat(0.01)));
    }

    #[test]
    fn placed_bounds_enclose_every_corner_of_rotated_mirrored_boxes() {
        let local = Aabb {
            min: [-1., -2., -3.],
            max: [2., 3., 4.],
        };
        for angle in (0..360).step_by(15) {
            let model = Transform::translation([8., -10., 3.])
                .mul(&Transform::rotation_z_deg(f64::from(angle)))
                .mul(&Transform::scale([1.5, -2., 0.25]));
            let (center, radius) =
                placed_bounds(local, model.cols.map(|col| col.map(|v| v as f32)));
            for x in [local.min[0], local.max[0]] {
                for y in [local.min[1], local.max[1]] {
                    for z in [local.min[2], local.max[2]] {
                        let p = Vec3::from(model.apply_point([x, y, z]).map(|v| v as f32));
                        assert!((p - center).abs().cmple(radius + Vec3::splat(1e-5)).all());
                    }
                }
            }
        }
    }
}
