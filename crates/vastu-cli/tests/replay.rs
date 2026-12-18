use std::{fs, path::PathBuf, process::Command};

use serde_json::Value;

struct World(PathBuf);

impl World {
    fn new(case: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("vastu-cli-replay-{case}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("world.toml"),
            "
world.name = 'replay-cli'
world.seed = 10
[[structure]]
id = 'hall'
kind = 'box'
size = [2, 2, 3]
[[camera]]
id = 'front'
position = [4, -6, 3]
target = [0, 0, 1]
",
        )
        .unwrap();
        Self(path)
    }

    fn replay(&self, args: &[&str], status: i32) -> Value {
        let run = Command::new(env!("CARGO_BIN_EXE_vastu"))
            .current_dir(&self.0)
            .arg("replay")
            .args(args)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(run.status.code(), Some(status), "{report}");
        assert_eq!(report["schema_version"], 1);
        assert_eq!(report["command"], "replay");
        assert_eq!(report["ok"], status == 0);
        report
    }
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn replay_reports_offline_html_and_is_identical_on_a_cache_hit() {
    let world = World::new("html");
    let report = world.replay(
        &[
            "--out",
            "out/first.html",
            "--seconds",
            "12",
            "--camera",
            "front",
        ],
        0,
    );
    assert_eq!(report["seconds"], 12.);
    assert_eq!(report["output"]["format"], "html");
    assert_eq!(report["output"]["path"], "./out/first.html");
    let first = fs::read(world.0.join("out/first.html")).unwrap();
    assert_eq!(report["output"]["bytes"], first.len());
    assert!(world.0.join(".vastu/out/events.jsonl").is_file());

    world.replay(
        &[
            "--out",
            "out/again.html",
            "--seconds",
            "12",
            "--camera",
            "front",
        ],
        0,
    );
    assert_eq!(first, fs::read(world.0.join("out/again.html")).unwrap());
}

#[test]
fn replay_failures_have_diagnostics_and_keep_existing_outputs() {
    let world = World::new("failure");
    for flags in [
        vec!["--out", "replay.html", "--seconds", "9"],
        vec!["--out", "replay.html", "--camera", "absent"],
        vec!["--out", "replay.mp4"],
    ] {
        let report = world.replay(&flags, 2);
        assert_eq!(report["diagnostics"][0]["code"], "E-REPLAY-001");
        assert!(report["diagnostics"][0]["fix"]["explain"].is_string());
        assert!(report["diagnostics"][0]["source"]["file"].is_string());
    }
    world.replay(&[], 2);
    world.replay(&["--out", "a.html", "--frames", "b"], 2);
    world.replay(&["--frames", "frames", "--size", "0x720"], 2);

    fs::create_dir(world.0.join("keep")).unwrap();
    fs::write(world.0.join("keep/000000.png"), "keep").unwrap();
    let report = world.replay(&["--frames", "keep"], 4);
    assert_eq!(report["diagnostics"][0]["code"], "E-ENV-REPLAY-IO");
    assert_eq!(fs::read(world.0.join("keep/000000.png")).unwrap(), b"keep");

    let report = world.replay(&["--frames", "invalid-render", "--size", "99999x1"], 2);
    assert_eq!(report["diagnostics"][0]["code"], "E-RENDER-001");
    assert!(!world.0.join("invalid-render").exists());
    assert!(!fs::read_dir(&world.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
}

#[test]
fn frames_report_a_completed_sequence_or_an_unavailable_adapter() {
    let world = World::new("frames");
    let destination = world.0.join("frames");
    fs::create_dir(&destination).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_vastu"))
        .current_dir(&world.0)
        .args([
            "replay",
            "--frames",
            "frames",
            "--seconds",
            "10",
            "--fps",
            "1",
            "--size",
            "64x48",
        ])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["command"], "replay");
    if report["diagnostics"][0]["code"] == "E-GPU-001" {
        assert_eq!(output.status.code(), Some(4), "{report}");
        assert_eq!(report["ok"], false);
        assert_eq!(fs::read_dir(destination).unwrap().count(), 0);
        return;
    }
    assert!(output.status.success(), "{report}");
    assert_eq!(report["ok"], true);
    assert_eq!(report["output"]["format"], "png");
    assert_eq!(report["output"]["count"], 10);
    assert_eq!(report["output"]["fps"], 1);
    assert_eq!(report["output"]["width"], 64);
    assert_eq!(report["output"]["height"], 48);
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 10);
    assert!(destination.join("000000.png").is_file());
    assert!(destination.join("000009.png").is_file());
}
