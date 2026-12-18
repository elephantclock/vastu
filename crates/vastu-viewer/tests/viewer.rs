use glam::{DVec3, DVec4};
use std::collections::BTreeMap;
use vastu_mesh::{Camera, Material, Mesh, Node, Scene, Transform};
use vastu_viewer::{
    Controller, Error, Mode, Motion, Patch, Quality, ShareOptions, WebAssets, decode_scene,
    encode_patch, encode_scene, encode_with_textures, pick, projection, share_html,
};

fn fixture() -> Scene {
    let mut scene = Scene {
        name: "Test world".into(),
        ..Scene::default()
    };
    scene.materials.insert("stone".into(), Material::default());
    scene.meshes.insert(
        "box".into(),
        Mesh {
            positions: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [1., 0., 1.],
                [1., 1., 1.],
                [0., 1., 1.],
            ],
            indices: vec![
                0, 2, 1, 0, 3, 2, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3,
                4, 7, 4, 5, 6, 4, 6, 7,
            ],
            material_slots: vec!["stone".into()],
            ..Mesh::default()
        },
    );
    scene.nodes.push(Node {
        id: "box_node".into(),
        mesh: "box".into(),
        instances: vec![Transform::IDENTITY, Transform::translation([2., 3., 0.])],
    });
    scene.cameras = vec![
        Camera {
            id: "southeast".into(),
            position: [4., -5., 3.],
            target: [0.5, 0.5, 0.5],
            vertical_fov_deg: 45.,
        },
        Camera {
            id: "northwest".into(),
            position: [-3., 4., 2.],
            target: [0.5, 0.5, 0.5],
            vertical_fov_deg: 55.,
        },
    ];
    scene
}

fn png(luma: u8) -> Vec<u8> {
    let pixels = image::GrayImage::from_pixel(2, 2, image::Luma([luma]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn vscn_round_trip_is_deterministic_and_reports_malformed_inputs() {
    let mut scene = fixture();
    let plain = encode_scene(&scene, ".").unwrap();
    assert_eq!(&plain[..6], b"VSCN\x01\0");
    assert_eq!(plain, encode_scene(&scene, ".").unwrap());
    assert_eq!(decode_scene(&plain).unwrap().scene, scene);
    for end in [0, 4, 6, 9, plain.len() - 1] {
        assert!(matches!(
            decode_scene(&plain[..end]),
            Err(Error::Format(..))
        ));
    }
    scene.materials.get_mut("stone").unwrap().base_color_texture = Some("tile.png".into());
    let textures = BTreeMap::from([("tile.png".into(), png(135))]);
    let encoded = encode_with_textures(&scene, &textures).unwrap();
    assert_eq!(encoded, encode_with_textures(&scene, &textures).unwrap());
    let decoded = decode_scene(&encoded).unwrap();
    assert_eq!(decoded.scene, scene);
    assert_eq!(decoded.textures, textures);
    assert!(matches!(
        encode_with_textures(&scene, &BTreeMap::new()),
        Err(Error::Texture(..))
    ));
    let mut malformed = scene.clone();
    malformed.meshes.get_mut("box").unwrap().indices[0] = 2;
    assert!(matches!(
        encode_with_textures(&malformed, &textures),
        Err(Error::Render(..))
    ));
}

#[test]
fn reads_png_and_keeps_asset_paths_under_root() {
    let dir = std::env::temp_dir().join(format!("vastu-viewer-assets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("tile.png");
    std::fs::write(&file, png(135)).unwrap();
    let mut scene = fixture();
    scene.materials.get_mut("stone").unwrap().normal_texture = Some("tile.png".into());
    let built = decode_scene(&encode_scene(&scene, &dir).unwrap()).unwrap();
    assert_eq!(built.textures.len(), 1);
    scene.materials.get_mut("stone").unwrap().normal_texture = Some(file.to_string_lossy().into());
    assert!(matches!(
        encode_scene(&scene, &dir),
        Err(Error::Texture(..))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn patch_atomically_updates_each_record_type_and_preserves_camera() {
    let scene = fixture();
    let mut state = decode_scene(&encode_scene(&scene, ".").unwrap()).unwrap();
    let camera = Controller::new(&scene).unwrap();
    let mut mesh = scene.meshes["box"].clone();
    mesh.material_slots[0] = "new".into();
    let mut node = scene.nodes[0].clone();
    node.mesh = "replacement".into();
    let mut extra = node.clone();
    extra.id = "extra".into();
    let patch = Patch {
        meshes: BTreeMap::from([("box".into(), None), ("replacement".into(), Some(mesh))]),
        materials: BTreeMap::from([
            ("stone".into(), None),
            (
                "new".into(),
                Some(Material {
                    roughness_texture: Some("rough.png".into()),
                    ..Material::default()
                }),
            ),
        ]),
        nodes: BTreeMap::from([
            (node.id.clone(), Some(node.clone())),
            (extra.id.clone(), Some(extra)),
        ]),
        textures: BTreeMap::from([("rough.png".into(), Some(png(122)))]),
    };
    let bytes = encode_patch(&patch).unwrap();
    assert_eq!(bytes, encode_patch(&patch).unwrap());
    let changed = state.apply_patch(&bytes).unwrap();
    assert!(changed.meshes.contains("box") && changed.meshes.contains("replacement"));
    assert!(changed.nodes.contains(&node.id) && changed.nodes.contains("extra"));
    assert!(changed.materials.contains("new") && changed.textures.contains("rough.png"));
    assert_eq!(state.scene.nodes[0], node);
    assert_eq!(state.scene.nodes.len(), 2);
    assert_eq!(state.scene.cameras, scene.cameras);
    assert_eq!(camera.camera(), &state.scene.cameras[0]);
    let before = state.clone();
    let invalid = Patch {
        meshes: BTreeMap::from([("replacement".into(), None)]),
        ..Patch::default()
    };
    assert!(state.apply_patch(&encode_patch(&invalid).unwrap()).is_err());
    assert_eq!(state, before);
    let deletion = Patch {
        nodes: BTreeMap::from([("extra".into(), None)]),
        ..Patch::default()
    };
    state
        .apply_patch(&encode_patch(&deletion).unwrap())
        .unwrap();
    assert_eq!(state.scene.nodes, [node]);
}

#[test]
fn orbit_pan_zoom_and_fly_keep_their_geometric_invariants() {
    let mut c = Controller::new(&fixture()).unwrap();
    let offset = |c: &Controller| DVec3::from(c.camera().position) - DVec3::from(c.camera().target);
    assert_eq!(c.mode(), Mode::Orbit);
    let a = offset(&c);
    for step in -15..15 {
        c.rotate(f64::from(step * 4), f64::from(step));
        assert!((a.length() - offset(&c).length()).abs() < 1e-10);
    }
    let old = c.camera().clone();
    let direction = offset(&c);
    c.pan(40., -12., 800.);
    assert_ne!(c.camera().target, old.target);
    assert!(direction.abs_diff_eq(offset(&c), 1e-10));
    c.scroll(-0.5);
    assert!(offset(&c).length() < direction.length());
    let eye = c.camera().position;
    c.toggle_fly();
    assert_eq!(c.mode(), Mode::Fly);
    c.rotate(-25., 12.);
    assert_eq!(c.camera().position, eye);
    c.update(
        0.1,
        Motion {
            forward: 1.,
            right: 0.,
        },
    );
    assert_ne!(c.camera().position, eye);
    c.toggle_fly();
    let z = c.camera().position[2];
    c.update(
        0.1,
        Motion {
            forward: 1.,
            right: 1.,
        },
    );
    assert_eq!(c.camera().position[2], z);
    c.set_mode(Mode::Orbit);
    assert_eq!(c.mode(), Mode::Orbit);
}

#[test]
fn camera_jump_starts_and_ends_at_authored_poses() {
    let scene = fixture();
    let mut c = Controller::new(&scene).unwrap();
    let first = &scene.cameras[0];
    let second = &scene.cameras[1];
    c.jump_to(second).unwrap();
    c.update(0., Motion::default());
    assert_eq!(c.camera(), first);
    c.update(0.325, Motion::default());
    let halfway = DVec3::from(first.position).lerp(DVec3::from(second.position), 0.5);
    assert!(DVec3::from(c.camera().position).abs_diff_eq(halfway, 1e-12));
    c.update(0.325, Motion::default());
    assert_eq!(c.camera(), second);
    let view = projection(second, 16. / 9.).unwrap();
    let center = view * DVec3::from(second.target).extend(1.);
    assert!((center.x / center.w).abs() < 1e-12);
    assert!((center.y / center.w).abs() < 1e-12);
    assert!((0. ..1.).contains(&(center.z / center.w)));
    let ray = view.inverse() * DVec4::W;
    assert!(ray.w.abs() < 1e-12);
    assert!(projection(second, 0.).is_err());
}

#[test]
fn picking_returns_nearest_world_distance_for_mirrored_scaled_instances() {
    let mut scene = fixture();
    for scale in [0.2, 0.75, 1., 10., 50.] {
        scene.nodes[0].instances = vec![
            Transform::IDENTITY,
            Transform::translation([3., 1., 2.]).mul(&Transform::scale([-2., 0.5, scale])),
        ];
        let distance = 5.;
        let top = scale + 2.;
        let hit = pick(&scene, [2., 1.25, top + distance], [0., 0., -27.])
            .unwrap()
            .unwrap();
        assert_eq!((hit.node.as_str(), hit.instance), ("box_node", 1));
        assert!((hit.distance - distance).abs() < 1e-12);
        assert!(DVec3::from(hit.point).abs_diff_eq(DVec3::new(2., 1.25, top), 1e-12));
    }
    assert!(
        pick(&scene, [-10., -10., 10.], [0., 0., -1.])
            .unwrap()
            .is_none()
    );
    assert!(pick(&scene, [0.; 3], [0.; 3]).is_err());
}

#[test]
fn share_reports_exact_size_and_has_no_network_loader() {
    let scene = fixture();
    let (html, report) = share_html(&scene, ".", &ShareOptions::default()).unwrap();
    assert_eq!(html.len(), report.bytes);
    assert_eq!(
        report.bytes,
        report.parts.iter().map(|part| part.bytes).sum::<usize>()
    );
    assert!(
        report
            .parts
            .windows(2)
            .all(|parts| parts[0].bytes >= parts[1].bytes)
    );
    assert!(
        html.contains("<canvas")
            && html.contains("connect-src 'none'")
            && html.contains("initSync")
    );
    assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("fetch("));
    assert!(WebAssets::served_page().contains("/viewer.js"));
    assert!(!WebAssets::embedded().unwrap().wasm_gzip.is_empty());
    let budget = ShareOptions {
        max_mb: 0.001,
        quality: Quality::Tier1,
    };
    assert!(matches!(
        share_html(&scene, ".", &budget),
        Err(Error::ShareSize { .. })
    ));
}
