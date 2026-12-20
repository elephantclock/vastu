use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};
use vastu_geom::{frustum, lathe, named_profile, smooth_profile};
use vastu_mesh::{Mesh, Transform};

use crate::{
    Built, Profile, Result, at, check_count, check_id, masonry::ring, part_with_crease, positive,
    require,
};

/// Freestanding chhatri or tower cap.
#[derive(Clone, Debug)]
pub struct KioskParams {
    /// Structure ID when freestanding.
    pub id: String,
    /// Surface slot for all parts except the gold finial.
    pub material: String,
    /// Bottom centre when freestanding.
    pub position: [f64; 3],
    /// Number of round columns, at least three.
    pub columns: usize,
    /// Radius of the column centre circle and nominal dome radius.
    pub radius: f64,
    /// Bottom of slab to top of entablature.
    pub height: f64,
    /// Shape of the roof meridian.
    pub dome: Profile,
    /// Height above the entablature, excluding the finial.
    pub dome_height: f64,
    /// Add a gold globe and spike rising a further 20% of dome height.
    pub finial: bool,
}

/// Tapered shaft with optional balconies and a chhatri.
#[derive(Clone, Debug)]
pub struct TowerParams {
    /// Structure ID, also used for the shaft.
    pub id: String,
    /// Shaft and balcony material slot.
    pub material: String,
    /// Bottom centre.
    pub position: [f64; 3],
    /// Shaft radius at the base.
    pub base_radius: f64,
    /// Shaft radius just below the cap.
    pub top_radius: f64,
    /// Shaft height, excluding the cap.
    pub height: f64,
    /// World Z elevations of balcony tops. Each includes a 0.35 m slab
    /// and 0.75 m parapet below that elevation.
    pub balconies: Vec<f64>,
    /// Number of sides on shaft, slabs and parapets.
    pub segments: usize,
    /// Kiosk placed at the shaft top under `<tower>/cap`. Its standalone
    /// position and ID are ignored. Its material and dimensions are retained.
    pub cap: Option<KioskParams>,
}

fn circle(index: usize, count: usize) -> DVec2 {
    DVec2::from_angle(TAU * index as f64 / count as f64)
}

fn annulus(inner: f64, outer: f64, height: f64, segments: usize) -> Mesh {
    let stations = (0..segments).map(|i| {
        let v = circle(i, segments);
        (inner * v, outer * v)
    });
    ring(stations, height)
}

fn place(built: &mut Built, id: &str, material: &str, mesh: Mesh, position: DVec3) -> Result<()> {
    place_with_crease(built, id, material, mesh, position, 32.)
}

fn place_with_crease(
    built: &mut Built,
    id: &str,
    material: &str,
    mut mesh: Mesh,
    position: DVec3,
    crease: f64,
) -> Result<()> {
    mesh.transform(&Transform::translation(position.into()));
    built
        .parts
        .push(part_with_crease(id, material, false, mesh, crease)?);
    Ok(())
}

fn finial(id: &str, height: f64) -> Result<Mesh> {
    // A single meridian joins the foot, spherical bead, neck and tapered spike.
    let radius = 0.19 * height;
    let mut profile = vec![[0.12 * height, 0.], [0.06 * height, 0.1 * height]];
    for i in -7..=7 {
        let (s, c) = vastu_math::sin_cos(i as f64 * PI / 18.);
        profile.push([radius * c, 0.3 * height + radius * s]);
    }
    profile.extend([[0.06 * height, 0.52 * height], [0., height]]);
    at(id, lathe(&profile, 32))
}

fn kiosk(built: &mut Built, p: &KioskParams, root: &str, base: DVec3) -> Result<()> {
    check_count(root, p.columns)?;
    require(p.columns >= 3, root, "use at least three kiosk columns")?;
    require(
        [p.radius, p.height, p.dome_height]
            .into_iter()
            .all(positive),
        root,
        "use positive finite radius, body height and dome height",
    )?;
    let z = DVec3::Z;
    let slab = p.height * 0.08;
    let beam = p.height * 0.1;
    let outer = 1.12 * p.radius;
    let id = format!("{root}/base");
    let mesh = at(&id, frustum(outer, outer, slab, 64))?;
    place(built, &id, &p.material, mesh, base)?;

    // Leave clearance between columns even for densely sampled kiosks.
    let r = p.radius * 0.07_f64.min(0.8 * vastu_math::sin(PI / p.columns as f64));
    let column = at(root, frustum(r, r, p.height - slab - beam, 24))?;
    for i in 0..p.columns {
        let id = format!("{root}/column/{}", i + 1);
        let offset = (circle(i, p.columns) * p.radius).extend(slab);
        place(built, &id, &p.material, column.clone(), base + offset)?;
    }

    let id = format!("{root}/entablature");
    let roof = base + z * p.height;
    let controls = named_profile(p.dome, p.dome_height, p.radius);
    let inner = 0.9 * controls[0][0];
    place(
        built,
        &id,
        &p.material,
        annulus(inner, outer, beam, 64),
        roof - z * beam,
    )?;

    let id = format!("{root}/dome");
    let profile = at(&id, smooth_profile(&controls, 6))?;
    let mesh = at(&id, lathe(&profile, 64))?;
    place(built, &id, &p.material, mesh, roof)?;
    if p.finial {
        let id = format!("{root}/finial");
        let mesh = finial(&id, 0.2 * p.dome_height)?;
        place(built, &id, "gold", mesh, roof + z * p.dome_height)?;
    }
    Ok(())
}

/// Build the slab, column circle, hollow entablature, dome and optional finial.
pub fn build_kiosk(p: &KioskParams) -> Result<Built> {
    check_id(&p.id)?;
    let mut built = Built::default();
    kiosk(&mut built, p, &p.id, p.position.into())?;
    Ok(built)
}

fn balconies(built: &mut Built, p: &TowerParams, crease: f64) -> Result<()> {
    const PARAPET: f64 = 0.75;
    const SLAB: f64 = 0.35;
    let [x, y, base] = p.position;
    let mut heights = p.balconies.clone();
    heights.sort_by(f64::total_cmp);
    require(
        heights.windows(2).all(|w| w[1] - w[0] >= PARAPET + SLAB),
        &p.id,
        "space balcony tops at least 1.1 m apart",
    )?;
    for (i, &top) in p.balconies.iter().enumerate() {
        let id = format!("{}/balcony/{}", p.id, i + 1);
        require(
            top >= base + SLAB + PARAPET && top <= base + p.height && top.is_finite(),
            &id,
            "place the whole balcony within the shaft's world elevation range",
        )?;
        let t = (top - base) / p.height;
        let radius = p.base_radius + (p.top_radius - p.base_radius) * t + 0.9;
        let platform = at(&id, frustum(radius, radius, SLAB, p.segments))?;
        let floor = DVec3::new(x, y, top - PARAPET);
        place_with_crease(
            built,
            &id,
            &p.material,
            platform,
            floor - DVec3::Z * SLAB,
            crease,
        )?;
        let parapet = annulus(radius - 0.12, radius, PARAPET, p.segments);
        place_with_crease(
            built,
            &format!("{id}/parapet"),
            &p.material,
            parapet,
            floor,
            crease,
        )?;
    }
    Ok(())
}

/// Build a tapered shaft, projecting platforms with hollow parapets, and cap.
pub fn build_tower(p: &TowerParams) -> Result<Built> {
    tower(p, 32.)
}

/// Build a tower with flat shaft, slab and parapet faces. Radii are measured
/// to the polygon's vertices. The cap retains its own circular geometry.
pub fn build_faceted_tower(p: &TowerParams) -> Result<Built> {
    tower(p, 0.)
}

fn tower(p: &TowerParams, crease: f64) -> Result<Built> {
    check_id(&p.id)?;
    check_count(&p.id, p.segments)?;
    require(
        positive(p.base_radius) && positive(p.top_radius),
        &p.id,
        "use positive finite shaft radii",
    )?;
    let shaft = at(
        &p.id,
        frustum(p.base_radius, p.top_radius, p.height, p.segments),
    )?;
    let mut built = Built::default();
    let base = DVec3::from(p.position);
    place_with_crease(&mut built, &p.id, &p.material, shaft, base, crease)?;
    balconies(&mut built, p, crease)?;
    if let Some(cap) = &p.cap {
        let top = base + DVec3::Z * p.height;
        kiosk(&mut built, cap, &format!("{}/cap", p.id), top)?;
    }
    Ok(built)
}
