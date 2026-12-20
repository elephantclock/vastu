#![allow(clippy::disallowed_methods)] // test-only expectations; build code uses vastu_math
use serde_json::Value;
use std::{fs, path::PathBuf};
use vastu_build::*;
use vastu_mesh::Mesh;
use vastu_schema::{Structure, validate};

const WORLD: &str = include_str!("build.toml");
const BOX: &str = "world.name='w'\n[[structure]]\nid='part'\nkind='box'\nsize=[2,3,4]\n";

struct World(PathBuf);
impl World {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("vastu-build-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn graph(&self, text: &str) -> BuildGraph {
        plan(validate("build.toml", text).unwrap(), &self.0)
    }

    fn build(&self, text: &str) -> BuildOutput {
        build(self.graph(text), opts(2))
    }

    fn artifacts(&self) -> [Vec<u8>; 3] {
        ["world.glb", "scene.json", "events.jsonl"]
            .map(|name| fs::read(self.0.join(".vastu/out").join(name)).unwrap())
    }
}
impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn opts(jobs: usize) -> BuildOptions {
    BuildOptions {
        jobs,
        ..Default::default()
    }
}

fn success(out: &BuildOutput) {
    assert!(out.report.ok, "{:?}", out.report.diagnostics);
    assert_eq!(out.report.output_hash.len(), 64);
    assert_eq!(out.report.input_hash.len(), 64);
}

fn missed(out: &BuildOutput) -> Vec<&str> {
    out.report
        .nodes
        .iter()
        .filter(|n| !n.cached)
        .map(|n| n.id.as_str())
        .collect()
}

#[test]
fn full_world_cache_incremental_edits_and_replay() {
    let w = World::new("full");
    let graph = w.graph(WORLD);
    let scatter = graph.nodes.iter().find(|n| n.id == "row").unwrap();
    assert_eq!(
        scatter.dependencies,
        ["avenue", "materials", "species:cypress", "terrain"]
    );
    let cold = build(&graph, opts(1));
    success(&cold);
    assert_eq!(cold.report.totals.cached, 0);
    let s = &cold.scene;
    let names: Vec<_> = s.nodes.iter().map(|n| &*n.id).collect();
    assert_eq!(names, ["dome", "hall", "plinth", "row", "terrain", "water"]);
    assert_eq!(s.cameras.len(), 2);
    assert_eq!(s.cameras[0].vertical_fov_deg, 60.);
    assert_eq!(s.cameras[1].vertical_fov_deg, 50.);
    assert_eq!(s.bounds().min, [-100., -100., -3.]);
    assert_eq!(s.bounds().max, [100., 100., 24.]);
    assert_eq!(
        s.meshes["terrain"].material_slots,
        ["terrain_sand", "terrain_grass", "terrain_dry"]
    );
    assert_eq!(s.meshes["water"].material_slots, ["water"]);
    assert_eq!(s.nodes[3].instances.len(), 11);
    for t in &s.nodes[3].instances {
        assert_eq!(t.cols[3][2], 1.25);
        assert!(
            (9.5..=11.).contains(&(s.meshes["species:cypress"].bounds().size()[2] * t.cols[2][2]))
        );
    }
    for id in ["dome", "hall", "plinth"] {
        assert!(vastu_geom::is_watertight(&s.meshes[id]));
    }
    let files = w.artifacts();
    assert_eq!(&files[0][..4], b"glTF");
    let manifest: Value = serde_json::from_slice(&files[1]).unwrap();
    assert_eq!(manifest["triangles"], s.triangle_count());
    assert_eq!(manifest["output_hash"], cold.report.output_hash);
    assert_eq!(
        manifest["nodes"].as_array().unwrap().len(),
        graph.nodes.len()
    );
    let row = &manifest["scene_nodes"][3];
    assert_eq!(row["id"], "row");
    assert_eq!(row["instances"], 11);
    assert_eq!(
        row["material_slots"],
        serde_json::json!(["bark", "foliage_cypress"])
    );
    assert!(row["bounds"]["min"].is_array());
    let log: Vec<Value> = std::str::from_utf8(&files[2])
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(log.iter().enumerate().all(|(i, v)| v["seq"] == i));
    assert!(
        log.iter()
            .any(|v| v["event"] == "scatter_batch" && v["count"] == 11)
    );
    assert_eq!(log.first().unwrap()["event"], "started");
    assert_eq!(log.last().unwrap()["event"], "finished");

    let warm = build(&graph, opts(8));
    success(&warm);
    assert!(missed(&warm).is_empty());
    assert_eq!(warm.scene, cold.scene);
    assert_eq!(warm.events, cold.events);
    assert_eq!(warm.report.output_hash, cold.report.output_hash);
    assert!(w.artifacts() == files);
    // Independent cold builds also exercise real parallel computation.
    for jobs in [8, 1] {
        let mut options = opts(jobs);
        options.cache_dir = format!("other-cache-{jobs}").into();
        let parallel = build(&graph, options);
        success(&parallel);
        assert_eq!(parallel.report.totals.cached, 0);
        assert_eq!(parallel.report.output_hash, cold.report.output_hash);
        assert!(w.artifacts() == files);
    }
    let edited = w.build(&WORLD.replace("depth = 12", "depth = 11"));
    success(&edited);
    assert_eq!(missed(&edited), ["hall"]);
    assert_ne!(edited.report.output_hash, cold.report.output_hash);
    let moved = w.build(&WORLD.replace("[50, -40]", "[40, -40]"));
    success(&moved);
    assert_eq!(missed(&moved), ["row"]);
    assert_eq!(moved.scene.nodes[3].instances.len(), 10);
    let channel = w.build(&WORLD.replace("[0, 72]", "[0, 73]"));
    success(&channel);
    assert_eq!(missed(&channel), ["row", "terrain"]);
}

#[test]
fn corrupt_cache_is_replaced_and_opening_warning_replays_once() {
    let w = World::new("cache");
    let opening = "{id='high',kind='rect',face='south',width=1,z0=6,spring=7,depth=[-1,1]}";
    let text = format!("{BOX}openings=[{opening}]\n");
    let graph = w.graph(&text);
    let key = &graph
        .nodes
        .iter()
        .find(|n| n.id == "part")
        .unwrap()
        .input_hash;
    let path = w.0.join(".vastu/cache").join(format!("{key}.bin"));
    for step in 0..4 {
        if step == 1 {
            fs::write(&path, b"bad").unwrap();
        }
        if step == 2 {
            let mut bytes = fs::read(&path).unwrap();
            *bytes.last_mut().unwrap() ^= 0x80;
            fs::write(&path, bytes).unwrap();
        }
        let out = build(&graph, opts(2));
        success(&out);
        let count = |code| {
            out.report
                .diagnostics
                .iter()
                .filter(|d| d.code == code)
                .count()
        };
        assert_eq!(count("W-BOOL-001"), 1);
        assert!(
            out.report
                .diagnostics
                .iter()
                .any(|d| d.node.as_deref() == Some("part")
                    && d.message.contains("part/openings/high/south"))
        );
        assert_eq!(count("W-CACHE-001"), usize::from(step == 1 || step == 2));
        assert!(
            !out.events
                .iter()
                .any(|e| matches!(e.kind, EventKind::CutApplied { .. }))
        );
        if step == 3 {
            assert!(missed(&out).is_empty());
        }
    }
}

#[test]
fn failures_are_local_and_only_selects_dependencies() {
    let w = World::new("fail");
    let graph = w.graph(&format!(
        "{BOX}
[[structure]]
id='minaret'
kind='group'
children=['part']
[[structure]]
id='typo'
kind='box'
size=[1,2,3]
material='white_marbel'
"
    ));
    let out = build(&graph, opts(1));
    assert!(!out.report.ok);
    assert_eq!(out.scene.nodes[0].id, "part");
    let ds = &out.report.diagnostics;
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].code, "E-MAT-001");
    assert!(ds[0].message.contains("did you mean 'white_marble'"));
    assert!(ds.iter().all(|d| d.fix.is_some() && d.source.is_some()));
    let mut options = opts(1);
    options.only = Some("part".into());
    let single = build(&graph, options.clone());
    success(&single);
    assert_eq!(single.report.totals.nodes, 2);
    options.only = Some("absent".into());
    assert!(!build(&graph, options).report.ok);
    assert!(!build(&graph, opts(0)).report.ok);
}

#[test]
fn prefabs_sweeps_and_profiles() {
    let w = World::new("profiles");
    let text = r#"
world.name="shapes"
prefab=[{id="step", params=["s"], structures=[{kind="box", size=["2*s", "s+1", "(s+2)/2"]}]}]
path=[{id="rail",points=[[0,0],[1,2],[4,2]]}]
structure=[
  {id="step1", use="step", s=2, position=[0,0,1]},
  {id="moulding",kind="sweep",path="rail",profile=[[0,0],[0.1,0],[0.1,0.1],[0,0.1]]},
  {id="handrail",kind="sweep",points3=[[0,0,0],[0,0,1],[0,2,2]],profile=[[0,0],[0.1,0],[0.1,0.1]]},
  {id="finial",kind="lathe",profile=[[0,0],[0.7,0],[0,9]],base=[0,0,3]},
  {id="section",kind="prism",outline=[[0,0],[2,0],[0,3]],depth=4,direction=[0,1,0]},
]
"#;
    let out = w.build(text);
    success(&out);
    assert_eq!(out.scene.meshes["step1"].bounds().size(), [4., 3., 2.]);
    assert_eq!(out.scene.meshes["step1"].bounds().min[2], 1.);
    assert_eq!(out.scene.meshes["finial"].bounds().max[2], 12.);
    assert_eq!(out.scene.meshes["section"].bounds().size(), [2., 4., 3.]);
    for m in out.scene.meshes.values() {
        assert!(vastu_geom::is_watertight(m));
        assert!(vastu_geom::signed_volume(m) > 0.);
    }
    for bad in [text.replace("2*s", "2/(s-2)"), text.replace("s=2,", "n=2,")] {
        let out = w.build(&bad);
        assert_eq!(out.report.diagnostics[0].code, "E-BUILD-002");
    }
}

#[test]
fn shared_species_area_height_and_reproducibility() {
    let w = World::new("area");
    let text = r#"
world={name="shrubs",seed=5}
terrain={size=[20,20],resolution=1,base_height=2,noise={amplitude=0.3,wavelength=3,octaves=2},pads=[{id="flat",polygon=[[-6,-6],[6,-6],[6,6],[-6,6]],falloff=1,height=3}]}
scatter=[
  {id="a",species="shrub",area=[[-5,-5],[5,-5],[5,5],[-5,5]],spacing=2,height=[2,2]},
  {id="b",species="shrub",area=[[-5,-5],[5,-5],[5,5],[-5,5]],spacing=2,height=[2,2]},
]
"#;
    let out = w.build(text);
    success(&out);
    let [a, b] = &out.scene.nodes[..2] else {
        panic!()
    };
    assert_eq!(a.mesh, b.mesh);
    assert_eq!(out.scene.meshes.len(), 2);
    assert_ne!(a.instances, b.instances);
    let height = out.scene.meshes[&a.mesh].bounds().size()[2];
    for t in a.instances.iter().chain(&b.instances) {
        assert_eq!(t.cols[3][2], 3.);
        assert!((t.cols[2][2] * height - 2.).abs() < 1e-9);
    }
    let moved = w.build(&text.replace("seed=5", "seed=6"));
    success(&moved);
    assert_ne!(a.instances, moved.scene.nodes[0].instances);
}

#[test]
fn lighting_materials_and_texture_changes() {
    let w = World::new("lighting");
    let text = r##"
world={name="light",look="dusk",origin={lat=27.1751,lon=78.0421}}
look={date="2026-03-21",time="17:30",utc_offset_hours=5.5,exposure=2}
material=[{id="custom",base_color="#8080ff",metallic=0.3,roughness=0.4,tile_m=1,base_color_texture="map.png",double_sided=true}]
structure=[{id="p",kind="box",size=[1,2,3],material="custom"}]
"##;
    let model = validate("build.toml", text).unwrap();
    let run = || build(plan_with_assets(&model, &w.0, "textures"), opts(2));
    let out = run();
    success(&out);
    assert_eq!(out.report.diagnostics[0].code, "W-EXPORT-001");
    let mat = &out.scene.materials["custom"];
    assert!((mat.base_color[0] - 0.21586).abs() < 0.0001 && mat.double_sided);
    assert_eq!(mat.metallic, 0.3);
    let (az, el) =
        vastu_material::sun_position(27.1751, 78.0421, (2026, 3, 21), 17.5, 5.5).unwrap();
    assert_eq!(
        out.scene.look.sun_direction,
        vastu_material::sun_from_azimuth_elevation(az, el).unwrap()
    );
    assert_eq!(out.scene.look.exposure, 2.);
    fs::create_dir(w.0.join("textures")).unwrap();
    fs::write(w.0.join("textures/map.png"), b"\x89PNG\r\n\x1a\nmap").unwrap();
    let textured = run();
    success(&textured);
    assert!(textured.report.diagnostics.is_empty());
    assert_ne!(textured.report.output_hash, out.report.output_hash);
    assert_ne!(textured.report.input_hash, out.report.input_hash);
    let sun = w.build("world.name='w'\nlook={azimuth=90,elevation=0}");
    assert!((sun.scene.look.sun_direction[0] - 1.).abs() < 1e-10);
}

struct Cutter;
impl StructureBackend for Cutter {
    fn build(&self, s: &Structure, ctx: &NodeCtx<'_>) -> Result<NodeOutput, Diag> {
        let mut node = GeometryBackend.build(s, ctx)?;
        node.cutters.push(("opening".into(), node.mesh.clone()));
        Ok(node)
    }
}
impl CutBackend for Cutter {
    fn subtract_many(
        &self,
        mut target: Mesh,
        cutters: Vec<(String, Mesh)>,
    ) -> Result<(Mesh, Vec<Diag>), Diag> {
        assert_eq!(cutters.len(), 1);
        // Stand-in for a backend returning a different valid solid.
        target.transform(&vastu_mesh::Transform::scale([0.5; 3]));
        Ok((target, vec![]))
    }
}

#[test]
fn backend_selection_is_part_of_cache_identity() {
    let w = World::new("backend");
    let graph = w.graph(BOX);
    let normal = build(&graph, opts(1));
    success(&normal);
    for warm in [false, true] {
        let custom = build_with_backends(&graph, opts(1), &Cutter, &Cutter, "test1");
        success(&custom);
        assert_eq!(missed(&custom).is_empty(), warm);
        assert_ne!(custom.report.output_hash, normal.report.output_hash);
        assert!(
            custom
                .events
                .iter()
                .any(|e| matches!(&e.kind, EventKind::CutApplied {cutter} if cutter == "opening"))
        );
    }
}

#[test]
fn malformed_geometry_and_landscapes_report_errors_without_dropping_valid_nodes() {
    let w = World::new("invalid");
    let text = r#"
world.name = "invalid"
terrain = {size=[10,10], resolution=3}
structure = [
  {id="good",kind="box",size=[1,2,3]},
  {id="cross",kind="prism",outline=[[0,0],[2,2],[2,0],[0,2]],direction=[0,0,1],depth=1},
  {id="lathe",kind="lathe",profile="onion",height=3},
]
scatter = [{id="tree",species="unknown",spacing=1,height=[1,2],area=[[0,0],[1,0],[0,1]]}]
camera = [{id="eye",position=[0,0,0],target=[0,0,0]}]
"#;
    let output = w.build(text);
    assert!(!output.report.ok);
    assert_eq!(output.scene.nodes.len(), 1);
    assert_eq!(output.scene.nodes[0].id, "good");
    for (node, code) in [
        ("cross", "E-GEOM-002"),
        ("lathe", "E-GEOM-004"),
        ("terrain", "E-TERRAIN-001"),
        ("species:unknown", "E-VEG-001"),
        ("eye", "E-EXPORT-001"),
    ] {
        assert!(
            output.report.diagnostics.iter().any(|d| {
                d.node.as_deref() == Some(node)
                    && d.code == code
                    && d.fix.is_some()
                    && d.source.is_some()
            }),
            "{node} {code}: {:?}",
            output.report.diagnostics
        );
    }
}

#[test]
fn selecting_a_prefab_includes_its_children() {
    let w = World::new("only-prefab");
    let text = r#"
world.name = "prefabs"
prefab = [{id="pair", params=[], structures=[
    {kind="box",id="a",size=[1,1,1]},
    {kind="box",id="b",size=[1,1,1],position=[3,0,0]},
]}]
structure = [
    {id="gate",use="pair"},
    {id="tower",kind="tower",height=1,base_radius=1,top_radius=1},
]
"#;
    let options = BuildOptions {
        only: Some("gate".into()),
        ..opts(2)
    };
    let result = build(w.graph(text), options);
    success(&result);
    let names: Vec<_> = result.scene.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(names, ["gate_a", "gate_b"]);
}

#[test]
fn cut_portal_and_body_independently_and_replay_each_cutter_once() {
    let w = World::new("portal");
    let text = r#"
world.name="portal"
[[structure]]
id="hall"
kind="octagon_hall"
half_width=6
chamfer=2
height=7
z0=0
position=[10,12,1]
rotation=90
pishtaq={faces="south",width=6,height=9,projection=1}
openings=[{id="gate",kind="rect",face="angle(0)",width=2,z0=2,spring=5,depth=[-1,3],frame_steps=[{width=3,depth=0.5}]}]
"#;
    let result = w.build(text);
    success(&result);
    assert!(result.report.diagnostics.is_empty());
    let body = &result.scene.meshes["hall"];
    let portal = &result.scene.meshes["hall/pishtaq/south"];
    // Area of the chamfered square times height, minus the two-metre recess.
    assert!((vastu_geom::signed_volume(body) - (136. * 7. - 12.)).abs() < 1e-8);
    assert!((vastu_geom::signed_volume(portal) - (54. - 6. - 1.5)).abs() < 1e-8);
    for m in [body, portal] {
        assert!(vastu_geom::is_watertight(m));
        assert_eq!(m.normals.len(), m.vertex_count());
        assert_eq!(m.uvs.len(), m.vertex_count());
        assert!(
            m.normals
                .iter()
                .all(|n| (n.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-5)
        );
    }
    let ids: Vec<_> = result
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::CutApplied { cutter } => Some(cutter.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        ids,
        ["hall/openings/gate/south", "hall/openings/gate/south/step1"]
    );
    let warm = w.build(text);
    assert!(missed(&warm).is_empty());
    assert_eq!(result.events, warm.events);
    assert_eq!(result.scene, warm.scene);
}

#[test]
fn cap_parameters_invalidate_towers_and_keep_materials() {
    let w = World::new("caps");
    let text = r#"
world.name="caps"
prefab=[{id="cap",params=["s"],structures=[{kind="kiosk",columns=6,radius="2*s",height="4*s",dome="onion",dome_height="2*s",finial="gold"}]}]
structure=[{id="tower",kind="tower",base_radius=2,top_radius=1,height=10,cap={use="cap",s=0.5},position=[5,0,3],balconies=[8],mirror=["x"]}]
"#;
    let result = w.build(text);
    success(&result);
    assert!((result.scene.bounds().max[2] - 16.2).abs() < 1e-9);
    assert_eq!(
        result.scene.meshes["tower_mx/cap/finial"].material_slots,
        ["gold"]
    );
    assert_eq!(
        result.scene.meshes["tower/balcony/1/parapet"].bounds().max[2],
        8.
    );
    let edited = w.build(&text.replace("4*s", "6*s"));
    success(&edited);
    assert_eq!(missed(&edited), ["tower"]);
    assert!((edited.scene.bounds().max[2] - 17.2).abs() < 1e-9);
}

#[test]
fn invalid_architecture_and_total_removal_are_located() {
    let w = World::new("bad_arch");
    let text = r#"
world.name="bad"
structure=[
  {id="gate",kind="box",size=[2,2,2],openings=[{id="huge",kind="rect",face="south",width=8,z0=-1,spring=4,depth=[-1,6]}]},
  {id="pavilion",kind="kiosk",columns=2,radius=2,dome="onion"},
  {id="stairs",kind="stairs",count=2,width=1,run=1,rise=1,openings=[{kind="rect",face="south",width=1,z0=0,spring=1,depth=[-1,1]}]},
]
"#;
    let out = w.build(text);
    assert!(!out.report.ok);
    assert_eq!(out.report.diagnostics.len(), 3);
    let error = &out.report.diagnostics[0];
    assert_eq!(error.code, "E-BOOL-005");
    assert!(error.message.contains("gate/openings/huge/south"));
    for d in &out.report.diagnostics[1..] {
        assert_eq!(d.code, "E-GEOM-101");
        assert!(d.fix.is_some() && d.source.is_some());
    }
}

#[test]
fn caravanserai_partitions_follow_the_rotated_prefab_frame() {
    let w = World::new("prefab-frame");
    let text = r#"
world.name = "East rooms"
prefab = [{id="rooms", params=["pitch"], structures=[
    {id="division", kind="box", size=[0.42,4.5,4.6], position=[-12.5,2.65,0],
     array={count=6, spacing="pitch", frame="local"}}
]}]
structure = [
    {id="east", use="rooms", params={pitch=5}, position=[18.4,0,0], rotation=-90},
    {id="court", kind="box", size=[48,48,0.2], position=[0,0,-0.2]},
]
"#;
    let local = w.build(text);
    success(&local);
    let enclosure = local.scene.meshes["court"].bounds();
    let mut combined = vastu_mesh::Aabb::EMPTY;
    let copies = &local.measurement_targets["east"];
    assert_eq!(
        copies,
        &[
            "east", "east_a1", "east_a2", "east_a3", "east_a4", "east_a5"
        ]
    );
    for (i, id) in copies.iter().enumerate() {
        let b = local.scene.meshes[id].bounds();
        assert!((b.min[0].midpoint(b.max[0]) - 21.05).abs() < 1e-12);
        assert!((b.min[1].midpoint(b.max[1]) - (12.5 - 5. * i as f64)).abs() < 1e-12);
        combined = combined.union(&b);
    }
    assert!(combined.max[0] <= enclosure.max[0] && combined.min[0] >= enclosure.min[0]);

    let default = w.build(&text.replace(", frame=\"local\"", ""));
    let world = w.build(&text.replace("frame=\"local\"", "frame=\"world\""));
    success(&default);
    success(&world);
    assert_eq!(default.report.output_hash, world.report.output_hash);
    let last = world.scene.meshes["east_a5"].bounds();
    assert!((last.min[0].midpoint(last.max[0]) - 46.05).abs() < 1e-12);

    let mirror = w.build(&text.replace(
        "array={count=6, spacing=\"pitch\", frame=\"local\"}",
        "mirror=[\"y\"]",
    ));
    success(&mirror);
    let reflected = mirror.scene.meshes["east_my"].bounds();
    assert!((reflected.min[0].midpoint(reflected.max[0]) - 15.75).abs() < 1e-12);
}

#[test]
fn opening_dimensions_come_from_the_cut_and_are_cached() {
    let w = World::new("opening");
    let input = r#"
world.name = "Portal"
structure = [{id="gate", kind="box", size=[9,3,8], rotation=-90,
    openings=[{id="passage", kind="rect", face="south", width=7, z0=-2, spring=5,
               depth=[-4,6], frame_steps=[{width=8, depth=0.5}]}]}]
"#;
    let cold = w.build(input);
    success(&cold);
    let warm = w.build(input);
    success(&warm);
    assert_eq!(warm.openings, cold.openings);
    assert_eq!(cold.openings.len(), 2);
    let primary = &cold.openings[0];
    assert_eq!(primary.id, "gate/openings/passage/south");
    assert_eq!(primary.host, "gate");
    assert!((primary.bounds.size()[0] - 3.).abs() < 1e-10);
    assert!((primary.bounds.size()[1] - 7.).abs() < 1e-10);
    assert!((primary.clear_width - 7.).abs() < 1e-10);
    assert_eq!(primary.clear_height, 5.);
    assert_eq!(primary.bounds.min[2], 0.);
    assert_eq!(cold.openings[1].id, "gate/openings/passage/south/step1");
    assert!((cold.openings[1].bounds.size()[0] - 0.5).abs() < 1e-10);
}

#[test]
fn a_group_composes_transform_with_prefab_children() {
    let w = World::new("groups");
    let input = r#"
world.name = "Grouped prefab"
prefab = [{id="step", params=[], structures=[
    {id="assembly", kind="group", children=["block"], transform={position=[2,0,1]}},
    {id="block", kind="box", size=[2,4,1], position=[1,0,0]},
]}]
structure = [
    {id="building", kind="group", position=[3,0,0], children=["floor"], material="red_sandstone",
     transform={position=[7,0,0], rotation=90, scale=[2,1,3]}},
    {id="floor", use="step", position=[4,0,0]},
    {id="outside", kind="box", size=[1,1,1]},
]
"#;
    let graph = w.graph(input);
    let out = build(
        &graph,
        BuildOptions {
            only: Some("building".into()),
            ..opts(2)
        },
    );
    success(&out);
    assert_eq!(out.measurement_targets["building"], ["floor_block"]);
    assert_eq!(out.measurement_targets["floor_assembly"], ["floor_block"]);
    assert_eq!(out.scene.nodes.len(), 1);
    assert_eq!(
        out.scene.meshes["floor_block"].material_slots,
        ["red_sandstone"]
    );
    let b = out.scene.meshes["floor_block"].bounds();
    for (actual, expected) in b
        .min
        .into_iter()
        .zip([8., 12., 3.])
        .chain(b.max.into_iter().zip([12., 16., 6.]))
    {
        assert!((actual - expected).abs() < 1e-12, "{b:?}");
    }
}

#[test]
fn invalid_look_has_the_same_code_in_schema_and_build() {
    let w = World::new("look-agreement");
    for (look, typed, code) in [
        (
            r#"preset="dusk",sun="midday""#,
            serde_json::json!({"preset":"dusk","sun":"midday"}),
            "E-SCHEMA-011",
        ),
        (
            "azimuth=90",
            serde_json::json!({"azimuth":90}),
            "E-SCHEMA-011",
        ),
        (
            "azimuth=90,elevation=91",
            serde_json::json!({"azimuth":90,"elevation":91}),
            "E-MAT-002",
        ),
        (
            r#"date="2026-03-21",time="17:30""#,
            serde_json::json!({"date":"2026-03-21","time":"17:30"}),
            "E-MAT-002",
        ),
        (
            r#"preset="noon""#,
            serde_json::json!({"preset":"noon"}),
            "E-MAT-002",
        ),
        ("exposure=0", serde_json::json!({"exposure":0}), "E-MAT-002"),
    ] {
        let text = format!("world.name='w'\nlook={{{look}}}");
        let vastu_schema::ValidationError::Invalid(diagnostics) =
            validate("build.toml", &text).unwrap_err();
        assert_eq!(diagnostics[0].code, code);
        let unchecked: vastu_schema::SceneModel = serde_json::from_value(serde_json::json!({
            "world":{"name":"w"}, "look":typed
        }))
        .unwrap();
        let out = build(plan(unchecked, &w.0), opts(1));
        assert!(!out.report.ok);
        assert_eq!(out.report.diagnostics[0].code, code);
    }
}

#[test]
fn baoli_terrain_exclusion_leaves_the_pool_visible_from_above() {
    let w = World::new("baoli");
    let input = r#"
world.name = "Baoli"
terrain = {size=[20,20], resolution=5, exclude=[{polygon=[[-3,-3],[3,-3],[3,3],[-3,3]]}]}
structure = [{id="pool", kind="box", size=[4,4,0.2], position=[0,0,-4], material="water"}]
"#;
    let out = w.build(input);
    success(&out);
    let land = &out.scene.meshes["terrain"];
    let pool = &out.scene.meshes["pool"];
    assert_eq!(land.bounds().size(), [20., 20., 0.]);
    assert_eq!(pool.bounds().size()[..2], [4., 4.]);
    assert_eq!(pool.bounds().max[2], -3.8);
    let xy = |p: [f64; 3]| glam::DVec3::from(p).truncate();
    let mut area = 0.;
    for tri in land.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| xy(land.positions[i as usize]));
        area += (b - a).perp_dot(c - a) / 2.;
        for x in -2..=2 {
            for y in -2..=2 {
                let p = glam::DVec2::new(f64::from(x), f64::from(y));
                assert!(
                    [(a, b), (b, c), (c, a)]
                        .into_iter()
                        .any(|(u, v)| (v - u).perp_dot(p - u) < 0.)
                );
            }
        }
    }
    assert!((area - (400. - 36.)).abs() < 1e-9, "{area}");
    assert!(out.watertight_exclusions["terrain"].contains("heightfield"));
    assert!(!out.watertight_exclusions.contains_key("pool"));
}

#[test]
fn lahori_gate_octagonal_tower_keeps_taper_balcony_and_cap() {
    let w = World::new("octagonal");
    let input = r#"
world.name = "Octagonal tower"
prefab = [{id="cap", params=[], structures=[
    {kind="kiosk", columns=4, radius=1, height=2, dome="onion", dome_height=1}
]}]
structure = [{id="shaft", kind="tower", sides=8, base_radius=5, top_radius=4,
              height=21, balconies=[15], cap={use="cap"}}]
"#;
    let out = w.build(input);
    success(&out);
    let shaft = &out.scene.meshes["shaft"];
    for (height, radius) in [(0., 5.), (21., 4.)] {
        let mut ring: Vec<_> = shaft
            .positions
            .iter()
            .filter(|p| p[2] == height && p[0].hypot(p[1]) > 0.)
            .map(|p| (p[0].to_bits(), p[1].to_bits()))
            .collect();
        ring.sort_unstable();
        ring.dedup();
        assert_eq!(ring.len(), 8);
        assert!(
            ring.iter()
                .all(|&(x, y)| (f64::from_bits(x).hypot(f64::from_bits(y)) - radius).abs() < 1e-12)
        );
    }
    assert_eq!(
        out.scene.meshes["shaft/balcony/1/parapet"].bounds().max[2],
        15.
    );
    assert_eq!(out.scene.meshes["shaft/cap/dome"].bounds().max[2], 24.);
    assert!(out.scene.meshes.values().all(vastu_geom::is_watertight));
    assert!(validate("build.toml", &input.replace("sides=8", "sides=2")).is_err());
}

#[test]
fn published_structure_kinds_and_alternatives_build() {
    let w = World::new("schema-coverage");
    let prefix = r#"
world = {name="Schema coverage", origin={lat=20,lon=77}}
path = [{id="route", points=[[0,0],[6,0]]}]
prefab = [{id="sample", params=["w"], structures=[
    {kind="box", size=["w",2,3], array={count=2,spacing="w",frame="local",direction=[0,1,0]}}
]}]
"#;
    let samples: std::collections::BTreeMap<_, &[_]> = [
        ("box", &[
            r#"structure=[{id="part",kind="box",size=[20,3,9],
              openings=[
                {kind="rect",face="south",offsets=[-7],width=2,z0=-0.1,spring=3,depth=[-0.2,4]},
                {kind="round_arch",face="south",width=2,z0=-0.1,spring=3,depth=[-0.2,4]},
                {kind="pointed_arch",face="south",offsets=[7],width=2,z0=-0.1,spring=3,depth=[-0.2,4],
                 frame_steps=[{width=2.5,depth=0.2}]}]}]"#,
        ][..]),
        ("prism", &[r#"structure=[{id="part",kind="prism",outline=[[0,0],[4,0],[4,3],[2,1],[0,3]],
                                   direction=[0,1,1],depth=3}]"#]),
        ("lathe", &[
            r#"structure=[{id="part",kind="lathe",profile=[[1,0],[2,1],[0,4]],segments=12,base=[4,0,1]}]"#,
            r#"structure=[{id="part",kind="lathe",profile="cone",height=4,max_radius=2}]"#,
        ]),
        ("octagon_hall", &[r#"structure=[{id="part",kind="octagon_hall",half_width=5,chamfer=2,
                                          z0=0,height=8,pishtaq={faces="north",width=4,height=8,projection=0.5}}]"#]),
        ("wall", &[
            r#"structure=[{id="part",kind="wall",path="route",height=4,thickness=2}]"#,
            r#"structure=[{id="part",kind="wall",points=[[0,0],[6,0]],height=4,thickness=2,
                           crenellation={merlon_width=1,gap=0.5,height=0.5}}]"#,
        ]),
        ("stairs", &[r#"structure=[{id="part",kind="stairs",width=4,rise=0.25,run=0.4,count=4,
                                     position=[3,0,1],rotation=90,mirror=["x","y","z"],mirror_frame="world",
                                     array={count=2,angle=90,frame="local"}}]"#]),
        ("sweep", &[
            r#"structure=[{id="part",kind="sweep",path="route",profile=[[-0.2,-0.2],[0.2,-0.2],[0.2,0.2],[-0.2,0.2]]}]"#,
            r#"structure=[{id="part",kind="sweep",points3=[[0,0,0],[4,0,0],[4,4,0],[0,4,0]],closed=true,
                           profile=[[-0.2,-0.2],[0.2,-0.2],[0.2,0.2],[-0.2,0.2]]}]"#,
        ]),
        ("tower", &[
            r#"structure=[{id="part",kind="tower",base_radius=4,top_radius=3,height=12}]"#,
            r#"structure=[{id="part",kind="tower",base_radius=4,top_radius=3,height=12,
                           sides=8,balconies=[4,8],cap={use="cap",s=0.8}},
                          {id="cap",kind="kiosk",columns=4,radius=2,dome="bell"}]"#,
        ]),
        ("kiosk", &[r#"structure=[{id="part",kind="kiosk",columns=5,radius=2,height=3,dome="bulb",
                                   dome_height=2.5,finial="gold"}]"#]),
        ("group", &[r#"structure=[{id="container",kind="group",children=["part"],transform={rotation=90}},
                                   {id="part",kind="box",size=[1,2,3]}]"#]),
        ("use", &[r#"structure=[{id="part",use="sample",params={w=2}}]"#]),
    ].into_iter().collect();
    let published = vastu_schema::schema();
    let variants = published.as_value()["$defs"]["Structure"]["oneOf"]
        .as_array()
        .unwrap();
    assert_eq!(variants.len(), samples.len());
    for variant in variants {
        let kind = variant["properties"]["kind"]["const"].as_str().unwrap();
        for sample in samples[kind] {
            let output = w.build(&format!("{prefix}\n{sample}"));
            success(&output);
            assert!(
                output.report.diagnostics.is_empty(),
                "{kind}: {:?}",
                output.report.diagnostics
            );
            assert!(output.scene.triangle_count() > 0, "{kind}");
        }
    }
    for look in [
        "{exposure=1}",
        "{preset='dusk'}",
        "{sun='overcast'}",
        "{sun={azimuth=90,elevation=30}}",
        "{sun_azimuth=90,sun_elevation=30}",
        "{azimuth=90,elevation=30}",
        "{date='2024-02-29',time='15:00',utc_offset_hours=5.5,preset='midday'}",
    ] {
        success(&w.build(&format!("{prefix}\nlook={look}")));
    }
}

#[test]
fn path_walls_accept_openings() {
    let w = World::new("wall-openings");
    let input = r#"
world.name = "Garden wall"
structure = [{id="fence", kind="wall", points=[[0,0],[12,0],[12,8]], height=3, thickness=0.4,
    position=[1,2,0.5], rotation=30,
    openings=[
        {id="door", kind="rect", face="segment(0)", width=1.2, z0=0, spring=2.2, depth=[0,0.4], offsets=[3]},
        {id="arch", kind="round_arch", face="segment(1)", width=1.6, z0=0.5, spring=2, depth=[0,0.4], offsets=[4]},
    ]}]
"#;
    let cold = w.build(input);
    success(&cold);
    assert!(
        cold.report.diagnostics.is_empty(),
        "{:?}",
        cold.report.diagnostics
    );
    assert_eq!(cold.openings.len(), 2, "{:?}", cold.openings);
    assert_eq!(cold.openings[0].id, "fence/openings/door/segment1");
    assert!((cold.openings[0].clear_width - 1.2).abs() < 1e-9);
    let mesh = &cold.scene.meshes["fence"];
    assert!(vastu_geom::is_watertight(mesh));
    // The wall is 3 m high, so cutting two holes must remove volume.
    let solid = 12. * 0.4 * 3. + 8. * 0.4 * 3.;
    assert!(vastu_geom::signed_volume(mesh) < solid - 1.2 * 0.4 * 2.2);
    let warm = w.build(input);
    assert_eq!(cold.scene, warm.scene);
    let bad = w.build(&input.replace("segment(0)", "segment(9)"));
    assert!(!bad.report.ok);
}
