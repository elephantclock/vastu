//! Run with `cargo run -p vastu-veg --example tree_gallery -- trees.obj`.
//! Coordinates are metres, Z up. Assign Vastu library materials by slot name.

use std::{
    env,
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use vastu_veg::{Lod, Species, tree_mesh};

#[derive(Debug, thiserror::Error)]
enum GalleryError {
    #[error(
        "E-VEG-OBJ-001 at tree_gallery arguments. Pass one nonempty output path, e.g. trees.obj."
    )]
    Usage,
    #[error("E-VEG-OBJ-002 at {0}: {1}. Check the output directory, permissions and free space.")]
    Write(PathBuf, #[source] io::Error),
}

fn write_gallery(mut out: impl Write) -> io::Result<()> {
    writeln!(out, "# Vastu tree gallery, metres, Z up")?;
    let mut base = 1;
    for (species, x_offset) in [
        (Species::Cypress, -10.),
        (Species::Broadleaf, -3.),
        (Species::Palm, 6.),
        (Species::Shrub, 11.),
    ] {
        let tree = tree_mesh(species, 47, Lod::Detailed);
        let mesh = &tree.lods[0];
        writeln!(out, "o {species:?}")?;
        for &[x, y, z] in &mesh.positions {
            writeln!(out, "v {} {y} {z}", x + x_offset)?;
        }
        for &[x, y, z] in &mesh.normals {
            writeln!(out, "vn {x} {y} {z}")?;
        }
        for (slot, name) in mesh.material_slots.iter().enumerate() {
            writeln!(out, "usemtl {name}")?;
            for (i, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                if usize::from(mesh.slot_of(i)) == slot {
                    let [a, b, c] = tri.map(|index| base + index);
                    writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}")?;
                }
            }
        }
        base += mesh.vertex_count() as u32;
    }
    out.flush()
}

fn run(args: &[PathBuf]) -> Result<(), GalleryError> {
    let [path] = args else {
        return Err(GalleryError::Usage);
    };
    if path == Path::new("") {
        return Err(GalleryError::Usage);
    }
    File::create(path)
        .and_then(|file| write_gallery(BufWriter::new(file)))
        .map_err(|err| GalleryError::Write(path.clone(), err))
}

fn main() -> ExitCode {
    let paths: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let result = run(&paths);
    let ok = result.is_ok();
    if let Err(error) = result {
        eprintln!("{error}");
    }
    println!(r#"{{"schema_version":1,"command":"tree_gallery","ok":{ok}}}"#);
    ExitCode::from(u8::from(!ok))
}

#[test]
fn invalid_output_is_diagnosed() {
    assert!(matches!(run(&[]), Err(GalleryError::Usage)));
    assert!(matches!(run(&[PathBuf::new()]), Err(GalleryError::Usage)));
    assert!(matches!(run(&[".".into()]), Err(GalleryError::Write(..))));
}
