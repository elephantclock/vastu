//! IFC4 export of a [`vastu_bim::Building`] as ISO 10303-21 STEP text (IFC4 ADD2 TC1,
//! schema identifier `IFC4`).
//!
//! Written directly from the public IFC4 schema and ISO 10303-21; no IfcOpenShell or other
//! (L)GPL code is used. Output is deterministic: entity order follows model order, GlobalIds
//! are hashes of element ids and the header timestamp comes from [`IfcOptions`].
//!
//! Mapping summary:
//! - Spatial structure: IfcProject → IfcSite → IfcBuilding → IfcBuildingStorey (one per
//!   level, at its elevation) → IfcSpace (one per room, aggregated under its storey).
//! - Walls: IfcWall `.STANDARD.` with an Axis curve and a SweptSolid body (centreline
//!   rectangle extruded to the wall height), typed by an IfcWallType that carries the
//!   IfcMaterialLayerSet; occurrences use IfcMaterialLayerSetUsage (`.AXIS2.`, `.NEGATIVE.`,
//!   offset +t/2), so layer 1 is the wall's left face looking from start to end.
//! - Doors and windows: IfcOpeningElement voiding the host wall (IfcRelVoidsElement) and
//!   filled by IfcDoor/IfcWindow (IfcRelFillsElement) with overall width and height.
//! - Slabs `.FLOOR.` and roofs (IfcRoof aggregating a `.ROOF.` slab and `.PARAPET.` walls)
//!   as extruded polygons with holes; stairs as tread and landing boxes.
//! - Fixtures and devices as small placed boxes: IfcSanitaryTerminal, IfcWasteTerminal,
//!   IfcElectricAppliance, IfcOutlet, IfcSwitchingDevice, IfcLightFixture, IfcSensor.
//!
//! - Services (see `services.rs`): IfcDistributionSystem per network, pipe, duct and cable
//!   segments with swept solids, fittings, equipment and group assignment of terminals.
//!
//! Not for construction: requires review and stamp by a licensed engineer.

mod services;
mod step;
mod structural;

use std::collections::BTreeMap;
use step::{Ref, Step, list, opt_string, string};
use vastu_bim::{self as bim, Building, P2};

/// The note written into every exported file.
pub const NOT_FOR_CONSTRUCTION: &str =
    "Not for construction: requires review and stamp by a licensed engineer";

/// Header and naming options. All fields are written verbatim, so output is reproducible.
#[derive(Clone, Debug, PartialEq)]
pub struct IfcOptions {
    /// ISO 8601 timestamp for the STEP header (`FILE_NAME.time_stamp`). Fixed, never the clock.
    pub timestamp: String,
    /// File name recorded in the header.
    pub file_name: String,
    pub author: String,
    pub organization: String,
    /// IfcProject name; defaults to the building name.
    pub project_name: Option<String>,
}

impl Default for IfcOptions {
    fn default() -> Self {
        Self {
            timestamp: "2000-01-01T00:00:00".into(),
            file_name: "building.ifc".into(),
            author: "Vastu".into(),
            organization: "Vastu".into(),
            project_name: None,
        }
    }
}

/// Why a building could not be exported.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IfcError {
    /// A missing reference, repeated id or non-positive / non-finite dimension.
    #[error("{element}: {message}")]
    Invalid { element: String, message: String },
}

impl IfcError {
    /// Registry entry (`E-IFC-001`).
    pub fn code(&self) -> &'static vastu_core::Code {
        &vastu_core::IFC_INVALID
    }
}

type Result<T> = std::result::Result<T, IfcError>;

fn invalid(element: &str, message: impl Into<String>) -> IfcError {
    IfcError::Invalid {
        element: element.into(),
        message: message.into(),
    }
}

/// Writes `building` as an IFC4 STEP file.
pub fn write_ifc(building: &Building, opts: &IfcOptions) -> Result<String> {
    let mut w = Writer::new(building)?;
    w.run(opts)?;
    let data = w.s.finish();
    let header = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(({},{},{}),'2;1');\n\
         FILE_NAME({},{},({}),({}),'vastu-ifc {}','Vastu','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
        string("ViewDefinition [DesignTransferView_V1.0]"),
        string(NOT_FOR_CONSTRUCTION),
        string(&issue_line(building)),
        string(&opts.file_name),
        string(&opts.timestamp),
        string(&opts.author),
        string(&opts.organization),
        env!("CARGO_PKG_VERSION"),
    );
    Ok(format!("{header}{data}ENDSEC;\nEND-ISO-10303-21;\n"))
}

/// `Revision B, for-review, 2026-12-20`: the issue state recorded in the header and in the
/// IfcProject description. The date comes from the world file, never the clock.
fn issue_line(b: &Building) -> String {
    let p = &b.project;
    let mut line = format!("Revision {}, {}", p.revision_id(), p.status.as_str());
    if let Some(date) = &p.date {
        line += &format!(", {date}");
    }
    line
}

/// Shared geometry entities.
struct Ctx {
    body: Ref,
    axis: Ref,
    origin3: Ref,
    z: Ref,
}

struct Writer<'a> {
    b: &'a Building,
    s: Step,
    ctx: Option<Ctx>,
    levels: BTreeMap<&'a str, &'a bim::Level>,
    wall_types: BTreeMap<&'a str, &'a bim::WallType>,
    walls: BTreeMap<&'a str, &'a bim::Wall>,
    rooms: BTreeMap<&'a str, &'a bim::Room>,
    /// Storey per level id: (entity, placement).
    storeys: BTreeMap<&'a str, (Ref, Ref)>,
    /// Elements contained per level id, in emission order.
    contained: BTreeMap<&'a str, Vec<Ref>>,
    /// Elements referenced by each space (room id).
    in_space: BTreeMap<&'a str, Vec<Ref>>,
    spaces: BTreeMap<&'a str, Ref>,
    /// Wall entity and placement per wall id.
    wall_refs: BTreeMap<&'a str, (Ref, Ref)>,
    materials: BTreeMap<String, Ref>,
    /// Elements with a single named material.
    material_users: BTreeMap<String, Vec<Ref>>,
    /// IfcBuilding and its placement, set by `header_entities`.
    building: Option<(Ref, Ref)>,
    /// Elements contained directly in the building (footings, grid).
    in_building: Vec<Ref>,
    /// IfcSlab per architectural slab id.
    slab_refs: BTreeMap<&'a str, Ref>,
    /// Exported fixture, device and equipment elements by model id (for group assignment).
    elem_refs: BTreeMap<String, Ref>,
}

/// Positive and not NaN.
fn pos(v: f64) -> bool {
    v > 0.0
}

fn dir_of(deg: f64) -> P2 {
    let r = deg.to_radians();
    [vastu_math::cos(r), vastu_math::sin(r)]
}

impl<'a> Writer<'a> {
    fn new(b: &'a Building) -> Result<Self> {
        fn index<'a, T>(
            items: &'a [T],
            id: impl Fn(&'a T) -> &'a str,
            what: &str,
        ) -> Result<BTreeMap<&'a str, &'a T>> {
            let mut map = BTreeMap::new();
            for item in items {
                if map.insert(id(item), item).is_some() {
                    return Err(invalid(id(item), format!("duplicate {what} id")));
                }
            }
            Ok(map)
        }
        Ok(Self {
            b,
            s: Step::new(&b.id),
            ctx: None,
            levels: index(&b.levels, |l| &l.id, "level")?,
            wall_types: index(&b.wall_types, |t| &t.id, "wall type")?,
            walls: index(&b.walls, |w| &w.id, "wall")?,
            rooms: index(&b.rooms, |r| &r.id, "room")?,
            storeys: BTreeMap::new(),
            contained: BTreeMap::new(),
            in_space: BTreeMap::new(),
            spaces: BTreeMap::new(),
            wall_refs: BTreeMap::new(),
            materials: BTreeMap::new(),
            material_users: BTreeMap::new(),
            building: None,
            in_building: vec![],
            slab_refs: BTreeMap::new(),
            elem_refs: BTreeMap::new(),
        })
    }

    fn ctx(&self) -> &Ctx {
        self.ctx.as_ref().expect("context is written first")
    }

    fn guid(&mut self, key: &str) -> Result<String> {
        self.s
            .guid(key)
            .ok_or_else(|| invalid(key, "duplicate id; ids must be unique per collection"))
    }

    /// Fails if any REAL written since the last call was NaN or infinite.
    fn finite(&self, element: &str) -> Result<()> {
        if self.s.take_nonfinite() {
            return Err(invalid(element, "dimensions must be finite numbers"));
        }
        Ok(())
    }

    fn level(&self, element: &str, id: &str) -> Result<&'a bim::Level> {
        self.levels
            .get(id)
            .copied()
            .ok_or_else(|| invalid(element, format!("unknown level '{id}'")))
    }

    fn storey(&self, level: &str) -> (Ref, Ref) {
        self.storeys[level]
    }

    // ---- geometry helpers ---------------------------------------------------------------

    fn pt3(&mut self, p: [f64; 3]) -> Ref {
        let a = format!("({},{},{})", self.s.r(p[0]), self.s.r(p[1]), self.s.r(p[2]));
        self.s.add("IFCCARTESIANPOINT", &a)
    }

    fn pt2(&mut self, p: P2) -> Ref {
        let a = format!("({},{})", self.s.r(p[0]), self.s.r(p[1]));
        self.s.add("IFCCARTESIANPOINT", &a)
    }

    fn dir3(&mut self, d: [f64; 3]) -> Ref {
        let a = format!("({},{},{})", self.s.r(d[0]), self.s.r(d[1]), self.s.r(d[2]));
        self.s.add("IFCDIRECTION", &a)
    }

    /// IfcAxis2Placement3D at `loc` with Z up and the X axis along `x_dir` (plan).
    fn axis3(&mut self, loc: [f64; 3], x_dir: Option<P2>) -> Ref {
        let p = if loc == [0.0; 3] && self.ctx.is_some() {
            self.ctx().origin3
        } else {
            self.pt3(loc)
        };
        match x_dir {
            Some(d) => {
                let z = self.ctx().z;
                let x = self.dir3([d[0], d[1], 0.0]);
                self.s.add("IFCAXIS2PLACEMENT3D", &format!("{p},{z},{x}"))
            }
            None => self.s.add("IFCAXIS2PLACEMENT3D", &format!("{p},$,$")),
        }
    }

    fn placement(&mut self, rel: Option<Ref>, loc: [f64; 3], x_dir: Option<P2>) -> Ref {
        let axis = self.axis3(loc, x_dir);
        let rel = rel.map_or_else(|| "$".into(), |r| r.to_string());
        self.s.add("IFCLOCALPLACEMENT", &format!("{rel},{axis}"))
    }

    /// Box from `min` to `max` in the local frame, as an extruded rectangle.
    fn block(&mut self, min: [f64; 3], max: [f64; 3]) -> Ref {
        let centre = self.pt2([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]);
        let pos2 = self.s.add("IFCAXIS2PLACEMENT2D", &format!("{centre},$"));
        let a = format!(
            ".AREA.,$,{pos2},{},{}",
            self.s.r(max[0] - min[0]),
            self.s.r(max[1] - min[1])
        );
        let profile = self.s.add("IFCRECTANGLEPROFILEDEF", &a);
        self.extrude(profile, min[2], max[2] - min[2])
    }

    fn extrude(&mut self, profile: Ref, z0: f64, depth: f64) -> Ref {
        let pos = self.axis3([0.0, 0.0, z0], None);
        let z = self.ctx().z;
        let d = self.s.r(depth);
        self.s
            .add("IFCEXTRUDEDAREASOLID", &format!("{profile},{pos},{z},{d}"))
    }

    fn polyline(&mut self, points: &[P2], closed: bool) -> Ref {
        let mut refs: Vec<Ref> = points.iter().map(|&p| self.pt2(p)).collect();
        if closed {
            refs.push(refs[0]);
        }
        self.s.add("IFCPOLYLINE", &list(&refs))
    }

    /// Extruded polygon with holes; the outer ring is made counter-clockwise, holes clockwise.
    fn prism(&mut self, outline: &[P2], holes: &[Vec<P2>], z0: f64, depth: f64) -> Ref {
        let ring = |pts: &[P2], ccw: bool| {
            let mut v = pts.to_vec();
            if (bim::polygon_area(&v) > 0.0) != ccw {
                v.reverse();
            }
            v
        };
        let outer = ring(outline, true);
        let outer = self.polyline(&outer, true);
        let profile = if holes.is_empty() {
            self.s
                .add("IFCARBITRARYCLOSEDPROFILEDEF", &format!(".AREA.,$,{outer}"))
        } else {
            let inner: Vec<Ref> = holes
                .iter()
                .map(|h| {
                    let h = ring(h, false);
                    self.polyline(&h, true)
                })
                .collect();
            self.s.add(
                "IFCARBITRARYPROFILEDEFWITHVOIDS",
                &format!(".AREA.,$,{outer},{}", list(&inner)),
            )
        };
        self.extrude(profile, z0, depth)
    }

    /// IfcProductDefinitionShape with a SweptSolid body and an optional 2D axis curve.
    fn shape(&mut self, items: &[Ref], axis: Option<Ref>) -> Ref {
        let ctx = self.ctx();
        let (body_ctx, axis_ctx) = (ctx.body, ctx.axis);
        let mut reps = vec![];
        if let Some(curve) = axis {
            reps.push(self.s.add(
                "IFCSHAPEREPRESENTATION",
                &format!("{axis_ctx},'Axis','Curve2D',({curve})"),
            ));
        }
        reps.push(self.s.add(
            "IFCSHAPEREPRESENTATION",
            &format!("{body_ctx},'Body','SweptSolid',{}", list(items)),
        ));
        self.s
            .add("IFCPRODUCTDEFINITIONSHAPE", &format!("$,$,{}", list(&reps)))
    }

    fn material(&mut self, name: &str) -> Ref {
        if let Some(&m) = self.materials.get(name) {
            return m;
        }
        let m = self.s.add("IFCMATERIAL", &format!("{},$,$", string(name)));
        self.materials.insert(name.into(), m);
        m
    }

    fn uses_material(&mut self, name: &str, element: Ref) {
        self.material_users
            .entry(name.into())
            .or_default()
            .push(element);
    }

    /// An element with the common IfcElement attributes followed by `tail`.
    #[allow(clippy::too_many_arguments)]
    fn element(
        &mut self,
        entity: &str,
        key: &str,
        name: &str,
        object_type: Option<&str>,
        placement: Ref,
        shape: Option<Ref>,
        tail: &str,
    ) -> Result<Ref> {
        let g = self.guid(key)?;
        let shape = shape.map_or_else(|| "$".into(), |r| r.to_string());
        let a = format!(
            "{g},$,{},$,{},{placement},{shape},{}{tail}",
            string(name),
            opt_string(object_type),
            string(name),
        );
        Ok(self.s.add(entity, &a))
    }

    fn rel(&mut self, entity: &str, key: &str, args: &str) -> Result<Ref> {
        let g = self.guid(key)?;
        Ok(self.s.add(entity, &format!("{g},$,$,$,{args}")))
    }

    // ---- model --------------------------------------------------------------------------

    fn run(&mut self, opts: &IfcOptions) -> Result<()> {
        self.header_entities(opts)?;
        self.wall_types_and_walls()?;
        self.openings()?;
        self.slabs()?;
        self.structure()?;
        self.roofs()?;
        self.stairs()?;
        self.spaces_quantities()?;
        self.fixtures()?;
        self.devices()?;
        self.equipment()?;
        self.services()?;
        self.relationships()
    }

    fn header_entities(&mut self, opts: &IfcOptions) -> Result<()> {
        let b = self.b;
        let origin3 = self.pt3([0.0; 3]);
        let z = self.dir3([0.0, 0.0, 1.0]);
        let x = self.dir3([1.0, 0.0, 0.0]);
        let wcs = self
            .s
            .add("IFCAXIS2PLACEMENT3D", &format!("{origin3},{z},{x}"));
        let north = self.s.add("IFCDIRECTION", "(0.,1.)");
        let model = self.s.add(
            "IFCGEOMETRICREPRESENTATIONCONTEXT",
            &format!("$,'Model',3,0.00001,{wcs},{north}"),
        );
        let body = self.s.add(
            "IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
            &format!("'Body','Model',*,*,*,*,{model},$,.MODEL_VIEW.,$"),
        );
        let axis = self.s.add(
            "IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
            &format!("'Axis','Model',*,*,*,*,{model},$,.GRAPH_VIEW.,$"),
        );
        self.ctx = Some(Ctx {
            body,
            axis,
            origin3,
            z,
        });
        let units: Vec<Ref> = [
            ".LENGTHUNIT.,$,.METRE.",
            ".AREAUNIT.,$,.SQUARE_METRE.",
            ".VOLUMEUNIT.,$,.CUBIC_METRE.",
            ".PLANEANGLEUNIT.,$,.RADIAN.",
        ]
        .iter()
        .map(|u| self.s.add("IFCSIUNIT", &format!("*,{u}")))
        .collect();
        let units = self.s.add("IFCUNITASSIGNMENT", &list(&units));
        let g = self.guid("project")?;
        let project_name = opts.project_name.as_deref().unwrap_or(&b.name);
        let project = self.s.add(
            "IFCPROJECT",
            &format!(
                "{g},$,{},{},$,{},$,({model}),{units}",
                string(project_name),
                string(&format!("{}. {NOT_FOR_CONSTRUCTION}", issue_line(b))),
                string(&b.name),
            ),
        );
        let site_place = self.placement(None, [0.0; 3], None);
        let g = self.guid("site")?;
        let (site_rep, ref_elev, title) = self.site_extras()?;
        let site = self.s.add(
            "IFCSITE",
            &format!(
                "{g},$,'Site',$,$,{site_place},{site_rep},$,.ELEMENT.,$,$,{ref_elev},{title},$"
            ),
        );
        let building_place = self.placement(Some(site_place), [0.0; 3], None);
        let g = self.guid("building")?;
        let building = self.s.add(
            "IFCBUILDING",
            &format!(
                "{g},$,{},$,$,{building_place},$,{},.ELEMENT.,$,$,$",
                string(&b.id),
                string(&b.name)
            ),
        );
        self.building = Some((building, building_place));
        self.rel(
            "IFCRELAGGREGATES",
            "agg:project",
            &format!("{project},({site})"),
        )?;
        self.rel(
            "IFCRELAGGREGATES",
            "agg:site",
            &format!("{site},({building})"),
        )?;
        let mut storeys = vec![];
        for l in &b.levels {
            let place = self.placement(Some(building_place), [0.0, 0.0, l.elevation], None);
            let g = self.guid(&format!("level:{}", l.id))?;
            let elev = self.s.r(l.elevation);
            let storey = self.s.add(
                "IFCBUILDINGSTOREY",
                &format!(
                    "{g},$,{},$,$,{place},$,{},.ELEMENT.,{elev}",
                    string(&l.name),
                    string(&l.id)
                ),
            );
            self.finite(&l.id)?;
            if !pos(l.height) {
                return Err(invalid(&l.id, "level height must be positive"));
            }
            self.storeys.insert(&l.id, (storey, place));
            storeys.push(storey);
        }
        if !storeys.is_empty() {
            self.rel(
                "IFCRELAGGREGATES",
                "agg:building",
                &format!("{building},{}", list(&storeys)),
            )?;
        }
        Ok(())
    }

    fn wall_types_and_walls(&mut self) -> Result<()> {
        let b = self.b;
        // Walls grouped by type keep one usage and one material/type relationship per type.
        let mut by_type: BTreeMap<&str, Vec<Ref>> = BTreeMap::new();
        for w in &b.walls {
            let level = self.level(&w.id, &w.level)?;
            let t = self
                .wall_types
                .get(w.wall_type.as_str())
                .copied()
                .ok_or_else(|| invalid(&w.id, format!("unknown wall type '{}'", w.wall_type)))?;
            let (len, thick) = (w.length(), t.thickness());
            let height = w.height.unwrap_or(level.height);
            if !(pos(len) && pos(thick) && pos(height)) {
                return Err(invalid(
                    &w.id,
                    "wall length, type thickness and height must be positive",
                ));
            }
            let (_, storey_place) = self.storey(&w.level);
            let place = self.placement(
                Some(storey_place),
                [w.start[0], w.start[1], w.base_offset],
                Some(w.direction()),
            );
            let axis = self.polyline(&[[0.0, 0.0], [len, 0.0]], false);
            let body = self.block([0.0, -thick / 2.0, 0.0], [len, thick / 2.0, height]);
            let shape = self.shape(&[body], Some(axis));
            let wall = self.element(
                "IFCWALL",
                &format!("wall:{}", w.id),
                &w.id,
                Some(&t.name),
                place,
                Some(shape),
                ",.STANDARD.",
            )?;
            self.finite(&w.id)?;
            self.wall_refs.insert(&w.id, (wall, place));
            self.contained.entry(&w.level).or_default().push(wall);
            by_type.entry(&t.id).or_default().push(wall);
        }
        for t in &b.wall_types {
            let mut layers = vec![];
            for l in &t.layers {
                if l.thickness.is_nan() || l.thickness < 0.0 {
                    return Err(invalid(&t.id, "layer thickness must be zero or positive"));
                }
                let m = self.material(&l.material);
                let category = format!("{:?}", l.function);
                let th = self.s.r(l.thickness);
                layers.push(self.s.add(
                    "IFCMATERIALLAYER",
                    &format!(
                        "{m},{th},$,{},$,{},$",
                        string(&l.material),
                        string(&category)
                    ),
                ));
            }
            self.finite(&t.id)?;
            if layers.is_empty() {
                return Err(invalid(&t.id, "wall type needs at least one layer"));
            }
            let set = self.s.add(
                "IFCMATERIALLAYERSET",
                &format!("{},{},$", list(&layers), string(&t.name)),
            );
            let g = self.guid(&format!("wall_type:{}", t.id))?;
            let predefined = if t.external {
                ".SOLIDWALL."
            } else {
                ".PARTITIONING."
            };
            let ty = self.s.add(
                "IFCWALLTYPE",
                &format!(
                    "{g},$,{},$,$,$,$,{},{},{predefined}",
                    string(&t.name),
                    string(&t.id),
                    string(&t.id)
                ),
            );
            self.rel(
                "IFCRELASSOCIATESMATERIAL",
                &format!("mat:wall_type:{}", t.id),
                &format!("({ty}),{set}"),
            )?;
            if let Some(walls) = by_type.get(t.id.as_str()) {
                let off = self.s.r(t.thickness() / 2.0);
                let usage = self.s.add(
                    "IFCMATERIALLAYERSETUSAGE",
                    &format!("{set},.AXIS2.,.NEGATIVE.,{off},$"),
                );
                self.rel(
                    "IFCRELASSOCIATESMATERIAL",
                    &format!("mat:walls:{}", t.id),
                    &format!("{},{usage}", list(walls)),
                )?;
                self.rel(
                    "IFCRELDEFINESBYTYPE",
                    &format!("type:walls:{}", t.id),
                    &format!("{},{ty}", list(walls)),
                )?;
            }
        }
        Ok(())
    }

    /// Opening in a host wall plus its filling; returns (filler placement parent, level id).
    #[allow(clippy::too_many_arguments)]
    fn opening(
        &mut self,
        kind: &str,
        id: &str,
        host: &str,
        offset: f64,
        z: f64,
        width: f64,
        height: f64,
    ) -> Result<(Ref, Ref, &'a str, f64)> {
        let w = self
            .walls
            .get(host)
            .copied()
            .ok_or_else(|| invalid(id, format!("unknown host wall '{host}'")))?;
        if !(pos(width) && pos(height)) {
            return Err(invalid(id, "opening width and height must be positive"));
        }
        let thick = self.wall_types[w.wall_type.as_str()].thickness();
        let (wall, wall_place) = self.wall_refs[host];
        let place = self.placement(Some(wall_place), [offset, 0.0, z - w.base_offset], None);
        let depth = thick + 0.2;
        let body = self.block(
            [-width / 2.0, -depth / 2.0, 0.0],
            [width / 2.0, depth / 2.0, height],
        );
        let shape = self.shape(&[body], None);
        let opening = self.element(
            "IFCOPENINGELEMENT",
            &format!("opening:{kind}:{id}"),
            &format!("{id}_opening"),
            None,
            place,
            Some(shape),
            ",.OPENING.",
        )?;
        self.rel(
            "IFCRELVOIDSELEMENT",
            &format!("voids:{kind}:{id}"),
            &format!("{wall},{opening}"),
        )?;
        Ok((opening, place, &w.level, thick))
    }

    fn openings(&mut self) -> Result<()> {
        let b = self.b;
        for d in &b.doors {
            let (opening, op_place, level, thick) =
                self.opening("door", &d.id, &d.wall, d.offset, 0.0, d.width, d.height)?;
            let place = self.placement(Some(op_place), [0.0; 3], None);
            let leaf = 0.05_f64.min(thick);
            let body = self.block(
                [-d.width / 2.0, -leaf / 2.0, 0.0],
                [d.width / 2.0, leaf / 2.0, d.height],
            );
            let shape = self.shape(&[body], None);
            use bim::DoorOperation::*;
            let (op, user) = match d.operation {
                SingleLeft => (".SINGLE_SWING_LEFT.", "$".into()),
                SingleRight => (".SINGLE_SWING_RIGHT.", "$".into()),
                Double => (".DOUBLE_DOOR_SINGLE_SWING.", "$".into()),
                Sliding => (".SLIDING_TO_LEFT.", "$".into()),
                Pocket => (".USERDEFINED.", string("POCKET")),
            };
            let tail = format!(
                ",{},{},.DOOR.,{op},{user}",
                self.s.r(d.height),
                self.s.r(d.width)
            );
            let door = self.element(
                "IFCDOOR",
                &format!("door:{}", d.id),
                &d.id,
                None,
                place,
                Some(shape),
                &tail,
            )?;
            self.finite(&d.id)?;
            self.rel(
                "IFCRELFILLSELEMENT",
                &format!("fills:door:{}", d.id),
                &format!("{opening},{door}"),
            )?;
            self.contained.entry(level).or_default().push(door);
            self.uses_material(&d.leaf_material, door);
        }
        for win in &b.windows {
            let (opening, op_place, level, thick) = self.opening(
                "window", &win.id, &win.wall, win.offset, win.sill, win.width, win.height,
            )?;
            let place = self.placement(Some(op_place), [0.0; 3], None);
            let frame = 0.05_f64.min(thick);
            let body = self.block(
                [-win.width / 2.0, -frame / 2.0, 0.0],
                [win.width / 2.0, frame / 2.0, win.height],
            );
            let shape = self.shape(&[body], None);
            let partition = match win.panes {
                1 => ".SINGLE_PANEL.",
                2 => ".DOUBLE_PANEL_VERTICAL.",
                3 => ".TRIPLE_PANEL_VERTICAL.",
                _ => ".NOTDEFINED.",
            };
            let tail = format!(
                ",{},{},.WINDOW.,{partition},$",
                self.s.r(win.height),
                self.s.r(win.width)
            );
            let window = self.element(
                "IFCWINDOW",
                &format!("window:{}", win.id),
                &win.id,
                Some(&format!("{:?}", win.operation)),
                place,
                Some(shape),
                &tail,
            )?;
            self.finite(&win.id)?;
            self.rel(
                "IFCRELFILLSELEMENT",
                &format!("fills:window:{}", win.id),
                &format!("{opening},{window}"),
            )?;
            self.contained.entry(level).or_default().push(window);
            self.uses_material(&win.frame_material, window);
        }
        Ok(())
    }

    fn check_polygon(id: &str, outline: &[P2], holes: &[Vec<P2>]) -> Result<()> {
        if outline.len() < 3 || bim::polygon_area(outline).abs() <= 0.0 {
            return Err(invalid(
                id,
                "outline needs three or more points enclosing area",
            ));
        }
        if holes
            .iter()
            .any(|h| h.len() < 3 || bim::polygon_area(h).abs() <= 0.0)
        {
            return Err(invalid(
                id,
                "holes need three or more points enclosing area",
            ));
        }
        Ok(())
    }

    fn slabs(&mut self) -> Result<()> {
        let b = self.b;
        for s in &b.slabs {
            self.level(&s.id, &s.level)?;
            Self::check_polygon(&s.id, &s.outline, &s.holes)?;
            if !pos(s.thickness) {
                return Err(invalid(&s.id, "slab thickness must be positive"));
            }
            let (_, storey_place) = self.storey(&s.level);
            let place = self.placement(Some(storey_place), [0.0; 3], None);
            let body = self.prism(&s.outline, &s.holes, s.top - s.thickness, s.thickness);
            let shape = self.shape(&[body], None);
            let slab = self.element(
                "IFCSLAB",
                &format!("slab:{}", s.id),
                &s.id,
                None,
                place,
                Some(shape),
                self.slab_type(s),
            )?;
            self.finite(&s.id)?;
            self.contained.entry(&s.level).or_default().push(slab);
            self.slab_properties(&s.id, slab)?;
            self.uses_material(&s.material, slab);
        }
        Ok(())
    }

    /// Mirrors `vastu-building`: a slab on the same level with the same outline supports the
    /// roof deck (deck top = slab top + roof thickness, slab holes reused); otherwise the
    /// deck's top is the level floor. Falls and pitches are not modelled (flat plate).
    fn roofs(&mut self) -> Result<()> {
        let b = self.b;
        for r in &b.roofs {
            self.level(&r.id, &r.level)?;
            let support = b
                .slabs
                .iter()
                .find(|s| s.level == r.level && s.outline == r.outline);
            let holes = support.map_or(&[][..], |s| &s.holes[..]);
            Self::check_polygon(&r.id, &r.outline, holes)?;
            if !pos(r.thickness) {
                return Err(invalid(&r.id, "roof thickness must be positive"));
            }
            let top = support.map_or(0.0, |s| s.top + r.thickness);
            let (_, storey_place) = self.storey(&r.level);
            let roof_place = self.placement(Some(storey_place), [0.0; 3], None);
            let (predefined, parapet) = match r.kind {
                bim::RoofKind::Flat { parapet_height, .. } => (".FLAT_ROOF.", parapet_height),
                bim::RoofKind::Pitched { .. } => (".GABLE_ROOF.", 0.0),
            };
            let roof = self.element(
                "IFCROOF",
                &format!("roof:{}", r.id),
                &r.id,
                None,
                roof_place,
                None,
                &format!(",{predefined}"),
            )?;
            let place = self.placement(Some(roof_place), [0.0; 3], None);
            let body = self.prism(&r.outline, holes, top - r.thickness, r.thickness);
            let shape = self.shape(&[body], None);
            let deck = self.element(
                "IFCSLAB",
                &format!("roof_slab:{}", r.id),
                &format!("{}_roof_slab", r.id),
                None,
                place,
                Some(shape),
                ",.ROOF.",
            )?;
            self.uses_material(&r.material, deck);
            let mut parts = vec![deck];
            if parapet > 0.0 {
                let n = r.outline.len();
                for i in 0..n {
                    let (a, z) = (r.outline[i], r.outline[(i + 1) % n]);
                    let len = ((z[0] - a[0]).powi(2) + (z[1] - a[1]).powi(2)).sqrt();
                    if len <= 0.0 {
                        continue;
                    }
                    let dir = [(z[0] - a[0]) / len, (z[1] - a[1]) / len];
                    let place = self.placement(Some(roof_place), [a[0], a[1], top], Some(dir));
                    let body = self.block([-0.1, -0.1, 0.0], [len + 0.1, 0.1, parapet]);
                    let shape = self.shape(&[body], None);
                    let wall = self.element(
                        "IFCWALL",
                        &format!("parapet:{}:{i}", r.id),
                        &format!("{}_parapet_{i}", r.id),
                        Some("Parapet"),
                        place,
                        Some(shape),
                        ",.PARAPET.",
                    )?;
                    self.uses_material(&r.material, wall);
                    parts.push(wall);
                }
            }
            self.finite(&r.id)?;
            self.rel(
                "IFCRELAGGREGATES",
                &format!("agg:roof:{}", r.id),
                &format!("{roof},{}", list(&parts)),
            )?;
            self.contained.entry(&r.level).or_default().push(roof);
        }
        Ok(())
    }

    /// Treads and landing as boxes, matching the building compiler's layout.
    fn stairs(&mut self) -> Result<()> {
        use bim::StairKind::*;
        let b = self.b;
        for s in &b.stairs {
            self.level(&s.id, &s.from_level)?;
            self.level(&s.id, &s.to_level)?;
            let rise = s
                .riser_height(&b.levels)
                .filter(|&v| v > 0.0)
                .ok_or_else(|| invalid(&s.id, "stair must rise to a higher level"))?;
            if s.risers < 2 || !(pos(s.going) && pos(s.width)) {
                return Err(invalid(
                    &s.id,
                    "stair needs two or more risers and positive going and width",
                ));
            }
            let half = s.width / 2.0;
            let first = if s.kind == Straight {
                s.risers
            } else {
                s.risers / 2
            };
            let run = f64::from(first) * s.going;
            let mid = f64::from(first) * rise;
            let depth = s.landing_depth;
            // Second-flight frame → stair frame (rotations by 180° or 90° keep boxes aligned).
            let turn = |x: f64, y: f64| -> P2 {
                match s.kind {
                    DogLeg => [run - x, s.width - y],
                    LShaped => [run + depth / 2.0 - y, half + x],
                    Straight => [x, y],
                }
            };
            let (_, storey_place) = self.storey(&s.from_level);
            let place = self.placement(
                Some(storey_place),
                [s.origin[0], s.origin[1], 0.0],
                Some(dir_of(s.direction_deg)),
            );
            let mut items = vec![];
            for i in 0..s.risers {
                let second = i >= first;
                let k = if second { i - first } else { i };
                let x = f64::from(k) * s.going;
                let h = f64::from(i) * rise;
                let (mut lo, mut hi) = ([x, -half], [x + s.going, half]);
                if second {
                    let (p, q) = (turn(lo[0], lo[1]), turn(hi[0], hi[1]));
                    lo = [p[0].min(q[0]), p[1].min(q[1])];
                    hi = [p[0].max(q[0]), p[1].max(q[1])];
                }
                items.push(self.block([lo[0], lo[1], h], [hi[0], hi[1], h + rise]));
            }
            if s.kind != Straight {
                if !pos(depth) {
                    return Err(invalid(&s.id, "landing depth must be positive"));
                }
                let far = if s.kind == DogLeg { 3.0 * half } else { half };
                items.push(self.block([run, -half, mid - 0.16], [run + depth, far, mid]));
            }
            let shape = self.shape(&items, None);
            let predefined = match s.kind {
                Straight => ".STRAIGHT_RUN_STAIR.",
                DogLeg => ".HALF_TURN_STAIR.",
                LShaped => ".QUARTER_TURN_STAIR.",
            };
            let stair = self.element(
                "IFCSTAIR",
                &format!("stair:{}", s.id),
                &s.id,
                None,
                place,
                Some(shape),
                &format!(",{predefined}"),
            )?;
            self.finite(&s.id)?;
            self.contained.entry(&s.from_level).or_default().push(stair);
            self.uses_material(&s.material, stair);
        }
        Ok(())
    }

    fn spaces_quantities(&mut self) -> Result<()> {
        use bim::RoomUse::*;
        let b = self.b;
        let mut per_level: BTreeMap<&str, Vec<Ref>> = BTreeMap::new();
        for r in &b.rooms {
            let level = self.level(&r.id, &r.level)?;
            Self::check_polygon(&r.id, &r.boundary, &[])?;
            let height = r.ceiling_height.unwrap_or(level.height);
            if !pos(height) {
                return Err(invalid(&r.id, "room height must be positive"));
            }
            let external = matches!(r.room_use, Balcony | Terrace | Roof);
            let (_, storey_place) = self.storey(&r.level);
            let place = self.placement(Some(storey_place), [0.0; 3], None);
            let body = self.prism(&r.boundary, &[], 0.0, height);
            let shape = self.shape(&[body], None);
            let g = self.guid(&format!("space:{}", r.id))?;
            let use_name = match &r.room_use {
                Other(name) => name.clone(),
                u => format!("{u:?}"),
            };
            let space = self.s.add(
                "IFCSPACE",
                &format!(
                    "{g},$,{},$,{},{place},{shape},{},.ELEMENT.,{},$",
                    string(&r.id),
                    string(&use_name),
                    string(&r.name),
                    if external { ".EXTERNAL." } else { ".INTERNAL." },
                ),
            );
            self.spaces.insert(&r.id, space);
            per_level.entry(&r.level).or_default().push(space);

            let area = r.gross_area();
            let n = r.boundary.len();
            let perimeter: f64 = (0..n)
                .map(|i| {
                    let (a, z) = (r.boundary[i], r.boundary[(i + 1) % n]);
                    ((z[0] - a[0]).powi(2) + (z[1] - a[1]).powi(2)).sqrt()
                })
                .sum();
            let (ar, he, pe, vo) = (
                self.s.r(area),
                self.s.r(height),
                self.s.r(perimeter),
                self.s.r(area * height),
            );
            let props = [
                format!("'Reference',$,IFCIDENTIFIER({}),$", string(&r.id)),
                format!(
                    "'IsExternal',$,IFCBOOLEAN({}),$",
                    if external { ".T." } else { ".F." }
                ),
                format!("'GrossPlannedArea',$,IFCAREAMEASURE({ar}),$"),
            ];
            let props: Vec<Ref> = props
                .iter()
                .map(|p| self.s.add("IFCPROPERTYSINGLEVALUE", p))
                .collect();
            let g = self.guid(&format!("pset:space:{}", r.id))?;
            let pset = self.s.add(
                "IFCPROPERTYSET",
                &format!("{g},$,'Pset_SpaceCommon',$,{}", list(&props)),
            );
            self.rel(
                "IFCRELDEFINESBYPROPERTIES",
                &format!("defines:pset:space:{}", r.id),
                &format!("({space}),{pset}"),
            )?;
            let qs = [
                ("IFCQUANTITYLENGTH", format!("'Height',$,$,{he},$")),
                ("IFCQUANTITYAREA", format!("'GrossFloorArea',$,$,{ar},$")),
                ("IFCQUANTITYLENGTH", format!("'GrossPerimeter',$,$,{pe},$")),
                ("IFCQUANTITYVOLUME", format!("'GrossVolume',$,$,{vo},$")),
            ];
            let qs: Vec<Ref> = qs.iter().map(|(e, a)| self.s.add(e, a)).collect();
            let g = self.guid(&format!("qto:space:{}", r.id))?;
            let qto = self.s.add(
                "IFCELEMENTQUANTITY",
                &format!(
                    "{g},$,'Qto_SpaceBaseQuantities',$,'BaseQuantities',{}",
                    list(&qs)
                ),
            );
            self.rel(
                "IFCRELDEFINESBYPROPERTIES",
                &format!("defines:qto:space:{}", r.id),
                &format!("({space}),{qto}"),
            )?;
            self.finite(&r.id)?;
        }
        for l in &b.levels {
            if let Some(spaces) = per_level.get(l.id.as_str()) {
                let (storey, _) = self.storey(&l.id);
                self.rel(
                    "IFCRELAGGREGATES",
                    &format!("agg:spaces:{}", l.id),
                    &format!("{storey},{}", list(spaces)),
                )?;
            }
        }
        Ok(())
    }

    /// A small placed box element in a room: contained in the room's storey and referenced
    /// by its space.
    #[allow(clippy::too_many_arguments)]
    fn terminal(
        &mut self,
        id: &str,
        key: &str,
        room: Option<&str>,
        entity: &str,
        object_type: Option<&str>,
        predefined: &str,
        at: [f64; 3],
        rotation_deg: f64,
        size: [f64; 3],
    ) -> Result<()> {
        // A device outside any room is contained by its level only.
        let (level, space) = match room {
            Some(room) => {
                let r = self
                    .rooms
                    .get(room)
                    .copied()
                    .ok_or_else(|| invalid(id, format!("unknown room '{room}'")))?;
                (r.level.as_str(), Some(r.id.as_str()))
            }
            None => {
                let d = self.b.devices.iter().find(|d| d.id == id);
                let level = d.and_then(|d| d.level.as_deref());
                (
                    level.ok_or_else(|| invalid(id, "device has no room or level"))?,
                    None,
                )
            }
        };
        let (_, storey_place) = self.storey(level);
        let place = self.placement(Some(storey_place), at, Some(dir_of(rotation_deg)));
        let body = self.block(
            [-size[0] / 2.0, -size[1] / 2.0, 0.0],
            [size[0] / 2.0, size[1] / 2.0, size[2]],
        );
        let shape = self.shape(&[body], None);
        let e = self.element(
            entity,
            key,
            id,
            object_type,
            place,
            Some(shape),
            &format!(",{predefined}"),
        )?;
        self.finite(id)?;
        self.elem_refs.entry(id.to_owned()).or_insert(e);
        self.contained.entry(level).or_default().push(e);
        if let Some(space) = space {
            self.in_space.entry(space).or_default().push(e);
        }
        Ok(())
    }

    fn fixtures(&mut self) -> Result<()> {
        use bim::FixtureKind::*;
        let b = self.b;
        for f in &b.fixtures {
            const SAN: &str = "IFCSANITARYTERMINAL";
            let (entity, ty, size) = match &f.kind {
                Wc => (SAN, ".TOILETPAN.", [0.38, 0.65, 0.4]),
                Basin => (SAN, ".WASHHANDBASIN.", [0.55, 0.45, 0.85]),
                Shower => (SAN, ".SHOWER.", [0.9, 0.9, 0.05]),
                Bathtub => (SAN, ".BATH.", [1.7, 0.75, 0.55]),
                Bidet => (SAN, ".BIDET.", [0.38, 0.55, 0.4]),
                KitchenSink => (SAN, ".SINK.", [0.8, 0.5, 0.9]),
                Shattaf | Ablution | Other(_) => (SAN, ".USERDEFINED.", [0.2, 0.2, 0.2]),
                FloorDrain => ("IFCWASTETERMINAL", ".FLOORWASTE.", [0.15, 0.15, 0.02]),
                Dishwasher => ("IFCELECTRICAPPLIANCE", ".DISHWASHER.", [0.6, 0.6, 0.85]),
                WashingMachine => ("IFCELECTRICAPPLIANCE", ".WASHINGMACHINE.", [0.6, 0.6, 0.85]),
            };
            let name = match &f.kind {
                Other(n) => n.clone(),
                k => format!("{k:?}"),
            };
            self.terminal(
                &f.id,
                &format!("fixture:{}", f.id),
                Some(&f.room),
                entity,
                Some(&name),
                ty,
                [f.position[0], f.position[1], 0.0],
                f.rotation_deg,
                size,
            )?;
        }
        Ok(())
    }

    fn devices(&mut self) -> Result<()> {
        use bim::DeviceKind::*;
        let b = self.b;
        for d in &b.devices {
            let (entity, ty, name) = match &d.kind {
                Socket { .. } => ("IFCOUTLET", ".POWEROUTLET.", "Socket".to_string()),
                DataPoint => ("IFCOUTLET", ".DATAOUTLET.", "Data point".into()),
                Switch { .. } => ("IFCSWITCHINGDEVICE", ".TOGGLESWITCH.", "Switch".into()),
                Isolator { .. } => (
                    "IFCSWITCHINGDEVICE",
                    ".SWITCHDISCONNECTOR.",
                    "Isolator".into(),
                ),
                Light { .. } => ("IFCLIGHTFIXTURE", ".POINTSOURCE.", "Light".into()),
                SmokeDetector => ("IFCSENSOR", ".SMOKESENSOR.", "Smoke detector".into()),
                HeatDetector => ("IFCSENSOR", ".HEATSENSOR.", "Heat detector".into()),
                ManualCallPoint => ("IFCALARM", ".BREAKGLASSBUTTON.", "Manual call point".into()),
                Sounder => ("IFCALARM", ".SIREN.", "Sounder".into()),
                ExtractFan { .. } => ("IFCFAN", ".PROPELLORAXIAL.", "Extract fan".into()),
                Diffuser { supply, .. } => (
                    "IFCAIRTERMINAL",
                    if *supply { ".DIFFUSER." } else { ".GRILLE." },
                    if *supply {
                        "Supply diffuser"
                    } else {
                        "Return grille"
                    }
                    .into(),
                ),
                Thermostat => ("IFCSENSOR", ".TEMPERATURESENSOR.", "Thermostat".into()),
                EmergencyLight => (
                    "IFCLIGHTFIXTURE",
                    ".SECURITYLIGHTING.",
                    "Emergency light".into(),
                ),
                Other { name } => ("IFCSWITCHINGDEVICE", ".USERDEFINED.", name.clone()),
            };
            let (size, z) = match d.kind {
                Light { .. } | SmokeDetector | HeatDetector | EmergencyLight => {
                    ([0.3, 0.3, 0.05], d.height - 0.05)
                }
                _ => ([0.09, 0.09, 0.09], d.height - 0.045),
            };
            self.terminal(
                &d.id,
                &format!("device:{}", d.id),
                d.room.as_deref(),
                entity,
                Some(&name),
                ty,
                [d.position[0], d.position[1], z],
                0.0,
                size,
            )?;
        }
        Ok(())
    }

    fn relationships(&mut self) -> Result<()> {
        let b = self.b;
        for (name, users) in std::mem::take(&mut self.material_users) {
            let m = self.material(&name);
            self.rel(
                "IFCRELASSOCIATESMATERIAL",
                &format!("mat:{name}"),
                &format!("{},{m}", list(&users)),
            )?;
        }
        for l in &b.levels {
            if let Some(elements) = self.contained.get(l.id.as_str()).cloned() {
                let (storey, _) = self.storey(&l.id);
                self.rel(
                    "IFCRELCONTAINEDINSPATIALSTRUCTURE",
                    &format!("contain:{}", l.id),
                    &format!("{},{storey}", list(&elements)),
                )?;
            }
        }
        if !self.in_building.is_empty() {
            let (building, _) = self.building.expect("building is written first");
            let elements = self.in_building.clone();
            self.rel(
                "IFCRELCONTAINEDINSPATIALSTRUCTURE",
                "contain:building",
                &format!("{},{building}", list(&elements)),
            )?;
        }
        for r in &b.rooms {
            if let Some(elements) = self.in_space.get(r.id.as_str()).cloned() {
                let space = self.spaces[r.id.as_str()];
                self.rel(
                    "IFCRELREFERENCEDINSPATIALSTRUCTURE",
                    &format!("ref:{}", r.id),
                    &format!("{},{space}", list(&elements)),
                )?;
            }
        }
        Ok(())
    }
}
