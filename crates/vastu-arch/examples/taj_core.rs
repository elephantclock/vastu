//! Export the uncut Taj core and its subtraction volumes as separate OBJs.
//! Run `cargo run -p vastu-arch --example taj_core -- parts.obj cutters.obj`.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use vastu_arch::*;
use vastu_geom::{box_uv, compute_normals_split, frustum, lathe, named_profile, smooth_profile};
use vastu_mesh::{Mesh, Transform};

const MARBLE: &str = "white_marble";

fn plinth() -> Result<Built, ArchError> {
    let p = BoxParams {
        id: "plinth".into(),
        material: MARBLE.into(),
        size: [95.5, 95.5, 7.],
        position: [0.; 3],
        rotation_z: 0.,
    };
    let row = OpeningSpec {
        id: "arches".into(),
        kind: OpeningKind::PointedArch,
        face: FaceSel::All,
        width: 2.6,
        z0: 1.6,
        spring: 4.4,
        depth: [-1., 0.45],
        offsets: vec![],
        levels: vec![],
        array: Some(OpeningArray {
            count: 21,
            spacing: 4.2,
        }),
        frame_steps: vec![],
        hood: None,
    };
    let mut built = build_box_structure(&p)?;
    built.cutters = openings(&p, &row)?;
    Ok(built)
}

fn mausoleum() -> Result<Built, ArchError> {
    let hall = OctagonHallParams {
        id: "mausoleum".into(),
        material: MARBLE.into(),
        half_width: 28.5,
        chamfer: 12.,
        z0: 7.,
        height: 26.,
        pishtaq: Some(PishtaqParams {
            faces: FaceSel::Cardinal,
            width: 24.,
            height: 31.5,
            projection: 0.6,
        }),
    };
    let iwan = OpeningSpec {
        id: "iwan".into(),
        kind: OpeningKind::PointedArch,
        face: FaceSel::Cardinal,
        width: 16.,
        z0: 8.,
        spring: 22.,
        depth: [-2., 5.],
        offsets: vec![],
        levels: vec![],
        array: None,
        frame_steps: vec![
            FrameStep {
                width: 17.4,
                depth: 0.25,
            },
            FrameStep {
                width: 16.7,
                depth: 0.48,
            },
        ],
        hood: Some(Hood {
            radius: Some(6.6),
            center_depth: Some(3.),
        }),
    };
    let mut built = build_octagon_hall(&hall)?;
    built.cutters = openings(&hall, &iwan)?;
    Ok(built)
}

fn minarets() -> Result<Built, ArchError> {
    let scale = 0.62;
    let tower = TowerParams {
        id: "minaret_ne".into(),
        material: MARBLE.into(),
        position: [43., 43., 7.],
        base_radius: 3.1,
        top_radius: 2.35,
        height: 32.,
        balconies: vec![16., 27., 39.],
        segments: 64,
        cap: Some(KioskParams {
            id: "chhatri".into(),
            material: MARBLE.into(),
            position: [0.; 3],
            columns: 8,
            radius: 3.7 * scale,
            height: 4.4 * scale,
            dome: Profile::Onion,
            dome_height: 6.3 * scale,
            finial: true,
        }),
    };
    mirror(&build_tower(&tower)?, ["x", "y"])
}

fn roof() -> Result<Built, vastu_geom::GeomError> {
    // Appendix A places the dome base at 40 m and the finial tip at 73 m.
    // A short drum bridges the hall roof at 33 m to the dome.
    let controls = named_profile(Profile::Onion, 24., 14.9);
    let drum = frustum(11.5, 11.5, 7., 96)?;
    let dome = lathe(&smooth_profile(&controls, 8)?, 96)?;
    let finial = lathe(
        &[
            [0.9, 0.],
            [0.35, 1.],
            [1., 2.],
            [0.35, 3.],
            [0.7, 4.],
            [0.25, 5.],
            [0., 9.],
        ],
        48,
    )?;
    let mut built = Built::default();
    for (id, mut mesh, z, material) in [
        ("drum", drum, 33., MARBLE),
        ("dome", dome, 40., MARBLE),
        ("finial", finial, 64., "gold"),
    ] {
        mesh.transform(&Transform::translation([0., 0., z]));
        compute_normals_split(&mut mesh, 32.)?;
        box_uv(&mut mesh, 1.)?;
        mesh.material_slots.push(material.into());
        built.parts.push(Part {
            id: id.into(),
            mesh,
            cut: false,
        });
    }
    Ok(built)
}

fn write_obj<'a>(
    path: &Path,
    objects: impl Iterator<Item = (&'a str, &'a Mesh)>,
) -> io::Result<()> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(file, "# Vastu Taj core, metres, +Z up")?;
    let mut base = 1usize;
    for (id, mesh) in objects {
        writeln!(file, "o {id}")?;
        if let Some(slot) = mesh.material_slots.first() {
            writeln!(file, "usemtl {slot}")?;
        }
        for [x, y, z] in &mesh.positions {
            writeln!(file, "v {x} {y} {z}")?;
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| base + i as usize);
            writeln!(file, "f {a} {b} {c}")?;
        }
        base += mesh.vertex_count();
    }
    file.flush()
}

fn run() -> Result<(), Box<dyn Error>> {
    let paths: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [parts, cutters] = paths.as_slice() else {
        return Err("E-ARGS at taj_core: supply paths for parts.obj and cutters.obj".into());
    };
    if parts == cutters {
        return Err("E-ARGS at taj_core: choose distinct output paths".into());
    }
    let world = [plinth()?, mausoleum()?, roof()?, minarets()?];
    let file_error = |path: &Path, err: io::Error| {
        format!(
            "E-IO at {}: {err}. Choose a writable OBJ path",
            path.display()
        )
    };
    write_obj(
        parts,
        world
            .iter()
            .flat_map(|b| &b.parts)
            .map(|p| (p.id.as_str(), &p.mesh)),
    )
    .map_err(|err| file_error(parts, err))?;
    write_obj(
        cutters,
        world
            .iter()
            .flat_map(|b| &b.cutters)
            .map(|c| (c.id.as_str(), &c.mesh)),
    )
    .map_err(|err| file_error(cutters, err))?;
    Ok(())
}

fn main() -> ExitCode {
    let result = run();
    println!(
        r#"{{"schema_version":1,"command":"taj_core","ok":{}}}"#,
        result.is_ok()
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
