//! Plot, level, door, stair and structure selectors on the villa and on hand-built boxes.

use std::{fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_rules::model::{Context, Selector};
use vastu_schema::validate;

fn villa() -> vastu_bim::Building {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/world.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-rules-site-test-{}", std::process::id()));
    build(plan(&model, &dir), BuildOptions::default())
        .building
        .expect("villa building")
}

fn select(b: &vastu_bim::Building, sel: &str) -> Vec<vastu_rules::model::Element> {
    Context::new(b).select(&Selector::parse(sel).unwrap())
}

fn prop(b: &vastu_bim::Building, sel: &str, id: &str, name: &str) -> f64 {
    select(b, sel)
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{sel} has no {id}"))
        .props[name]
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not within {tol} of {b}");
}

#[test]
fn villa_plot_numbers() {
    let b = villa();
    near(prop(&b, "plot", "plot", "area"), 750.0, 1e-9);
    // Villa 20.1 x 14.1 plus annex, service block and utility block, on a 0.1 m grid.
    near(prop(&b, "plot", "plot", "coverage"), 0.5187, 0.005);
    // North: plinth edge at y = 20.05 against the plot line at 25 (the fence is not a building).
    near(prop(&b, "plot", "plot", "setback_north"), 4.95, 1e-6);
    // The annex, service block and utility block stand on the street, west and east lines.
    near(prop(&b, "plot", "plot", "setback_street"), 0.0, 1e-6);
    near(prop(&b, "plot", "plot", "setback_west"), 0.0, 1e-6);
    near(prop(&b, "plot", "plot", "setback_east"), 0.0, 1e-6);
    // Roof level 8.7 + stair head cover slab top 3.2 = 11.9 above ground level 0.
    near(prop(&b, "plot", "plot", "height"), 11.9, 1e-6);
    near(prop(&b, "roof", "roof", "structure_area"), 16.74, 1e-6);
    near(
        prop(&b, "roof", "roof", "structure_coverage"),
        16.74 / 269.89,
        1e-4,
    );
}

#[test]
fn moving_the_plot_line_changes_the_setback() {
    let mut b = villa();
    // Plot 0..26 wide: the east service block now stands 4 m from the east line.
    b.site.as_mut().unwrap().plot = vec![[0.0, 0.0], [34.0, 0.0], [34.0, 25.0], [0.0, 25.0]];
    near(prop(&b, "plot", "plot", "setback_east"), 4.0, 1e-6);
    near(prop(&b, "plot", "plot", "area"), 850.0, 1e-9);
}

#[test]
fn levels_doors_stairs() {
    let b = villa();
    // Window area over room area, per level.
    let r = prop(&b, "level", "ground", "window_floor_ratio");
    assert!((0.10..0.14).contains(&r), "{r}");
    let ids: Vec<String> = select(&b, "door:bedroom,master_bedroom")
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert!(ids.iter().any(|i| i == "d_bedroom_2"), "{ids:?}");
    assert!(!ids.iter().any(|i| i == "d_bath_2"), "{ids:?}");
    near(prop(&b, "stair", "main_stair", "flight_risers"), 12.0, 0.0);
    near(prop(&b, "stair", "roof_stair", "flight_risers"), 11.0, 0.0);
}

#[test]
fn structure_properties() {
    let b = villa();
    let st = b.structure.as_ref().unwrap();
    let c = &st.columns[0];
    let e = &select(&b, "column")[0];
    assert_eq!(e.id, c.id);
    near(e.props["height"], c.top - c.base, 1e-9);
    near(
        e.props["slenderness"],
        e.props["height"] / e.props["width"],
        1e-9,
    );
    let bm = &st.beams[0];
    near(
        prop(&b, "beam", &bm.id, "span_depth"),
        bm.span() / bm.h,
        1e-9,
    );
    near(prop(&b, "concrete", "foundation", "cover"), 0.075, 1e-12);
    near(prop(&b, "concrete", "slab", "cover"), 0.025, 1e-12);
    near(prop(&b, "load", "corridor", "live"), 4.8, 1e-12);
    for e in select(&b, "footing") {
        assert!(e.props["bearing_utilisation"] <= 1.0 + 1e-9, "{}", e.id);
    }
}

fn failed(b: &vastu_bim::Building) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let uae = vastu_rules::load_pack(&root.join("rules/uae-ad-villa.toml")).unwrap();
    vastu_rules::check_building(b, &[vastu_rules::generic_pack(), uae])
        .unwrap()
        .into_iter()
        .filter(|r| r.status == vastu_rules::Outcome::Fail)
        .map(|r| format!("{}:{}", r.rule, r.element))
        .collect()
}

#[test]
fn rules_catch_site_and_structure_faults() {
    let base = failed(&villa());
    assert_eq!(
        base,
        [
            "uae_ad.plot.setback_street:plot",
            "uae_ad.plot.setback_other:plot"
        ]
    );

    let mut b = villa();
    {
        let st = b.structure.as_mut().unwrap();
        st.loads.live.iter_mut().for_each(|l| {
            if vastu_rules::model::use_name(&l.room_use) == "corridor" {
                l.kn_m2 = 3.0;
            }
        });
        st.materials.concrete[0].cover_mm = 40.0;
        st.beams[0].h = 0.05;
        if let vastu_bim::Section::Rect { b: w, .. } = &mut st.columns[0].section {
            *w = 0.1;
        }
    }
    b.site.as_mut().unwrap().plot = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 21.0], [0.0, 21.0]];
    let f = failed(&b);
    for want in [
        "uae_ad.struct.live_corridor:corridor",
        "struct.beam.span_depth",
        "struct.column.size",
        "uae_ad.plot.setback_other:plot",
    ] {
        assert!(f.iter().any(|x| x.starts_with(want)), "{want} in {f:?}");
    }
    assert!(
        f.iter().any(|x| x.starts_with("uae_ad.struct.cover_")),
        "{f:?}"
    );
}
