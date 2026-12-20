#![allow(clippy::disallowed_methods)] // preview fixture, not a build output
//! A small repeatable lighting fixture shared by the demo and image regression tests.

use vastu_mesh::{Camera, Material, Mesh, Node, Scene, Transform};

/// A two-metre clay box on an eighteen-metre ground plane, illuminated from the east.
pub fn scene() -> Scene {
    let mut scene = Scene::default();
    let (height, east) = 35_f64.to_radians().sin_cos();
    scene.look.sun_direction = [east, 0.0, height];
    scene.cameras.push(Camera {
        id: "main".into(),
        position: [0.0, -7.0, 3.2],
        target: [0.0, 0.0, 1.15],
        vertical_fov_deg: 52.0,
    });

    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let ground = Mesh {
        positions: corners.map(|[x, y]| [x * 9.0, y * 9.0, 0.0]).to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Mesh::default()
    };

    let faces = [
        [0, 2, 1, 0, 3, 2],
        [4, 5, 6, 4, 6, 7],
        [0, 1, 5, 0, 5, 4],
        [1, 2, 6, 1, 6, 5],
        [2, 3, 7, 2, 7, 6],
        [3, 0, 4, 3, 4, 7],
    ];
    let cube = Mesh {
        positions: [0.0, 2.0]
            .into_iter()
            .flat_map(|z| corners.map(|[x, y]| [x, y, z]))
            .collect(),
        indices: faces.into_iter().flatten().collect(),
        material_slots: vec!["clay".into()],
        ..Mesh::default()
    };
    scene.materials.insert(
        "clay".into(),
        Material {
            base_color: [0.72, 0.24, 0.09, 1.0],
            ..Material::default()
        },
    );
    for (id, mesh, angle) in [("box", cube, 18.0), ("ground", ground, 0.0)] {
        scene.meshes.insert(id.into(), mesh);
        scene.nodes.push(Node {
            id: id.into(),
            mesh: id.into(),
            instances: vec![Transform::rotation_z_deg(angle)],
        });
    }
    scene
}
