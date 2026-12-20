use super::*;

#[test]
fn taj_and_schema() {
    let scene = validate("taj.toml", include_str!("../tests/fixtures/taj.toml")).unwrap();
    assert_eq!(scene.structure.len(), 6);
    assert_eq!(schema().get("additionalProperties").unwrap(), false);
}

#[test]
fn diagnostics_pinpoint_offending_tokens() {
    for (file, expected) in [
        ("parse", &[(1, 1, 10)][..]),
        ("missing", &[(9, 2, 1)]),
        ("type", &[(10, 2, 14)]),
        (
            "values",
            &[
                (11, 2, 8),
                (5, 3, 13),
                (14, 3, 27),
                (11, 4, 59),
                (12, 5, 32),
                (15, 5, 52),
                (11, 6, 12),
                (13, 7, 26),
            ],
        ),
        ("typo", &[(2, 5, 1)]),
        ("units", &[(3, 1, 28)]),
        ("ranges", &[(4, 5, 9), (4, 6, 45), (4, 8, 7)]),
        ("duplicate", &[(6, 3, 18)]),
        ("references", &[(7, 2, 45), (8, 3, 47), (8, 4, 15)]),
    ] {
        let text = std::fs::read_to_string(format!("tests/fixtures/{file}.toml")).unwrap();
        let ValidationError::Invalid(ds) = validate(file, &text).unwrap_err();
        assert_eq!(ds.len(), expected.len(), "{ds:?}");
        for (d, &(code, line, col)) in ds.iter().zip(expected) {
            let s = d.source.as_ref().unwrap();
            assert!(!d.fix.as_ref().unwrap().explain.is_empty());
            assert_eq!(d.code, format!("E-SCHEMA-{code:03}"));
            assert_eq!((s.file.as_str(), s.line, s.col), (file, line, col));
            assert!(code != 2 || d.message.contains("did you mean `size`"));
        }
    }
}

#[test]
fn forward_references_and_inline_modifiers() {
    let input = r#"
world.name = "example"
look = {sun={azimuth=180, elevation=20}, exposure=0.9}
structure = [
  {kind="group", id="group", children=["bounds"], transform={rotation=45}},
  {kind="box", id="bounds", size=[1,2,3], array={count=4, angle=90},
   openings=[{kind="round_arch", face="angle(-22.5)", width=1, z0=0, spring=1, depth=[-1,1]}]}]
checks.bounds.bounds = {size_xy=[1,2], tol=0.01}
material = [{id="gold", base_color=[1,0.8,0.2], metallic=1}]
scatter = [{id="row", species="oak", area=[[0,0],[2,0],[2,1]], spacing=1, height=[1,2]}]
terrain = {size=[10,10], resolution=1, noise={amplitude=1,wavelength=4,octaves=3},
           rivers=[{path="stream",width=2,depth=1,bank=1,water_level=0}]}
path = [{id="stream", points=[[0,0],[1,2]]}]
"#;
    let scene = validate("example.toml", input).unwrap();
    assert_eq!(scene.world.units, "m");
    assert_eq!(scene.terrain.unwrap().rivers[0].path, "stream");
    let bad = input.replace("width=2", "widht=2");
    let ValidationError::Invalid(errors) = validate("bad.toml", &bad).unwrap_err();
    assert!(errors[0].message.contains("did you mean `width`"));
}

#[test]
fn dimensions_are_finite_and_strictly_positive() {
    for invalid in ["-1", "0", "-0.0", "inf", "-inf", "nan"] {
        let text = format!("world.name='w'\nterrain={{size=[1,{invalid}],resolution=1}}");
        assert!(validate("test", &text).is_err(), "{invalid}");
    }
}

#[test]
fn new_kinds_are_strict_and_documented() {
    let input = r#"
world.name = "kinds"
path = [{id="p", points=[[0,0],[1,2]]}]
structure = [
    {id="stairs",kind="stairs",width=1,rise=0.2,run=0.3,count=8},
    {id="hall",kind="octagon_hall",half_width=12,chamfer=3,z0=1,height=9,pishtaq={faces="cardinal",width=5,height=5,projection=1}},
    {id="wall",kind="wall",height=3,thickness=1,path="p",crenellation={merlon_width=1,gap=1,height=1}},
    {id="s",kind="sweep",profile=[[0,0],[0,1],[1,1]],points3=[[1,0,2],[3,0,2]],closed=false},
]
"#;
    let scene = validate("build.toml", input).unwrap();
    assert_eq!(
        scene
            .structure
            .iter()
            .map(Structure::kind)
            .collect::<Vec<_>>(),
        ["stairs", "octagon_hall", "wall", "sweep"]
    );
    for bad in [
        input.replace("rise=0.2", "rise=0"),
        input.replace("merlon_width", "merlon_widht"),
        input.replace("thickness=1", "thickness=1,points=[[0,0],[2,0]]"),
        input.replace("path=\"p\",", ""),
        input.replace("closed=false", "closed=false,path='p'"),
        input.replace("points3", "points"),
        input.replace("height=9", "height=9,extra=1"),
    ] {
        assert!(validate("bad", &bad).is_err());
    }
    let json = schema();
    let variants = json.as_value()["$defs"]["Structure"]["oneOf"]
        .as_array()
        .unwrap();
    for kind in ["stairs", "wall", "octagon_hall", "sweep", "use"] {
        assert!(
            variants
                .iter()
                .any(|v| v["properties"]["kind"]["const"] == kind)
        );
    }
    let body = &json.as_value()["$defs"]["Prefab"]["properties"]["structures"]["items"]["oneOf"][0];
    assert!(
        !body["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "id")
    );
    assert!(
        body["properties"]["size"]["items"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t == "string")
    );
}

#[test]
fn prefab_parameters_expressions_and_scoped_ids() {
    let text = r#"
world.name = "parts"
prefab = [{id="pair", params=["s","x"], structures=[
  {id="base",kind="box",size=["3.7*s","(x+2)/2","-(-s) + 2*3 - 1"],position=[1,0,0]},
  {kind="stairs",count="s * 4",width="1e1",rise=0.25,run=0.5},
]}]
structure = [
  {id="a",use="pair",s=2,x=4,rotation=90,position=[0,3,0],material="gold"},
  {id="b",use="pair",params={s=3,x=5}},
]
"#;
    let scene = validate("build.toml", text).unwrap();
    let Structure::Use(instance) = &scene.structure[0] else {
        panic!()
    };
    let children = scene.prefab[0].expand(instance).unwrap();
    assert_eq!(children[0].id(), "a_base");
    assert_eq!(children[1].id(), "a_1");
    assert_eq!(children[0].position().unwrap()[1], 4.);
    assert_eq!(children[0].rotation(), Some(90.));
    assert_eq!(children[0].material(), Some("gold"));
    assert!(children[0].openings().is_empty());
    assert!(!children[0].has_modifiers());
    assert!(matches!(
        children[0],
        Structure::Box {
            size: [7.4, 3., 7.],
            ..
        }
    ));
    assert!(matches!(
        children[1],
        Structure::Stairs {
            count: 8,
            width: 10.,
            ..
        }
    ));
    for expr in ["1/0", "1 2", "s +", "missing", "(s", "1e999", "s#"] {
        let scene = validate("build.toml", &text.replace("3.7*s", expr)).unwrap();
        let Structure::Use(i) = &scene.structure[0] else {
            panic!()
        };
        assert!(scene.prefab[0].expand(i).is_err(), "{expr}");
    }
    for bad in [
        text.replace("size=", "szie="),
        text.replace("pair\", params=[\"s\",\"x", "pair\", params=[\"s\",\"s"),
    ] {
        assert!(validate("build.toml", &bad).is_err());
    }
}

#[test]
fn includes_merge_before_validation_and_keep_file_coordinates() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("vastu-schema-includes-{}", std::process::id()));
    fs::create_dir_all(dir.join("parts")).unwrap();
    let file = dir.join("build.toml");
    let part = dir.join("parts/a.toml");
    let nested = dir.join("parts/b.toml");
    let text = "include=['parts/a.toml']\nworld.name='w'\npath=[{id='p',points=[[0,0],[1,1]]}]";
    fs::write(&file, text).unwrap();
    fs::write(&part, "include=['b.toml']\nworld.seed=42\nstructure=[{id='wall',kind='wall',path='p',height=2,thickness=1}]").unwrap();
    let good = "[[structure]]\nid='cube'\nkind='box'\nsize=[1,2,3]";
    fs::write(&nested, good).unwrap();
    let read = || validate(file.to_str().unwrap(), text);
    let scene = read().unwrap();
    assert_eq!(scene.structure.len(), 2);
    assert_eq!(scene.world.seed, 42);
    assert_eq!(scene.sources["wall"].line, 3);
    for (bad, line, col) in [
        (good.replace("size", "szie"), 4, 1),
        (good.replace("1,2", "1,-2"), 4, 9),
        ("include=['../build.toml']".into(), 1, 10),
    ] {
        fs::write(&nested, bad).unwrap();
        let ValidationError::Invalid(ds) = read().unwrap_err();
        let source = ds[0].source.as_ref().unwrap();
        let expected = nested
            .to_str()
            .unwrap()
            .replace(std::path::MAIN_SEPARATOR, "/");
        assert_eq!(source.file, expected, "{ds:?}");
        assert_eq!((source.line, source.col), (line, col), "{ds:?}");
        if line == 1 {
            assert!(ds[0].message.contains("cycle"));
        }
    }
    assert!(read().unwrap_err().to_string().contains("cycle"));
    let outside = dir.with_extension("toml");
    fs::write(&outside, "world.seed=1").unwrap();
    let escape = format!(
        "include=['../{}']\nworld.name='w'",
        outside.file_name().unwrap().to_string_lossy()
    );
    let result = validate(file.to_str().unwrap(), &escape);
    fs::remove_file(outside).unwrap();
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("inside the world directory")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn assertion_locations_and_tolerance() {
    let text = "world.name='w'\n[checks]\nassert=['top(a) == 0']\n[[assert]]\nexpr='top(b) == 1'\ntolerance=0.0\nmessage='Check height.'";
    let model = validate("build.toml", text).unwrap();
    assert_eq!(model.sources["assert:0"].line, 5);
    assert_eq!(model.sources["checks.assert:0"].line, 3);
    assert_eq!(model.assert[0].tolerance, Some(0.));
    let ValidationError::Invalid(ds) =
        validate("build.toml", &text.replace("0.0", "-0.1")).unwrap_err();
    assert_eq!(ds[0].source.as_ref().unwrap().line, 6);
    assert_eq!(ds[0].code, "E-SCHEMA-004");
}

#[test]
fn published_look_alternatives_match_validation() {
    fn accepts(rule: &serde_json::Value, keys: &[&str]) -> bool {
        rule.get("required")
            .and_then(serde_json::Value::as_array)
            .is_none_or(|required| required.iter().all(|k| keys.contains(&k.as_str().unwrap())))
            && rule.get("not").is_none_or(|sub| !accepts(sub, keys))
            && rule
                .get("allOf")
                .and_then(serde_json::Value::as_array)
                .is_none_or(|subs| subs.iter().all(|sub| accepts(sub, keys)))
            && rule
                .get("anyOf")
                .and_then(serde_json::Value::as_array)
                .is_none_or(|subs| subs.iter().any(|sub| accepts(sub, keys)))
            && rule
                .get("oneOf")
                .and_then(serde_json::Value::as_array)
                .is_none_or(|subs| subs.iter().filter(|sub| accepts(sub, keys)).count() == 1)
    }

    let published = schema();
    let look = &published.as_value()["$defs"]["Look"];
    let fields = [
        ("preset", "\"midday\""),
        ("sun", "{azimuth=15,elevation=30}"),
        ("sun_azimuth", "15"),
        ("sun_elevation", "30"),
        ("date", "\"2024-02-29\""),
        ("time", "\"14:00\""),
        ("azimuth", "15"),
        ("elevation", "30"),
    ];
    for bits in 0..256 {
        let chosen: Vec<_> = fields
            .iter()
            .enumerate()
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, &(key, value))| (key, value))
            .collect();
        let keys: Vec<_> = chosen.iter().map(|(key, _)| *key).collect();
        let values = chosen
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(",");
        let text = format!("world={{name='w', origin={{lat=0,lon=0}}}}\nlook={{{values}}}");
        assert_eq!(
            accepts(look, &keys),
            validate("build.toml", &text).is_ok(),
            "{text}"
        );
    }
}

#[test]
fn group_validation_reports_cycles_and_reused_children() {
    for structure in [
        r#"[{id="a",kind="group",children=["b"]},{id="b",kind="group",children=["a"]}]"#,
        r#"[{id="a",kind="group",children=["b","b"]},{id="b",kind="box",size=[1,1,1]}]"#,
        r#"[{id="a",kind="group",children=["b"],transform={scale=[1,0,1]}},{id="b",kind="box",size=[1,1,1]}]"#,
    ] {
        let error = validate(
            "build.toml",
            &format!("world.name='w'\nstructure={structure}"),
        )
        .unwrap_err();
        let ValidationError::Invalid(diagnostics) = error;
        assert_eq!(diagnostics[0].code, "E-SCHEMA-008");
        assert!(diagnostics[0].fix.is_some());
        assert!(diagnostics[0].source.is_some());
    }
}

fn errors(text: &str) -> Vec<vastu_core::Diagnostic> {
    let ValidationError::Invalid(d) = validate("build.toml", text).unwrap_err();
    d
}

#[test]
fn format_is_optional_and_only_one_is_readable() {
    assert!(validate("build.toml", "world.name='w'").is_ok());
    assert!(validate("build.toml", "format = 1\nworld.name='w'").is_ok());
    for (text, hint) in [
        (
            "format = 2",
            "this file needs format 2; this Vastu reads format 1. Update Vastu.",
        ),
        ("format = 99", "this file needs format 99;"),
        ("format = 0", "format 0 is not valid"),
        ("format = -1", "format -1 is not valid"),
        ("format = 'one'", "whole number"),
        ("format = 1.5", "whole number"),
    ] {
        let d = errors(&format!("{text}\nworld.name='w'"));
        assert_eq!(d.len(), 1, "{text}");
        assert_eq!(d[0].code, "E-SCHEMA-017", "{text}");
        assert!(d[0].message.contains(hint), "{text}: {}", d[0].message);
        assert!(d[0].fix.is_some() && d[0].source.as_ref().unwrap().line == 1);
    }
    // A newer file that also uses unknown tables still gets the format answer first.
    let d = errors("format = 2\nworld.name='w'\n[[future_table]]\nx = 1");
    assert_eq!(d[0].code, "E-SCHEMA-017");
}

const PROJECT: &str = "format = 1
[project]
name = 'Dar'
revision = 'B'
status = 'for-review'
date = '2026-12-20'
[[revision]]
id = 'A'
date = '2026-12-19'
note = 'First issue'
[[revision]]
id = 'B'
date = '2026-12-20'
note = 'Structure added'
";

#[test]
fn project_and_revisions_are_read() {
    let scene = validate("build.toml", PROJECT).unwrap();
    assert_eq!(scene.world.name, "Dar");
    let p = scene.project_info();
    assert_eq!(p.revision_id(), "B");
    assert_eq!(p.status, vastu_bim::ProjectStatus::ForReview);
    assert_eq!(p.date.as_deref(), Some("2026-12-20"));
    let notes: Vec<_> = p.revisions.iter().map(|r| r.note.as_str()).collect();
    assert_eq!(notes, ["First issue", "Structure added"]);
    assert!(scene.warnings().is_empty());
}

#[test]
fn project_defaults_are_deterministic() {
    let p = validate("build.toml", "world.name='w'")
        .unwrap()
        .project_info();
    assert_eq!(p, vastu_bim::Project::default());
    assert_eq!(p.revision_id(), "A");
    assert_eq!(p.status, vastu_bim::ProjectStatus::Preliminary);
    assert_eq!(p.date, None);
    // The date follows the current revision when only revisions are listed.
    let text = "world.name='w'\n[[revision]]\nid='A'\ndate='2026-01-02'\n[[revision]]\nid='B'\ndate='2026-03-04'\n";
    let p = validate("build.toml", text).unwrap().project_info();
    assert_eq!(
        (p.revision_id(), p.date.as_deref()),
        ("B", Some("2026-03-04"))
    );
    let text = format!("{text}[project]\nrevision='A'\n");
    let p = validate("build.toml", &text).unwrap().project_info();
    assert_eq!(
        (p.revision_id(), p.date.as_deref()),
        ("A", Some("2026-01-02"))
    );
}

#[test]
fn project_name_replaces_world_name_and_conflicts_warn() {
    let only_world = validate("build.toml", "world.name='w'").unwrap();
    assert_eq!(only_world.world.name, "w");
    let only_project = validate("build.toml", "[project]\nname='Villa'\n[world]\nseed=1").unwrap();
    assert_eq!(only_project.world.name, "Villa");
    assert!(only_project.warnings().is_empty());
    let same = validate("build.toml", "[project]\nname='V'\n[world]\nname='V'").unwrap();
    assert!(same.warnings().is_empty());
    let both = validate("build.toml", "[project]\nname='Villa'\n[world]\nname='old'").unwrap();
    assert_eq!(both.world.name, "Villa");
    let w = both.warnings();
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].code, "W-PROJECT-001");
    assert_eq!(w[0].source.as_ref().unwrap().line, 4);
    assert!(w[0].fix.is_some());
    // Neither name is an error.
    let d = errors("[world]\nseed=1");
    assert_eq!(d[0].code, "E-SCHEMA-009");
}

#[test]
fn project_validation_errors_have_codes_locations_and_hints() {
    let swap = |from: &str, to: &str| PROJECT.replacen(from, to, 1);
    let cases = [
        (swap("'for-review'", "'draft'"), "E-PROJECT-001", 5),
        (
            swap("'for-review'", "'for-construction'"),
            "E-PROJECT-002",
            5,
        ),
        (swap("'for-review'", "'construction'"), "E-PROJECT-002", 5),
        (swap("'for-review'", "'ifc'"), "E-PROJECT-002", 5),
        (
            swap("'for-review'", "'issued-for-construction'"),
            "E-PROJECT-002",
            5,
        ),
        (
            swap("date = '2026-12-20'\n[[", "date = '20/12/2026'\n[["),
            "E-PROJECT-003",
            6,
        ),
        (swap("'2026-12-19'", "'2026-02-30'"), "E-PROJECT-003", 9),
        (swap("'2026-12-19'", "'2026-1-9'"), "E-PROJECT-003", 9),
        (swap("id = 'B'", "id = 'A'"), "E-PROJECT-004", 12),
        (swap("id = 'A'", "id = ''"), "E-PROJECT-004", 8),
        (swap("revision = 'B'", "revision = 'C'"), "E-PROJECT-005", 4),
    ];
    for (text, code, line) in cases {
        let d = errors(&text);
        let hit: Vec<_> = d.iter().filter(|d| d.code == code).collect();
        assert_eq!(hit.len(), 1, "{code}: {d:?}");
        assert_eq!(hit[0].source.as_ref().unwrap().line, line, "{code}");
        assert!(hit[0].fix.is_some(), "{code}");
    }
    let d = errors(&swap("'for-review'", "'for-construction'"));
    assert!(
        d[0].message.contains("licensed engineer"),
        "{}",
        d[0].message
    );
    // A project revision need not be listed when no revisions exist.
    assert!(validate("build.toml", "world.name='w'\n[project]\nrevision='Z'").is_ok());
    // The revision id may be any text, including upper case, without tripping the id rule.
    assert!(
        validate(
            "build.toml",
            "world.name='w'\n[[revision]]\nid='P01'\ndate='2026-01-01'"
        )
        .is_ok()
    );
}

#[test]
fn building_carries_the_project() {
    let text = format!("{PROJECT}[[level]]\nid='l0'\nelevation=0\nheight=3\n");
    let b = validate("build.toml", &text)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    assert_eq!(b.name, "Dar");
    assert_eq!(b.project.revision_id(), "B");
    assert_eq!(b.project.revisions.len(), 2);
    let lines = b.header_lines(None);
    assert_eq!(
        lines[..4],
        [
            "Project: Dar",
            "Revision: B",
            "Status: For review",
            "Date: 2026-12-20"
        ]
    );
}

#[test]
fn published_schema_documents_format_project_and_revision() {
    let schema = schema();
    let props = &schema.as_value()["properties"];
    assert_eq!(props["format"]["minimum"], 1);
    let defs = &schema.as_value()["$defs"];
    let keys = |name: &str| {
        let mut k: Vec<_> = defs[name]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    assert_eq!(keys("Project"), ["date", "name", "revision", "status"]);
    assert_eq!(keys("Revision"), ["date", "id", "note"]);
    assert_eq!(props["revision"]["type"], "array");
    // `[world].name` is no longer required: `[project].name` may carry the name.
    assert!(
        !defs["World"]["required"]
            .as_array()
            .is_some_and(|r| r.contains(&"name".into()))
    );
    // Serde accepts exactly what the schema lists.
    for field in ["format", "project", "revision"] {
        assert!(props.get(field).is_some(), "{field}");
    }
}

#[test]
fn services_contract_sources_terminals_and_roomless_devices() {
    let base = "world.name='w'\n[[level]]\nid='g'\nelevation=0\nheight=3\n[[level]]\nid='r'\nelevation=3\nheight=1\n\
        [[wall_type]]\nid='p'\nlayers=[{material='plaster',thickness=0.2,function='structure'}]\n\
        [[wall]]\nid='w'\nlevel='g'\ntype='p'\npath=[[0,0],[2,0],[2,2],[0,2]]\nclosed=true\n\
        [[room]]\nid='bath'\nlevel='g'\nname='Bath'\nuse='bathroom'\nboundary=[[0,0],[2,0],[2,2],[0,2]]\n\
        [[fixture]]\nid='fd'\nroom='bath'\nkind='floor_drain'\nposition=[1,1]\n\
        [[equipment]]\nid='wh1'\nlevel='g'\nroom='bath'\nkind={kind='water_heater',litres=80,kw=1.5}\nposition=[0.5,0.5,2]\n\
        [[equipment]]\nid='wh2'\nlevel='g'\nkind={kind='solar_water_heater',litres=300}\nposition=[1.5,1.5,0]\n\
        [[equipment]]\nid='ic'\nlevel='g'\nkind={kind='inspection_chamber',depth_m=0.9}\nposition=[3,3,0]\n\
        [[device]]\nid='iso'\nlevel='r'\nkind={kind='isolator',amps=20}\nposition=[1,1]\nheight=0.5\n\
        [[device]]\nid='hd'\nroom='bath'\nkind={kind='heat_detector'}\nposition=[1,1]\nheight=2.5\n\
        [[shaft]]\nid='sh'\noutline=[[0.2,0.2],[0.6,0.2],[0.6,0.5],[0.2,0.5]]\nfrom='g'\nto='r'\npurpose='plumbing'\n\
        [[system]]\nid='hw'\nkind='hot_water'\nsources=['wh1','wh2']\nroute='auto'\n\
        [[system]]\nid='cond'\nkind='condensate'\nsource='fd'\nterminals=['wh1']\nroute='auto'\n\
        [[sheet]]\nid='m1'\ntitle='SLD'\npaper='A3'\nscale=100\nview={kind='single_line'}\n\
        [[sheet]]\nid='m2'\ntitle='Riser'\npaper='A3'\nscale=100\nview={kind='riser',system='hw'}\n\
        [[sheet]]\nid='m3'\ntitle='Plan'\npaper='A3'\nscale=100\nview={kind='services_plan',level='g',disciplines=['hot_water']}\n";
    let b = validate("build.toml", base)
        .unwrap()
        .building()
        .unwrap()
        .unwrap();
    assert_eq!(b.shafts[0].purpose, vastu_bim::ShaftPurpose::Plumbing);
    let hw = &b.systems[0];
    assert!(hw.auto);
    assert_eq!(hw.sources().collect::<Vec<_>>(), ["wh1", "wh2"]);
    // Source nodes carry absolute positions: level elevation plus the item's height.
    assert_eq!(hw.nodes[0].position, [0.5, 0.5, 2.0]);
    // A fixture may feed a system; it sits on its room's floor.
    assert_eq!(b.systems[1].nodes[0].position, [1.0, 1.0, 0.0]);
    assert_eq!(b.systems[1].terminals, ["wh1"]);
    let iso = b.devices.iter().find(|d| d.id == "iso").unwrap();
    assert_eq!(
        (iso.room.as_deref(), b.device_level(iso)),
        (None, Some("r"))
    );
    assert_eq!(b.device_level(&b.devices[1]), Some("g"));
    assert!(matches!(
        b.sheets[0].view,
        vastu_bim::SheetView::SingleLine { board: None }
    ));
    // Old single `source` and explicit nodes still read; unknown terminals and roomless
    // devices without a level are rejected with fix hints.
    for (bad, needle) in [
        (
            base.replace("terminals=['wh1']", "terminals=['nope']"),
            "nope",
        ),
        (
            base.replace("id='iso'\nlevel='r'\n", "id='iso'\n"),
            "neither a room nor a level",
        ),
        (base.replace("system='hw'", "system='zz'"), "zz"),
        (
            base.replace("from='g'\nto='r'", "from='r'\nto='g'"),
            "below its start",
        ),
    ] {
        let e = errors(&bad);
        assert!(e[0].message.contains(needle) && e[0].fix.is_some(), "{e:?}");
    }
}
