use super::*;

fn vertex(m: &mut Mesh, [x, y, z]: [f64; 3], normal: [f64; 3]) {
    m.positions.push([x, y, z]);
    m.normals.push(normal.map(|v| v as f32));
    m.uvs.push([(x / 8.0) as f32, (y / 8.0) as f32]);
}

fn triangle(m: &mut Mesh, ids: [u32; 3], rivers: Option<&[River]>) -> Result<()> {
    let [a, b, c] = ids.map(|i| m.positions[i as usize]);
    let u = sub([b[0], b[1]], [a[0], a[1]]);
    let v = sub([c[0], c[1]], [a[0], a[1]]);
    let area = u[0] * v[1] - u[1] * v[0];
    if area <= 0.0 || !area.is_finite() {
        return Err(Invalid("triangle", "space points out or ease river bends"));
    }
    let mut slot = 0;
    if let Some(rs) = rivers {
        let [x, y, z] = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0);
        let sand = rs.iter().any(|r| {
            z < r.water_level + 0.5 || distance([x, y], &r.path, false) <= r.width * 0.5 + r.bank
        });
        if !sand {
            // Both terrain triangles start at the right-angle vertex.
            let slope2 = (b[2] - a[2]).powi(2) / dot(u, u) + (c[2] - a[2]).powi(2) / dot(v, v);
            slot = if slope2 > 0.25 || z > 100.0 { 2 } else { 1 };
        }
    }
    m.indices.extend(ids);
    m.triangle_slots.push(slot);
    Ok(())
}

/// Open CCW grid retaining the last row and column at every LOD. Dry above
/// 100 m or 50% grade, sandy on banks and below water level plus 0.5 m.
pub fn heightfield_to_mesh(hf: &Heightfield, lod_step: usize) -> Result<Mesh> {
    if lod_step == 0 {
        return Err(Invalid("lod_step", "use a positive sample stride"));
    }
    let [w, h] = hf.shape()?;
    let names = ["terrain_sand", "terrain_grass", "terrain_dry"];
    let mut m = Mesh {
        material_slots: names.map(String::from).into(),
        ..Mesh::default()
    };
    let samples = |n: usize| (0..n - 1).step_by(lod_step).chain([n - 1]);
    let stride = samples(w).count() as u32;
    for j in samples(h) {
        for i in samples(w) {
            let [x, y] = hf.xy(i, j);
            let d = m.vertex_count() as u32;
            vertex(&mut m, [x, y, hf.heights[j * w + i]], hf.normal_at(x, y)?);
            if i > 0 && j > 0 {
                let (b, c) = (d - stride, d - 1);
                triangle(&mut m, [b - 1, b, c], Some(&hf.rivers))?;
                triangle(&mut m, [d, c, b], Some(&hf.rivers))?;
            }
        }
    }
    Ok(m)
}

/// Level strips with mitered bends. Extend into the banks and over both end caps.
pub fn river_water_mesh(spec: &TerrainSpec, hf: &Heightfield) -> Result<Mesh> {
    if spec.rivers != hf.rivers
        || spec.origin != hf.origin
        || spec.size != hf.size
        || spec.resolution != hf.resolution
    {
        return Err(Invalid("water", "use matching river profiles and grid"));
    }
    let mut m = Mesh::default();
    m.material_slots.push("water".into());
    for r in &hf.rivers {
        let radius = r.width * 0.5 + r.bank;
        let tangent = |i: usize| {
            let d = sub(r.path[i + 1], r.path[i]);
            d.map(|x| x / dot(d, d).sqrt())
        };
        let last = r.path.len() - 1;
        for (i, p) in r.path.iter().enumerate() {
            let a = tangent(i.saturating_sub(1));
            let b = tangent(i.min(last - 1));
            let scale = radius / (1.0 + dot(a, b));
            let offset = [-(a[1] + b[1]) * scale, (a[0] + b[0]) * scale];
            let cap = radius * (f64::from(i == last) - f64::from(i == 0));
            let d = m.vertex_count() as u32;
            for sign in [1.0, -1.0] {
                let [x, y] = [0, 1].map(|k| p[k] + cap * a[k] + sign * offset[k]);
                vertex(&mut m, [x, y, r.water_level], [0.0, 0.0, 1.0]);
            }
            if i > 0 {
                triangle(&mut m, [d - 2, d - 1, d], None)?;
                triangle(&mut m, [d, d - 1, d + 1], None)?;
            }
        }
    }
    Ok(m)
}
