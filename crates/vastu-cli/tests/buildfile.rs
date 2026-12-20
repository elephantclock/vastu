//! The build file name (`build.toml`, old name `world.toml`, `--file`) and the project and
//! revision data that reaches drawings, schedules and IFC.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

const SMALL: &str =
    "format = 1\n[world]\nname='garden'\n[[structure]]\nid='base'\nkind='box'\nsize=[3,4,5]\n";

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vastu-buildfile-{tag}-{}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn vastu(dir: &Path, args: &[&str]) -> (i32, Value, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_vastu"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let doc = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
    (
        o.status.code().unwrap(),
        doc,
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn codes(doc: &Value) -> Vec<&str> {
    doc["diagnostics"]
        .as_array()
        .map(|a| a.iter().map(|d| d["code"].as_str().unwrap()).collect())
        .unwrap_or_default()
}

#[test]
fn build_toml_alone_is_used_without_warnings() {
    let dir = temp("new");
    fs::write(dir.join("build.toml"), SMALL).unwrap();
    let (status, doc, err) = vastu(&dir, &["validate"]);
    assert_eq!((status, doc["ok"].as_bool()), (0, Some(true)), "{doc}");
    assert!(codes(&doc).is_empty());
    assert!(err.is_empty(), "{err}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn old_name_alone_works_with_w_file_001() {
    let dir = temp("old");
    fs::write(dir.join("world.toml"), SMALL).unwrap();
    for verb in ["validate", "build", "check"] {
        let (status, doc, err) = vastu(&dir, &[verb]);
        assert_eq!(status, 0, "{verb}: {doc}");
        assert_eq!(codes(&doc), ["W-FILE-001"], "{verb}");
        assert_eq!(doc["diagnostics"][0]["severity"], "warning");
        assert!(
            err.contains("W-FILE-001") && err.contains("build.toml"),
            "{err}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn both_files_use_build_toml_with_w_file_002() {
    let dir = temp("both");
    fs::write(dir.join("build.toml"), SMALL).unwrap();
    fs::write(dir.join("world.toml"), "this is not toml [").unwrap();
    let (status, doc, err) = vastu(&dir, &["validate"]);
    assert_eq!(status, 0, "{doc}");
    assert_eq!(codes(&doc), ["W-FILE-002"]);
    assert!(err.contains("W-FILE-002"), "{err}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn neither_file_is_a_coded_error_with_a_fix_hint() {
    let dir = temp("none");
    for verb in ["validate", "build", "drawings", "boq", "worker"] {
        let (status, doc, _) = vastu(&dir, &[verb]);
        assert_eq!(status, 4, "{verb}: {doc}");
        assert_eq!(doc["command"], verb);
        assert_eq!(codes(&doc), ["E-ENV-003"], "{verb}");
        assert!(
            doc["diagnostics"][0]["fix"]["explain"]
                .as_str()
                .unwrap()
                .contains("--file")
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_flag_and_hidden_world_alias_select_the_file() {
    let dir = temp("flag");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/other.toml"), SMALL).unwrap();
    // A world.toml in the directory must not be touched when a file is named.
    fs::write(dir.join("world.toml"), "broken [").unwrap();
    for flag in ["--file", "-f", "--world"] {
        let (status, doc, err) = vastu(&dir, &["validate", flag, "sub/other.toml"]);
        assert_eq!(status, 0, "{flag}: {doc}");
        assert_eq!(doc["world"], "garden");
        assert!(codes(&doc).is_empty(), "{flag}");
        assert!(err.is_empty(), "{flag}: {err}");
    }
    let (_, help, _) = vastu(&dir, &["help", "build"]);
    let text = help["help"].as_str().unwrap();
    assert!(
        text.contains("--file") && !text.contains("--world"),
        "{text}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn format_numbers() {
    let dir = temp("format");
    let with = |format: &str| format!("{format}\n[world]\nname='g'\n");
    for (head, ok) in [
        ("", true),
        ("format = 1", true),
        ("format = 2", false),
        ("format = 0", false),
        ("format = -3", false),
        ("format = 'one'", false),
        ("format = 1.5", false),
    ] {
        fs::write(dir.join("build.toml"), with(head)).unwrap();
        let (status, doc, _) = vastu(&dir, &["validate"]);
        assert_eq!(doc["ok"].as_bool(), Some(ok), "{head}: {doc}");
        if !ok {
            assert_eq!(status, 2, "{head}");
            assert_eq!(codes(&doc), ["E-SCHEMA-017"], "{head}");
        }
    }
    fs::write(dir.join("build.toml"), with("format = 2")).unwrap();
    let (_, doc, _) = vastu(&dir, &["validate"]);
    let d = &doc["diagnostics"][0];
    assert_eq!(
        d["message"],
        "this file needs format 2; this Vastu reads format 1. Update Vastu."
    );
    assert_eq!(d["source"]["line"], 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vastu_new_writes_build_toml_with_format() {
    let dir = temp("new-template");
    let (status, doc, _) = vastu(&dir, &["new", "minaret", "--dir", "m"]);
    assert_eq!(status, 0, "{doc}");
    assert!(!dir.join("m/world.toml").exists());
    let text = fs::read_to_string(dir.join("m/build.toml")).unwrap();
    assert!(text.starts_with("format = 1\n"), "{text}");
    let (status, doc, err) = vastu(&dir.join("m"), &["validate"]);
    assert_eq!(status, 0, "{doc}");
    assert!(err.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

fn villa() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa")
}

#[test]
fn revision_reaches_title_block_boq_worker_and_ifc() {
    let tag = std::process::id();
    let (draw, boq, work) = (
        format!(".vastu/rev-test-draw-{tag}"),
        format!(".vastu/rev-test-boq-{tag}"),
        format!(".vastu/rev-test-worker-{tag}"),
    );
    let ifc = format!(".vastu/rev-test-{tag}.ifc");
    let dir = villa();

    let (status, doc, _) = vastu(
        &dir,
        &[
            "drawings", "--format", "svg", "--sheet", "A-101", "--out", &draw,
        ],
    );
    assert_eq!(status, 0, "{doc}");
    assert_eq!(doc["date"], "2026-12-20");
    let svg = fs::read_to_string(dir.join(&draw).join("A-101.svg")).unwrap();
    for needle in [
        "Rev B",
        "For review",
        "2026-12-20",
        "2026-12-19",
        "First issue",
        "Structure added",
        "Revisions",
    ] {
        assert!(svg.contains(needle), "title block lacks {needle:?}");
    }
    // --date overrides the file date, not the revision.
    let (_, doc, _) = vastu(
        &dir,
        &[
            "drawings",
            "--format",
            "svg",
            "--sheet",
            "A-101",
            "--out",
            &draw,
            "--date",
            "2027-03-04",
        ],
    );
    assert_eq!(doc["date"], "2027-03-04");
    let svg = fs::read_to_string(dir.join(&draw).join("A-101.svg")).unwrap();
    assert!(svg.contains("2027-03-04") && svg.contains("Rev B"));

    let (status, doc, _) = vastu(&dir, &["boq", "--out", &boq]);
    assert_eq!(status, 0, "{doc}");
    let csv = fs::read_dir(dir.join(&boq))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "csv"))
        .unwrap();
    let csv = fs::read_to_string(csv).unwrap();
    assert!(csv.starts_with("ref,section,description"));
    for needle in [
        "PROJECT,,Project: Dar Al Yasmin",
        "Revision: B",
        "Status: For review",
        "Date: 2026-12-20",
        "Issue A: 2026-12-19: First issue",
        "Issue B: 2026-12-20: Structure added",
    ] {
        assert!(csv.contains(needle), "BOQ csv lacks {needle:?}");
    }

    let (status, doc, _) = vastu(&dir, &["worker", "--format", "csv", "--out", &work]);
    assert_eq!(status, 0, "{doc}");
    let bbs = fs::read_to_string(dir.join(&work).join("bbs.csv")).unwrap();
    for needle in [
        "PROJECT,Project: Dar Al Yasmin",
        "PROJECT,Revision: B",
        "PROJECT,Status: For review",
        "PROJECT,Date: 2026-12-20",
    ] {
        assert!(bbs.contains(needle), "worker csv lacks {needle:?}");
    }

    let (status, doc, _) = vastu(&dir, &["export", "--format", "ifc", "--out", &ifc]);
    assert_eq!(status, 0, "{doc}");
    let text = fs::read_to_string(dir.join(&ifc)).unwrap();
    let header = &text[..text.find("DATA;").unwrap()];
    assert!(
        header.contains("Revision B, for-review, 2026-12-20"),
        "{header}"
    );
    assert!(header.contains("'2026-12-20T00:00:00'"), "{header}");
    let project = text.lines().find(|l| l.contains("IFCPROJECT(")).unwrap();
    assert!(
        project.contains("'Dar Al Yasmin'")
            && project.contains("Revision B, for-review, 2026-12-20"),
        "{project}"
    );

    for p in [draw, boq, work, ifc] {
        let p = dir.join(p);
        fs::remove_dir_all(&p)
            .or_else(|_| fs::remove_file(&p))
            .unwrap();
    }
}

#[test]
fn defaults_without_a_project_block() {
    let dir = temp("defaults");
    let world = "format = 1\n[world]\nname='plain'\n";
    fs::write(dir.join("build.toml"), world).unwrap();
    let (_, doc, _) = vastu(&dir, &["validate"]);
    assert_eq!(doc["world"], "plain");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_build_toml_in_the_repo_starts_with_format_1() {
    fn walk(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() && name != ".vastu" && name != "target" {
                walk(&path, found);
            } else if name == "build.toml" {
                found.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = vec![];
    for sub in ["examples", "templates", "crates"] {
        walk(&root.join(sub), &mut found);
    }
    assert!(found.len() >= 11, "{found:?}");
    for path in found {
        let text = fs::read_to_string(&path).unwrap();
        let first = text
            .lines()
            .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .unwrap();
        assert_eq!(first, "format = 1", "{}", path.display());
        assert!(
            !path.with_file_name("world.toml").exists(),
            "{}",
            path.display()
        );
    }
}
