use crate::BuildGraph;
use vastu_core::{Code, Diagnostic, SourceLoc};

macro_rules! codes {
    ($($name:ident: $code:literal, $title:literal, $why:literal, $example:literal, $fix:literal;)*) => {
        $(pub(crate) const $name: Code = Code {
            code: $code, title: $title, explanation: $why, example: $example, fix_hint: $fix,
        };)*
        /// Build-specific entries for the CLI's diagnostic registry.
        pub static CODES: &[Code] = &[$($name),*];
    };
}

codes! {
    ARCH: "E-BUILD-001", "Unsupported structure", "The selected backend cannot construct this kind.", "kind = 'tower' with the primitive backend", "Choose a supported structure kind or expand the group into individual structures.";
    INVALID_ARCH: "E-GEOM-101", "Invalid architecture", "The parameters cannot describe the requested solid.", "columns = 2", "Check the named dimensions, face selection and placement.";
    BOOL_INPUT: "E-BOOL-003", "Invalid boolean input", "Invalid mesh buffers.", "Missing indices", "Check finite vertices and triangle indices.";
    BOOL_FACE: "E-BOOL-004", "Degenerate boolean face", "A triangle collapsed.", "Coincident vertices", "Separate coincident edges or change the opening dimensions.";
    BOOL_VOLUME: "E-BOOL-005", "Invalid boolean volume", "A solid has no positive volume.", "Opening removes entire wall", "Reduce the opening size or depth.";
    INTERSECTION: "E-GEOM-002", "Intersecting outline", "Non-adjacent outline edges cross or touch.", "A bow-tie polygon", "Remove crossing or overlapping edges.";
    POINTS: "E-GEOM-003", "Too few geometry points", "The solid needs more distinct points.", "A sweep with one path point", "Add distinct points or increase subdivisions.";
    PARAMETER: "E-GEOM-004", "Invalid geometry parameter", "The constructor needs a finite value in its supported range.", "height = 0", "Check the named field and use a finite value in range.";
    PREFAB: "E-BUILD-002", "Prefab expansion failed", "Arguments or dimensions could not be evaluated.", "height = 'h/0'", "Check the prefab declaration, numeric arguments and divisors.";
    TERRAIN: "E-TERRAIN-001", "Invalid terrain", "The grid, channel, pad or exclusion cannot be built.", "size=[10,10], resolution=3", "Use whole grid steps, positive river dimensions and simple pad or exclusion polygons that leave terrain to mesh.";
    SCATTER: "E-VEG-001", "Invalid scatter", "Vegetation could not be placed.", "species = 'oak'", "Choose cypress, broadleaf, palm or shrub and check spacing and terrain coverage.";
    MATERIAL: "E-MAT-001", "Unknown material", "No material matches the slot.", "material = 'marbel'", "Use a library key or declare a material with this ID.";
    LOOK: "E-MAT-002", "Invalid lighting", "A preset, date or solar coordinate cannot be resolved.", "preset = 'noon'", "Use golden_hour, midday, overcast or dusk, valid angles, or a date and time with world.origin.";
    FACTOR: "E-MAT-003", "Invalid material", "A material parameter cannot be represented.", "base_color = '#xyz'", "Use #RRGGBB, #RRGGBBAA or linear factors in [0,1] and a positive tile size.";
    NO_BOOL: "W-BOOL-000", "Openings pending", "The current backend records openings without changing the mesh.", "openings = [{kind='rect', ...}]", "Install a boolean backend to cut openings.";
    CACHE: "W-CACHE-001", "Unusable cache entry", "The cache entry failed validation or could not be saved.", "A truncated .bin file", "Rebuild with a writable cache directory. Invalid entries are replaced automatically.";
    MODIFIERS: "W-BUILD-001", "Unapplied modifiers", "The selected backend cannot apply the requested modifiers.", "mirror=['x']", "Remove unsupported decoration or model it as separate geometry.";
    EXPORT: "E-EXPORT-001", "Invalid export", "The scene cannot be encoded as GLB.", "Coincident camera position and target", "Check the named mesh, dimensions and camera parameters.";
    TEXTURE: "W-EXPORT-001", "Texture skipped", "The exporter could not embed the specified texture.", "Missing brick.png", "Supply a readable PNG or JPEG under the asset root.";
    WRITE: "E-ENV-002", "Output unavailable", "The build could not write an output file or create workers.", "Unwritable .vastu/out", "Check permissions, free space and the requested worker count.";
}

impl BuildGraph {
    pub(crate) fn locate(&self, id: &str, mut diagnostic: Diagnostic) -> Diagnostic {
        diagnostic.node = Some(id.into());
        let original = self.origins.get(id).map_or(id, String::as_str);
        if let Some(loc) = self
            .model
            .sources
            .get(original)
            .or_else(|| self.model.sources.get("world"))
        {
            diagnostic.source = Some(SourceLoc {
                file: loc.file.clone(),
                line: loc.line,
                col: loc.col,
            });
        }
        diagnostic
    }

    pub(crate) fn error(&self, id: &str, code: Code, msg: impl ToString) -> Diagnostic {
        self.locate(
            id,
            code.diagnostic("build.toml", "", Some(id), msg.to_string()),
        )
    }
}
