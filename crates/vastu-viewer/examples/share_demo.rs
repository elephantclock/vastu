use std::{error::Error, path::PathBuf};
use vastu_mesh::{Camera, Material, Mesh, Node, Scene, Transform};
use vastu_viewer::{ShareOptions, share_html};

fn cube(material: &str) -> Mesh {
    let mut mesh = Mesh {
        material_slots: vec![material.into()],
        ..Mesh::default()
    };
    let corners = [
        [-0.5, -0.5, 0.],
        [0.5, -0.5, 0.],
        [0.5, 0.5, 0.],
        [-0.5, 0.5, 0.],
        [-0.5, -0.5, 1.],
        [0.5, -0.5, 1.],
        [0.5, 0.5, 1.],
        [-0.5, 0.5, 1.],
    ];
    for (face, normal) in [
        ([3, 2, 1, 0], [0., 0., -1.]),
        ([0, 1, 5, 4], [0., -1., 0.]),
        ([1, 2, 6, 5], [1., 0., 0.]),
        ([2, 3, 7, 6], [0., 1., 0.]),
        ([3, 0, 4, 7], [-1., 0., 0.]),
        ([4, 5, 6, 7], [0., 0., 1.]),
    ] {
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(face.map(|vertex| corners[vertex]));
        mesh.normals.extend([normal; 4]);
        mesh.uvs.extend([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
        mesh.indices
            .extend([0, 1, 2, 0, 2, 3].map(|index| base + index));
    }
    mesh
}

fn demo() -> Scene {
    let mut scene = Scene {
        name: "Vastu · Share demo".into(),
        ..Scene::default()
    };
    for (id, color, roughness) in [
        ("clay", [0.67, 0.20, 0.092, 1.], 0.40),
        ("slate", [0.12, 0.24, 0.30, 1.], 0.43),
        ("sand", [0.40, 0.36, 0.27, 1.], 0.75),
    ] {
        scene.materials.insert(
            id.into(),
            Material {
                base_color: color,
                roughness,
                ..Material::default()
            },
        );
        scene.meshes.insert(id.into(), cube(id));
    }
    scene.nodes = vec![
        Node {
            id: "ground".into(),
            mesh: "sand".into(),
            instances: vec![
                Transform::translation([0., 0., -0.3]).mul(&Transform::scale([12., 12., 0.3])),
            ],
        },
        Node {
            id: "box".into(),
            mesh: "clay".into(),
            instances: vec![Transform::rotation_z_deg(12.).mul(&Transform::scale([2.7, 2.7, 2.7]))],
        },
        Node {
            id: "cubes".into(),
            mesh: "slate".into(),
            instances: [
                ([2.7, -1.4, 0.], 1.1),
                ([1.7, 2.5, 0.], 1.4),
                ([-2.2, -2.1, 0.], 0.75),
                ([-3.1, 1.2, 0.], 1.3),
            ]
            .into_iter()
            .map(|(position, scale)| {
                Transform::translation(position).mul(&Transform::scale([scale; 3]))
            })
            .collect(),
        },
    ];
    scene.cameras = vec![
        Camera {
            id: "Overview".into(),
            position: [9., -12., 7.],
            target: [0., 0., 0.7],
            vertical_fov_deg: 44.,
        },
        Camera {
            id: "From above".into(),
            position: [0., -0.002, 15.],
            target: [0., 0., 0.],
            vertical_fov_deg: 48.,
        },
    ];
    scene
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("usage: share_demo <output.html>")?,
    );
    let (html, report) = share_html(&demo(), ".", &ShareOptions::default())?;
    std::fs::write(&out, html)?;
    eprintln!("Wrote {} bytes to {}", report.bytes, out.display());
    Ok(())
}
