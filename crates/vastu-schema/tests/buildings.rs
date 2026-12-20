use vastu_schema::{SceneModel, ValidationError, validate};

const PLAN: &str = r#"
world.name = "House"
level = [{id="g", elevation=0, height=3.6}, {id="first", elevation=3.6, height=3.4}]
wall_type = [{id="ext", layers=[{material="render", thickness=0.2, function="finish"}]}]
wall = [{id="a", level="g", type="ext", path=[[0,0],[6,0],[6,5],[0,5]], closed=true}]
room = [{id="r", name="Hall", level="g", use="entrance", boundary=[[0,0],[6,0],[6,5],[0,5]], ceiling_height=3.2}]
door = [{id="d", wall="a_1", offset=1.2, width=1, height=2.2, operation="single_left", opens_into="r"}]
window = [{id="w", wall="a_1", offset=4, width=2, height=1.5, sill=0.6, operation="fixed", panes=2}]
stair = [{id="s", from="g", to="first", kind="dog_leg", origin=[2,1], direction=90, width=1.2, risers=20, going=0.28}]
equipment = [{id="board", level="g", kind={kind="distribution_board", ways=12, main_rating_a=80}, position=[1,2,1]}]
device = [{id="light", room="r", kind={kind="light", watts=16}, position=[3,2], height=3.1}]
circuit = [{id="c", board="board", way=1, purpose="lighting", protective_device_a=10, devices=["light"]}]
system = [{id="power", kind="power", source="board", route="auto"}]
sheet = [{id="A-101", title="Ground", scale=100, paper="A1", view={kind="plan", level="g"}}]
rules.packs=["generic"]
"#;

#[test]
fn round_trip_all_villa_tables_and_bim_defaults() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/villa/build.toml"
    );
    let mut scene = validate(file, &std::fs::read_to_string(file).unwrap()).unwrap();
    scene.include.clear(); // validate already merged the included files
    let serialized = toml::to_string(&scene).unwrap();
    let again = validate("build.toml", &serialized).unwrap();
    let b = scene.building().unwrap().unwrap();
    assert_eq!(b, again.building().unwrap().unwrap());
    assert_eq!(b.sheets[0].id, "A-100");
    assert_eq!(b.sheets[1].id, "A-101");
    assert_eq!(b.systems[0].nodes[0].position, [16.6, 15.65, 8.7 + 0.379]);
    assert_eq!(b.fixtures[0].room, "parents_bath");
    assert_eq!(b.circuits[0].devices, ["iso_ac_in_majlis"]);
    assert_eq!(b.stairs[0].direction_deg, 90.);
    assert_eq!(b.roofs[0].level, b.roofs[0].id);
    assert!(
        b.walls
            .iter()
            .any(|w| w.id == "ext_g_4" && w.end == [3.15, 6.15])
    );
    let json = serde_json::to_string(&scene).unwrap();
    assert_eq!(
        serde_json::from_str::<SceneModel>(&json)
            .unwrap()
            .building()
            .unwrap()
            .unwrap(),
        b
    );
    assert!(
        validate("w", "world.name='w'")
            .unwrap()
            .building()
            .unwrap()
            .is_none()
    );
}

fn rejected(input: &str, part: &str) {
    let ValidationError::Invalid(ds) = validate("house.toml", input).unwrap_err();
    let d = &ds[0];
    assert!(d.message.contains(part), "{d:?} expected {part}");
    assert!(vastu_core::CODES.iter().any(|c| c.code == d.code));
    let loc = d.source.as_ref().unwrap();
    assert_eq!(loc.file, "house.toml");
    assert!(loc.line > 1 && loc.col > 0, "{d:?}");
    assert!(!d.fix.as_ref().unwrap().explain.is_empty());
}

#[test]
fn semantic_errors_are_registered_located_and_actionable() {
    validate("house.toml", PLAN).unwrap();
    for (before, after, message) in [
        ("level=\"g\"", "level=\"absent\"", "unknown level"),
        ("type=\"ext\"", "type=\"absent\"", "unknown type"),
        ("wall=\"a_1\"", "wall=\"a_7\"", "unknown wall"),
        (
            "opens_into=\"r\"",
            "opens_into=\"missing\"",
            "unknown opens_into",
        ),
        ("room=\"r\"", "room=\"missing\"", "unknown room"),
        ("board=\"board\"", "board=\"missing\"", "unknown board"),
        (
            "kind=\"distribution_board\", ways=12, main_rating_a=80",
            "kind=\"meter\"",
            "unknown board",
        ),
        (
            "devices=[\"light\"]",
            "devices=[\"missing\"]",
            "unknown devices",
        ),
        ("source=\"board\"", "source=\"absent\"", "unknown source"),
        ("offset=1.2", "offset=0.1", "beyond wall"),
        ("offset=4", "offset=5.2", "beyond wall"),
        ("offset=4", "offset=2.6", "overlaps opening"),
        ("sill=0.6", "sill=3", "beyond wall"),
        ("panes=2", "panes=0", "pane count"),
        ("closed=true", "closed=false", "unclosed room"),
        (
            "boundary=[[0,0],[6,0]",
            "boundary=[[0,0.006],[6,0.006]",
            "off wall",
        ),
        (
            "boundary=[[0,0],[6,0],[6,5],[0,5]]",
            "boundary=[[0,0],[6,0]]",
            "invalid room",
        ),
        (
            "boundary=[[0,0],[6,0],[6,5],[0,5]]",
            "boundary=[[0,0],[6,5],[6,0],[0,5]]",
            "invalid room",
        ),
        ("ceiling_height=3.2", "ceiling_height=4", "ceiling outside"),
        ("elevation=3.6", "elevation=3.7", "stair rise"),
        ("risers=20", "risers=20, rise=3.5", "stair rise"),
        ("risers=20", "risers=0", "invalid stair"),
        ("going=0.28", "going=0", "invalid stair"),
        ("closed=true", "closed=true, from=[0,0]", "wall endpoints"),
        ("path=[[0,0],[6,0]", "path=[[0,0],[0,0]", "zero-length"),
        (
            "layers=[{material=\"render\", thickness=0.2, function=\"finish\"}]",
            "layers=[]",
            "empty wall type",
        ),
        ("thickness=0.2", "thickness=0", "Invalid dimension"),
        ("thickness=0.2", "thicknes=0.2", "did you mean `thickness`"),
        ("height=3.6", "heigth=3.6", "did you mean `height`"),
        ("ways=12", "wayz=12", "did you mean `ways`"),
    ] {
        assert!(PLAN.contains(before));
        rejected(&PLAN.replacen(before, after, 1), message);
    }
}

#[test]
fn coverage_accepts_five_mm_and_splits_but_rejects_gaps_and_diagonals() {
    let split = PLAN.replace(
        "path=[[0,0],[6,0],[6,5],[0,5]], closed=true",
        "path=[[0,0],[6,0],[6,5],[3,5],[0,5],[0,0]]",
    );
    let offset = split.replace("boundary=[[0,0],[6,0]", "boundary=[[0,0.005],[6,0.005]");
    let b = validate("house.toml", &offset)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    assert_eq!(b.walls.len(), 5);
    assert_eq!(b.devices[0].load_w, 16.);
    rejected(&split.replace("[3,5]", "[3,4.98]"), "off wall");
    rejected(
        &PLAN.replace("boundary=[[0,0],[6,0]", "boundary=[[0,0]"),
        "off wall",
    );
    let duplicate = PLAN.replace(
        "closed=true}",
        "closed=true},{id='a_1', level='g', type='ext', from=[1,2], to=[2,2]}",
    );
    rejected(&duplicate, "duplicate wall segment");
    let stacked = PLAN
        .replace("offset=4", "offset=1.2")
        .replace("sill=0.6", "sill=2.4")
        .replace("height=1.5", "height=1");
    validate("house.toml", &stacked).unwrap();
}

#[test]
fn explicit_networks_and_bad_polygons() {
    let explicit=PLAN.replace("route=\"auto\"","nodes=[{id='tap',position=[1,2,3],kind={kind='terminal',element='light'}}],segments=[{id='s',from='board',to='tap',material='copper',size={kind='cable',cores=3,csa_mm2=2.5}}]");
    let b = validate("house.toml", &explicit)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    assert_eq!(b.systems[0].segments.len(), 1);
    rejected(
        &explicit.replace("to='tap'", "to='absent'"),
        "unknown segments",
    );
    rejected(
        &explicit.replace("element='light'", "element='absent'"),
        "unknown nodes",
    );
    rejected(
        &explicit.replace("id='tap'", "id='board'"),
        "duplicate network node",
    );
    rejected(
        &format!(
            "{PLAN}\nslab=[{{id='s',level='g',outline=[[0,0],[1,0],[1,1]],thickness=0.2,holes=[[[2,2],[3,2],[3,3]]]}}]"
        ),
        "invalid slab",
    );
    rejected(
        &format!(
            "{PLAN}\nroof=[{{id='r',level='g',outline=[[0,0],[1,0],[1,1]],kind={{kind='flat',fall=-1,parapet_height=1}}}}]"
        ),
        "negative fall",
    );
}

const SITE: &str = r#"
[site]
plot = [[-2, -2], [10, -2], [10, 9], [-2, 9]]
datum = "finished plot level"
soil = { allowable_bearing_kpa = 150, groundwater_depth = 3, source = "practice", status = "practice" }
"#;

const MEMBERS: &str = r#"
[[grid]]
name = "A"
direction = "x"
offset = 0

[[grid]]
name = "1"
direction = "y"
offset = 0

[[column]]
id = "c1"
grid = "A/1"
from = "g"
to = "first"
b = 0.25
h = 0.4

[[beam]]
id = "b1"
level = "first"
from = [0, 0]
to = [6, 0]
b = 0.25
h = 0.5

[[footing]]
id = "f1"
shape = { kind = "isolated", l = 1.6, w = 1.6 }
at = [0, 0]
thickness = 0.5
supports = ["c1"]
"#;

#[test]
fn site_and_structural_tables_convert_with_defaults() {
    let auto = format!(
        "{PLAN}{SITE}\n[structural]\nauto = true\nlive = [{{use = \"bedroom\", kn_m2 = 2.5}}]\n"
    );
    let b = validate("house.toml", &auto)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    let site = b.site.as_ref().unwrap();
    assert_eq!(site.soil.allowable_bearing_kpa, 150.);
    assert_eq!(site.soil.founding_depth, 1.5);
    assert_eq!(site.soil.unit_weight_kn_m3, 18.);
    assert_eq!(site.soil.status, vastu_bim::ValueStatus::Practice);
    let s = b.structure.as_ref().unwrap();
    assert!(s.auto && s.columns.is_empty());
    assert_eq!(s.span_limit, 6.);
    assert_eq!(s.status, vastu_bim::PRELIMINARY);
    assert_eq!(s.note, vastu_bim::NOT_FOR_CONSTRUCTION);
    assert_eq!(s.loads.live[0].room_use, vastu_bim::RoomUse::Bedroom);
    assert_eq!(s.loads.live[0].status, vastu_bim::ValueStatus::Assumed);

    let explicit = format!("{PLAN}{SITE}{MEMBERS}");
    let scene = validate("house.toml", &explicit).unwrap();
    let b = scene.building().unwrap().unwrap();
    let s = b.structure.as_ref().unwrap();
    assert!(!s.auto);
    assert_eq!(s.columns[0].at, [0., 0.]);
    assert_eq!(s.columns[0].base, 0.);
    assert!((s.columns[0].top - 3.59).abs() < 1e-9);
    assert!((s.beams[0].top - 3.59).abs() < 1e-9);
    assert_eq!(s.footings[0].bottom, -1.5);
    // Serialized worlds keep the new tables.
    let again = validate("w.toml", &toml::to_string(&scene).unwrap()).unwrap();
    assert_eq!(again.building().unwrap().unwrap(), b);
}

#[test]
fn structural_errors_are_registered_located_and_actionable() {
    let ok = format!("{PLAN}{SITE}{MEMBERS}");
    validate("house.toml", &ok).unwrap();
    for (before, after, message) in [
        (
            "allowable_bearing_kpa = 150",
            "allowable_bearing_kpa = 0",
            "must be positive",
        ),
        (
            "groundwater_depth = 3",
            "groundwater_depth = -1",
            "groundwater depth",
        ),
        (
            "[10, 9], [-2, 9]]",
            "[-2, 9], [10, 9]]",
            "invalid plot polygon",
        ),
        (
            "status = \"practice\"",
            "status = \"practise\"",
            "unknown variant",
        ),
        (
            "allowable_bearing_kpa = 150,",
            "allowable_bearing = 150,",
            "did you mean `allowable_bearing_kpa`",
        ),
        (
            "grid = \"A/1\"",
            "grid = \"A2/1\"",
            "unknown grid reference 'A2', did you mean `A`",
        ),
        (
            "grid = \"A/1\"",
            "grid = \"1/1\"",
            "one X axis and one Y axis",
        ),
        (
            "grid = \"A/1\"",
            "at = [0, 0]\ngrid = \"A/1\"",
            "exactly one of at or grid",
        ),
        (
            "from = \"g\"",
            "from = \"gg\"",
            "unknown from reference 'gg', did you mean `g`",
        ),
        ("to = \"first\"\nb", "to = \"g\"\nb", "is not above"),
        ("b = 0.25\nh = 0.4", "b = 0\nh = 0.4", "b must be positive"),
        ("to = [6, 0]", "to = [0, 0]", "zero-length beam"),
        (
            "level = \"first\"\nfrom",
            "level = \"frist\"\nfrom",
            "did you mean `first`",
        ),
        (
            "supports = [\"c1\"]",
            "supports = [\"c2\"]",
            "unknown supports reference 'c2', did you mean `c1`",
        ),
        (
            "at = [0, 0]\nthickness",
            "thickness",
            "pad footings need a plan centre",
        ),
        (
            "id = \"b1\"",
            "id = \"c1\"",
            "duplicate structural member 'c1'",
        ),
        ("name = \"1\"", "name = \"A\"", "duplicate grid axis"),
        (
            "thickness = 0.5",
            "thickness = 0.5\nbearing = 2",
            "did you mean",
        ),
    ] {
        assert!(ok.contains(before), "{before}");
        rejected(&ok.replacen(before, after, 1), message);
    }
    // auto conflicts with explicit members; structure needs a site.
    rejected(
        &format!("{ok}\n[structural]\nauto = true\n"),
        "conflicts with explicit",
    );
    rejected(
        &format!("{PLAN}\n[structural]\nauto = true\n"),
        "needs [site]",
    );
    rejected(
        &format!("{PLAN}{SITE}\n[structural]\nauto = true\nspan_limit = 0\n"),
        "span_limit must be positive",
    );
    rejected(
        &format!(
            "{PLAN}{SITE}\n[structural]\nauto = true\nlive = [{{use = \"bedroom\", kn_m2 = -1}}]\n"
        ),
        "live load must be zero or more",
    );
}

#[test]
fn site_street_edges_buildings_and_slabs_on_grade() {
    let world = format!(
        "{PLAN}{SITE}street_edges = [0]\n\n[[site.building]]\nid = \"main\"\nrole = \"principal\"\noutline = [[0, 0], [6, 0], [6, 5], [0, 5]]\n\n[[site.building]]\nid = \"majlis\"\nname = \"Majlis\"\nrole = \"accessory\"\nuse = \"majlis\"\noutline = [[7, 0], [9, 0], [9, 3], [7, 3]]\n\n[[slab]]\nid = 'sog'\nlevel = 'g'\noutline = [[0, 0], [6, 0], [6, 5], [0, 5]]\nthickness = 0.15\non_grade = true\n"
    );
    let scene = validate("house.toml", &world).unwrap();
    let b = scene.building().unwrap().unwrap();
    let site = b.site.as_ref().unwrap();
    assert_eq!(site.street_edges, [0]);
    let roles: Vec<_> = site
        .buildings
        .iter()
        .map(|g| (g.id.as_str(), g.role, g.building_use))
        .collect();
    use vastu_bim::{BuildingRole::*, BuildingUse::*};
    assert_eq!(
        roles,
        [("main", Principal, Dwelling), ("majlis", Accessory, Majlis)]
    );
    assert!(b.slabs.iter().find(|s| s.id == "sog").unwrap().on_grade);
    // Serialized worlds keep the new keys.
    let again = validate("w.toml", &toml::to_string(&scene).unwrap()).unwrap();
    assert_eq!(again.building().unwrap().unwrap(), b);
    // A clockwise plot is reversed; its street edge keeps naming the same two corners.
    let cw = world.replace(
        "plot = [[-2, -2], [10, -2], [10, 9], [-2, 9]]",
        "plot = [[-2, -2], [-2, 9], [10, 9], [10, -2]]",
    );
    let b = validate("house.toml", &cw)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    let site = b.site.as_ref().unwrap();
    let (n, e) = (site.plot.len(), site.street_edges[0]);
    let edge = [site.plot[e], site.plot[(e + 1) % n]];
    assert!(
        edge.contains(&[-2., -2.]) && edge.contains(&[-2., 9.]),
        "{edge:?}"
    );
    for (before, after, message) in [
        ("street_edges = [0]", "street_edges = [4]", "not an edge"),
        ("id = \"majlis\"", "id = \"main\"", "duplicate ID"),
        (
            "outline = [[7, 0], [9, 0], [9, 3], [7, 3]]",
            "outline = [[7, 0], [9, 3], [9, 0], [7, 3]]",
            "invalid building outline",
        ),
        (
            "role = \"accessory\"",
            "role = \"annex\"",
            "unknown variant",
        ),
    ] {
        assert!(world.contains(before), "{before}");
        rejected(&world.replacen(before, after, 1), message);
    }
}
