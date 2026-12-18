//! Reconstruct the architectural operands referenced by CutApplied records.

use std::collections::{BTreeMap, BTreeSet};
use vastu_arch as arch;
use vastu_build::{Event, EventKind};
use vastu_mesh::{Material, Mesh, Node, Scene, Transform};
use vastu_schema::{self as schema, SceneModel, Structure};

use crate::ReplayError;

pub(crate) const BEFORE: &str = "__replay/before/";
pub(crate) const CUTTER: &str = "__replay/cutter/";
const HIGHLIGHT: &str = "__replay_highlight";

/// Add pre-cut meshes and cutter volumes to a replay scene.
///
/// The original nodes and their cut meshes remain available for the final state.
/// This uses the opening declarations from the same validated world as the log.
pub fn with_openings(
    mut scene: Scene,
    events: &[Event],
    model: &SceneModel,
) -> Result<Scene, ReplayError> {
    let mut groups = BTreeMap::<&str, BTreeSet<&str>>::new();
    for event in events {
        if let EventKind::CutApplied { cutter } = &event.kind {
            groups
                .entry(event.node.as_str())
                .or_default()
                .insert(cutter);
        }
    }
    if !groups.is_empty() {
        scene.materials.insert(
            HIGHLIGHT.into(),
            Material {
                base_color: [1., 0.41, 0.045, 1.],
                double_sided: true,
                ..Material::default()
            },
        );
    }
    for original in &model.structure {
        if let Structure::Use(use_) = original {
            let prefab = model
                .prefab
                .iter()
                .find(|prefab| prefab.id == use_.template)
                .ok_or_else(|| error(&use_.id, "missing prefab"))?;
            for structure in prefab.expand(use_).map_err(|e| error(&use_.id, e))? {
                add_openings(&mut scene, &mut groups, &structure)?;
            }
        } else {
            add_openings(&mut scene, &mut groups, original)?;
        }
    }
    // Empty scatter batches are legitimate outputs, but carry no drawable placement.
    scene.nodes.retain(|node| !node.instances.is_empty());
    Ok(scene)
}

fn add_openings(
    scene: &mut Scene,
    groups: &mut BTreeMap<&str, BTreeSet<&str>>,
    structure: &Structure,
) -> Result<(), ReplayError> {
    let id = structure.id();
    let Some(cut_ids) = groups.remove(id) else {
        return Ok(());
    };
    let mut assembly = make_assembly(structure)?;
    assembly
        .cutters
        .retain(|cutter| cut_ids.contains(cutter.id.as_str()));
    for &cutter in &cut_ids {
        if !assembly
            .cutters
            .iter()
            .any(|candidate| candidate.id == cutter)
        {
            return Err(error(
                id,
                format!("cutter '{cutter}' is absent from the opening declarations"),
            ));
        }
    }
    for part in assembly.parts {
        if !assembly
            .cutters
            .iter()
            .any(|cutter| cutter.applies_to(&part))
        {
            continue;
        }
        let placement = scene
            .nodes
            .iter()
            .find(|node| node.id == part.id)
            .ok_or_else(|| {
                error(
                    id,
                    format!("cut part '{}' is absent from the scene", part.id),
                )
            })?;
        let mut mesh = part.mesh;
        let tile_m = mesh
            .material_slots
            .first()
            .and_then(|key| scene.materials.get(key))
            .map(|m| m.tile_m)
            .ok_or_else(|| error(id, format!("missing material for '{}'", part.id)))?;
        vastu_geom::box_uv(&mut mesh, tile_m.into()).map_err(|e| error(id, e))?;
        add_mesh(
            scene,
            format!("{BEFORE}{}", part.id),
            mesh,
            placement.instances.clone(),
        )?;
    }
    for cutter in assembly.cutters {
        let mut mesh = cutter.mesh;
        mesh.material_slots = vec![HIGHLIGHT.into()];
        mesh.triangle_slots.clear();
        add_mesh(
            scene,
            format!("{CUTTER}{}", cutter.id),
            mesh,
            vec![Transform::IDENTITY],
        )?;
    }
    Ok(())
}

fn add_mesh(
    scene: &mut Scene,
    id: String,
    mesh: Mesh,
    instances: Vec<Transform>,
) -> Result<(), ReplayError> {
    if scene.meshes.contains_key(&id) || scene.nodes.iter().any(|node| node.id == id) {
        return Err(error(&id, "reserved replay geometry ID is already used"));
    }
    scene.meshes.insert(id.clone(), mesh);
    scene.nodes.push(Node {
        mesh: id.clone(),
        id,
        instances,
    });
    Ok(())
}

fn make_assembly(s: &Structure) -> Result<arch::Built, ReplayError> {
    let fail = |e: arch::ArchError| error(s.id(), e);
    let id = s.id().to_owned();
    let material = s.material().unwrap_or("white_marble").to_owned();
    let position = s.position().unwrap_or_default();
    let rotation = s.rotation().unwrap_or_default();
    // These parameter conversions mirror the build architecture backend.
    let mut built = match s {
        Structure::Box { size, .. } => {
            let params = arch::BoxParams {
                id,
                material,
                size: *size,
                position,
                rotation_z: rotation,
            };
            let mut built = arch::build_box_structure(&params).map_err(fail)?;
            add_cutters(&mut built, (&params).into(), s, 0.)?;
            built
        }
        Structure::OctagonHall {
            half_width,
            chamfer,
            z0,
            height,
            pishtaq,
            ..
        } => {
            let pishtaq = pishtaq
                .as_ref()
                .map(|p| {
                    Ok::<_, ReplayError>(arch::PishtaqParams {
                        faces: face(s.id(), &p.faces, rotation)?,
                        width: p.width,
                        height: p.height,
                        projection: p.projection,
                    })
                })
                .transpose()?;
            let params = arch::OctagonHallParams {
                id,
                material,
                half_width: *half_width,
                chamfer: *chamfer,
                z0: z0 + position[2],
                height: *height,
                pishtaq,
            };
            let mut built = arch::build_octagon_hall(&params).map_err(fail)?;
            add_cutters(&mut built, (&params).into(), s, rotation)?;
            let placement = Transform::translation([position[0], position[1], 0.])
                .mul(&Transform::rotation_z_deg(rotation));
            for part in &mut built.parts {
                part.mesh.transform(&placement);
            }
            for cutter in &mut built.cutters {
                cutter.mesh.transform(&placement);
            }
            built
        }
        _ => {
            return Err(error(
                &id,
                "only box and octagon_hall expose facade cutting geometry",
            ));
        }
    };
    let (array, mirror) = s.repetition();
    if let Some(array) = array {
        let step = match (array.spacing, array.angle) {
            (Some(x), None) => arch::ArrayStep::Spacing([x, 0., 0.]),
            (None, Some(angle)) => arch::ArrayStep::Angle(angle),
            _ => return Err(error(s.id(), "array needs one spacing or angle")),
        };
        built = arch::array(&built, array.count as usize, step).map_err(fail)?;
    }
    if !mirror.is_empty() {
        let axes: Vec<_> = mirror
            .iter()
            .map(|axis| match axis {
                schema::Axis::X => "x",
                schema::Axis::Y => "y",
                schema::Axis::Z => "z",
            })
            .collect();
        built = arch::mirror(&built, axes).map_err(fail)?;
    }
    Ok(built)
}

fn face(id: &str, value: &str, rotation: f64) -> Result<arch::FaceSel, ReplayError> {
    use arch::{Face::*, FaceSel::*};
    Ok(match value {
        "all" => All,
        "cardinal" => Cardinal,
        "south" => Named(South),
        "east" => Named(East),
        "north" => Named(North),
        "west" => Named(West),
        "ne" => Named(Ne),
        "nw" => Named(Nw),
        "se" => Named(Se),
        "sw" => Named(Sw),
        _ => {
            let angle = value
                .strip_prefix("angle(")
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .ok_or_else(|| error(id, format!("unknown face '{value}'")))?;
            Angle(angle - rotation)
        }
    })
}

fn add_cutters(
    built: &mut arch::Built,
    target: arch::OpeningTarget<'_>,
    s: &Structure,
    rotation: f64,
) -> Result<(), ReplayError> {
    for (i, o) in s.openings().iter().enumerate() {
        let array = o
            .array
            .as_ref()
            .map(|a| {
                Ok::<_, ReplayError>(arch::OpeningArray {
                    count: a.count as usize,
                    spacing: a
                        .spacing
                        .ok_or_else(|| error(s.id(), "opening array needs spacing"))?,
                })
            })
            .transpose()?;
        let spec = arch::OpeningSpec {
            id: o.id.clone().unwrap_or_else(|| format!("opening_{}", i + 1)),
            kind: match o.kind {
                schema::OpeningKind::Rect => arch::OpeningKind::Rect,
                schema::OpeningKind::RoundArch => arch::OpeningKind::RoundArch,
                schema::OpeningKind::PointedArch => arch::OpeningKind::PointedArch,
            },
            face: face(s.id(), &o.face, rotation)?,
            width: o.width,
            z0: o.z0,
            spring: o.spring,
            depth: o.depth,
            offsets: o.offsets.clone().unwrap_or_default(),
            levels: o.levels.clone().unwrap_or_default(),
            array,
            frame_steps: o
                .frame_steps
                .iter()
                .flatten()
                .map(|f| arch::FrameStep {
                    width: f.width,
                    depth: f.depth,
                })
                .collect(),
            hood: o.hood.as_ref().map(|h| arch::Hood {
                radius: h.radius,
                center_depth: h.center_depth,
            }),
        };
        built
            .cutters
            .extend(arch::openings(target, &spec).map_err(|e| error(s.id(), e))?);
    }
    Ok(())
}

fn error(node: &str, message: impl ToString) -> ReplayError {
    ReplayError::Opening {
        node: node.into(),
        message: message.to_string(),
    }
}
