//! Homogeneous clipping and tiled triangle coverage.

use glam::{Vec2, Vec3, Vec3Swizzles, Vec4};

pub(super) const TILE: usize = 32;
pub(super) const AREA: usize = TILE * TILE;

// Fixed-point screen coordinates make the top-left rule agree across shared edges.
const SUBPIXEL: i64 = 256;
const HALF: i64 = SUBPIXEL / 2;

#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pub clip: Vec4,
    pub world: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
}

impl Vertex {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            clip: self.clip.lerp(other.clip, t),
            world: self.world.lerp(other.world, t),
            normal: self.normal.lerp(other.normal, t),
            uv: self.uv.lerp(other.uv, t),
        }
    }
}

fn distances(v: Vec4) -> [f32; 6] {
    [v.w + v.x, v.w - v.x, v.w + v.y, v.w - v.y, v.z, v.w - v.z]
}

/// Sutherland and Hodgman's homogeneous polygon clipping (CACM, 1974).
fn clip(triangle: [Vertex; 3], mut emit: impl FnMut([Vertex; 3])) {
    let masks = triangle.map(|v| {
        distances(v.clip)
            .into_iter()
            .enumerate()
            .fold(0, |mask, (i, d)| mask | (u8::from(d < 0.) << i))
    });
    if masks[0] & masks[1] & masks[2] != 0 {
        return;
    }
    let mask = masks[0] | masks[1] | masks[2];
    if mask == 0 {
        emit(triangle);
        return;
    }

    let mut vertices = [Vertex::default(); 9];
    let mut next = vertices;
    vertices[..3].copy_from_slice(&triangle);
    let mut len = 3;
    for plane in (0..6).filter(|plane| mask & (1 << plane) != 0) {
        let mut count = 0;
        let mut a = vertices[len - 1];
        let mut da = distances(a.clip)[plane];
        for &b in &vertices[..len] {
            let db = distances(b.clip)[plane];
            if (da < 0. && db > 0.) || (da > 0. && db < 0.) {
                // Always interpolate from the same side so adjacent clipped edges agree.
                next[count] = if da > 0. {
                    a.lerp(b, da / (da - db))
                } else {
                    b.lerp(a, db / (db - da))
                };
                count += 1;
            }
            if db >= 0. {
                next[count] = b;
                count += 1;
            }
            (a, da) = (b, db);
        }
        if count < 3 {
            return;
        }
        len = count;
        std::mem::swap(&mut vertices, &mut next);
    }
    for i in 1..len - 1 {
        emit([vertices[0], vertices[i], vertices[i + 1]]);
    }
}

#[derive(Clone, Copy)]
struct Edge {
    dx: i64,
    dy: i64,
    c: i64,
    inclusive: bool,
}

impl Edge {
    fn new([ax, ay]: [i64; 2], [bx, by]: [i64; 2]) -> Self {
        let (dx, dy) = (bx - ax, by - ay);
        Self {
            dx,
            dy,
            c: dy * ax - dx * ay,
            inclusive: dy < 0 || (dy == 0 && dx > 0),
        }
    }

    fn at(self, x: i64, y: i64) -> i64 {
        self.dx * y - self.dy * x + self.c
    }
}

pub(super) struct Triangle {
    pub vertices: [Vertex; 3],
    pub material: usize,
    pub front: bool,
    // Screen-facing normal points toward the camera/light even for backfaces.
    pub geometric: Vec3,
    inv_w: Vec3,
    depth: Vec3,
    edges: [Edge; 3],
    inv_area: f32,
    bounds: [usize; 4],
}

impl Triangle {
    fn new(
        mut vertices: [Vertex; 3],
        size: Vec2,
        material: usize,
        orientation: f32,
        double_sided: bool,
    ) -> Option<Self> {
        let mut inv_w = Vec3::from_array(vertices.map(|v| v.clip.w.recip()));
        let ndc = std::array::from_fn::<_, 3, _>(|i| vertices[i].clip.truncate() * inv_w[i]);
        let mut points = ndc.map(|p| {
            let screen = (p.truncate() * Vec2::new(0.5, -0.5) + 0.5) * size;
            screen
                .to_array()
                .map(|x| (x * SUBPIXEL as f32).round() as i64)
        });
        let mut depth = Vec3::from_array(ndc.map(|p| p.z));
        let area = Edge::new(points[0], points[1]).at(points[2][0], points[2][1]);
        let front = (area < 0) == (orientation > 0.);
        if area == 0 || (!front && !double_sided) {
            return None;
        }
        if area < 0 {
            points.swap(1, 2);
            vertices.swap(1, 2);
            inv_w = inv_w.xzy();
            depth = depth.xzy();
        }

        let edges = std::array::from_fn(|i| Edge::new(points[(i + 1) % 3], points[(i + 2) % 3]));
        let axis = |i: usize, cap: f32| {
            let p = points.map(|p| p[i]);
            let lo = (p[0].min(p[1]).min(p[2]) - HALF + SUBPIXEL - 1).div_euclid(SUBPIXEL);
            let hi = (p[0].max(p[1]).max(p[2]) - HALF).div_euclid(SUBPIXEL) + 1;
            (lo.max(0) as usize, hi.clamp(0, cap as i64) as usize)
        };
        let (x, right) = axis(0, size.x);
        let (y, bottom) = axis(1, size.y);
        if x >= right || y >= bottom {
            return None;
        }

        let [a, b, c] = vertices.map(|v| v.world);
        Some(Self {
            vertices,
            material,
            front,
            geometric: (c - a).cross(b - a).normalize_or_zero(),
            inv_w,
            depth,
            edges,
            inv_area: (area.abs() as f32).recip(),
            bounds: [x, y, right, bottom],
        })
    }

    pub fn perspective(&self, bary: Vec3) -> Vec3 {
        let weighted = bary * self.inv_w;
        weighted / weighted.element_sum()
    }

    pub fn uv(&self, weights: Vec3) -> Vec2 {
        let [a, b, c] = self.vertices.map(|v| v.uv);
        a * weights.x + b * weights.y + c * weights.z
    }

    pub fn world(&self, weights: Vec3) -> Vec3 {
        let [a, b, c] = self.vertices.map(|v| v.world);
        a * weights.x + b * weights.y + c * weights.z
    }

    pub fn footprint(&self, bary: Vec3, world: Vec3) -> Vec2 {
        let dx = Vec3::from_array(self.edges.map(|e| (-e.dy * SUBPIXEL) as f32)) * self.inv_area;
        let dy = Vec3::from_array(self.edges.map(|e| (e.dx * SUBPIXEL) as f32)) * self.inv_area;
        // Analytic derivative of perspective interpolation at the fragment.
        let inverse_depth = bary.dot(self.inv_w);
        let [a, b, c] = self.vertices.map(|v| v.world - world);
        let gradient = |d: Vec3| {
            let w = d * self.inv_w / inverse_depth;
            (a * w.x + b * w.y + c * w.z).truncate().abs()
        };
        gradient(dx) + gradient(dy)
    }

    /// Edge-function coverage with the WebGPU rasterization coordinate and fill rules.
    pub fn rasterize(&self, tile: [usize; 2], mut fragment: impl FnMut(usize, f32, Vec3)) {
        let [x, y, right, bottom] = self.bounds;
        let [tx, ty] = tile;
        let (left, top) = (x.max(tx), y.max(ty));
        let right = right.min(tx + TILE);
        let bottom = bottom.min(ty + TILE);
        let mut row = self
            .edges
            .map(|edge| edge.at(left as i64 * SUBPIXEL + HALF, top as i64 * SUBPIXEL + HALF));
        let step_x = self.edges.map(|edge| -edge.dy * SUBPIXEL);
        let step_y = self.edges.map(|edge| edge.dx * SUBPIXEL);
        let minimum = self.edges.map(|edge| i64::from(!edge.inclusive));
        for y in top..bottom {
            let mut e = row;
            let start = (y - ty) * TILE + left - tx;
            for index in start..start + right - left {
                if e[0] >= minimum[0] && e[1] >= minimum[1] && e[2] >= minimum[2] {
                    let bary = Vec3::new(e[0] as f32, e[1] as f32, e[2] as f32) * self.inv_area;
                    fragment(index, self.depth.dot(bary), bary);
                }
                e[0] += step_x[0];
                e[1] += step_x[1];
                e[2] += step_x[2];
            }
            row[0] += step_y[0];
            row[1] += step_y[1];
            row[2] += step_y[2];
        }
    }
}

pub(super) struct Bins {
    size: Vec2,
    pub columns: usize,
    pub tiles: Vec<Vec<u32>>,
    pub triangles: Vec<Triangle>,
}

impl Bins {
    pub fn new(width: usize, height: usize) -> Self {
        let columns = width.div_ceil(TILE);
        Self {
            size: Vec2::new(width as f32, height as f32),
            columns,
            tiles: vec![Vec::new(); columns * height.div_ceil(TILE)],
            triangles: Vec::new(),
        }
    }

    pub fn origin(&self, index: usize) -> [usize; 2] {
        [(index % self.columns) * TILE, (index / self.columns) * TILE]
    }

    pub fn add(
        &mut self,
        vertices: [Vertex; 3],
        material: usize,
        orientation: f32,
        double_sided: bool,
    ) {
        clip(vertices, |vertices| {
            let Some(triangle) =
                Triangle::new(vertices, self.size, material, orientation, double_sided)
            else {
                return;
            };
            let [left, top, right, bottom] = triangle.bounds;
            let index = self.triangles.len() as u32;
            for y in top / TILE..bottom.div_ceil(TILE) {
                for x in left / TILE..right.div_ceil(TILE) {
                    self.tiles[y * self.columns + x].push(index);
                }
            }
            self.triangles.push(triangle);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_quad_covers_each_pixel_once_across_tiles() {
        for (width, height) in [(1, 1), (17, 23), (65, 33)] {
            let mut bins = Bins::new(width, height);
            let vertex = |x, y| Vertex {
                clip: Vec4::new(x, y, 0.5, 1.0),
                ..Vertex::default()
            };
            let [a, b, c, d] = [
                vertex(-2., -2.),
                vertex(2., -2.),
                vertex(2., 2.),
                vertex(-2., 2.),
            ];
            bins.add([a, b, c], 0, 1., false);
            bins.add([a, c, d], 0, 1., false);
            for (i, triangles) in bins.tiles.iter().enumerate() {
                let mut count = [0; AREA];
                let [tx, ty] = bins.origin(i);
                for &triangle in triangles {
                    bins.triangles[triangle as usize].rasterize([tx, ty], |p, depth, _| {
                        assert!((depth - 0.5).abs() < 1e-6);
                        count[p] += 1;
                    });
                }
                for (p, hits) in count.into_iter().enumerate() {
                    assert_eq!(
                        hits,
                        u8::from(tx + p % TILE < width && ty + p / TILE < height)
                    );
                }
            }
        }
    }

    #[test]
    fn near_plane_and_perspective_weights() {
        let vertex = |x, y, w| Vertex {
            clip: Vec4::new(x, y, 0.5, w),
            ..Vertex::default()
        };
        let mut bins = Bins::new(32, 32);
        bins.add(
            [
                vertex(-1., -1., 1.),
                vertex(1., -1., 2.),
                vertex(0., 1., 4.),
            ],
            0,
            1.,
            false,
        );
        let weights = bins.triangles[0].perspective(Vec3::splat(1. / 3.));
        assert!((weights - Vec3::new(4., 1., 2.) / 7.).length() < 1e-6);

        let mut count = 0;
        clip(
            [
                vertex(-1., -1., 1.),
                vertex(1., -1., 2.),
                vertex(0., 1., -1.),
            ],
            |v| {
                count += 1;
                assert!(v.into_iter().all(|vertex| vertex.clip.w >= 0.5 - 1e-6));
            },
        );
        assert!(count > 0);
    }
}
