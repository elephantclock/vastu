//! Shared machine-readable results and diagnostic vocabulary (DESIGN §§6, 10).
mod blake3;
use serde::Serialize;
use serde_json::Value;

/// Status returned to the calling process (DESIGN §6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    /// Successful command.
    Ok = 0,
    /// At least one check failed.
    ChecksFailed = 1,
    /// Malformed arguments or scene.
    InvalidInput = 2,
    /// World construction failed.
    BuildError = 3,
    /// Unavailable resource or I/O failure.
    Environment = 4,
    /// Compiler bug.
    Internal = 5,
}

/// Versioned JSON envelope. Payload fields share the top level with the header.
#[derive(Debug, Serialize)]
pub struct Report {
    schema_version: u32,
    /// CLI verb.
    pub command: String,
    /// Whether the command succeeded.
    pub ok: bool,
    /// Command-specific JSON object, excluding reserved envelope keys.
    #[serde(flatten)]
    pub payload: Value,
    /// Findings in source order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

impl Report {
    /// Wrap a command result, retaining successful status for warnings and notes.
    pub fn new(command: &str, payload: Value, diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            schema_version: 1,
            command: command.into(),
            ok: !diagnostics.iter().any(|d| d.severity == Severity::Error),
            payload,
            diagnostics,
        }
    }
}

/// Impact of a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Invalid input or unsuccessful operation.
    Error,
    /// Potential problem.
    Warning,
    /// Informational finding.
    Info,
}

/// One finding with optional scene and source context.
#[derive(Debug, Serialize)]
pub struct Diagnostic {
    /// Stable identifier accepted by `vastu explain`.
    pub code: &'static str,
    /// Impact on the result.
    pub severity: Severity,
    /// Affected scene node.
    pub node: Option<String>,
    /// Position of the offending token.
    pub source: Option<SourceLoc>,
    /// Message specific to this input.
    pub message: String,
    /// Suggested repair.
    pub fix: Option<Fix>,
}

/// Position in a UTF-8 input file.
#[derive(Debug, Serialize)]
pub struct SourceLoc {
    /// Input path or logical input name.
    pub file: String,
    /// One-based line number.
    pub line: usize,
    /// One-based Unicode character column.
    pub col: usize,
}

/// A proposed correction to the input.
#[derive(Debug, Serialize)]
pub struct Fix {
    /// Instructions for the author.
    pub explain: String,
    /// Safe automatic edits, or empty when a decision is needed.
    pub patch: Vec<JsonPatchOp>,
}

/// Operation on the parsed world (RFC 6902 §4). Paths are JSON Pointers.
#[derive(Debug, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum JsonPatchOp {
    /// Insert a value.
    Add {
        /// Insertion point.
        path: String,
        /// Value to insert.
        value: Value,
    },
    /// Delete an entry.
    Remove {
        /// Entry to delete.
        path: String,
    },
    /// Overwrite an entry.
    Replace {
        /// Entry to overwrite.
        path: String,
        /// Replacement value.
        value: Value,
    },
    /// Assert a precondition.
    Test {
        /// Entry to compare.
        path: String,
        /// Required value.
        value: Value,
    },
    /// Relocate an entry.
    Move {
        /// Destination pointer.
        path: String,
        /// Source pointer.
        from: String,
    },
    /// Duplicate an entry.
    Copy {
        /// Destination pointer.
        path: String,
        /// Source pointer.
        from: String,
    },
}

/// Registry entry returned by `vastu explain`.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Code {
    /// Stable identifier.
    pub code: &'static str,
    /// Short description.
    pub title: &'static str,
    /// Why this finding occurs.
    pub explanation: &'static str,
    /// Example of offending input or output.
    pub example: &'static str,
    /// Suggested remediation.
    pub fix_hint: &'static str,
}

impl Code {
    /// Locate an offending token using the original file contents before it.
    pub fn diagnostic(
        &self,
        file: &str,
        before: &str,
        node: Option<&str>,
        message: String,
    ) -> Diagnostic {
        let source = SourceLoc {
            file: file.into(),
            line: before.matches('\n').count() + 1,
            col: before.rsplit('\n').next().unwrap_or("").chars().count() + 1,
        };
        Diagnostic {
            code: self.code,
            severity: if self.code.starts_with("W-") {
                Severity::Warning
            } else {
                Severity::Error
            },
            node: node.map(str::to_owned),
            source: Some(source),
            message,
            fix: Some(Fix {
                explain: self.fix_hint.into(),
                patch: vec![],
            }),
        }
    }
}

macro_rules! codes {
    ($($name:ident: $code:literal, $title:literal, $why:literal, $example:literal, $fix:literal;)*) => {
        $(#[doc = $title]
        pub const $name: Code = Code { code: $code, title: $title, explanation: $why, example: $example, fix_hint: $fix };)*
        /// All supported diagnostics, in stable display order.
        pub static CODES: &[Code] = &[$($name),*];
    }
}
codes! {
    PARSE: "E-SCHEMA-001", "Invalid TOML", "The file could not be parsed.", "size = [1,", "Check TOML syntax and value types.";
    FIELD: "E-SCHEMA-002", "Unknown field", "The field is not defined here.", "widht = 2", "Use the spelling shown by vastu schema.";
    UNITS: "E-SCHEMA-003", "Unsupported units", "Lengths must be in metres.", "units = 'ft'", "Convert lengths to metres and set units to 'm'.";
    RANGE: "E-SCHEMA-004", "Invalid dimension", "A dimension is outside its valid range.", "max_radius = 0", "Use positive finite lengths and tolerances.";
    ID: "E-SCHEMA-005", "Invalid ID", "IDs must match [a-z0-9_]+.", "id = 'North Gate'", "Use lowercase ASCII letters, digits and underscores.";
    DUPLICATE: "E-SCHEMA-006", "Duplicate ID", "Nodes share one namespace.", "Two nodes named dome", "Rename the later node and its references.";
    PATH: "E-SCHEMA-007", "Unknown path", "A path reference cannot be resolved.", "along = ['missing']", "Declare the path or correct its ID.";
    STRUCTURE: "E-SCHEMA-008", "Unknown structure", "The named structure is absent.", "children = ['missing']", "Use an existing structure ID.";
    REQUIRED: "E-SCHEMA-009", "Missing field", "A required parameter is absent.", "A box without size", "Supply the field shown by vastu schema.";
    TYPE: "E-SCHEMA-010", "Invalid value", "A value has the wrong type or variant.", "kind = 'cube'", "Choose a value allowed by vastu schema.";
    CHOICE: "E-SCHEMA-011", "Conflicting options", "Exactly one alternative is required.", "Both along and area", "Supply one of the listed alternatives.";
    FACE: "E-SCHEMA-012", "Unknown face", "An opening needs a face selector.", "face = 'up'", "Use all, cardinal, a compass side or angle(degrees).";
    CAMERA: "E-SCHEMA-013", "Unknown camera", "An image check names a missing camera.", "cameras = ['missing']", "Declare the camera or correct its ID.";
    POINTS: "E-SCHEMA-014", "Too few points", "A path or polygon is incomplete.", "points = [[0,0]]", "Use two points for a line or three for a polygon.";
    FINITE: "E-SCHEMA-015", "Nonfinite number", "Scene numbers must be finite.", "z0 = nan", "Use a finite number.";
    USAGE: "E-SCHEMA-016", "Invalid argument", "The command or code is unknown.", "vastu explain X", "Check the code or run vastu --help.";
    GEOMETRY: "E-GEOM-001", "Degenerate outline", "The outline encloses no area.", "Three collinear points", "Use noncollinear points.";
    THIN: "W-GEOM-001", "Thin wall", "The wall may collapse during cutting.", "1 µm wall", "Increase wall thickness.";
    NO_CUT: "W-BOOL-001", "Cutter removes nothing", "The cutter misses the wall.", "Opening outside a wall", "Move the cutter through the wall face.";
    LEAK: "E-BOOL-002", "Non-watertight result", "The cut leaves open edges.", "Gap at a reveal", "Adjust cutter depth and avoid coincident faces.";
    FLOAT: "W-FLOAT-001", "Floating node", "The base misses the terrain.", "Gap below a tower", "Align the base with ground level.";
    BUDGET: "E-BUDGET-001", "Budget exceeded", "A resource limit was exceeded.", "Too many triangles", "Reduce scene complexity.";
    IMAGE: "E-IMAGE-001", "Image mismatch", "Difference exceeds the allowed limit.", "Front view changed", "Inspect the camera and scene changes.";
    GPU_UNAVAILABLE: "E-GPU-001", "GPU adapter unavailable", "The headless renderer could not find a GPU adapter.", "vastu preview --backend gpu", "Use vastu preview --backend cpu, or enable Metal, Vulkan or DX12 on the rendering host.";
    CPU_FALLBACK: "W-RENDER-CPU", "CPU preview fallback", "Automatic backend selection uses the CPU when a GPU adapter is unavailable.", "vastu preview --backend auto", "Use --backend cpu to select software rendering explicitly. If rendering is slow, try --size 800x450.";
    IO: "E-ENV-001", "Cannot read world", "The input file is inaccessible.", "Missing world.toml", "Check --world and file permissions.";
    INTERNAL: "E-INTERNAL-001", "Internal error", "A compiler invariant failed.", "Invalid node index", "Report the input and compiler version.";
}

/// Lowercase BLAKE3-256 content digest using the upstream Rust reference implementation.
pub fn content_hash(bytes: &[u8]) -> String {
    let mut hash = [0; 32];
    let mut hasher = blake3::Hasher::new();
    hasher.update(bytes);
    hasher.finalize(&mut hash);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn registry_and_fix_contract() {
    let mut seen = std::collections::BTreeSet::new();
    for c in CODES {
        assert!(seen.insert(c.code));
        for s in [c.code, c.title, c.explanation, c.example, c.fix_hint] {
            assert!(!s.trim().is_empty());
        }
        let d = c.diagnostic("x", "a\né", None, c.title.into());
        assert_eq!(d.source.unwrap().col, 2);
        assert_eq!(d.fix.unwrap().explain, c.fix_hint);
    }
    assert!(seen.len() >= 17);
}

#[test]
fn blake3_vector() {
    assert_eq!(
        content_hash(b"abc"),
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
    );
}

#[test]
fn report_flattens_payload_and_omits_empty_diagnostics() {
    use serde_json::json;
    let ok = Report::new("validate", json!({"world":"taj"}), vec![]);
    assert_eq!(
        json!(ok),
        json!({"schema_version":1,"command":"validate","ok":true,"world":"taj"})
    );
    let d = NO_CUT.diagnostic("x", "", None, "miss".into());
    assert!(Report::new("check", json!({}), vec![d]).ok);
    let patch = JsonPatchOp::Move {
        path: "/b".into(),
        from: "/a".into(),
    };
    assert_eq!(json!(patch), json!({"op":"move","from":"/a","path":"/b"}));
}
