//! Detailed building solids in metres, +Z up. The input is the resolved BIM,
//! with references and room boundaries checked by `vastu-schema`.

mod details;
mod floors;
mod frame;
mod services;
mod walls;

use glam::DVec2 as V;
use std::collections::BTreeMap;
use vastu_bim::{self as bim, Building, P2, P3};
use vastu_csg::Cutter;
use vastu_mesh::{Material, Mesh, Node, Scene, Transform};

/// A construction failure, located on a BIM element.
#[derive(Debug, thiserror::Error)]
#[error("{node}: {cause}")]
pub struct Error {
    /// Scene path of the failing element.
    pub node: String,
    /// Underlying error and correction.
    #[source]
    pub cause: Failure,
}

/// Reasons a building solid could not be emitted.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// Invalid dimensions or polygon.
    #[error(transparent)]
    Geometry(#[from] vastu_geom::GeomError),
    /// Invalid operands or result.
    #[error(transparent)]
    Cut(#[from] vastu_csg::CsgError),
    /// Missing reference, invalid or unsupported assembly.
    #[error("{0}")]
    Invalid(String),
    /// Unresolved surface.
    #[error("unknown material '{0}'. Use a library key or declare the material.")]
    Material(String),
}
type Result<T> = std::result::Result<T, Failure>;
type Materials = BTreeMap<String, Material>;

/// Compile a validated model into a self-contained scene using the supplied library.
/// Mesh positions are world coordinates. Each independently closed part has one placement.
pub fn compile(b: &Building, materials: &Materials) -> std::result::Result<Scene, Error> {
    let mut output = Output {
        scene: Scene {
            name: b.name.clone(),
            ..Default::default()
        },
        materials,
    };
    macro_rules! build {
        ($collection:ident,$prefix:literal,$builder:path) => {
            for element in &b.$collection {
                let node = format!("{}/{}", $prefix, element.id);
                $builder(&mut output, b, element, &node).map_err(|cause| Error { node, cause })?;
            }
        };
    }
    build!(walls, "wall", walls::wall);
    build!(doors, "door", details::door);
    build!(windows, "window", details::window);
    build!(slabs, "slab", floors::slab);
    build!(roofs, "roof", floors::roof);
    build!(rooms, "room", floors::room);
    build!(stairs, "stair", floors::stair);
    build!(fixtures, "fixture", details::fixture);
    build!(equipment, "equipment", details::equipment);
    build!(devices, "device", details::device);
    services::services(&mut output, b).map_err(|cause| Error {
        node: "pipe".into(),
        cause,
    })?;
    if let Some(s) = &b.structure {
        macro_rules! members {
            ($collection:ident,$prefix:literal,$builder:path) => {
                for element in &s.$collection {
                    let node = format!("{}/{}", $prefix, element.id);
                    $builder(&mut output, element, &node).map_err(|cause| Error { node, cause })?;
                }
            };
        }
        members!(footings, "footing", frame::footing);
        members!(columns, "column", frame::column);
        members!(beams, "beam", frame::beam);
    }
    Ok(output.scene)
}

struct Output<'a> {
    scene: Scene,
    materials: &'a Materials,
}
impl Output<'_> {
    fn add(&mut self, id: &str, mut mesh: Mesh, pose: Transform) -> Result<()> {
        if self.scene.meshes.contains_key(id) {
            return Err(Failure::Invalid(format!(
                "duplicate part {id}. Rename the element."
            )));
        }
        mesh.transform(&pose);
        if !vastu_geom::is_watertight(&mesh) || vastu_geom::signed_volume(&mesh) <= 0. {
            return Err(Failure::Invalid(format!(
                "invalid solid {id}. Check dimensions and junctions."
            )));
        }
        vastu_geom::compute_normals_split(&mut mesh, 30.)?;
        vastu_geom::box_uv(&mut mesh, 1.)?;
        for name in &mesh.material_slots {
            let mat = self
                .materials
                .get(name)
                .ok_or_else(|| Failure::Material(name.clone()))?;
            self.scene
                .materials
                .entry(name.clone())
                .or_insert_with(|| mat.clone());
        }
        // A corner on a layer boundary can belong to two different tile scales.
        let mut scaled = Mesh {
            material_slots: mesh.material_slots.clone(),
            triangle_slots: mesh.triangle_slots.clone(),
            ..Default::default()
        };
        for (i, &vertex) in mesh.indices.iter().enumerate() {
            let tile = self.materials[&mesh.material_slots[mesh.slot_of(i / 3) as usize]].tile_m;
            scaled.indices.push(i as u32);
            scaled.positions.push(mesh.positions[vertex as usize]);
            scaled.normals.push(mesh.normals[vertex as usize]);
            scaled
                .uvs
                .push(mesh.uvs[vertex as usize].map(|uv| uv / tile));
        }
        self.scene.meshes.insert(id.into(), scaled);
        self.scene.nodes.push(Node {
            id: id.into(),
            mesh: id.into(),
            instances: vec![Transform::IDENTITY],
        });
        Ok(())
    }

    fn block(&mut self, id: &str, pose: Transform, material: &str, min: P3, max: P3) -> Result<()> {
        self.add(id, block(min, max, material)?, pose)
    }
}

fn level<'a>(b: &'a Building, id: &str) -> Result<&'a bim::Level> {
    b.levels
        .iter()
        .find(|l| l.id == id)
        .ok_or_else(|| Failure::Invalid(format!("declare level '{id}'")))
}
fn wall_type<'a>(b: &'a Building, w: &bim::Wall) -> Result<&'a bim::WallType> {
    b.wall_types
        .iter()
        .find(|t| t.id == w.wall_type)
        .ok_or_else(|| Failure::Invalid(format!("declare wall type '{}'", w.wall_type)))
}
fn at([x, y]: P2, z: f64, angle: f64) -> Transform {
    Transform::translation([x, y, z]).mul(&Transform::rotation_z_deg(angle))
}
fn prism(points: &[P2], bottom: f64, top: f64, material: &str) -> Result<Mesh> {
    let mut m = vastu_geom::prism(points, top - bottom)?;
    m.material_slots.push(material.into());
    for p in &mut m.positions {
        p[2] += bottom;
    }
    Ok(m)
}
fn block([x, y, z]: P3, [u, v, w]: P3, material: &str) -> Result<Mesh> {
    if u <= x || v <= y {
        return Err(Failure::Invalid(
            "collapsed block. Increase the clear dimensions.".into(),
        ));
    }
    prism(&[[x, y], [u, y], [u, v], [x, v]], z, w, material)
}

fn subtract(mesh: Mesh, cutters: Vec<Cutter>) -> Result<Mesh> {
    if cutters.is_empty() {
        return Ok(mesh);
    }
    let result = vastu_csg::subtract_many(&mesh, &cutters)?;
    if let Some(issue) = result.diagnostics.first() {
        return Err(Failure::Invalid(issue.to_string()));
    }
    Ok(result.mesh)
}

#[cfg(test)]
mod tests;
