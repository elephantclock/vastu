use std::collections::BTreeMap;

use glam::DVec3;
use serde::Serialize;
use vastu_mesh::{Aabb, Mesh, Node, Scene, Transform};

use crate::{Error, Result};

/// Edge incidence after welding vertices to a 1 µm grid.
#[derive(Debug, Default, Serialize)]
pub struct WatertightReport {
    /// Every edge occurs twice in opposite directions and no face is degenerate.
    pub ok: bool,
    /// Edges used by a single face.
    pub boundary_edges: usize,
    /// Edges with more than two incident faces.
    pub nonmanifold_edges: usize,
    /// Two-face edges traversed in the same direction.
    pub inconsistent_edges: usize,
    /// Triangles with zero area or coincident welded endpoints.
    pub degenerate_triangles: usize,
    /// Up to eight representative zero-based face indices.
    pub sample_faces: Vec<u32>,
}

impl WatertightReport {
    fn sample(&mut self, face: u32) {
        if self.sample_faces.len() < 8 && !self.sample_faces.contains(&face) {
            self.sample_faces.push(face);
        }
    }
}

/// World-space envelope and additive per-placement measurements.
#[derive(Debug, Default, Clone, Serialize)]
pub struct Measurement {
    /// Node id or requested glob.
    pub id: String,
    /// Number of placements contributing to the envelope.
    pub instances: usize,
    /// Lower corner in metres.
    pub bounds_min: [f64; 3],
    /// Upper corner in metres.
    pub bounds_max: [f64; 3],
    /// World-axis extents in metres.
    pub size: [f64; 3],
    /// Maximum Z in metres.
    pub top: f64,
    /// Minimum Z in metres.
    pub bottom: f64,
    /// Midpoint of the world-space bounds.
    pub center: [f64; 3],
    /// Sum of triangle areas in square metres.
    pub surface_area: f64,
    /// Signed cubic metres, meaningful only for watertight surfaces.
    pub volume: f64,
    /// True when every individual placement passes the topology check.
    pub watertight: bool,
    /// Total drawn triangles.
    pub triangles: usize,
    /// Bounds of each contributing placement or architectural assembly.
    pub placements: Vec<MeasurementInstance>,
    /// Solid parts cut by an opening measurement.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Minimum of the facade-tangent spans of the matched cut volumes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear_width: Option<f64>,
    /// Minimum of the vertical spans of the matched cut volumes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear_height: Option<f64>,
    // Keep the first failure for assertions without repeating a large topology pass.
    #[serde(skip)]
    pub(crate) first_defect: Option<String>,
}

/// One placement contributing to a measurement envelope.
#[derive(Clone, Debug, Serialize)]
pub struct MeasurementInstance {
    /// Scene node, cutter path or assembly root.
    pub node: String,
    /// Zero-based transform index within the scene node.
    pub index: usize,
    /// World bounds of this placement.
    pub bounds: Aabb,
    /// Scene parts contributing to an assembly, or host part of a cutter.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

impl Measurement {
    pub(crate) fn set_bounds(&mut self, bounds: Aabb) {
        self.bounds_min = bounds.min;
        self.bounds_max = bounds.max;
        self.size = bounds.size();
        self.bottom = bounds.min[2];
        self.top = bounds.max[2];
        self.center = std::array::from_fn(|i| bounds.min[i].midpoint(bounds.max[i]));
    }
}

/// Draw counts and estimated resident geometry buffer sizes.
#[derive(Debug, Default, Serialize)]
pub struct Stats {
    /// Drawn triangles by node id.
    pub per_node: BTreeMap<String, usize>,
    /// Total triangles after instancing.
    pub triangles: usize,
    /// Triangles stored once per mesh key.
    pub unique_triangles: usize,
    /// Number of placement transforms.
    pub instances: usize,
    /// f32 attributes, u32 indices and one 4×4 f32 matrix per placement.
    pub gpu_bytes: usize,
}

fn validate(mesh: &Mesh, id: &str) -> Result<()> {
    let invalid = |hint: &str| Error::Geometry(id.into(), hint.into());
    if mesh.indices.is_empty() || !mesh.indices.len().is_multiple_of(3) {
        return Err(invalid("supply a nonempty list of complete triangles"));
    }
    if mesh.triangle_count() > u32::MAX as usize || mesh.vertex_count() > u32::MAX as usize {
        return Err(invalid(
            "split the mesh to fit 32-bit vertex and face indices",
        ));
    }
    if let Some(index) = mesh
        .indices
        .iter()
        .find(|&&i| i as usize >= mesh.positions.len())
    {
        return Err(invalid(&format!(
            "index {index} is out of range, repair the triangle list"
        )));
    }
    if mesh.positions.iter().flatten().any(|v| !v.is_finite())
        || mesh
            .normals
            .iter()
            .flatten()
            .chain(mesh.uvs.iter().flatten())
            .any(|v| !v.is_finite())
    {
        return Err(invalid("replace NaN or infinite vertex attributes"));
    }
    Ok(())
}

// Sort by undirected endpoints, then orientation and face for stable samples.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    vertices: (u32, u32),
    forward: bool,
    face: u32,
}

fn check_edges(mut edges: Vec<Edge>, report: &mut WatertightReport) {
    edges.sort_unstable();
    for group in edges.chunk_by(|a, b| a.vertices == b.vertices) {
        match group {
            [_] => report.boundary_edges += 1,
            [a, b] if a.forward != b.forward => continue,
            [_, _] => report.inconsistent_edges += 1,
            _ => report.nonmanifold_edges += 1,
        }
        report.sample(group[0].face);
    }
    report.ok = report.sample_faces.is_empty();
}

fn weld(positions: &[DVec3], id: &str) -> Result<Vec<u32>> {
    let mut keys = BTreeMap::new();
    let mut welded = Vec::with_capacity(positions.len());
    for point in positions {
        let microns = *point * 1e6;
        if !microns.is_finite() || microns.abs().max_element() >= i64::MAX as f64 {
            return Err(Error::Geometry(
                id.into(),
                "rescale non-finite or out-of-range coordinates before welding".into(),
            ));
        }
        let key = microns.to_array().map(|x| x.round() as i64);
        let next = keys.len() as u32;
        welded.push(*keys.entry(key).or_insert(next));
    }
    Ok(welded)
}

struct Inspection {
    topology: WatertightReport,
    bounds: Aabb,
    area: f64,
    volume: f64,
}

/// Integrate triangles and signed tetrahedra in one pass. Using a local reference
/// point reduces cancellation far from the origin (Zhang & Chen, "Efficient
/// Feature Extraction for 2D/3D Objects in Mesh Representation", 2001).
fn inspect(mesh: &Mesh, transform: &Transform, id: &str) -> Result<Inspection> {
    let positions: Vec<_> = mesh
        .positions
        .iter()
        .map(|&point| DVec3::from(transform.apply_point(point)))
        .collect();
    let welded = weld(&positions, id)?;
    let mut topology = WatertightReport::default();
    let mut edges = Vec::with_capacity(mesh.indices.len());
    let mut bounds = Aabb::EMPTY;
    let origin = positions[mesh.indices[0] as usize];
    let mut twice_area = 0.0;
    let mut six_volume = 0.0;

    for (face, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = tri.map(|index| positions[index as usize]);
        for point in [a, b, c] {
            bounds.expand(point.to_array());
        }
        let normal = (b - a).cross(c - a);
        twice_area += normal.length();
        six_volume += (a - origin).dot(normal);

        let [i, j, k] = tri.map(|index| welded[index as usize]);
        if i == j || j == k || k == i || normal == DVec3::ZERO {
            topology.degenerate_triangles += 1;
            topology.sample(face as u32);
        }
        for (x, y) in [(i, j), (j, k), (k, i)] {
            edges.push(Edge {
                vertices: (x.min(y), x.max(y)),
                forward: x < y,
                face: face as u32,
            });
        }
    }
    check_edges(edges, &mut topology);
    // Match Mesh::transform, which reverses winding for mirrored placements.
    if transform.determinant() < 0.0 {
        six_volume = -six_volume;
    }
    Ok(Inspection {
        topology,
        bounds,
        area: twice_area / 2.0,
        volume: six_volume / 6.0,
    })
}

/// Check directed edge incidence, reporting zero-area and weld-collapsed faces.
pub fn watertight(mesh: &Mesh) -> Result<WatertightReport> {
    validate(mesh, "mesh")?;
    Ok(inspect(mesh, &Transform::IDENTITY, "mesh")?.topology)
}

fn matches_id(id: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = id.strip_prefix(parts.next().unwrap()) else {
        return false;
    };
    let Some(end) = parts.next_back() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some((_, tail)) = rest.split_once(part) else {
            return false;
        };
        rest = tail;
    }
    rest.ends_with(end)
}

fn node_mesh<'a>(scene: &'a Scene, node: &Node) -> Result<&'a Mesh> {
    let invalid = |hint| Error::Geometry(node.id.clone(), hint);
    if node.instances.is_empty() {
        return Err(invalid("supply at least one placement".into()));
    }
    for (index, transform) in node.instances.iter().enumerate() {
        let determinant = transform.determinant();
        if !transform.cols.iter().flatten().all(|v| v.is_finite()) || !determinant.is_finite() {
            return Err(invalid(format!(
                "replace non-finite transform at instance {index}"
            )));
        }
        if determinant == 0.0 {
            return Err(invalid(format!(
                "restore nonzero scale at instance {index}"
            )));
        }
    }
    scene
        .meshes
        .get(&node.mesh)
        .ok_or_else(|| invalid(format!("provide missing mesh {}", node.mesh)))
}

/// Measure a literal id (including its slash-delimited architectural parts)
/// or a `*` glob. Bounds enclose all matching indexed geometry.
/// Overlapping placements contribute their full areas and volumes independently.
pub fn measure(scene: &Scene, id: &str) -> Result<Measurement> {
    aggregate(
        scene,
        id,
        scene.nodes.iter().filter(|n| {
            matches_id(&n.id, id)
                || n.id
                    .strip_prefix(id)
                    .is_some_and(|tail| tail.starts_with('/'))
        }),
    )
}

pub(crate) fn aggregate<'a>(
    scene: &Scene,
    id: &str,
    nodes: impl Iterator<Item = &'a Node>,
) -> Result<Measurement> {
    let mut out = Measurement {
        id: id.into(),
        ..Default::default()
    };
    let mut bounds = Aabb::EMPTY;
    let mut seen = std::collections::BTreeSet::new();
    for node in nodes {
        if !seen.insert(&node.id) {
            return Err(Error::Geometry(
                node.id.clone(),
                "assign unique node ids".into(),
            ));
        }
        let mesh = node_mesh(scene, node)?;
        validate(mesh, &node.id)?;
        for (index, transform) in node.instances.iter().enumerate() {
            let inspection = inspect(mesh, transform, &node.id)?;
            bounds = bounds.union(&inspection.bounds);
            out.placements.push(MeasurementInstance {
                node: node.id.clone(),
                index,
                bounds: inspection.bounds,
                parts: Vec::new(),
            });
            out.instances += 1;
            out.triangles += mesh.triangle_count();
            out.surface_area += inspection.area;
            out.volume += inspection.volume;
            let topology = inspection.topology;
            if !topology.ok && out.first_defect.is_none() {
                out.first_defect = Some(format!(
                    "{} instance {index} has {} boundary edges, {} nonmanifold edges, \
                     {} inconsistent edges and {} degenerate triangles",
                    node.id,
                    topology.boundary_edges,
                    topology.nonmanifold_edges,
                    topology.inconsistent_edges,
                    topology.degenerate_triangles,
                ));
            }
        }
    }
    if out.instances == 0 {
        return Err(Error::Unknown(id.into()));
    }
    out.watertight = out.first_defect.is_none();
    out.set_bounds(bounds);
    Ok(out)
}

pub(crate) fn measure_assemblies<'a>(
    scene: &Scene,
    id: &str,
    roots: impl Iterator<Item = &'a str>,
) -> Result<Measurement> {
    fn root_of(part: &str) -> &str {
        part.split('/').next().unwrap_or_default()
    }
    let roots: Vec<_> = roots.collect();
    let root_set: std::collections::BTreeSet<_> = roots.iter().copied().collect();
    let mut out = aggregate(
        scene,
        id,
        scene
            .nodes
            .iter()
            .filter(|n| root_set.contains(root_of(&n.id))),
    )?;
    let mut assemblies = BTreeMap::<String, MeasurementInstance>::new();
    for part in std::mem::take(&mut out.placements) {
        let root = root_of(&part.node).to_owned();
        let entry = assemblies
            .entry(root.clone())
            .or_insert_with(|| MeasurementInstance {
                node: root,
                index: 0,
                bounds: Aabb::EMPTY,
                parts: Vec::new(),
            });
        entry.bounds = entry.bounds.union(&part.bounds);
        entry.parts.push(part.node);
    }
    out.placements = roots
        .into_iter()
        .filter_map(|root| assemblies.remove(root))
        .collect();
    out.instances = out.placements.len();
    Ok(out)
}

/// All measurements in ascending node id order.
pub fn measure_all(scene: &Scene) -> Result<Vec<Measurement>> {
    let mut nodes: Vec<_> = scene.nodes.iter().collect();
    nodes.sort_by_key(|n| &n.id);
    if let Some(pair) = nodes.windows(2).find(|pair| pair[0].id == pair[1].id) {
        return Err(Error::Geometry(
            pair[0].id.clone(),
            "assign unique node ids".into(),
        ));
    }
    nodes
        .into_iter()
        .map(|n| aggregate(scene, &n.id, std::iter::once(n)))
        .collect()
}

pub(crate) fn center_distances(a: &Measurement, b: &Measurement) -> (f64, f64) {
    let delta = DVec3::from(a.center) - DVec3::from(b.center);
    (delta.truncate().length(), delta.length())
}

/// Return (XY, 3D) distances between bounds centers in metres.
pub fn distance(scene: &Scene, a: &str, b: &str) -> Result<(f64, f64)> {
    Ok(center_distances(&measure(scene, a)?, &measure(scene, b)?))
}

/// Count each resident mesh once and each drawn placement once.
pub fn stats(scene: &Scene) -> Result<Stats> {
    let mut stats = Stats::default();
    for (id, mesh) in &scene.meshes {
        validate(mesh, id)?;
        stats.unique_triangles += mesh.triangle_count();
        stats.gpu_bytes += 12 * (mesh.positions.len() + mesh.normals.len())
            + 8 * mesh.uvs.len()
            + 4 * mesh.indices.len();
    }
    for node in &scene.nodes {
        let count = node_mesh(scene, node)?.triangle_count() * node.instances.len();
        if stats.per_node.insert(node.id.clone(), count).is_some() {
            return Err(Error::Geometry(
                node.id.clone(),
                "assign unique node ids".into(),
            ));
        }
        stats.triangles += count;
        stats.instances += node.instances.len();
    }
    stats.gpu_bytes += 64 * stats.instances;
    Ok(stats)
}
