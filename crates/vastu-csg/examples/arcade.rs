//! Run with `cargo run -p vastu-csg --release --example arcade -- wall.obj`.
mod support;

use std::collections::BTreeMap;
use std::io::{self, BufWriter, Write};
use vastu_mesh::Mesh;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("usage: arcade OUTPUT.obj")?;
    let (wall, cutters) = support::arcade();
    let result = vastu_csg::subtract_many(&wall, &cutters)?;
    for warning in result.diagnostics {
        eprintln!("{warning}");
    }
    let file = std::fs::File::create(path)?;
    write_obj(&result.mesh, BufWriter::new(file))?;
    Ok(())
}

fn write_obj(mesh: &Mesh, mut out: impl Write) -> io::Result<()> {
    // OBJ position indices can be shared across every flat-normal seam.
    let mut indices = BTreeMap::new();
    let mut remap = Vec::with_capacity(mesh.vertex_count());
    for &[x, y, z] in &mesh.positions {
        let key = [x, y, z].map(|x| (x + 0.0).to_bits());
        let next = indices.len() + 1;
        let index = *indices.entry(key).or_insert(next);
        if index == next {
            writeln!(out, "v {x} {y} {z}")?;
        }
        remap.push(index);
    }
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|i| remap[i as usize]);
        writeln!(out, "f {a} {b} {c}")?;
    }
    out.flush()
}
