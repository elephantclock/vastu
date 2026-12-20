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
    IO: "E-ENV-001", "Cannot read world", "The input file is inaccessible.", "Missing build.toml", "Check --file and file permissions.";
    INTERNAL: "E-INTERNAL-001", "Internal error", "A compiler invariant failed.", "Invalid node index", "Report the input and compiler version.";
    BUILD_ARCH: "E-BUILD-001", "Unsupported structure", "The selected backend cannot construct this kind.", "kind = 'group'", "Choose a supported structure kind or expand the group into individual structures.";
    BUILD_PREFAB: "E-BUILD-002", "Prefab expansion failed", "Prefab arguments or dimensions could not be evaluated.", "height = 'h/0'", "Check prefab declarations, numeric arguments and divisors.";
    BOOL_INPUT: "E-BOOL-003", "Invalid boolean input", "Boolean mesh buffers or attributes are invalid.", "Missing triangle indices", "Check finite vertices, buffer lengths and triangle indices.";
    BOOL_FACE: "E-BOOL-004", "Degenerate boolean face", "A boolean triangle collapsed to zero area.", "Coincident vertices", "Separate coincident edges or change the opening dimensions.";
    BOOL_VOLUME: "E-BOOL-005", "Invalid boolean volume", "A boolean solid has no positive volume.", "Opening removes entire wall", "Reduce the opening size or depth and check winding.";
    DRAW_INVALID: "E-DRAW-001", "Invalid drawing input", "Building data or drawing primitives cannot be drawn.", "Door wider than its wall", "Correct the model element or sheet field named in the message.";
    DRAW_UNSUPPORTED: "E-DRAW-002", "Unsupported drawing view", "The sheet requests a view the drawing engine does not produce.", "view = riser_diagram", "Select a plan, section, elevation or supported schedule.";
    DRAW_LAYOUT: "E-DRAW-003", "Drawing does not fit", "Content cannot be placed on the paper at the requested true scale.", "Villa plan at 1:50 on A4", "Use larger paper, a larger scale denominator or shorter annotations.";
    DRAW_NO_BUILDING: "E-DRAW-004", "No building to draw", "The world has no building tables, so there are no sheets to draw.", "vastu drawings on a scenery-only world", "Add [[level]], [[wall]] and related building tables, or draw a world that has a building.";
    BOQ_NO_BUILDING: "E-BOQ-001", "No building to quantify", "The world has no building tables, so there is no bill of quantities.", "vastu boq on a scenery-only world", "Add [[level]], [[wall]] and related building tables, or run boq on a world that has a building.";
    WORKER_NO_STRUCTURE: "E-WORKER-001", "No structure to document", "The building has no structure, so there is no bar bending schedule, pour card or setting-out sheet.", "vastu worker on a world without [site] and [structural]", "Add [site] soil data and a [structural] table (auto = true for the preliminary designer), then run vastu worker again.";
    WORKER_SHAPE: "E-WORKER-002", "Unsupported bar shape", "A bar set uses a shape code the bar bending schedule has no cut-length formula for.", "shape_code = '21' on a footing", "Use shape code 00, 11 or 51, or extend the schedule formulas.";
    RULE_SYNTAX: "E-RULE-001", "Invalid rule pack", "The rule pack is not valid TOML, has an unknown field, or misses a required field.", "status = 'checked'", "Use the fields id, name, version, [values.<id>] and [[checks]] with status default, unverified or verified.";
    RULE_VALUE: "E-RULE-002", "Invalid rule value", "A rule value is not finite, has an unknown unit or lacks a source.", "unit = 'furlong'", "Use a finite number, a unit from m, cm, mm, m2, deg, %, ratio or count, and cite a source.";
    RULE_EXPR: "E-RULE-003", "Invalid rule expression", "A check expression could not be parsed.", "expr = 'width >='", "Write comparisons such as width >= $door.main_width_min and combine them with and, or, not.";
    RULE_REFERENCE: "E-RULE-004", "Unknown rule reference", "A check names a rule value, property or function that does not exist for its selector.", "expr = 'width >= $door.missing'", "Define the value in the pack or use a property listed for the selector kind.";
    RULE_CHECK: "E-RULE-005", "Invalid rule selector", "A check's applies_to selector is not recognised.", "applies_to = 'ceiling:*'", "Use room, door, window, stair, wall, level or roof, optionally followed by a filter such as room:bedroom.";
    RULE_DUPLICATE: "E-RULE-006", "Duplicate rule id", "Two checks in one pack share an id.", "Two [[checks]] with id = 'stair.riser'", "Give each check a unique id.";
    RULE_TYPE: "E-RULE-007", "Rule unit mismatch", "A check mixes values with different units or is not a true/false expression.", "width >= 2.4m2", "Compare lengths with lengths and areas with areas; end the check with a comparison.";
    RULE_ID: "E-RULE-008", "Invalid rule id", "Pack, value and check ids use lowercase letters, digits and underscores, with dots between segments.", "id = 'Stair Riser'", "Use ids such as stair.riser_max.";
    IFC_INVALID: "E-IFC-001", "Invalid IFC export input", "A building element cannot be written as IFC because a reference is missing, an id repeats or a dimension is not positive and finite.", "door wall = 'missing'", "Correct the element named in the message, then export again.";
    IFC_WRITE: "E-IFC-002", "IFC write failed", "The IFC file could not be written to its destination.", "target/ifc-smoke/villa.ifc cannot be created", "Choose a writable path with enough free space.";
    ARGS: "E-ARGS", "Invalid example arguments", "An example program received an invalid argument list.", "vastu-arch example with one path", "Supply the required input and distinct output paths.";
    IO_GENERIC: "E-IO", "Example I/O error", "An example could not read or write a requested file.", "output.obj cannot be written", "Choose a writable path and check permissions.";
    ASSERTION: "E-ASSERT-001", "Assertion failed", "A requested geometric assertion is outside its tolerance.", "top(dome) == 64", "Inspect the measured value and adjust the scene or assertion tolerance.";
    ASSERTION_NODE: "E-ASSERT-002", "Unknown assertion node", "The assertion names no built node or matching glob.", "size_y(passage) == 7", "Choose a built node ID or a glob that matches one or more nodes.";
    ASSERTION_PARSE: "E-ASSERT-003", "Invalid assertion", "The verifier could not parse the expression or assertion file.", "top(dome) ==", "Use a supported expression and provide one expression per line.";
    BOUNDS: "E-BOUNDS-001", "Bounds check failed", "A measured bound differs from the requested target beyond its tolerance.", "top = 63.8, expected = 64", "Correct the geometry or increase the explicitly justified tolerance.";
    BUDGET_MEMORY: "E-BUDGET-002", "Memory budget exceeded", "The generated scene uses more memory than its configured budget.", "memory_mb = 512", "Reduce scene complexity, texture sizes or the configured workload.";
    BUDGET_BUILD: "E-BUDGET-003", "Build-time budget exceeded", "The build took longer than its configured budget.", "build_seconds = 10", "Reduce scene complexity or raise the budget deliberately.";
    BUDGET_TEXTURES: "E-BUDGET-004", "Texture budget exceeded", "Embedded textures use more memory than their configured budget.", "textures_mb = 128", "Use smaller textures or fewer texture maps.";
    BUDGET_SHARE: "E-BUDGET-005", "Share budget exceeded", "The generated share file exceeds its configured size budget.", "share_mb = 60", "Lower share quality, remove assets or raise the budget deliberately.";
    CLI_DESTINATION: "E-CLI-001", "Destination is not empty", "Scaffolding only writes into a new or empty directory.", "vastu new minaret --dir existing-project", "Choose a new or empty --dir path, or move existing files before scaffolding.";
    CLI_NAME: "E-CLI-002", "Invalid world name", "The world name is not a valid single-line TOML string.", "vastu new minaret --name ''", "Supply a non-empty --name without quotes or line breaks.";
    CLI_HELP: "E-CLI-020", "Help target unavailable", "The requested help target is not a command or alias.", "vastu help build", "Use vastu --help or vastu help to list command names and aliases.";
    ENV_OUTPUT: "E-ENV-002", "Output unavailable", "The build or preview could not write an output or create workers.", "Unwritable .vastu/out", "Check permissions, free space and the requested worker count.";
    REPLAY_IO: "E-ENV-REPLAY-IO", "Cannot publish replay output", "Replay output could not be written to the requested path.", "vastu replay --out /read-only/replay.html", "Choose a writable path with free space.";
    EXPORT_INVALID: "E-EXPORT-001", "Invalid export", "The scene cannot be encoded as the requested export.", "Coincident camera position and target", "Check mesh, dimensions and camera parameters.";
    EXPORT_LIMIT: "E-EXPORT-002", "Export too large", "The GLB exceeds the format's representable size limit.", "A GLB larger than 4 GiB", "Split the scene into smaller exports.";
    EXPORT_WRITE: "E-EXPORT-003", "Export write failed", "The exporter could not write its destination.", "Cannot create world.glb", "Choose a writable destination with enough free space.";
    GEOM_INTERSECTION: "E-GEOM-002", "Intersecting outline", "Non-adjacent outline edges cross or touch.", "A bow-tie polygon", "Remove crossing or overlapping edges.";
    GEOM_POINTS: "E-GEOM-003", "Too few geometry points", "The solid needs more distinct points.", "A sweep with one path point", "Add distinct points or increase subdivisions.";
    GEOM_PARAMETER: "E-GEOM-004", "Invalid geometry parameter", "The constructor needs a finite value in its supported range.", "height = 0", "Check the named field and use a finite value in range.";
    GEOM_MEASURE: "E-GEOM-010", "Invalid geometric measurement", "A requested measurement cannot be evaluated for the selected geometry.", "area(unknown) == 2", "Choose a measurable node and valid geometric expression.";
    GEOM_WATERTIGHT: "E-GEOM-011", "Non-watertight geometry", "The selected mesh has an open, inconsistent or non-manifold boundary.", "watertight(*)", "Close the shell and correct winding or coincident edges.";
    GEOM_ARCH: "E-GEOM-101", "Invalid architecture", "The parameters cannot describe the requested solid.", "columns = 2", "Check the named dimensions, face selection and placement.";
    GEOM_VEG: "E-GEOM-VEG", "Invalid vegetation geometry", "Vegetation input cannot be converted into finite geometry.", "tree position = [nan, 0]", "Use finite positions and supported vegetation parameters.";
    GEOM_HEIGHT: "E-GEOM-HEIGHT", "Missing vegetation height", "Terrain coverage does not provide a height at the requested position.", "tree at [1000, 1000]", "Extend terrain coverage or move the vegetation inside it.";
    GPU_ERROR: "E-GPU-002", "GPU rendering failed", "The adapter rejected a pipeline, limit or readback operation.", "preview exceeds adapter limits", "Check the driver and adapter limits or use a smaller preview.";
    IMAGE_DIMENSIONS: "E-IMAGE-002", "Image dimensions differ", "The reference and rendered images have different dimensions.", "reference 800x600, render 1280x720", "Render at the reference dimensions.";
    IMAGE_INVALID: "E-IMAGE-003", "Invalid reference image", "The image comparison could not use the supplied reference or render.", "reference.png is empty", "Supply valid, nonzero PNG references and render outputs.";
    IMAGE_READ: "E-IMAGE-004", "Image read failed", "An image could not be decoded for comparison.", "reference.png is not PNG", "Replace the reference with a readable PNG.";
    MATERIAL_UNKNOWN: "E-MAT-001", "Unknown material", "No material matches the requested key.", "material = 'marbel'", "Use a library key or declare a material with this ID.";
    MATERIAL_LOOK: "E-MAT-002", "Invalid lighting", "A preset, date or solar coordinate cannot be resolved.", "preset = 'noon'", "Use a supported look preset or valid solar coordinates.";
    MATERIAL_SUN: "E-MAT-003", "Invalid sun setting", "A solar coordinate, date or time is invalid.", "sun.elevation = 100", "Use finite coordinates within the supported solar range.";
    MATERIAL_IO: "E-MAT-004", "Material file error", "A material asset could not be read.", "missing material texture", "Check the asset path and permissions.";
    MATERIAL_PNG: "E-MAT-005", "Material image error", "A material image could not be encoded or written.", "tile.png cannot be saved", "Check write access and free space.";
    MATERIAL_SMALL: "E-MAT-006", "Material tile too small", "A seam check needs an image at least 2x2 pixels.", "tile = 1x1", "Supply a larger tile image.";
    MATERIAL_PATH: "E-MAT-007", "Invalid material output path", "Material generation needs one nonempty output directory.", "vastu material --out ''", "Pass one nonempty output directory.";
    MATERIAL_SIZE: "E-MAT-008", "Invalid material texture size", "Procedural textures require a supported side length.", "size = 8", "Choose a side length from 16 to 4096 pixels.";
    PNG: "E-PNG", "Cannot write PNG", "PNG encoding or output failed.", "preview.png cannot be written", "Check the destination and available disk space.";
    RENDER_INVALID: "E-RENDER-001", "Invalid render input", "The renderer rejected scene data or preview parameters.", "preview with zero width", "Correct the scene or preview parameters.";
    REPLAY_INPUT: "E-REPLAY-001", "Invalid replay input", "Replay duration, camera or output arguments are invalid.", "vastu replay --seconds 2", "Use a 10 to 20 second duration, an existing camera and an output.";
    REPLAY_OPENING: "E-REPLAY-002", "Replay opening geometry", "Opening declarations do not match the replay cut events.", "opening event has no cutter", "Rebuild the world and check opening declarations.";
    REPLAY_LOG: "E-REPLAY-003", "Invalid event log", "The replay event log is missing or malformed.", "events.jsonl has invalid JSON", "Rebuild to regenerate events.jsonl.";
    SERVE_IO: "E-SERVE-IO", "Local viewer I/O failure", "The server or watcher could not access a local resource.", "port is already in use", "Check local port availability and system resources.";
    SERVE_THREAD: "E-SERVE-THREAD", "Local viewer worker stopped", "A server or watcher worker ended unexpectedly.", "viewer worker panicked", "Restart the local viewer and inspect the preceding error.";
    SHARE_SIZE: "E-SHARE-SIZE", "Share exceeds the size limit", "The complete HTML, including inlined assets, exceeds the requested byte limit.", "share is larger than --max-mb", "Choose lower quality, use fewer textures or raise --max-mb.";
    TERRAIN: "E-TERRAIN", "Invalid terrain", "Terrain coordinates or dimensions cannot form a valid heightfield.", "point lies outside the heightfield", "Use finite coordinates inside the terrain coverage.";
    TERRAIN_BUILD: "E-TERRAIN-001", "Invalid terrain", "The terrain grid, channel or pad cannot be built.", "size=[10,10], resolution=3", "Use whole grid steps, positive river dimensions and valid polygons.";
    SCATTER: "E-VEG-001", "Invalid scatter", "Vegetation could not be placed.", "species = 'oak'", "Choose a supported species and check spacing and terrain coverage.";
    VEG_OBJECT_PATH: "E-VEG-OBJ-001", "Invalid vegetation export path", "The vegetation OBJ example needs one nonempty output path.", "tree_gallery with no output path", "Pass one nonempty OBJ output path.";
    VEG_OBJECT_WRITE: "E-VEG-OBJ-002", "Vegetation export failed", "The vegetation OBJ example could not write its output.", "trees.obj cannot be written", "Check the output directory, permissions and free space.";
    VIEW_DOM: "E-VIEW-DOM", "Viewer DOM error", "The browser viewer could not update its page or event bindings.", "viewer event target is missing", "Open the generated viewer in a modern browser and reload it.";
    VIEW_GPU: "E-VIEW-GPU", "Browser GPU error", "The browser renderer could not create or use a GPU device.", "WebGPU device creation failed", "Check browser GPU support or try a smaller scene.";
    VIEW_WEB: "E-VIEW-WEB", "Browser viewer unavailable", "Embedded browser resources are missing or incompatible.", "web/pkg/viewer.js is absent", "Run crates/vastu-viewer/build-web.sh and rebuild the CLI.";
    VSCN_FORMAT: "E-VSCN-001", "Unsupported viewer data", "Scene or patch bytes could not be encoded or decoded.", "viewer receives an unknown VSCN version", "Regenerate data with a compatible Vastu viewer.";
    VSCN_INVALID: "E-VSCN-002", "Invalid viewer scene", "The scene contains data or references the viewer cannot render.", "scene references a missing mesh", "Correct the scene data or references.";
    VSCN_TEXTURE: "E-VSCN-003", "Unreadable viewer texture", "The viewer could not load or convert a texture.", "texture.png is corrupt", "Supply a readable PNG or JPEG under the asset root.";
    WATCH_IO: "E-WATCH-IO", "Cannot inspect watched path", "The watcher could not check a source path for changes.", "build.toml cannot be stat'ed", "Check file permissions and parent directories.";
    WATCH_PATH: "E-WATCH-PATH", "Watch list is empty", "The watcher received no source paths.", "watch with no world file", "Provide a build file with --file.";
    BOOL_PENDING: "W-BOOL-000", "Openings pending", "The current backend records openings without changing the mesh.", "openings = [{kind='rect', ...}]", "Install a boolean backend to cut openings.";
    CACHE: "W-CACHE-001", "Unusable cache entry", "A cache entry failed validation or could not be saved.", "A truncated .bin file", "Rebuild with a writable cache directory.";
    EXPORT_TEXTURE: "W-EXPORT-001", "Texture skipped", "The exporter could not embed the specified texture.", "Missing brick.png", "Supply a readable PNG or JPEG under the asset root.";
    MAT_TEXTURE: "W-MAT-001", "Material texture unavailable", "A material texture is missing and the factor fallback is used.", "white_marble/basecolor.png missing", "Install the map under the library root to enable it.";
    REPLAY_UNKNOWN: "W-REPLAY-001", "Unknown event node", "The event log names a node absent from the current scene.", "event node = old_tower", "Rebuild from the current world so the event log matches the scene.";
    REPLAY_MESH: "W-REPLAY-002", "Missing mesh milestone", "The replay has no mesh milestone for a visible node.", "node has no mesh event", "Rebuild the full world to record milestones.";
    REPLAY_CUTTER: "W-REPLAY-003", "Missing cutter geometry", "A replay cut event has no corresponding cutter geometry.", "cut event without cutter", "Restore opening declarations and rebuild the scene.";
    REPLAY_SCATTER: "W-REPLAY-004", "Scatter count mismatch", "Replay scatter events and placements have different counts.", "event count = 10, placement count = 9", "Rebuild the world to synchronize scatter events and placements.";
    SERVE_CLIENT: "W-SERVE-CLIENT", "Viewer client disconnected", "A loopback viewer client disconnected while the server was sending an update.", "browser tab closed during reload", "Reload the viewer if it does not reconnect automatically.";
    TEXTURE: "W-TEXTURE", "Texture fallback", "A texture could not be loaded and material factors are used.", "Missing brick.png", "Supply a readable PNG or JPEG in the asset library.";
    VIEW_OPEN: "W-VIEW-OPEN", "Could not open browser", "The system browser launcher was unavailable or failed.", "vastu view --open", "Open the reported URL manually.";
    VIEW_WEBGL: "W-VIEW-WEBGL", "WebGPU fallback", "The browser renderer is retrying with WebGL2.", "WebGPU initialization failed", "Update the browser or use a device with WebGPU support.";
    STRUCT_DESIGN: "E-STRUCT-001", "Structure cannot be designed", "The preliminary structural designer cannot lay out or check the structure.", "[structural] auto = true with no slab over any room", "Add [site] soil data and slabs over the rooms, or author the members explicitly.";
    STRUCT_CHECK: "W-STRUCT-001", "Structural check exceeded", "A preliminary structural check is over its limit or a member is unsupported. Results are preliminary and need a licensed structural engineer.", "footing bearing 180 kPa > 150 kPa", "Enlarge or add the member, adjust the layout, or confirm the design with a licensed structural engineer.";
    MODIFIERS: "W-BUILD-001", "Unapplied modifiers", "The selected backend cannot apply the requested modifiers.", "mirror=['x']", "Remove unsupported decoration or model it as separate geometry.";
    FORMAT: "E-SCHEMA-017", "Unsupported file format", "The file's top-level format number is not one this Vastu reads. Format 1 is current; a missing format means 1.", "format = 2", "If the file needs a newer format, update Vastu. Otherwise set format = 1 or remove the key.";
    NO_BUILD_FILE: "E-ENV-003", "No build file found", "No --file was given and the current directory has neither build.toml nor the old name world.toml.", "vastu build in an empty directory", "Run from the directory that holds build.toml, pass --file <PATH>, or create one with vastu new.";
    FILE_OLD_NAME: "W-FILE-001", "Old file name", "The world file is named world.toml, the old name. Vastu still reads it.", "world.toml next to no build.toml", "Rename world.toml to build.toml.";
    FILE_BOTH: "W-FILE-002", "Two world files", "Both build.toml and world.toml exist. Vastu uses build.toml and ignores world.toml.", "build.toml and world.toml in one directory", "Delete or rename world.toml so only build.toml remains.";
    PROJECT_STATUS: "E-PROJECT-001", "Invalid project status", "The status must be preliminary, for-review or for-permit.", "status = 'draft'", "Use preliminary, for-review or for-permit.";
    SVC_UNCONNECTED: "W-SVC-001", "Service terminal not connected", "A fixture, device or equipment item served by a service system has no route to the system's source. Services results are preliminary and need an MEP engineer's design.", "wc_maid has no drainage route to mh_sewer", "Add a shaft or riser the router can use, move the element, or route the run explicitly with nodes and segments.";
    SVC_LOOP: "E-SVC-002", "Service network has a loop", "A supply, power or drainage network must be a tree from its source; this one closes a loop.", "segments s1, s4 and s7 form a ring", "Remove one segment of the loop or split the network into separate systems.";
    SVC_OPEN_END: "W-SVC-003", "Open end in a service network", "A cap or a dangling junction ends a run without serving anything.", "node j12 has one segment and serves nothing", "Remove the dead leg or connect it to a terminal.";
    SVC_FALL: "W-SVC-004", "Gravity run without enough fall", "A drainage, rainwater or condensate run does not fall towards its outlet at the rule pack's minimum gradient.", "segment s8 falls 1:150, needs 1:80", "Deepen the outlet, shorten the run, add a stack or chamber nearer the fixtures, or lower the run in a deeper void.";
    SVC_STRUCTURE: "E-SVC-005", "Service run through structure", "A pipe, duct or cable run passes through a column or footing.", "segment s3 crosses column c12_ground", "Reroute around the member or coordinate a sleeve with the structural engineer.";
    SVC_PLOT: "E-SVC-006", "Service run outside the plot", "A run or node lies outside the plot boundary.", "segment s2 leaves the plot at x = 31.2", "Keep runs inside the plot or obtain the authority connection approval.";
    SVC_SOURCES: "W-SVC-007", "Service tree without exactly one source", "Each connected part of a service system must hold exactly one source (one tree per heater, tank or board).", "hot_water part with wh_1 and wh_2 joined", "Split the system or remove the extra source; connect parts with no source to one.";
    SVC_VOID: "W-SVC-008", "Ceiling void too shallow", "The space between the false ceiling and the beam soffits is too shallow for the services routed through it.", "ground floor void 0.04 m", "Lower the ceiling, raise the beams or route the services elsewhere.";
    // Plumbing and drainage (w22).
    PLB_VELOCITY: "W-PLB-001", "Water pipe too small for its flow", "Even the largest pipe size on the practice list keeps this run above the velocity limit.", "segment s5 of cold_water needs more than 63 mm for 2.4 m/s", "Split the network, add a second riser or raise the velocity limit with an engineer's agreement.";
    PLB_PRESSURE: "W-PLB-002", "Low pressure at an outlet", "The static head from the tank minus friction leaves less than the practice minimum at an outlet and the model has no booster pump.", "shower_bath_2 gets 2.1 m head, needs 5 m", "Add a booster pump (equipment id with booster) or raise the tank.";
    PLB_DEAD_LEG: "W-PLB-003", "Long hot-water dead leg", "The hot pipe from the heater to an outlet is longer than the practice limit, so a long run of cooled water is drawn off before hot water arrives.", "hot run to sink_kitchen is 14 m", "Move the heater nearer the outlet or add a heater.";
    PLB_PUMP: "E-PLB-004", "Pump below the estimated duty", "The installed pump power is below the estimated hydraulic duty for its flow, head and efficiency.", "pump_transfer 0.25 kW, duty needs 0.8 kW", "Choose a larger pump or reduce the head and flow.";
    DRN_STACK_TIE: "E-DRN-001", "Ground-floor drain through an upper stack", "A ground-floor fixture drains through the foot of a stack that carries upper floors; ground-floor drainage must reach an inspection chamber separately.", "wc_maid drains through riser r1", "Re-route the ground-floor branch to a chamber or give the stack its own chamber.";
    DRN_CHAMBER: "W-DRN-002", "Inspection chamber missing", "The buried external drain changes direction, has a junction or runs more than the maximum spacing without an inspection chamber. The message proposes a position.", "bend at (24.65, 12.55) has no chamber; propose a chamber there", "Add an inspection chamber at the proposed position.";
    DRN_FALL: "W-DRN-003", "Soil run flatter than the soil fall", "A drain that carries a WC falls less than the soil fall of the rule pack.", "segment s3 falls 1:90, needs 1:60", "Deepen the outlet or shorten the run.";
    DRN_SIZE: "E-DRN-004", "Drain, vent or rainwater pipe undersized", "A pipe is smaller than the practice minimum for its content or its loading.", "segment s9 is 50 mm, needs 100 mm for a WC", "Increase the pipe size.";
    DRN_VENT: "E-DRN-005", "Vent termination too low", "A vent terminates less than 1 m above the highest opening within 2 m horizontally.", "vent_p1 is 0.4 m above window w_bath_2", "Raise the vent terminal or move it away from openings.";
    DRN_RAIN_TO_SEWER: "E-DRN-006", "Rainwater connected to sewer", "The rainwater system discharges into the foul drainage network; rainwater must go to a soakaway, storm drain or the plot.", "rainwater source mh_sewer is a foul chamber", "Discharge rainwater to a soakaway or storm connection.";
    DRN_CONDENSATE: "E-DRN-007", "Condensate without a trap", "AC condensate must reach drainage through a trapped fixture such as a floor drain.", "condensate source mh_1 is a chamber", "Connect condensate to a trapped floor drain or tundish.";
    DRN_COVER: "W-DRN-008", "Chamber too shallow", "The inspection chamber's cover-to-invert depth is less than the least cover plus the pipe size.", "mh_1 depth 0.4 m, needs 0.5 m", "Deepen the chamber or raise the cover.";
    // --- Clash block (w23-svc-clash) ---
    CLS_HARD: "E-CLS-001", "Service run through a column or footing", "A pipe, duct or cable run, swept at its size, passes through a column or footing. Results are preliminary and need an MEP engineer's design.", "drainage:s14 passes through f12", "Move the run or the element; a column or footing cannot take a sleeve.";
    CLS_BEAM: "W-CLS-002", "Service run through a beam", "A run passes through a beam or ground beam and needs a sleeve approved by the structural engineer (RAK-197). The sleeve is listed in the sleeve schedule.", "cold_water:s9 passes through b3: sleeve SL004", "Route under or beside the beam, or have the sleeve approved and cast before the pour.";
    CLS_SERVICE: "E-CLS-003", "Two services in the same space", "The swept volumes of two runs from different systems overlap.", "hot_water:s2 clashes with data:s7", "Move one run to its own lane or level.";
    CLS_CLEARANCE: "W-CLS-004", "Clearance between services too small", "Two runs are closer than the practice clearance (25 mm pipes, 50 mm ducts, 150 mm electrical to water in parallel).", "power:s3 is too close to cold_water:s8", "Increase the spacing or cross at right angles.";
    CLS_SLAB: "W-CLS-005", "Service run through a slab outside a shaft", "A run passes through a slab away from any shaft or declared hole; it needs a core or a cast sleeve.", "drainage:s4 passes through slab ground_slab", "Use a shaft, declare the opening in the slab or move the run.";
    // --- end Clash block ---
    // --- HVAC block (w22-hvac) ---
    HVC_LOAD: "E-HVC-001", "AC unit does not cover its zone", "The indoor unit's cooling capacity is below the estimated peak cooling load of the rooms it serves. Loads use a simplified practice method and are preliminary.", "ac_in_master 5.3 kW serves 6.1 kW", "Choose a larger indoor unit, split the zone, or reassign rooms to another unit.";
    HVC_OUTDOOR: "E-HVC-002", "Outdoor unit capacity below its indoor units", "The outdoor unit paired with indoor units has less cooling capacity than their total, or an indoor unit has no outdoor unit.", "ac_out_1 12.5 kW serves 14.1 kW", "Add or enlarge an outdoor unit, or change the pairing.";
    HVC_PLACEMENT: "E-HVC-003", "Outdoor unit placement", "An outdoor unit is not on a roof, is closer than 1 m to the plot boundary (RAK-137), or stands outside the roof plant zone.", "ac_out_3 0.6 m from the boundary", "Move the unit to the roof plant zone, at least 1 m from the boundary.";
    HVC_DUCT_FIT: "E-HVC-004", "Duct does not fit the ceiling void", "A duct sized by velocity is deeper than the ceiling void or too flat to be practical.", "segment s4 needs 700 x 150 mm in a 120 mm void", "Deepen the void, split the duct, add a unit or reduce the airflow.";
    HVC_AIR_TERMINALS: "E-HVC-005", "Air-conditioned room without terminals", "A room served by an AC unit has no supply diffuser or no return grille.", "master_bedroom has no return grille", "Add a supply diffuser and a return grille to the room.";
    HVC_EXTRACT: "E-HVC-006", "Extract fan missing or too small", "Every bathroom and WC needs an extract fan of at least 24 L/s (50 cfm) and every kitchen one of at least 47 L/s (100 cfm) (GS-147, GS-148).", "bath_2 has no extract fan", "Add an extract fan device of the required rate to the room.";
    HVC_CONDENSATE: "E-HVC-007", "Condensate not drained to a trap", "An indoor unit's condensate does not reach a floor-drain trap that discharges to the drainage system (RAK-188).", "ac_in_foyer has no condensate route", "Connect the unit to the condensate system and give it a floor drain as source.";
    HVC_PIPE_LIMIT: "W-HVC-008", "Refrigerant line over the practice limit", "A refrigerant line is longer, or its height difference larger, than the practice limits.", "ac_in_master line 52 m", "Move the outdoor unit nearer, or review the line sizes with the unit maker.";
    HVC_BENCHMARK: "W-HVC-009", "Whole-house load far from the Dubai benchmark", "The whole-house cooling load per floor area differs strongly from the Dubai DX figure of 0.160 kW/m2 (SBE-069). A sanity warning only: the figure is for Dubai.", "0.31 kW/m2 against 0.160", "Check envelope, glazing and internal gain inputs.";
    HVC_ZONE: "W-HVC-010", "Room not assigned to an indoor unit", "An air-conditioned room has no indoor unit on its level to serve it.", "study has no unit on first", "Add an indoor unit on that level.";
    // --- end HVAC block ---
    // electrical + fire alarm (w22-electrical)
    ELE_OVERLOAD: "E-ELE-001", "Circuit or board overloaded", "A circuit protective device is below the circuit design current, or a board incomer or the main incomer is below its diversified demand. Preliminary: requires MEP engineer design and stamp.", "c_ground_sockets_1 carries 31 A on a 20 A device", "Raise the protective device and cable, split the circuit, or move load to another board.";
    ELE_CABLE: "E-ELE-002", "No cable size fits the circuit", "No standard cable size meets the rating, derating and voltage-drop limits of the circuit (cable at least 1.15 times the device rating, DoE EL-102).", "c_ev_charger needs more than 35 mm2", "Shorten the run, split the circuit or lower the device rating.";
    ELE_VDROP: "E-ELE-003", "Voltage drop above 4 percent", "Voltage drop from the connection point to the end of a final circuit, including its sub-main share, exceeds the 4 percent limit (DoE EL-100).", "c_service_sockets drops 4.6 %", "Use a larger cable, shorten the run or move the board closer to the load.";
    ELE_RCD: "E-ELE-004", "RCD grouping wrong", "A final board needs at least 2 RCD zones, at most 9 circuits per RCD and a 30 mA RCD on sockets, wet areas, kitchens and outdoors (DoE EL-118 to EL-121).", "db_ground has 1 RCD zone", "Group the circuits into at least two RCD zones of 9 circuits or fewer.";
    ELE_SPARE: "E-ELE-005", "Spare ways below 10 percent", "A board must keep at least 10 percent of its ways spare (DoE EL-122), and cannot hold more circuits than ways.", "db_first has 36 ways, 34 used", "Use a board with more ways or fewer circuits.";
    ELE_ROUTE: "W-ELE-006", "Circuit device not connected", "A device of a circuit has no cable route to its board, or a power device sits on no circuit.", "s_foyer_1 is on no circuit", "Add the device to a circuit or add a shaft or riser the router can use.";
    ELE_SOCKETS: "E-ELE-007", "Too few sockets in room", "A room has fewer double-socket equivalents than the minimum for its type (DoE EL-083, EL-084).", "bedroom_2 has 2 of 3 double sockets", "Add sockets to the room.";
    ELE_WET: "E-ELE-008", "Socket or switch in a wet room or near a sink", "A switch or socket stands in a bathroom or WC (EL-076, EL-087), a socket is within 1 m of a sink (EL-078) or a kitchen switch is within 2 m of the sink (EL-087).", "sw_kitchen_1 is 1.2 m from the kitchen sink", "Move the device or use a ceiling pull-cord or an outside switch.";
    ELE_DEMAND: "W-ELE-009", "Demand outside the benchmark", "The diversified maximum demand per floor area is outside the 30 to 80 W/m2 domestic benchmark (DoE EL-117). It is a sanity warning only.", "12 W/m2", "Check the load schedule and diversity factors.";
    ELE_FIRE_CIRCUIT: "E-ELE-010", "Fire or emergency circuit not segregated", "Fire alarm and emergency circuits must be outside RCD protection (EL-045) and run in PH 120 or MICC cable (EL-098, EL-099).", "c_ground_emergency is in an RCD zone", "Move the circuit out of the RCD zones and give it PH 120 cable.";
    ELE_DATA: "W-ELE-011", "Data run too long", "A Cat6 home run from the ELV rack exceeds 90 m (practice) or has no route.", "dp_master is 96 m from the rack", "Add a secondary rack or move the rack.";
    FIR_COVERAGE: "E-FIR-001", "Room without required detector", "A room that needs a smoke detector (bedroom, corridor, living room, majlis, stair, store) or a heat detector (kitchen, laundry) has none, or has the wrong type (practice, VILLA-SPEC 5.8).", "kitchen has no heat detector", "Add a detector of the right type in the room.";
    FIR_SPACING: "E-FIR-002", "Detector coverage gap", "A point of a room is farther from the nearest detector than the practice radius (7.5 m smoke, 5.3 m heat).", "point 8.1 m from the nearest smoke detector in hall_g", "Add a detector near the uncovered part of the room.";
    FIR_CALLPOINT: "E-FIR-003", "No manual call point at the entrance", "A manual call point is expected at the entrance, and a sounder on every floor with detectors (practice).", "no call point in the foyer", "Add a manual call point by the entrance and a sounder per floor.";
    FIR_LOOP: "W-FIR-004", "Fire alarm loop not closed", "The detection circuit should be a Class A loop (out and back by a different route). The return shares segments with the outgoing route or is missing.", "return shares 40 percent of the outgoing route", "Add a shaft or riser that gives a second route, or accept a tee and report it.";
    PROJECT_CONSTRUCTION: "E-PROJECT-002", "Construction issue not supported", "Issue for construction needs a licensed engineer's review and stamp, which is outside Vastu.", "status = 'for-construction'", "Use for-permit at most. Have a licensed engineer issue the construction set.";
    PROJECT_DATE: "E-PROJECT-003", "Invalid date", "Project and revision dates are written YYYY-MM-DD and must be real calendar days.", "date = '20/12/2026'", "Write the date as YYYY-MM-DD, for example 2026-12-20.";
    PROJECT_REVISION_DUP: "E-PROJECT-004", "Duplicate or empty revision id", "Every [[revision]] needs a unique, non-empty id.", "Two revisions with id = 'A'", "Give each revision its own id such as A, B, C.";
    PROJECT_REVISION_UNKNOWN: "E-PROJECT-005", "Unknown project revision", "[project].revision must match the id of a [[revision]] when revisions are listed.", "revision = 'C' with only A and B listed", "Add a [[revision]] with that id or correct [project].revision.";
    PROJECT_NAME: "W-PROJECT-001", "Project and world names differ", "[project].name and [world].name are both set and differ. Drawings and exports use [project].name.", "project name 'Dar Al Yasmin', world name 'villa'", "Remove [world].name or make the two names equal.";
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
fn registry_covers_diagnostic_literals_in_source_tree() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root");
    let mut files = vec![root.join("crates")];
    let mut literals = std::collections::BTreeSet::new();
    while let Some(path) = files.pop() {
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else {
                continue;
            };
            files.extend(entries.flatten().map(|entry| entry.path()));
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        for literal in quoted_literals(&source) {
            let bytes = literal.as_bytes();
            for start in 0..bytes.len().saturating_sub(1) {
                if !matches!(bytes[start], b'E' | b'W') || bytes.get(start + 1) != Some(&b'-') {
                    continue;
                }
                let end = bytes[start..]
                    .iter()
                    .position(|byte| !matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b'-'))
                    .map_or(bytes.len(), |offset| start + offset);
                let code = &literal[start..end];
                let is_short_code = matches!(
                    code,
                    "E-ARGS" | "E-IO" | "E-PNG" | "E-TERRAIN" | "W-TEXTURE"
                );
                if !code.ends_with('-')
                    && !code.ends_with("-00")
                    && (code.split('-').count() >= 3 || is_short_code)
                {
                    literals.insert(code.to_owned());
                }
            }
        }
    }
    let registered: std::collections::BTreeSet<_> = CODES.iter().map(|code| code.code).collect();
    let missing: Vec<_> = literals
        .iter()
        .filter(|code| !registered.contains(code.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "unregistered diagnostic codes: {missing:?}"
    );
}

#[cfg(test)]
fn quoted_literals(source: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = None;
    let mut escaped = false;
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'"' && !escaped {
            if let Some(begin) = start.take() {
                result.push(&source[begin..index]);
            } else {
                start = Some(index + 1);
            }
        }
        escaped = byte == b'\\' && !escaped;
        if byte != b'\\' {
            escaped = false;
        }
    }
    result
}

#[test]
fn generated_error_docs_are_current() {
    let mut families = std::collections::BTreeMap::<String, Vec<&Code>>::new();
    for code in CODES {
        let family = code
            .code
            .split_once('-')
            .and_then(|(severity, rest)| {
                rest.split_once('-')
                    .map(|(area, _)| format!("{severity}-{area}"))
            })
            .unwrap_or_else(|| code.code.to_owned());
        families.entry(family).or_default().push(code);
    }
    for entries in families.values_mut() {
        entries.sort_by_key(|code| code.code);
    }

    let mut expected = String::from(
        "# Vastu diagnostics\n\n<!-- Generated from `vastu_core::CODES`; do not edit by hand. -->\n\n",
    );
    for (family, entries) in families {
        expected.push_str(&format!("## {family}\n\n"));
        for code in entries {
            expected.push_str(&format!(
                "### {} — {}\n\n- Cause: {}\n- Fix: {}\n- Example: `{}`\n\n",
                code.code, code.title, code.explanation, code.fix_hint, code.example
            ));
        }
    }

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ERRORS.md");
    if std::env::var("VASTU_BLESS").as_deref() == Ok("1") {
        std::fs::write(&path, &expected).expect("write generated error docs");
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "read {}: {error}; run VASTU_BLESS=1 cargo test -p vastu-core",
            path.display()
        )
    });
    assert_eq!(
        actual, expected,
        "docs/ERRORS.md is stale; run VASTU_BLESS=1 cargo test -p vastu-core"
    );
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
