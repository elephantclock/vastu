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
        assert_eq!(source.file, nested.to_str().unwrap(), "{ds:?}");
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

#[test]
fn published_schema_documents_format() {
    let schema = schema();
    let props = &schema.as_value()["properties"];
    assert_eq!(props["format"]["minimum"], 1);
    assert!(props.get("format").is_some());
}
