//! Routing space: one plan grid ("plane") per run zone, obstacles and vertical links.
//!
//! Planes (all on one global 100 mm lattice, so a cell index means the same plan square in
//! every plane):
//! - `Ground`: below finished ground over the whole plot. The lowest level (the site) routes
//!   here, and so does gravity drainage of on-grade floors (below the slab).
//! - `Void`: the ceiling void of a level, between the highest false ceiling of its rooms and
//!   the lowest beam soffit above (both with the rule-pack clearance).
//! - `Roof`: on top of a roof level, for tanks, outdoor units and roof outlets.
//!
//! Obstacles: columns (all planes they pass through) and footings (`Ground`) block cells;
//! walls (and ground beams below grade) may be crossed only at right angles, at a cost;
//! shafts are open only to the system kinds their purpose admits.
//! Vertical links: shaft cells join the planes the shaft serves (a shaft starting on an
//! on-grade level also reaches `Ground`); external-wall cells of an on-grade level join its
//! void to `Ground` (a riser in the wall, no shaft) at a higher cost.

use crate::Finding;
use std::collections::BTreeMap;
use vastu_bim::{
    BeamKind, Building, FootingShape, Id, P2, RulePack, Section, ShaftPurpose, Structure,
    SystemKind,
};

/// Grid pitch, metres.
pub const CELL: f64 = 0.1;

pub(crate) const BLOCK: u8 = 1;
/// Inside a wall band that runs along x (crossable by moving in y).
pub(crate) const WALL_X: u8 = 2;
/// Inside a wall band that runs along y (crossable by moving in x).
pub(crate) const WALL_Y: u8 = 4;
/// Inside a wall at another angle (crossable either way at a cost).
pub(crate) const WALL_ANY: u8 = 8;
/// Inside an external wall: a riser site between an on-grade void and the ground.
pub(crate) const EXTERNAL: u8 = 16;
/// Inside a shaft (see `Plane::shaft`).
pub(crate) const SHAFT: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PlaneKind {
    Ground,
    Void,
    Roof,
}

#[derive(Clone)]
pub(crate) struct Plane {
    pub kind: PlaneKind,
    /// Level whose runs live here (the lowest level for `Ground`).
    pub level: Id,
    /// Order used for vertical moves: ground first, then by level elevation.
    pub height: f64,
    /// Usable z range of runs.
    pub lo: f64,
    pub hi: f64,
    /// Lattice origin (cell index of the first column and row) and size.
    pub i0: i64,
    pub j0: i64,
    pub nx: usize,
    pub ny: usize,
    /// Offset of this plane's cells in the shared state numbering.
    pub offset: usize,
    pub cells: Vec<u8>,
    /// Shaft index + 1 per cell (0: none).
    pub shaft: Vec<u16>,
    /// The void's level has no other level below it (slab on grade).
    pub on_grade: bool,
}

impl Plane {
    pub fn cell(&self, gi: i64, gj: i64) -> Option<usize> {
        let (i, j) = (gi - self.i0, gj - self.j0);
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then(|| j as usize * self.nx + i as usize)
    }
    pub fn global(&self, c: usize) -> (i64, i64) {
        (
            (c % self.nx) as i64 + self.i0,
            (c / self.nx) as i64 + self.j0,
        )
    }
    pub fn centre(&self, c: usize) -> P2 {
        let (i, j) = self.global(c);
        [(i as f64 + 0.5) * CELL, (j as f64 + 0.5) * CELL]
    }
    fn contains(&self, p: P2) -> bool {
        self.cell(lattice(p[0]), lattice(p[1])).is_some()
    }
}

#[derive(Clone)]
pub(crate) struct ShaftInfo {
    pub id: Id,
    pub purpose: ShaftPurpose,
    /// Planes served, bottom to top.
    pub planes: Vec<usize>,
}

#[derive(Clone)]
pub(crate) struct Space {
    pub planes: Vec<Plane>,
    pub shafts: Vec<ShaftInfo>,
    pub ground: usize,
    /// Plane of each level's own runs.
    pub by_level: BTreeMap<Id, usize>,
    pub cells: usize,
    /// Highest invert of buried gravity runs: finished ground less the minimum cover.
    pub drain_top: f64,
}

pub(crate) fn lattice(x: f64) -> i64 {
    (x / CELL).floor() as i64
}

fn bbox(points: impl IntoIterator<Item = P2>) -> Option<[f64; 4]> {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    b[0].is_finite().then_some(b)
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = a[2].min(b[2]) - a[0].max(b[0]);
    let h = a[3].min(b[3]) - a[1].max(b[1]);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// Even-odd point-in-polygon test.
pub(crate) fn inside(poly: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Whether a shaft of this purpose may carry systems of this kind.
pub(crate) fn admits(purpose: ShaftPurpose, kind: SystemKind) -> bool {
    use SystemKind::*;
    match purpose {
        ShaftPurpose::Mixed => true,
        ShaftPurpose::Plumbing => matches!(
            kind,
            ColdWater | HotWater | Drainage | Vent | Rainwater | Condensate
        ),
        ShaftPurpose::Electrical => matches!(kind, Power | Lighting | Data | FireAlarm),
        ShaftPurpose::Hvac => matches!(kind, Refrigerant | Condensate | HvacSupply | HvacReturn),
    }
}

/// Plan rectangle (min, max) of a member section at a point.
fn section_box(at: P2, s: &Section, deg: f64) -> [f64; 4] {
    let (b, h) = match *s {
        Section::Rect { b, h } => (b, h),
        Section::Circle { d } => (d, d),
    };
    let quarter = (deg.rem_euclid(180.0) - 90.0).abs() < 45.0;
    let (b, h) = if quarter { (h, b) } else { (b, h) };
    [
        at[0] - b / 2.0,
        at[1] - h / 2.0,
        at[0] + b / 2.0,
        at[1] + h / 2.0,
    ]
}

/// Plan rectangles and z ranges of columns and footings, for obstacles and checks.
pub(crate) fn members(st: &Structure) -> Vec<(Id, [f64; 4], f64, f64)> {
    let mut out = Vec::new();
    for c in &st.columns {
        out.push((
            c.id.clone(),
            section_box(c.at, &c.section, c.rotation_deg),
            c.base,
            c.top,
        ));
    }
    for f in &st.footings {
        let (z0, z1) = (f.bottom, f.bottom + f.thickness);
        match &f.shape {
            FootingShape::Isolated { l, w } | FootingShape::Combined { l, w } => out.push((
                f.id.clone(),
                [
                    f.at[0] - l / 2.0,
                    f.at[1] - w / 2.0,
                    f.at[0] + l / 2.0,
                    f.at[1] + w / 2.0,
                ],
                z0,
                z1,
            )),
            FootingShape::Strip { path, width } => {
                for p in path.windows(2) {
                    if let Some(b) = bbox([p[0], p[1]]) {
                        let h = width / 2.0;
                        out.push((
                            f.id.clone(),
                            [b[0] - h, b[1] - h, b[2] + h, b[3] + h],
                            z0,
                            z1,
                        ));
                    }
                }
            }
            FootingShape::Raft { outline } => {
                if let Some(b) = bbox(outline.iter().copied()) {
                    out.push((f.id.clone(), b, z0, z1));
                }
            }
        }
    }
    out
}

impl Space {
    pub fn new(
        b: &Building,
        structure: Option<&Structure>,
        pack: &RulePack,
        findings: &mut Vec<Finding>,
    ) -> Self {
        let clearance = pack.value_or("services.void_clearance", 0.05);
        let burial = pack.value_or("services.burial_depth", 0.6);
        let mut levels: Vec<_> = b.levels.iter().collect();
        levels.sort_by(|a, c| a.elevation.total_cmp(&c.elevation).then(a.id.cmp(&c.id)));
        let lowest = levels.first().map(|l| l.id.clone()).unwrap_or_default();
        let ground_z = levels.first().map_or(0.0, |l| l.elevation);
        let mut planes = Vec::new();
        let mut by_level = BTreeMap::new();
        // Plan extent of each level from its rooms, slabs and roofs.
        let extent = |id: &str| {
            bbox(
                b.rooms
                    .iter()
                    .filter(|r| r.level == id)
                    .flat_map(|r| r.boundary.iter().copied())
                    .chain(
                        b.slabs
                            .iter()
                            .filter(|s| s.level == id)
                            .flat_map(|s| s.outline.iter().copied()),
                    )
                    .chain(
                        b.roofs
                            .iter()
                            .filter(|r| r.level == id)
                            .flat_map(|r| r.outline.iter().copied()),
                    ),
            )
            .map(|e| [e[0] - 0.3, e[1] - 0.3, e[2] + 0.3, e[3] + 0.3])
        };
        let mut all = None::<[f64; 4]>;
        for l in levels.iter().skip(1) {
            let Some(e) = extent(&l.id) else { continue };
            all = Some(all.map_or(e, |a| {
                [
                    a[0].min(e[0]),
                    a[1].min(e[1]),
                    a[2].max(e[2]),
                    a[3].max(e[3]),
                ]
            }));
            let roof = b.roofs.iter().any(|r| r.level == l.id);
            let (kind, lo, hi) = if roof {
                (PlaneKind::Roof, l.elevation + 0.1, l.elevation + 0.6)
            } else {
                let ceiling = b
                    .rooms
                    .iter()
                    .filter(|r| r.level == l.id)
                    .filter_map(|r| r.ceiling_height)
                    .fold(f64::NEG_INFINITY, f64::max);
                let ceiling = if ceiling.is_finite() {
                    ceiling
                } else {
                    l.height - 0.6
                };
                let lo = l.elevation + ceiling + clearance;
                let top = l.elevation + l.height;
                let soffit = structure
                    .into_iter()
                    .flat_map(|s| &s.beams)
                    .filter(|m| m.kind != BeamKind::Ground)
                    .filter(|m| m.top > l.elevation + 1.0 && m.top <= top + 0.3)
                    .filter(|m| {
                        bbox([m.start, m.end]).is_some_and(|mb| {
                            overlap([mb[0] - 0.2, mb[1] - 0.2, mb[2] + 0.2, mb[3] + 0.2], e) > 0.0
                        })
                    })
                    .map(|m| m.top - m.h)
                    .fold(top - 0.25, f64::min);
                let mut hi = soffit - clearance;
                if hi - lo < 0.1 {
                    findings.push(Finding::new(
                        &vastu_core::SVC_VOID,
                        "*",
                        &l.id,
                        format!(
                            "ceiling void of level {} is {:.2} m deep between the ceiling at {:.2} m and the beam soffits at {:.2} m",
                            l.id,
                            (hi - lo).max(0.0),
                            lo - clearance,
                            soffit
                        ),
                    ));
                    hi = lo + 0.1;
                }
                (PlaneKind::Void, lo, hi)
            };
            by_level.insert(l.id.clone(), planes.len());
            planes.push(Plane::empty(kind, &l.id, l.elevation, lo, hi, e));
        }
        // Below ground over the plot (or everything, with a margin, when no plot is given).
        let plot = b
            .site
            .as_ref()
            .map(|s| s.plot.clone())
            .filter(|p| p.len() >= 3);
        let extent = plot
            .as_ref()
            .and_then(|p| bbox(p.iter().copied()))
            .or(all.map(|a| [a[0] - 2.0, a[1] - 2.0, a[2] + 2.0, a[3] + 2.0]))
            .unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let ground = planes.len();
        let mut g = Plane::empty(
            PlaneKind::Ground,
            &lowest,
            f64::NEG_INFINITY,
            ground_z - 1.5,
            ground_z - burial,
            extent,
        );
        if let Some(poly) = &plot {
            for c in 0..g.cells.len() {
                if !inside(poly, g.centre(c)) {
                    g.cells[c] |= BLOCK;
                }
            }
        }
        planes.push(g);
        if !lowest.is_empty() {
            by_level.insert(lowest, ground);
        }
        // On-grade voids: no other void below overlapping in plan.
        let boxes: Vec<_> = planes.iter().map(Plane::bounds).collect();
        for i in 0..planes.len() {
            if planes[i].kind != PlaneKind::Void {
                continue;
            }
            planes[i].on_grade = !(0..planes.len()).any(|k| {
                planes[k].kind == PlaneKind::Void
                    && planes[k].height < planes[i].height
                    && overlap(boxes[i], boxes[k]) > 1.0
            });
        }
        let mut offset = 0;
        for p in &mut planes {
            p.offset = offset;
            offset += p.cells.len();
        }
        let mut space = Space {
            planes,
            shafts: Vec::new(),
            ground,
            by_level,
            cells: offset,
            drain_top: ground_z - pack.value_or("services.drain_cover_min", 0.3),
        };
        space.obstacles(b, structure);
        space.shafts(b);
        space
    }

    fn obstacles(&mut self, b: &Building, structure: Option<&Structure>) {
        let ground = self.ground;
        for (pi, p) in self.planes.iter_mut().enumerate() {
            let level = p.level.clone();
            for w in b.walls.iter().filter(|w| pi != ground && w.level == level) {
                let Some(t) = b.wall_types.iter().find(|t| t.id == w.wall_type) else {
                    continue;
                };
                let flags = if t.external { EXTERNAL } else { 0 };
                p.band(w.start, w.end, t.thickness(), flags);
            }
            if pi != ground {
                // Runs stay inside the level's rooms, slabs and roofs (and its wall bands).
                let outlines: Vec<&[P2]> = b
                    .rooms
                    .iter()
                    .filter(|r| r.level == level)
                    .map(|r| r.boundary.as_slice())
                    .chain(
                        b.slabs
                            .iter()
                            .filter(|s| s.level == level)
                            .map(|s| s.outline.as_slice()),
                    )
                    .chain(
                        b.roofs
                            .iter()
                            .filter(|r| r.level == level)
                            .map(|r| r.outline.as_slice()),
                    )
                    .collect();
                for c in 0..p.cells.len() {
                    let at = p.centre(c);
                    if p.cells[c] & (WALL_X | WALL_Y | WALL_ANY) == 0
                        && !outlines.iter().any(|o| inside(o, at))
                    {
                        p.cells[c] |= BLOCK;
                    }
                }
            }
            let Some(st) = structure else { continue };
            if pi == ground {
                for m in st.beams.iter().filter(|m| m.kind == BeamKind::Ground) {
                    p.band(m.start, m.end, m.b, 0);
                }
            }
            let (z0, z1) = (p.lo, p.hi);
            for (id, r, base, top) in members(st) {
                let footing = st.footings.iter().any(|f| f.id == id);
                if (footing && pi == ground) || (!footing && base < z1 && top > z0) {
                    p.fill(r, 0.05, BLOCK);
                }
            }
        }
    }

    fn shafts(&mut self, b: &Building) {
        let height = |id: &str| b.levels.iter().find(|l| l.id == id).map(|l| l.elevation);
        for s in &b.shafts {
            let (Some(from), Some(to)) = (height(&s.from_level), height(&s.to_level)) else {
                continue;
            };
            let Some(c) = bbox(s.outline.iter().copied()) else {
                continue;
            };
            let centre = [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
            let mut planes: Vec<usize> = (0..self.planes.len())
                .filter(|&i| {
                    let p = &self.planes[i];
                    i != self.ground
                        && p.height >= from - 1e-6
                        && p.height <= to + 1e-6
                        && p.contains(centre)
                })
                .collect();
            if self
                .by_level
                .get(&s.from_level)
                .is_some_and(|&i| self.planes[i].on_grade)
            {
                planes.push(self.ground);
            }
            planes.sort_by(|&a, &c| self.planes[a].height.total_cmp(&self.planes[c].height));
            let index = self.shafts.len() as u16 + 1;
            for &pi in &planes {
                let p = &mut self.planes[pi];
                for cell in 0..p.cells.len() {
                    if inside(&s.outline, p.centre(cell)) {
                        p.cells[cell] = SHAFT;
                        p.shaft[cell] = index;
                    }
                }
            }
            self.shafts.push(ShaftInfo {
                id: s.id.clone(),
                purpose: s.purpose,
                planes,
            });
        }
    }

    /// Plane a run of `kind` uses for an element on `level` at plan point `at`.
    pub fn plane_for(&self, b: &Building, level: &str, at: P2, kind: SystemKind) -> usize {
        let Some(&own) = self.by_level.get(level) else {
            return self.ground;
        };
        let p = &self.planes[own];
        if own == self.ground {
            return own;
        }
        // Floor and roof outlets drain through the slab into the void below.
        if matches!(kind, SystemKind::Drainage | SystemKind::Rainwater) {
            if p.on_grade {
                return self.ground;
            }
            // The void of the level below, under this floor.
            let elevation = b
                .levels
                .iter()
                .find(|l| l.id == level)
                .map_or(0.0, |l| l.elevation);
            return (0..self.planes.len())
                .filter(|&i| {
                    let q = &self.planes[i];
                    q.kind == PlaneKind::Void && q.height < elevation - 1e-6 && q.contains(at)
                })
                .max_by(|&a, &c| self.planes[a].height.total_cmp(&self.planes[c].height))
                .unwrap_or(self.ground);
        }
        own
    }
}

impl Plane {
    fn empty(kind: PlaneKind, level: &str, height: f64, lo: f64, hi: f64, e: [f64; 4]) -> Self {
        let (i0, j0) = (lattice(e[0]), lattice(e[1]));
        let nx = (lattice(e[2]) - i0 + 1).max(1) as usize;
        let ny = (lattice(e[3]) - j0 + 1).max(1) as usize;
        Plane {
            kind,
            level: level.into(),
            height,
            lo,
            hi,
            i0,
            j0,
            nx,
            ny,
            offset: 0,
            cells: vec![0; nx * ny],
            shaft: vec![0; nx * ny],
            on_grade: false,
        }
    }

    pub fn bounds(&self) -> [f64; 4] {
        [
            self.i0 as f64 * CELL,
            self.j0 as f64 * CELL,
            (self.i0 + self.nx as i64) as f64 * CELL,
            (self.j0 + self.ny as i64) as f64 * CELL,
        ]
    }

    /// Set `flag` on cells whose centre lies in the rectangle grown by `grow`.
    fn fill(&mut self, r: [f64; 4], grow: f64, flag: u8) {
        for gj in lattice(r[1] - grow)..=lattice(r[3] + grow) {
            for gi in lattice(r[0] - grow)..=lattice(r[2] + grow) {
                if let Some(c) = self.cell(gi, gj) {
                    let [x, y] = self.centre(c);
                    if x >= r[0] - grow && x <= r[2] + grow && y >= r[1] - grow && y <= r[3] + grow
                    {
                        self.cells[c] |= flag;
                    }
                }
            }
        }
    }

    /// Mark a wall band of thickness `t` along `a`-`b`. Cells where bands of both directions
    /// meet (corners, tees) are blocked: runs cross walls, not wall junctions.
    fn band(&mut self, a: P2, b: P2, t: f64, extra: u8) {
        let h = t / 2.0;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-9 {
            return;
        }
        let flag = if dy.abs() < 1e-6 {
            WALL_X
        } else if dx.abs() < 1e-6 {
            WALL_Y
        } else {
            WALL_ANY
        };
        let Some(r) = bbox([a, b]) else { return };
        for gj in lattice(r[1] - h)..=lattice(r[3] + h) {
            for gi in lattice(r[0] - h)..=lattice(r[2] + h) {
                let Some(c) = self.cell(gi, gj) else { continue };
                let [x, y] = self.centre(c);
                // Distance along and across the wall's centreline.
                let u = ((x - a[0]) * dx + (y - a[1]) * dy) / len;
                let v = ((x - a[0]) * dy - (y - a[1]) * dx) / len;
                if u < -h || u > len + h || v.abs() > h {
                    continue;
                }
                let cell = &mut self.cells[c];
                if *cell & SHAFT != 0 {
                    continue;
                }
                *cell |= flag | extra;
                if *cell & WALL_X != 0 && *cell & WALL_Y != 0 {
                    *cell |= BLOCK;
                }
            }
        }
    }
}
