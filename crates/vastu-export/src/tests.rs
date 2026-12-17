use super::*;
use glam::{Mat4, Quat};
use gltf::Gltf;
use gltf::accessor::{DataType, Iter};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

fn scene() -> Scene {
    let mesh = Mesh {
        positions: vec![[1., 2., 3.], [2., 2., 3.], [1., 3., 3.], [2., 3., 3.]],
        normals: vec![[0., 0., 1.]; 4],
        uvs: vec![[0., 0.], [1., 0.], [0., 1.], [1., 1.]],
        indices: vec![0, 1, 2, 2, 1, 3],
        material_slots: vec!["b".into(), "a".into()],
        triangle_slots: vec![1, 0],
    };
    let mut s = Scene::default();
    s.meshes.insert("tile".into(), mesh);
    for id in ["a", "b"] {
        s.materials.insert(id.into(), Material::default());
    }
    s.nodes.push(Node {
        id: "floor".into(),
        mesh: "tile".into(),
        instances: vec![Transform::translation([1., 2., 3.])],
    });
    s
}

#[test]
fn round_trip_and_camera() {
    let mut s = scene();
    s.cameras.push(Camera {
        id: "top".into(),
        position: [0., 0., 5.],
        target: [0.; 3],
        vertical_fov_deg: 60.,
    });
    let (bytes, r) = to_glb_bytes(&s, &ExportOptions::default()).unwrap();
    let g = Gltf::from_slice(&bytes).unwrap();
    assert_eq!((g.meshes().len(), g.nodes().len()), (1, 2));
    assert_eq!(g.materials().len(), 2);
    assert_eq!((r.bytes, r.meshes, r.primitives), (bytes.len(), 1, 2));
    assert_eq!((r.nodes, r.instances), (2, 1));
    let mut nodes = g.nodes();
    let floor = nodes.next().unwrap();
    assert_eq!(floor.name(), Some("floor"));
    assert_eq!(floor.transform().matrix()[3], [1., 3., -2., 1.]);
    let extras: Value = serde_json::from_str(floor.extras().as_ref().unwrap().get()).unwrap();
    assert_eq!(extras["bounds_m"]["max"], json!([3., 6., -4.]));
    let camera = nodes.next().unwrap();
    assert!(camera.camera().is_some());
    assert_eq!(camera.transform().matrix()[2], [0., 1., 0., 0.]);
    let mut primitives = floor.mesh().unwrap().primitives();
    assert_eq!(primitives.len(), 2);
    let p = primitives.next().unwrap();
    assert_eq!(p.material().name(), Some("b"));
    assert_eq!(p.indices().unwrap().data_type(), DataType::U16);
    let reader = p.reader(|_| g.blob.as_deref());
    assert_eq!(reader.read_positions().unwrap().next(), Some([1., 3., -2.]));
    assert_eq!(reader.read_normals().unwrap().next(), Some([0., 1., 0.]));
    assert_eq!(reader.read_indices().unwrap().into_u32().next(), Some(2));
}

#[test]
fn instancing_matches_expansion() {
    let mut s = scene();
    let mesh = s.meshes.get_mut("tile").unwrap();
    mesh.normals.clear();
    mesh.uvs.clear();
    mesh.triangle_slots.clear();
    mesh.positions.resize(65536, [1., 2., 3.]);
    mesh.indices[0] = 65535;
    for deg in (0..360).step_by(30) {
        let rot = Transform::rotation_z_deg(deg as f64);
        let reflected = rot.mul(&Transform::scale([-2., 3., 4.]));
        s.nodes[0].instances.push(reflected);
    }
    let read = |expand_instances| {
        let opts = ExportOptions {
            expand_instances,
            ..Default::default()
        };
        Gltf::from_slice(&to_glb_bytes(&s, &opts).unwrap().0).unwrap()
    };
    let g = read(false);
    let expanded = read(true);
    assert_eq!(expanded.extensions_used().count(), 0);
    assert_eq!(g.extensions_used().next(), Some(EXT));
    let node = g.nodes().next().unwrap();
    let p = node.mesh().unwrap().primitives().next().unwrap();
    assert_eq!(p.attributes().count(), 1);
    assert_eq!(p.indices().unwrap().data_type(), DataType::U32);
    let a = &node.extension_value(EXT).unwrap()["attributes"];
    let acc = |k: &str| g.accessors().nth(a[k].as_u64().unwrap() as usize).unwrap();
    let bytes = |_| g.blob.as_deref();
    let ts = Iter::<[f32; 3]>::new(acc("TRANSLATION"), bytes).unwrap();
    let rs = Iter::<[f32; 4]>::new(acc("ROTATION"), bytes).unwrap();
    let ss = Iter::<[f32; 3]>::new(acc("SCALE"), bytes).unwrap();
    assert_eq!([ts.len(), rs.len(), ss.len()], [13; 3]);
    assert_eq!(expanded.nodes().len(), 13);
    for (((t, r), scale), node) in ts.zip(rs).zip(ss).zip(expanded.nodes()) {
        let m = Mat4::from_scale_rotation_translation(scale.into(), Quat::from_array(r), t.into());
        let expected = Mat4::from_cols_array_2d(&node.transform().matrix());
        assert!(m.abs_diff_eq(expected, 1e-5));
    }
}

#[test]
fn deterministic_file_and_embedded_png() {
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0:~\x9bU\0\0\0\n\
        IDATx\x9cc\xf8\x0f\0\x01\x01\x01\0\xb18\xf6\x14\0\0\0\0IEND\xaeB\x60\x82";
    let dir = std::env::temp_dir().join(format!("vastu-export-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("tile.png"), png).unwrap();
    let mut s = scene();
    let mat = s.materials.get_mut("a").unwrap();
    mat.base_color_texture = Some("tile.png".into());
    mat.roughness_texture = mat.base_color_texture.clone();
    mat.normal_texture = Some("missing.jpg".into());
    mat.double_sided = true;
    mat.alpha_cutoff = Some(0.4);
    let opts = ExportOptions {
        asset_root: dir.clone(),
        expand_instances: false,
    };
    let out = dir.join("tile.glb");
    let report = write_glb(&s, &out, &opts).unwrap();
    let data = fs::read(out).unwrap();
    let (again, r) = to_glb_bytes(&s, &opts).unwrap();
    let err = write_glb(&s, &dir, &opts).unwrap_err();
    assert!(matches!(err, ExportError::Write(..)));
    s.meshes.get_mut("tile").unwrap().uvs.clear();
    assert!(to_glb_bytes(&s, &opts).is_err());
    fs::remove_dir_all(dir).unwrap();
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(hash.hash_one(&data), hash.hash_one(&again));
    assert_eq!(data, again);
    assert_eq!(report, r);
    assert_eq!((r.textures_embedded, r.warnings.len()), (1, 1));
    let g = Gltf::from_slice(&data).unwrap();
    let m = g.materials().next().unwrap();
    assert!(m.double_sided() && m.alpha_mode() == gltf::material::AlphaMode::Mask);
    let gltf::image::Source::View { view, mime_type } = g.images().next().unwrap().source() else {
        panic!()
    };
    assert_eq!(mime_type, "image/png");
    let blob = g.blob.as_ref().unwrap();
    assert_eq!(&blob[view.offset()..][..view.length()], png);
    let pbr = m.pbr_metallic_roughness();
    assert!(pbr.base_color_texture().is_some() && pbr.metallic_roughness_texture().is_some());
}

#[test]
fn rejects_invalid_inputs() {
    let large = glb_size(4, u32::MAX as usize);
    assert!(matches!(large, Err(ExportError::TooLarge)));
    let bad = |s: &Scene| {
        let err = to_glb_bytes(s, &ExportOptions::default()).unwrap_err();
        assert!(matches!(err, ExportError::Invalid(..)));
    };
    let mut s = scene();
    s.nodes[0].instances.clear();
    bad(&s);
    s.nodes[0].instances.push(Transform::scale([0.; 3]));
    bad(&s);
    s.nodes[0].instances[0] = Transform::IDENTITY;
    s.meshes.get_mut("tile").unwrap().indices[0] = 1;
    bad(&s);
    s.meshes.get_mut("tile").unwrap().indices[0] = 99;
    bad(&s);
}
