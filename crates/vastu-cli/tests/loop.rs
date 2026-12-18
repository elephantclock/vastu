use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

const SMALL: &str = r#"
world.name="mini"
path=[{id="edge",points=[[-6,9],[6,9]]}]
structure=[
  {id="tower",kind="tower",position=[10,0,0],height=10,base_radius=2,top_radius=1,balconies=[8]},
  {id="kiosk",kind="kiosk",position=[-10,0,0],columns=6,radius=2,height=3,dome="onion",dome_height=2,finial="gold"},
  {id="hall",kind="octagon_hall",half_width=5,chamfer=2,z0=0,height=6,pishtaq={faces="south",width=5,height=7,projection=0.5},openings=[{id="iwan",kind="pointed_arch",face="south",width=2,z0=0.5,spring=3,depth=[-1,2]}]},
  {id="walls",kind="wall",path="edge",height=3,thickness=1,crenellation={merlon_width=1,gap=1,height=1}},
  {id="stairs",kind="stairs",width=2,rise=0.25,run=0.5,count=2,position=[0,-6.5,0]},
  {id="gate",kind="box",size=[5,1,5],position=[0,-10,0],openings=[{kind="round_arch",face="south",width=2,z0=-0.2,spring=2,depth=[-1,2]}]},
]
camera=[{id="front",position=[0,-35,10],target=[0,0,3]}]
[checks]
budget={triangles=100000}
bounds={hall={top=7,tol=0.01}}
assert=["size_z(walls) == 4"]
[[assert]]
expr="size_z(kiosk) == 5.4"
tolerance=0.001
message="Check the finial."
"#;

struct World(PathBuf);

impl World {
    fn new(name: &str, source: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("vastu-loop-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("world.toml"), source).unwrap();
        Self(dir)
    }

    fn invoke(&self, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        let doc: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        assert_eq!(doc["command"], args[0]);
        assert_eq!(doc["schema_version"], 1);
        assert_eq!(doc["ok"], out.status.success());
        (out.status.code().unwrap(), doc)
    }

    fn run(&self, args: &[&str], expected: i32) -> Value {
        let (status, doc) = self.invoke(args);
        assert_eq!(status, expected, "{doc}");
        doc
    }
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn architecture_loop() {
    let w = World::new("commands", SMALL);
    let cold = w.run(&["build", "--jobs", "1"], 0);
    assert_eq!(cold["totals"]["cached"], 0);
    let events = fs::read_to_string(w.0.join(".vastu/out/events.jsonl")).unwrap();
    assert_eq!(events.matches("cut_applied").count(), 2);
    let warm = w.run(&["build", "--jobs", "8"], 0);
    assert_eq!(warm["totals"]["cached"], warm["totals"]["nodes"]);
    assert_eq!(cold["output_hash"], warm["output_hash"]);
    assert_eq!(w.run(&["check"], 0)["summary"]["passed"], 5);
    fs::write(
        w.0.join("more.txt"),
        "# Additional checks\nsize_z(stairs) == 0.5\ntop(tower) < 9",
    )
    .unwrap();
    let failed = w.run(
        &[
            "check",
            "--assert",
            "more.txt",
            "--assert",
            "watertight(gate)",
        ],
        4,
    );
    assert_eq!(failed["summary"]["failed"], 1);
    let failure = failed["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["pass"] == false)
        .unwrap();
    assert_eq!(failure["source"], "more.txt:3:1");
    assert_eq!(failure["code"], "E-ASSERT-001");
    assert!(failure["fix"]["explain"].is_string());
    w.run(&["check", "--assert", "top()"], 2);
    w.run(&["check", "--assert", "triangles() <= 2"], 4);
    let m = w.run(&["measure", "hall"], 0);
    assert_eq!(m["height_m"], 7.);
    assert_eq!(m["footprint_m"], serde_json::json!([10., 10.5]));
    assert_eq!(
        w.run(&["measure", "[0,0,0]", "3,4,12"], 0)["distance_m"],
        13.
    );
    assert_eq!(
        w.run(&["measure", "tower", "kiosk"], 0)["distance_xy_m"],
        20.
    );
    w.run(&["measure", "missing"], 2);
    let glb = w.run(&["export", "--out", "mini.glb"], 0);
    assert_eq!(glb["totals"]["built"], 0);
    assert!(fs::read(w.0.join("mini.glb")).unwrap().starts_with(b"glTF"));
    fs::write(w.0.join("world.toml"), SMALL.replace("5.4", "6.4")).unwrap();
    let bad = w.run(&["check"], 4);
    let failed = &bad["checks"][3];
    assert!(
        failed["message"]
            .as_str()
            .unwrap()
            .contains("Check the finial.")
    );
    let line = SMALL.lines().position(|l| l.starts_with("expr=")).unwrap() + 1;
    assert_eq!(failed["source"], format!("world.toml:{line}:6"));
    fs::write(
        w.0.join("world.toml"),
        SMALL.replace("columns=6", "columns=2"),
    )
    .unwrap();
    w.run(&["check"], 3);
}

#[test]
fn measure_reports_array_placements_openings_and_check_coverage() {
    let caravanserai = World::new(
        "caravanserai-measure",
        include_str!("../../../examples/mestri/caravanserai/world.toml"),
    );
    let partitions = caravanserai.run(&["measure", "north_divisions"], 0);
    assert_eq!(partitions["placements"].as_array().unwrap().len(), 6);
    let enclosure = caravanserai.run(&["measure", "compound_wall"], 0);
    let combined = &enclosure["combined"];
    for placement in partitions["placements"].as_array().unwrap() {
        let bounds = &placement["bounds"];
        for axis in 0..3 {
            assert!(
                bounds["min"][axis].as_f64().unwrap() >= combined["min"][axis].as_f64().unwrap()
            );
            assert!(
                bounds["max"][axis].as_f64().unwrap() <= combined["max"][axis].as_f64().unwrap()
            );
        }
    }
    assert!(partitions["placements"][0]["id"].is_string());

    let gate = World::new(
        "lahori-gate-measure",
        include_str!("../../../examples/mestri/lahori-gate/world.toml"),
    );
    let passage = gate.run(&["measure", "passage"], 0);
    assert!((passage["clear_width"].as_f64().unwrap() - 7.0).abs() < 1e-9);
    assert!(passage["clear_height"].as_f64().unwrap() > 0.0);
    assert_eq!(passage["host"], "gatehouse");

    let check = gate.run(&["check"], 0);
    let watertight = check["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "watertight.parts")
        .unwrap();
    assert!(watertight["coverage"]["covered"].as_array().unwrap().len() > 1);
    let excluded = watertight["coverage"]["excluded"].as_array().unwrap();
    assert!(
        excluded
            .iter()
            .any(|entry| { entry["id"] == "avenue_trees" && entry["reason"].is_string() })
    );
}

#[test]
fn preview_or_explicit_no_adapter() {
    let w = World::new("preview", SMALL);
    w.run(&["preview", "--size", "0x5"], 2);
    w.run(&["preview", "--camera", "missing"], 2);
    let (status, doc) = w.invoke(&["preview", "--all", "--size", "160x90", "--out", "images"]);
    assert!(w.0.join(".vastu/library/generated").is_dir());
    assert_eq!(w.run(&["build"], 0)["totals"]["built"], 0);
    if doc["diagnostics"][0]["code"] == "E-GPU-001" {
        assert_eq!(status, 4);
        assert!(!w.0.join("images/front.png").exists());
        eprintln!(
            "Skipping GPU pixel checks: {}",
            doc["diagnostics"][0]["message"]
        );
        return;
    }
    assert_eq!(status, 0, "{doc}");
    let image = &doc["images"][0];
    assert!(image["draw_calls"].as_u64().unwrap() > 0);
    assert!(image["triangles"].as_u64().unwrap() > 0);
    assert!(image["gpu_adapter"].is_string() && image["millis"].is_number());
    let png = image::open(w.0.join(image["path"].as_str().unwrap()))
        .unwrap()
        .into_rgb8();
    assert_eq!(png.dimensions(), (160, 90));
    assert!(png.as_raw().iter().any(|v| *v != 0));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "Two independent full-detail CSG builds take over 20 seconds in debug"
)]
fn taj_acceptance() {
    let mut hash = None;
    for jobs in ["1", "8"] {
        let w = World::new(jobs, include_str!("../../../examples/taj/world.toml"));
        fs::write(
            w.0.join("garden.toml"),
            include_str!("../../../examples/taj/garden.toml"),
        )
        .unwrap();
        let cold = w.run(&["build", "--jobs", jobs], 0);
        assert_eq!(cold["totals"]["cached"], 0);
        assert!(cold["diagnostics"].is_null(), "{cold}");
        assert_eq!(
            hash.get_or_insert(cold["output_hash"].clone()),
            &cold["output_hash"]
        );
        let check = w.run(&["check"], 0);
        assert_eq!(check["summary"]["passed"], 17);
        assert_eq!(check["summary"]["failed"], 0);
        let warm = w.run(&["build", "--jobs", jobs], 0);
        assert_eq!(warm["totals"]["built"], 0);
        assert_eq!(cold["output_hash"], warm["output_hash"]);
    }
}

#[test]
fn included_assertions_and_resource_failures_are_actionable() {
    let w = World::new(
        "included",
        "include=['tests.toml']\nworld.name='limits'\nstructure=[{id='box',kind='box',size=[2,2,2]}]\n[checks.budget]\ntextures_mb=0.01\nshare_mb=60",
    );
    fs::write(
        w.0.join("tests.toml"),
        "[[assert]]\nexpression='top(box) == 4'\ntol=0.1",
    )
    .unwrap();
    let doc = w.run(&["check"], 4);
    assert_eq!(doc["summary"]["failed"], 3);
    assert_eq!(doc["checks"][0]["code"], "E-BUDGET-003");
    assert_eq!(doc["checks"][1]["code"], "E-BUDGET-005");
    assert!(
        doc["checks"][1]["message"]
            .as_str()
            .unwrap()
            .contains("unavailable")
    );
    assert_eq!(doc["checks"][2]["source"], "tests.toml:2:12");
    fs::write(w.0.join("tests.toml"), "[[assert]]\nexpr='top('").unwrap();
    let invalid = w.run(&["check"], 2);
    assert_eq!(invalid["diagnostics"][0]["code"], "E-ASSERT-003");
    assert_eq!(invalid["diagnostics"][0]["source"]["file"], "tests.toml");
}
