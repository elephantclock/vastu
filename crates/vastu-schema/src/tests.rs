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
