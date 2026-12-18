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
    assert_eq!(d["source"]["file"], "world.toml");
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
    let world = dir.join("garden/world.toml");
    let source = "world.name='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]";
    fs::write(&world, source).unwrap();
    let invoke = |verb: &str, args: &[&str], status: i32| {
        let out = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(&dir)
            .args([verb, "--world", "garden/world.toml"])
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
