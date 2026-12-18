use crate::{BuildGraph, plan::seed};
use std::sync::OnceLock;
use vastu_mesh::{Mesh, Transform};
use vastu_schema::{Scatter, Terrain};
use vastu_terrain::{self as terrain, Heightfield, TerrainSpec};
use vastu_veg::{self as veg, Species};

/// On a warm terrain hit there is no reason to reconstruct a heightfield
/// unless some placement actually needs new elevation samples.
#[derive(Default)]
pub(crate) struct Ground(OnceLock<Result<(TerrainSpec, Heightfield), String>>);

impl Ground {
    fn get(&self, graph: &BuildGraph) -> Result<&(TerrainSpec, Heightfield), String> {
        self.0
            .get_or_init(|| {
                let t = graph
                    .model
                    .terrain
                    .as_ref()
                    .ok_or("missing terrain specification")?;
                let spec = specification(graph, t)?;
                let field = terrain::build_heightfield(&spec).map_err(|e| e.to_string())?;
                Ok((spec, field))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub fn meshes(&self, graph: &BuildGraph) -> Result<(Mesh, Option<Mesh>), String> {
        let (spec, field) = self.get(graph)?;
        let mut land = terrain::heightfield_to_mesh(field, 1).map_err(|e| e.to_string())?;
        if let Some(t) = graph
            .model
            .terrain
            .as_ref()
            .filter(|t| !t.exclude.is_empty())
        {
            let footprints: Vec<_> = t.exclude.iter().map(|e| e.polygon.clone()).collect();
            land = vastu_geom::exclude_xy(&land, &footprints)
                .map_err(|e| format!("terrain.exclude: {e}"))?;
        }
        let water = if spec.rivers.is_empty() {
            None
        } else {
            Some(terrain::river_water_mesh(spec, field).map_err(|e| e.to_string())?)
        };
        Ok((land, water))
    }

    pub fn place(
        &self,
        graph: &BuildGraph,
        scatter: &Scatter,
        height: f64,
    ) -> Result<Vec<Transform>, String> {
        let mut transforms = placements(graph, scatter, height)?;
        if transforms.is_empty() {
            return Err("scatter produced no instances".into());
        }
        if graph.model.terrain.is_some() {
            let (_, field) = self.get(graph)?;
            for t in &mut transforms {
                let [x, y, _, _] = t.cols[3];
                t.cols[3][2] = field.height_at(x, y).map_err(|e| e.to_string())?;
            }
        }
        Ok(transforms)
    }
}

fn specification(graph: &BuildGraph, t: &Terrain) -> Result<TerrainSpec, String> {
    let noise = terrain::Noise {
        seed: seed(graph.model.world.seed, "terrain"),
        amplitude: t.noise.as_ref().map_or(0., |n| n.amplitude),
        wavelength: t.noise.as_ref().map_or(1., |n| n.wavelength),
        octaves: t
            .noise
            .as_ref()
            .map_or(Ok(1), |n| u8::try_from(n.octaves))
            .map_err(|_| "use 1 to 32 noise octaves")?,
    };
    let pads = t
        .pads
        .iter()
        .map(|p| terrain::Pad {
            polygon: p.polygon.clone(),
            height: p.height.unwrap_or(0.),
            falloff: p.falloff,
        })
        .collect();
    let mut rivers = Vec::new();
    for r in t.river.iter().chain(&t.rivers) {
        rivers.push(terrain::River {
            path: graph
                .paths
                .get(&r.path)
                .ok_or_else(|| format!("unknown river path '{}'", r.path))?
                .clone(),
            width: r.width,
            depth: r.depth,
            bank: r.bank,
            water_level: r.water_level,
        });
    }
    Ok(TerrainSpec {
        origin: t.size.map(|v| -v / 2.),
        size: t.size,
        resolution: t.resolution,
        base_height: t.base_height,
        noise,
        pads,
        rivers,
    })
}

pub(crate) fn tree(species: &str, seed: u64) -> Result<Mesh, String> {
    let kind = match species {
        "cypress" => Species::Cypress,
        "broadleaf" => Species::Broadleaf,
        "palm" => Species::Palm,
        "shrub" => Species::Shrub,
        _ => return Err(format!("unknown species '{species}'")),
    };
    let mut mesh = veg::tree_mesh(kind, seed, veg::Lod::Detailed)
        .lods
        .into_iter()
        .next()
        .ok_or("missing LOD0")?;
    // Keep the generator's crown and branch normals when available.
    if mesh.normals.is_empty() {
        vastu_geom::compute_normals_split(&mut mesh, 60.).map_err(|e| e.to_string())?;
    }
    vastu_geom::box_uv(&mut mesh, 1.).map_err(|e| e.to_string())?;
    Ok(mesh)
}

fn placements(graph: &BuildGraph, s: &Scatter, mesh_height: f64) -> Result<Vec<Transform>, String> {
    let node_seed = seed(graph.model.world.seed, &s.id);
    let range = s.height.map(|v| v / mesh_height);
    if !(range[0] > 0. && range[0] <= range[1] && range[1].is_finite()) {
        return Err("use a positive, ordered instance height range".into());
    }
    if let Some(area) = &s.area {
        let mut ts =
            veg::poisson_in_polygon(area, s.spacing, node_seed).map_err(|e| e.to_string())?;
        // Remap the generator's uniform [0.9, 1.1] scale to the requested
        // height interval while retaining its seeded yaw and XY placement.
        for t in &mut ts {
            let scale = t.cols[2][2];
            let u = ((scale - 0.9) / 0.2).clamp(0., 1.);
            let desired = range[0] + u * (range[1] - range[0]);
            *t = t.mul(&Transform::scale([desired / scale; 3]));
        }
        return Ok(ts);
    }
    let mut ts = Vec::new();
    for id in s.along.as_deref().unwrap_or_default() {
        let path = graph
            .paths
            .get(id)
            .ok_or_else(|| format!("unknown path '{id}'"))?;
        ts.extend(
            veg::along_path(
                path,
                s.spacing,
                s.offset,
                s.both_sides,
                0.,
                range,
                seed(node_seed, id),
            )
            .map_err(|e| e.to_string())?,
        );
    }
    Ok(ts)
}
