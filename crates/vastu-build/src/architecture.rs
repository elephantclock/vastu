//! Conversion between scene parameters and independent architectural solids.
use crate::{
    CutBackend, Diag, GeometryBackend, NodeCtx, NodeOutput, StructureBackend, backend::material,
    diagnostics as diag,
};
use vastu_arch as arch;
use vastu_core as core;
use vastu_mesh::{Mesh, Transform};
use vastu_schema::{self as schema, NamedProfile, Profile, SceneModel, Structure};

pub(crate) struct Architecture<'a>(pub &'a SceneModel);
pub(crate) struct Booleans;

fn invalid(message: impl ToString) -> Diag {
    diag::INVALID_ARCH.diagnostic("world.toml", "", None, message.to_string())
}

fn face(value: &str, rotation: f64) -> Result<arch::FaceSel, Diag> {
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
                .ok_or_else(|| {
                    invalid(format!(
                        "unknown face '{value}', use a compass side or angle(degrees)"
                    ))
                })?;
            Angle(angle - rotation)
        }
    })
}

fn openings(
    built: &mut arch::Built,
    target: arch::OpeningTarget<'_>,
    s: &Structure,
    rotation: f64,
) -> Result<(), Diag> {
    for (i, o) in s.openings().iter().enumerate() {
        let array = match &o.array {
            None => None,
            Some(a) => Some(arch::OpeningArray {
                count: a.count as usize,
                spacing: a
                    .spacing
                    .ok_or_else(|| invalid("use spacing for an opening array"))?,
            }),
        };
        let spec = arch::OpeningSpec {
            id: o.id.clone().unwrap_or_else(|| format!("opening_{}", i + 1)),
            kind: match o.kind {
                schema::OpeningKind::Rect => arch::OpeningKind::Rect,
                schema::OpeningKind::RoundArch => arch::OpeningKind::RoundArch,
                schema::OpeningKind::PointedArch => arch::OpeningKind::PointedArch,
            },
            face: face(&o.face, rotation)?,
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
            .extend(arch::openings(target, &spec).map_err(invalid)?);
    }
    Ok(())
}

fn kiosk(s: &Structure, scale: f64, fallback: &str) -> Result<arch::KioskParams, Diag> {
    let Structure::Kiosk {
        id,
        columns,
        radius,
        height,
        dome,
        dome_height,
        finial,
        ..
    } = s
    else {
        return Err(invalid("a tower cap must reference a single kiosk"));
    };
    let dome = match dome {
        Profile::Named(NamedProfile::Onion) => arch::Profile::Onion,
        Profile::Named(NamedProfile::Bell) => arch::Profile::Bell,
        Profile::Named(NamedProfile::Bulb) => arch::Profile::Bulb,
        Profile::Named(NamedProfile::Cone) => arch::Profile::Cone,
        Profile::Points(_) => return Err(invalid("choose a named dome profile for a kiosk")),
    };
    if finial.as_deref().is_some_and(|m| m != "gold") {
        return Err(invalid("use a gold finial or omit finial"));
    }
    Ok(arch::KioskParams {
        id: id.clone(),
        material: s.material().unwrap_or(fallback).into(),
        position: [0.; 3],
        columns: *columns as usize,
        radius: radius * scale,
        height: height.unwrap_or(*radius) * scale,
        dome,
        dome_height: dome_height.unwrap_or(*radius) * scale,
        finial: finial.is_some(),
    })
}

// Cap declarations are inputs even when the tower itself came from a prefab.
pub(crate) fn cap_source<'a>(
    model: &'a SceneModel,
    s: &Structure,
) -> Option<(Option<&'a schema::Prefab>, Option<&'a Structure>)> {
    let Structure::Tower { cap: Some(c), .. } = s else {
        return None;
    };
    Some((
        model.prefab.iter().find(|p| p.id == c.template),
        model.structure.iter().find(|p| p.id() == c.template),
    ))
}

fn cap(
    model: &SceneModel,
    s: &Structure,
    material: &str,
) -> Result<Option<arch::KioskParams>, Diag> {
    let Structure::Tower { cap: Some(c), .. } = s else {
        return Ok(None);
    };
    let scale = c.s.unwrap_or(1.);
    let k = match cap_source(model, s) {
        Some((Some(p), _)) => {
            let instance = schema::PrefabUse {
                id: c.template.clone(),
                template: c.template.clone(),
                position: None,
                rotation: None,
                material: None,
                params: if p.params.is_empty() {
                    Default::default()
                } else {
                    [("s".into(), scale)].into()
                },
            };
            let expanded = p.expand(&instance).map_err(invalid)?;
            let [child] = expanded.as_slice() else {
                return Err(invalid("use a single kiosk for the cap prefab"));
            };
            kiosk(
                child,
                if p.params.is_empty() { scale } else { 1. },
                material,
            )?
        }
        Some((_, Some(child))) => kiosk(child, scale, material)?,
        _ => return Err(invalid(format!("unknown kiosk cap '{}'", c.template))),
    };
    Ok(Some(k))
}

fn repeat(s: &Structure, mut built: arch::Built) -> Result<arch::Built, Diag> {
    let (array, mirror) = s.repetition();
    if let Some(a) = array {
        let step = match (a.spacing, a.angle) {
            (Some(x), None) => arch::ArrayStep::Spacing([x, 0., 0.]),
            (None, Some(deg)) => arch::ArrayStep::Angle(deg),
            _ => return Err(invalid("set spacing or angle for array")),
        };
        built = arch::array(&built, a.count as usize, step).map_err(invalid)?;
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
        built = arch::mirror(&built, axes).map_err(invalid)?;
    }
    Ok(built)
}

fn hall(s: &Structure, material: &str, elevation: f64, rotation: f64) -> Result<arch::Built, Diag> {
    let Structure::OctagonHall {
        half_width,
        chamfer,
        z0,
        height,
        pishtaq,
        ..
    } = s
    else {
        return Err(invalid("expected octagon_hall"));
    };
    let pishtaq = if let Some(p) = pishtaq {
        Some(arch::PishtaqParams {
            faces: face(&p.faces, rotation)?,
            width: p.width,
            height: p.height,
            projection: p.projection,
        })
    } else {
        None
    };
    let params = arch::OctagonHallParams {
        id: s.id().into(),
        material: material.into(),
        half_width: *half_width,
        chamfer: *chamfer,
        z0: z0 + elevation,
        height: *height,
        pishtaq,
    };
    let mut built = arch::build_octagon_hall(&params).map_err(invalid)?;
    openings(&mut built, (&params).into(), s, rotation)?;
    Ok(built)
}

impl StructureBackend for Architecture<'_> {
    fn build(&self, s: &Structure, ctx: &NodeCtx<'_>) -> Result<NodeOutput, Diag> {
        let id = s.id().to_owned();
        let key = s.material().unwrap_or("white_marble");
        material(&id, key, ctx.materials)?;
        let position = s.position().unwrap_or_default();
        let rotation = s.rotation().unwrap_or_default();
        let mut placement =
            Transform::translation(position).mul(&Transform::rotation_z_deg(rotation));
        if !s.openings().is_empty()
            && !matches!(s, Structure::Box { .. } | Structure::OctagonHall { .. })
        {
            return Err(invalid("openings require a box or octagon_hall facade"));
        }
        let mut built = match s {
            Structure::Box { size, .. } => {
                let p = arch::BoxParams {
                    id,
                    material: key.into(),
                    size: *size,
                    position,
                    rotation_z: rotation,
                };
                let mut b = arch::build_box_structure(&p).map_err(invalid)?;
                openings(&mut b, (&p).into(), s, 0.)?;
                placement = Transform::IDENTITY;
                b
            }
            Structure::OctagonHall { .. } => {
                // Opening sills and springs already use absolute elevations.
                placement.cols[3][2] = 0.;
                hall(s, key, position[2], rotation)?
            }
            Structure::Tower {
                base_radius,
                top_radius,
                height,
                balconies,
                ..
            } => {
                let cap = cap(self.0, s, key)?;
                arch::build_tower(&arch::TowerParams {
                    id,
                    material: key.into(),
                    position: [0.; 3],
                    base_radius: *base_radius,
                    top_radius: *top_radius,
                    height: *height,
                    segments: 64,
                    cap,
                    balconies: balconies
                        .iter()
                        .flatten()
                        .map(|z| z - position[2])
                        .collect(),
                })
                .map_err(invalid)?
            }
            Structure::Kiosk { .. } => arch::build_kiosk(&kiosk(s, 1., key)?).map_err(invalid)?,
            Structure::Wall {
                points,
                path,
                height,
                thickness,
                crenellation,
                ..
            } => {
                let path = points
                    .as_ref()
                    .or_else(|| path.as_ref().and_then(|id| ctx.paths.get(id)))
                    .ok_or_else(|| invalid("provide a wall path or inline points"))?;
                arch::build_wall(&arch::WallParams {
                    id,
                    material: key.into(),
                    path: path.clone(),
                    height: *height,
                    thickness: *thickness,
                    crenellation: crenellation.as_ref().map(|c| arch::Crenellation {
                        merlon_width: c.merlon_width,
                        gap: c.gap,
                        height: c.height,
                    }),
                })
                .map_err(invalid)?
            }
            Structure::Stairs {
                width,
                rise,
                run,
                count,
                ..
            } => arch::build_stairs(&arch::StairsParams {
                id,
                material: key.into(),
                position: [0.; 3],
                rotation: 0.,
                width: *width,
                rise: *rise,
                run: *run,
                count: *count as usize,
            })
            .map_err(invalid)?,
            _ => {
                let output = GeometryBackend.build(s, ctx)?;
                if !s.has_modifiers() {
                    return Ok(output);
                }
                placement = Transform::IDENTITY;
                arch::Built {
                    parts: vec![arch::Part {
                        id,
                        mesh: output.mesh,
                        cut: false,
                    }],
                    cutters: vec![],
                }
            }
        };
        if placement != Transform::IDENTITY {
            for part in &mut built.parts {
                part.mesh.transform(&placement);
            }
            for cutter in &mut built.cutters {
                cutter.mesh.transform(&placement);
            }
        }
        let built = repeat(s, built)?;
        Ok(NodeOutput {
            assembly: Some(built),
            modifiers_pending: s.has_decoration(),
            ..Default::default()
        })
    }
}

impl CutBackend for Booleans {
    fn subtract_many(
        &self,
        target: Mesh,
        cutters: Vec<(String, Mesh)>,
    ) -> Result<(Mesh, Vec<Diag>), Diag> {
        use vastu_csg::{CsgError, Cutter};
        let cutters: Vec<_> = cutters
            .into_iter()
            .map(|(id, mesh)| Cutter { id, mesh })
            .collect();
        let out = vastu_csg::subtract_many(&target, &cutters).map_err(|e| {
            let code = match &e {
                CsgError::NonWatertight(_) => core::LEAK,
                CsgError::Invalid(_) => diag::BOOL_INPUT,
                CsgError::Degenerate(..) => diag::BOOL_FACE,
                CsgError::Volume(_) => diag::BOOL_VOLUME,
            };
            let ids = match &e {
                CsgError::NonWatertight(d) if d.cutter.is_some() => {
                    d.cutter.clone().unwrap_or_default()
                }
                _ => cutters
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            code.diagnostic("world.toml", "", None, format!("{ids}: {e}"))
        })?;
        let diagnostics = out
            .diagnostics
            .into_iter()
            .map(|d| core::NO_CUT.diagnostic("world.toml", "", d.cutter.as_deref(), d.message))
            .collect();
        Ok((out.mesh, diagnostics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_diagnostics_name_the_cutter() {
        let target = vastu_geom::boxed([2.; 3], [0.; 3], 0.).unwrap();
        let mut miss = target.clone();
        miss.transform(&Transform::translation([10., 0., 0.]));
        let id = "hall/openings/arch/south";
        let (_, warnings) = Booleans
            .subtract_many(target.clone(), vec![(id.into(), miss)])
            .unwrap();
        assert_eq!(warnings[0].code, "W-BOOL-001");
        assert_eq!(warnings[0].node.as_deref(), Some(id));

        let mut broken = target.clone();
        broken.indices.truncate(broken.indices.len() - 3);
        let error = Booleans
            .subtract_many(target, vec![(id.into(), broken)])
            .unwrap_err();
        assert_eq!(error.code, "E-BOOL-002");
        assert!(error.message.contains(id) && error.message.contains("faces"));
        assert!(error.fix.is_some());
    }
}
