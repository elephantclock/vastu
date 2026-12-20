use serde_json::Value;
use std::process::Command;

fn run(args: &[&str], status: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_vastu"))
        .current_dir("../vastu-schema/tests/fixtures")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(status), "{out:?}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["command"], args[0]);
    assert_eq!(doc["ok"], status == 0);
    doc
}

#[test]
fn commands() {
    assert!(run(&["doctor", "--json"], 0)["cpu_threads"].is_number());
    assert!(run(&["schema"], 0)["schema"]["properties"]["world"].is_object());
    assert_eq!(run(&["explain", "W-BOOL-001"], 0)["code"], "W-BOOL-001");
    assert!(run(&["explain", "bad"], 2)["diagnostics"].is_array());
    let world = |name, status| run(&["validate", "--world", name], status);
    assert_eq!(world("taj.toml", 0)["world"], "taj");
    assert_eq!(world("typo.toml", 2)["diagnostics"][0]["source"]["line"], 5);
    assert_eq!(
        world("absent.toml", 4)["diagnostics"][0]["code"],
        "E-ENV-001"
    );
}

#[test]
fn default_path_and_malformed_arguments() {
    let d = &run(&["validate"], 4)["diagnostics"][0];
    assert_eq!(d["code"], "E-ENV-003");
    assert_eq!(d["source"]["file"], "build.toml");
    let out = Command::new(env!("CARGO_BIN_EXE_vastu"))
        .args(["--json", "explain"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["diagnostics"][0]["code"], "E-SCHEMA-016");
}

#[test]
fn build_and_export_use_the_world_root_and_json_contract() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("vastu-cli-build-{}", std::process::id()));
    fs::create_dir_all(dir.join("garden")).unwrap();
    let world = dir.join("garden/build.toml");
    let source = "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]";
    fs::write(&world, source).unwrap();
    let invoke = |verb: &str, args: &[&str], status: i32| {
        let out = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(&dir)
            .args([verb, "--world", "garden/build.toml"])
            .args(args)
            .output()
            .unwrap();
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(status), "{doc}");
        assert_eq!(doc["schema_version"], 1);
        assert_eq!(doc["command"], verb);
        assert_eq!(doc["ok"], status == 0);
        doc
    };
    let cold = invoke("build", &["--jobs", "1", "--profile"], 0);
    assert_eq!(cold["totals"]["cached"], 0);
    assert!(cold["timing_ms"]["nodes"]["base"].is_number());
    let warm = invoke("build", &["--jobs", "8"], 0);
    assert!(warm["timing_ms"].get("nodes").is_none());
    assert_eq!(warm["totals"]["built"], 0);
    assert_eq!(cold["output_hash"], warm["output_hash"]);
    let exported = invoke(
        "export",
        &["--format", "glb", "--out", "deliver/garden.glb"],
        0,
    );
    assert_eq!(exported["totals"]["built"], 0);
    let path = dir.join(exported["path"].as_str().unwrap());
    assert_eq!(path, dir.join("garden/deliver/garden.glb"));
    let bytes = fs::read(path).unwrap();
    assert_eq!(exported["bytes"], bytes.len());
    assert_eq!(&bytes[..4], b"glTF");
    assert_eq!(invoke("export", &[], 0)["bytes"], bytes.len());
    assert_eq!(
        invoke("build", &["--only", "base"], 0)["totals"]["nodes"],
        2
    );
    invoke("build", &["--only", "absent"], 2);
    invoke("build", &["--jobs", "0"], 2);
    invoke("build", &["--jobs", "invalid"], 2);
    invoke("export", &["--format", "fbx"], 2);
    invoke("export", &["--out", "deliver"], 4);
    fs::write(&world, "world.unknown=5").unwrap();
    invoke("build", &[], 2);
    fs::write(&world, format!("include=['tower.toml']\n{source}")).unwrap();
    fs::write(
        dir.join("garden/tower.toml"),
        "[[structure]]\nid='minaret'\nkind='kiosk'\ncolumns=2\nradius=3\nheight=4\ndome='onion'\ndome_height=4",
    )
    .unwrap();
    let failed = invoke("export", &["--out", "broken.glb"], 3);
    assert!(!dir.join("garden/broken.glb").exists());
    let diagnostic = &failed["diagnostics"][0];
    assert_eq!(diagnostic["code"], "E-GEOM-101");
    assert_eq!(diagnostic["source"]["file"], "garden/tower.toml");
    assert_eq!(diagnostic["source"]["line"], 2);
    assert!(run(&["explain", "W-BOOL-000"], 0)["fix_hint"].is_string());
    assert!(run(&["explain", "E-BUILD-001"], 0)["fix_hint"].is_string());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn starter_templates_validate_build_check_and_protect_existing_files() {
    use std::fs;

    let root =
        std::env::temp_dir().join(format!("vastu-cli-template-tests-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    for template in [
        "courtyard-house",
        "hill-fort",
        "pavilion-garden",
        "river-village",
        "villa-starter",
        "minaret",
    ] {
        let directory = root.join(template);
        let created = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(&root)
            .args(["new", template, "--dir"])
            .arg(&directory)
            .output()
            .unwrap();
        assert!(
            created.status.success(),
            "{}",
            String::from_utf8_lossy(&created.stderr)
        );
        let created_doc: Value = serde_json::from_slice(&created.stdout).unwrap();
        assert_eq!(created_doc["files"].as_array().unwrap().len(), 2);

        for args in [
            vec!["validate"],
            vec!["build", "--jobs", "1"],
            vec!["check"],
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_vastu"))
                .current_dir(&directory)
                .args(&args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{template} {:?}: {}",
                args,
                String::from_utf8_lossy(&output.stdout)
            );
            let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(doc["ok"], true, "{template} {:?}: {doc}", args);
        }
    }

    let occupied = root.join("occupied");
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("keep.txt"), "keep").unwrap();
    let refused = Command::new(env!("CARGO_BIN_EXE_vastu"))
        .current_dir(&root)
        .args(["new", "minaret", "--dir"])
        .arg(&occupied)
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    let refused_doc: Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(refused_doc["diagnostics"][0]["code"], "E-CLI-001");
    assert!(
        refused_doc["diagnostics"][0]["fix"]["explain"]
            .as_str()
            .is_some_and(|hint| hint.contains("empty"))
    );
    assert_eq!(
        fs::read_to_string(occupied.join("keep.txt")).unwrap(),
        "keep"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn villa_starter_passes_strict_rules_and_has_no_service_errors() {
    use std::fs;

    let root = std::env::temp_dir().join(format!("vastu-cli-villa-starter-{}", std::process::id()));
    let directory = root.join("my-villa");
    fs::create_dir_all(&root).unwrap();
    let run_in = |dir: &std::path::Path, args: &[&str]| -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let created = run_in(&root, &["new", "villa-starter", "--dir", "my-villa"]);
    assert_eq!(created["template"], "villa-starter");
    let validated = run_in(&directory, &["validate"]);
    assert_eq!(validated["ok"], true);
    assert!(
        validated["diagnostics"]
            .as_array()
            .is_none_or(|diagnostics| diagnostics.is_empty()),
        "scaffolded names must agree: {validated}"
    );
    run_in(&directory, &["build", "--jobs", "1"]);
    let checked = run_in(&directory, &["check", "--strict-rules"]);
    assert_eq!(checked["ok"], true);
    assert_eq!(checked["rules"]["fail"], 0);
    assert!(checked["rules"]["pass"].as_u64().unwrap() > 300);
    let services: Value =
        serde_json::from_slice(&fs::read(directory.join(".vastu/out/services.json")).unwrap())
            .unwrap();
    let errors: Vec<_> = services["findings"]
        .as_array()
        .unwrap()
        .iter()
        .chain(services["fire"]["findings"].as_array().unwrap())
        .filter(|f| f["code"].as_str().is_some_and(|c| c.starts_with("E-")))
        .collect();
    assert!(errors.is_empty(), "service errors: {errors:?}");
    fs::remove_dir_all(root).unwrap();
}

mod drawings {
    use serde_json::Value;
    use std::{fs, path::Path, process::Command};

    fn villa() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa")
    }

    fn drawings(world: &Path, out: &str, extra: &[&str]) -> (i32, Value) {
        let o = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .args(["drawings", "--json", "--world"])
            .arg(world)
            .args(["--out", out])
            .args(extra)
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            serde_json::from_slice(&o.stdout).unwrap(),
        )
    }

    #[test]
    fn villa_sheet_set_is_complete_and_deterministic() {
        let world = villa().join("build.toml");
        let (a, b) = (".vastu/drawings-test-a", ".vastu/drawings-test-b");
        let (status, one) = drawings(&world, a, &[]);
        assert_eq!(status, 0, "{one}");
        let ids: Vec<_> = one["sheets"].as_array().unwrap().iter().collect();
        assert_eq!(ids.len(), 46, "{ids:?}");
        for id in [
            "A-100", "A-101", "A-102", "A-103", "A-104", "A-105", "A-106", "A-201", "A-202",
            "A-301", "A-304", "A-603", "P-601", "S-100", "S-101", "S-102", "S-103", "S-201",
            "S-301", "P-101", "P-201", "P-301", "E-101", "E-601", "E-606", "FA-101", "M-101",
            "M-103",
        ] {
            assert!(
                one["sheets"].as_array().unwrap().contains(&id.into()),
                "{id}"
            );
        }
        // 1 PDF + SVG and DXF for each of 46 sheets.
        assert_eq!(one["files"].as_array().unwrap().len(), 93);
        let dir = villa().join(a);
        let pdf = fs::read(dir.join("sheet-set.pdf")).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/Type /Page /Parent").count(), 46);
        // The villa's project date is 2026-12-20; passing it explicitly must change nothing.
        let (status, two) = drawings(&world, b, &["--date", "2026-12-20"]);
        assert_eq!(status, 0, "{two}");
        let other = villa().join(b);
        for name in fs::read_dir(&dir).unwrap() {
            let name = name.unwrap().file_name();
            assert_eq!(
                fs::read(dir.join(&name)).unwrap(),
                fs::read(other.join(&name)).unwrap(),
                "{name:?}"
            );
        }
        let (status, picked) = drawings(&world, b, &["--sheet", "A-201", "--format", "svg"]);
        assert_eq!(status, 0);
        assert_eq!(picked["sheets"], serde_json::json!(["A-201"]));
        let (status, bad) = drawings(&world, b, &["--sheet", "Z-9"]);
        assert_eq!(status, 2, "{bad}");
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn villa_worker_documents_are_deterministic() {
        let world = villa().join("build.toml");
        let run = |out: &str| {
            let o = Command::new(env!("CARGO_BIN_EXE_vastu"))
                .args(["worker", "--json", "--world"])
                .arg(&world)
                .args(["--out", out])
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(0), "{o:?}");
            serde_json::from_slice::<Value>(&o.stdout).unwrap()
        };
        let (a, b) = (".vastu/worker-test-a", ".vastu/worker-test-b");
        let one = run(a);
        run(b);
        // 8 CSV tables... 3 workbooks and 3 PDFs: 4 + 4 + 2 CSV files, 3 xlsx, 3 pdf (with
        // bbs-summary, pour-concrete, pour-checklists, pour-elements, 4 setting-out).
        // w23-svc-clash adds the sleeve schedule, first-fix checklist and inspection chambers
        // (3 CSV, 3 xlsx, 3 pdf).
        assert_eq!(one["files"].as_array().unwrap().len(), 25, "{one}");
        assert_eq!(one["pours"].as_array().unwrap().len(), 8);
        let (da, db) = (villa().join(a), villa().join(b));
        for name in fs::read_dir(&da).unwrap() {
            let name = name.unwrap().file_name();
            assert_eq!(
                fs::read(da.join(&name)).unwrap(),
                fs::read(db.join(&name)).unwrap(),
                "{name:?}"
            );
        }
        fs::remove_dir_all(da).unwrap();
        fs::remove_dir_all(db).unwrap();
    }

    #[test]
    fn worker_on_a_world_without_structure_is_a_coded_error() {
        let dir = std::env::temp_dir().join(format!("vastu-cli-worker-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let world = dir.join("build.toml");
        fs::write(
            &world,
            "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]",
        )
        .unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .args(["worker", "--json", "--world"])
            .arg(&world)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2));
        let doc: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(doc["diagnostics"][0]["code"], "E-WORKER-001");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn world_without_a_building_is_a_coded_error() {
        let dir = std::env::temp_dir().join(format!("vastu-cli-draw-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let world = dir.join("build.toml");
        fs::write(
            &world,
            "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]",
        )
        .unwrap();
        let (status, doc) = drawings(&world, "out", &[]);
        assert_eq!(status, 2, "{doc}");
        assert_eq!(doc["diagnostics"][0]["code"], "E-DRAW-004");
        fs::remove_dir_all(dir).unwrap();
    }

    fn vastu(args: &[&str]) -> (i32, Value) {
        let o = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .args(args)
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            serde_json::from_slice(&o.stdout).unwrap(),
        )
    }

    #[test]
    fn villa_check_passes_both_packs_and_strict_holds() {
        let world = villa().join("build.toml");
        let w = world.to_str().unwrap();
        // Every rule passes, so strict mode holds too: the annex, service block and
        // utility block are accessory buildings ([[site.building]]) under the AD accessory
        // rows, and the plot setbacks apply to the principal villa (docs/VILLA-SPEC.md 6.3).
        let (strict, doc) = vastu(&["check", "--json", "--strict-rules", "--world", w]);
        assert_eq!(strict, 0, "{doc}");
        let (status, doc) = vastu(&["check", "--json", "--world", w]);
        assert_eq!(status, 0, "{doc}");
        let r = &doc["rules"];
        assert_eq!(r["packs"], serde_json::json!(["generic", "uae-ad-villa"]));
        assert_eq!(r["fail"], 0, "{r}");
        assert!(r["pass"].as_u64().unwrap() > 300, "{r}");
        assert!(r["label"].as_str().unwrap().contains("no code compliance"));
        // Services: advisory network checks for every routed system. The only finding is the
        // electrical demand benchmark warning (W-ELE-009): heavy AC puts the villa over 80 W/m2.
        let s = &doc["services"];
        assert_eq!(
            s["label"],
            "Preliminary: requires MEP engineer design and stamp"
        );
        assert_eq!(s["advisory"], true);
        assert_eq!(s["systems"].as_array().unwrap().len(), 13);
        let codes: Vec<_> = s["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            // Coordination warnings (W-CLS: sleeves, clearances) are counted in the clash
            // tests; no E-CLS remains (w24-svc-coord).
            .filter(|c| !c.starts_with("W-CLS-"))
            .collect();
        assert_eq!(codes, ["W-ELE-009"], "{s}");
        assert!(
            s["findings_by_code"]
                .as_object()
                .unwrap()
                .contains_key("W-CLS-002"),
            "{s}"
        );
        assert!(
            s["disclaimer"]
                .as_str()
                .unwrap()
                .starts_with("Not for construction")
        );
    }

    #[test]
    fn failed_rules_are_advisory_and_strict_fails() {
        // A bathroom without fixtures fails the generic WC and basin checks.
        let dir = std::env::temp_dir().join(format!("vastu-cli-rules-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let world = dir.join("build.toml");
        fs::write(
            &world,
            r#"world.name = "Bath"
level = [{id="g", elevation=0, height=3}]
wall_type = [{id="ext", external=true, layers=[{material="render", thickness=0.2, function="finish"}]}]
wall = [{id="a", level="g", type="ext", path=[[0,0],[3,0],[3,2],[0,2]], closed=true}]
room = [{id="bath", name="Bath", level="g", use="bathroom", boundary=[[0,0],[3,0],[3,2],[0,2]], ceiling_height=2.6}]
"#,
        )
        .unwrap();
        let w = world.to_str().unwrap();
        let (status, doc) = vastu(&["check", "--json", "--world", w]);
        assert_eq!(status, 0, "{doc}");
        assert_eq!(doc["ok"], true);
        let r = &doc["rules"];
        assert!(r["fail"].as_u64().unwrap() > 0, "{r}");
        let f = &r["failures"][0];
        for k in ["rule", "element", "measured", "limit", "message"] {
            assert!(f.get(k).is_some(), "missing {k}");
        }
        let (status, doc) = vastu(&["check", "--json", "--strict-rules", "--world", w]);
        assert_ne!(status, 0, "{doc}");
        assert_eq!(doc["ok"], false);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn boq_writes_deterministic_files_and_errors_without_building() {
        let base = std::env::temp_dir().join(format!("vastu-cli-boq-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let world = villa().join("build.toml");
        let mut hashes = Vec::new();
        for run in ["a", "b"] {
            let out = base.join(run);
            let (status, doc) = vastu(&[
                "boq",
                "--json",
                "--world",
                world.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ]);
            assert_eq!(status, 0, "{doc}");
            assert_eq!(doc["files"].as_array().unwrap().len(), 2);
            let mut bytes = Vec::new();
            for f in doc["files"].as_array().unwrap() {
                bytes.push(fs::read(f["path"].as_str().unwrap()).unwrap());
            }
            assert!(bytes.iter().all(|b| !b.is_empty()));
            hashes.push(bytes);
        }
        assert_eq!(hashes[0], hashes[1]);
        let dir = base.join("garden");
        fs::create_dir_all(&dir).unwrap();
        let w = dir.join("build.toml");
        fs::write(
            &w,
            "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]",
        )
        .unwrap();
        let (status, doc) = vastu(&["boq", "--json", "--world", w.to_str().unwrap()]);
        assert_eq!(status, 2, "{doc}");
        assert_eq!(doc["diagnostics"][0]["code"], "E-BOQ-001");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn export_ifc_writes_deterministic_ifc4_and_errors_without_building() {
        let base = std::env::temp_dir().join(format!("vastu-cli-ifc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let world = villa().join("build.toml");
        let mut texts = Vec::new();
        for run in ["a", "b"] {
            let out = base.join(run).join("villa.ifc");
            let (status, doc) = vastu(&[
                "export",
                "--json",
                "--format",
                "ifc",
                "--world",
                world.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ]);
            assert_eq!(status, 0, "{doc}");
            assert_eq!(doc["schema"], "IFC4");
            let text = fs::read_to_string(&out).unwrap();
            assert!(text.starts_with("ISO-10303-21;"));
            assert!(text.contains("IFCBUILDINGSTOREY"));
            texts.push(text);
        }
        assert_eq!(texts[0], texts[1]);
        let dir = base.join("garden");
        fs::create_dir_all(&dir).unwrap();
        let w = dir.join("build.toml");
        fs::write(
            &w,
            "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]",
        )
        .unwrap();
        let (status, doc) = vastu(&[
            "export",
            "--json",
            "--format",
            "ifc",
            "--world",
            w.to_str().unwrap(),
        ]);
        assert_ne!(status, 0, "{doc}");
        assert_eq!(doc["diagnostics"][0]["code"], "E-IFC-001");
        fs::remove_dir_all(base).unwrap();
    }
}
