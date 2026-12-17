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
