//! Structural members in IFC4: IfcGrid, IfcColumn, IfcBeam, IfcFooting, structural slab
//! types, concrete materials and reinforcement.
//!
//! Reinforcement choice: bars are NOT written as IfcReinforcingBar elements. A villa carries
//! thousands of bars and the designer's output is a preliminary schedule of bar sets (mark,
//! diameter, count, cut length), not placed bar geometry. Each host element therefore gets a
//! `Pset_VastuReinforcement` property set (bar sets as text, bar count, total mass in kg) and
//! an `Qto_VastuConcrete` element quantity with net concrete volume. Placed bars can follow
//! once the designer produces bar geometry.
//!
//! Not for construction: requires review and stamp by a licensed engineer.

use super::{Result, Writer, dir_of, invalid, pos};
use crate::step::{Ref, list, string};
use std::collections::BTreeMap;
use vastu_bim::{self as bim, ElementClass, P2, Section};

/// A property value for a property set.
pub(crate) enum Pv {
    Text(String),
    Real(f64),
    Int(i64),
}

/// Mass per metre of a round bar, kg/m (density 7850 kg/m3).
pub(crate) fn bar_kg_per_m(diameter_mm: u32) -> f64 {
    let d = f64::from(diameter_mm) / 1000.0;
    std::f64::consts::PI / 4.0 * d * d * 7850.0
}

impl<'a> Writer<'a> {
    /// IfcPropertySet with `props`, related to `elements`.
    pub(crate) fn pset(
        &mut self,
        key: &str,
        name: &str,
        props: &[(&str, Pv)],
        elements: &[Ref],
    ) -> Result<()> {
        let mut refs = vec![];
        for (n, v) in props {
            let val = match v {
                Pv::Text(t) => format!("IFCTEXT({})", string(t)),
                Pv::Real(r) => format!("IFCREAL({})", self.s.r(*r)),
                Pv::Int(i) => format!("IFCINTEGER({i})"),
            };
            refs.push(self.s.add(
                "IFCPROPERTYSINGLEVALUE",
                &format!("{},$,{val},$", string(n)),
            ));
        }
        let g = self.guid(&format!("pset:{key}"))?;
        let set = self.s.add(
            "IFCPROPERTYSET",
            &format!("{g},$,{},$,{}", string(name), list(&refs)),
        );
        self.rel(
            "IFCRELDEFINESBYPROPERTIES",
            &format!("psetrel:{key}"),
            &format!("{},{set}", list(elements)),
        )?;
        Ok(())
    }

    /// IfcElementQuantity with a net volume (and optional length) for one element.
    fn quantities(
        &mut self,
        key: &str,
        name: &str,
        volume: f64,
        length: Option<f64>,
        e: Ref,
    ) -> Result<()> {
        let mut q = vec![self.s.add(
            "IFCQUANTITYVOLUME",
            &format!("'NetVolume',$,$,{},$", self.s.r(volume)),
        )];
        if let Some(l) = length {
            q.push(self.s.add(
                "IFCQUANTITYLENGTH",
                &format!("'Length',$,$,{},$", self.s.r(l)),
            ));
        }
        let g = self.guid(&format!("qto:{key}"))?;
        let set = self.s.add(
            "IFCELEMENTQUANTITY",
            &format!("{g},$,{},$,'Vastu',{}", string(name), list(&q)),
        );
        self.rel(
            "IFCRELDEFINESBYPROPERTIES",
            &format!("qtorel:{key}"),
            &format!("({e}),{set}"),
        )?;
        Ok(())
    }

    /// Site representation (plot footprint), elevation and plot number for IfcSite.
    pub(crate) fn site_extras(&mut self) -> Result<(String, String, String)> {
        let Some(site) = self.b.site.as_ref() else {
            return Ok(("$".into(), "$".into(), "$".into()));
        };
        let mut rep = "$".to_string();
        if site.plot.len() >= 3 {
            if bim::polygon_area(&site.plot).abs() <= 0.0 {
                return Err(invalid("site", "plot boundary must enclose area"));
            }
            let mut plot = site.plot.clone();
            if bim::polygon_area(&plot) < 0.0 {
                plot.reverse();
            }
            let curve = self.polyline(&plot, true);
            let axis = self.ctx().axis;
            let r = self.s.add(
                "IFCSHAPEREPRESENTATION",
                &format!("{axis},'FootPrint','Curve2D',({curve})"),
            );
            rep = self
                .s
                .add("IFCPRODUCTDEFINITIONSHAPE", &format!("$,$,({r})"))
                .to_string();
        }
        let elev = self.s.r(site.ground_level);
        self.finite("site")?;
        let title = site
            .plot_number
            .as_deref()
            .map_or_else(|| "$".into(), string);
        Ok((rep, elev, title))
    }

    /// Slab predefined type. With a structure, a concrete slab on a level near ground that
    /// no floor or roof beam supports is a ground-supported `BASESLAB`; the rest are floors.
    pub(crate) fn slab_type(&self, slab: &bim::Slab) -> &'static str {
        let Some(st) = self.b.structure.as_ref() else {
            return ",.FLOOR.";
        };
        let ground = self.b.site.as_ref().map_or(0.0, |s| s.ground_level);
        let near_ground = self
            .levels
            .get(slab.level.as_str())
            .is_some_and(|l| l.elevation <= ground + 1.0);
        let beamed = st
            .beams
            .iter()
            .any(|b| b.level == slab.level && b.kind != bim::BeamKind::Ground);
        if near_ground && !beamed && slab.material.to_lowercase().contains("concrete") {
            ",.BASESLAB."
        } else {
            ",.FLOOR."
        }
    }

    /// Property set from the slab design of architectural slab `id`, if any.
    pub(crate) fn slab_properties(&mut self, id: &'a str, slab: Ref) -> Result<()> {
        self.slab_refs.insert(id, slab);
        let Some(st) = self.b.structure.as_ref() else {
            return Ok(());
        };
        let Some(d) = st.slabs.iter().find(|d| d.slab == id) else {
            return Ok(());
        };
        let dir = format!("{:?}", d.span_direction);
        self.pset(
            &format!("slab:{id}"),
            "Pset_VastuStructuralSlab",
            &[
                ("Panel", Pv::Text(d.panel.clone().unwrap_or_default())),
                ("SpanDirection", Pv::Text(dir)),
                ("ShortSpan", Pv::Real(d.short_span)),
                ("LongSpan", Pv::Real(d.long_span)),
                ("RequiredThickness", Pv::Real(d.required_thickness)),
                ("Thickness", Pv::Real(d.thickness)),
            ],
            &[slab],
        )
    }

    /// IfcMaterial for the concrete grade of an element class, with strength and cover.
    fn concrete(&mut self, class: ElementClass) -> String {
        let spec = self
            .b
            .structure
            .as_ref()
            .and_then(|s| s.materials.concrete.iter().find(|c| c.element == class));
        let Some(c) = spec else {
            return "Concrete".into();
        };
        let name = format!("Concrete {}", c.grade);
        if !self.materials.contains_key(&name) {
            let m = self
                .s
                .add("IFCMATERIAL", &format!("{},$,'concrete'", string(&name)));
            self.materials.insert(name.clone(), m);
            let p1 = self.s.add(
                "IFCPROPERTYSINGLEVALUE",
                &format!("'Fck_MPa',$,IFCREAL({}),$", self.s.r(c.fck_mpa)),
            );
            let p2 = self.s.add(
                "IFCPROPERTYSINGLEVALUE",
                &format!("'Grade',$,IFCLABEL({}),$", string(&c.grade)),
            );
            self.s.add(
                "IFCMATERIALPROPERTIES",
                &format!("'Pset_MaterialConcrete',$,({p1},{p2}),{m}"),
            );
        }
        name
    }

    fn section_profile(&mut self, section: &Section) -> Result<Ref> {
        match *section {
            Section::Rect { b, h } => {
                let c = self.pt2([0.0, 0.0]);
                let p = self.s.add("IFCAXIS2PLACEMENT2D", &format!("{c},$"));
                let a = format!(".AREA.,$,{p},{},{}", self.s.r(b), self.s.r(h));
                Ok(self.s.add("IFCRECTANGLEPROFILEDEF", &a))
            }
            Section::Circle { d } => {
                let c = self.pt2([0.0, 0.0]);
                let p = self.s.add("IFCAXIS2PLACEMENT2D", &format!("{c},$"));
                let a = format!(".AREA.,$,{p},{}", self.s.r(d / 2.0));
                Ok(self.s.add("IFCCIRCLEPROFILEDEF", &a))
            }
        }
    }

    pub(crate) fn structure(&mut self) -> Result<()> {
        let b = self.b;
        let Some(st) = b.structure.as_ref() else {
            return Ok(());
        };
        let (_, building_place) = self.building.expect("building is written first");
        // host id -> element, for reinforcement
        let mut hosts: BTreeMap<&str, Ref> = BTreeMap::new();

        // Grid
        if !st.grid.is_empty() {
            self.grid(st, building_place)?;
        }

        // Columns
        for c in &st.columns {
            let level = self.level(&c.id, &c.level)?;
            let height = c.top - c.base;
            let (w, h) = match c.section {
                Section::Rect { b, h } => (b, h),
                Section::Circle { d } => (d, d),
            };
            if !(pos(height) && pos(w) && pos(h)) {
                return Err(invalid(&c.id, "column height and section must be positive"));
            }
            let (_, storey_place) = self.storey(&c.level);
            let place = self.placement(
                Some(storey_place),
                [c.at[0], c.at[1], c.base - level.elevation],
                Some(dir_of(c.rotation_deg)),
            );
            let profile = self.section_profile(&c.section)?;
            let body = self.extrude(profile, 0.0, height);
            let shape = self.shape(&[body], None);
            let grid = c.grid.clone().unwrap_or_default();
            let e = self.element(
                "IFCCOLUMN",
                &format!("column:{}", c.id),
                &c.id,
                Some(&grid),
                place,
                Some(shape),
                ",.COLUMN.",
            )?;
            self.finite(&c.id)?;
            self.contained.entry(&level.id).or_default().push(e);
            let m = self.concrete(ElementClass::Column);
            self.uses_material(&m, e);
            let area = match c.section {
                Section::Rect { b, h } => b * h,
                Section::Circle { d } => std::f64::consts::PI * d * d / 4.0,
            };
            self.quantities(
                &format!("column:{}", c.id),
                "Qto_VastuConcrete",
                area * height,
                Some(height),
                e,
            )?;
            hosts.insert(&c.id, e);
        }

        // Beams, including ground (tie) beams
        for bm in &st.beams {
            let level = self.level(&bm.id, &bm.level)?;
            let span = bm.span();
            if !(pos(span) && pos(bm.b) && pos(bm.h)) {
                return Err(invalid(&bm.id, "beam span and section must be positive"));
            }
            let dir = [
                (bm.end[0] - bm.start[0]) / span,
                (bm.end[1] - bm.start[1]) / span,
            ];
            let (_, storey_place) = self.storey(&bm.level);
            let place = self.placement(
                Some(storey_place),
                [bm.start[0], bm.start[1], bm.top - level.elevation],
                Some(dir),
            );
            let body = self.block([0.0, -bm.b / 2.0, -bm.h], [span, bm.b / 2.0, 0.0]);
            let shape = self.shape(&[body], None);
            let kind = format!("{:?} beam", bm.kind);
            let e = self.element(
                "IFCBEAM",
                &format!("beam:{}", bm.id),
                &bm.id,
                Some(&kind),
                place,
                Some(shape),
                ",.BEAM.",
            )?;
            self.finite(&bm.id)?;
            self.contained.entry(&level.id).or_default().push(e);
            let class = if bm.kind == bim::BeamKind::Ground {
                ElementClass::GroundBeam
            } else {
                ElementClass::Beam
            };
            let m = self.concrete(class);
            self.uses_material(&m, e);
            self.quantities(
                &format!("beam:{}", bm.id),
                "Qto_VastuConcrete",
                span * bm.b * bm.h,
                Some(span),
                e,
            )?;
            hosts.insert(&bm.id, e);
        }

        // Footings
        for f in &st.footings {
            if !pos(f.thickness) {
                return Err(invalid(&f.id, "footing thickness must be positive"));
            }
            let (entity_type, vol, items, loc) = match &f.shape {
                bim::FootingShape::Isolated { l, w } | bim::FootingShape::Combined { l, w } => {
                    if !(pos(*l) && pos(*w)) {
                        return Err(invalid(&f.id, "footing size must be positive"));
                    }
                    let body =
                        self.block([-l / 2.0, -w / 2.0, 0.0], [l / 2.0, w / 2.0, f.thickness]);
                    (
                        "IFCFOOTING",
                        l * w * f.thickness,
                        vec![body],
                        [f.at[0], f.at[1], f.bottom],
                    )
                }
                bim::FootingShape::Strip { path, width } => {
                    if path.len() < 2 || !pos(*width) {
                        return Err(invalid(&f.id, "strip footing needs a path and a width"));
                    }
                    let mut items = vec![];
                    let mut len = 0.0;
                    for seg in path.windows(2) {
                        let (dx, dy) = (seg[1][0] - seg[0][0], seg[1][1] - seg[0][1]);
                        let l = (dx * dx + dy * dy).sqrt();
                        if !pos(l) {
                            return Err(invalid(&f.id, "strip footing path repeats a point"));
                        }
                        len += l;
                        let n = [-dy / l * width / 2.0, dx / l * width / 2.0];
                        let rect: Vec<P2> = vec![
                            [seg[0][0] - n[0], seg[0][1] - n[1]],
                            [seg[1][0] - n[0], seg[1][1] - n[1]],
                            [seg[1][0] + n[0], seg[1][1] + n[1]],
                            [seg[0][0] + n[0], seg[0][1] + n[1]],
                        ];
                        items.push(self.prism(&rect, &[], 0.0, f.thickness));
                    }
                    (
                        "IFCFOOTING",
                        len * width * f.thickness,
                        items,
                        [0.0, 0.0, f.bottom],
                    )
                }
                bim::FootingShape::Raft { outline } => {
                    Self::check_polygon(&f.id, outline, &[])?;
                    let body = self.prism(outline, &[], 0.0, f.thickness);
                    let area = bim::polygon_area(outline).abs();
                    (
                        "IFCSLAB",
                        area * f.thickness,
                        vec![body],
                        [0.0, 0.0, f.bottom],
                    )
                }
            };
            let place = self.placement(Some(building_place), loc, None);
            let shape = self.shape(&items, None);
            let (tail, ptype) = match &f.shape {
                bim::FootingShape::Isolated { .. } | bim::FootingShape::Combined { .. } => {
                    (",.PAD_FOOTING.", "pad")
                }
                bim::FootingShape::Strip { .. } => (",.STRIP_FOOTING.", "strip"),
                bim::FootingShape::Raft { .. } => (",.BASESLAB.", "raft"),
            };
            let e = self.element(
                entity_type,
                &format!("footing:{}", f.id),
                &f.id,
                Some(ptype),
                place,
                Some(shape),
                tail,
            )?;
            self.finite(&f.id)?;
            self.in_building.push(e);
            let m = self.concrete(ElementClass::Foundation);
            self.uses_material(&m, e);
            self.quantities(
                &format!("footing:{}", f.id),
                "Qto_VastuConcrete",
                vol,
                None,
                e,
            )?;
            if !f.supports.is_empty() {
                self.pset(
                    &format!("footing:{}", f.id),
                    "Pset_VastuFooting",
                    &[
                        ("Supports", Pv::Text(f.supports.join(","))),
                        ("FoundingLevel", Pv::Real(f.bottom)),
                    ],
                    &[e],
                )?;
            }
            hosts.insert(&f.id, e);
        }
        for d in &st.slabs {
            if let Some(&e) = self.slab_refs.get(d.slab.as_str()) {
                hosts.insert(&d.id, e);
            }
        }

        // Reinforcement as property sets on the host (see module docs)
        let mut by_host: BTreeMap<&str, Vec<&bim::RebarSet>> = BTreeMap::new();
        for r in &st.rebar {
            by_host.entry(&r.host).or_default().push(r);
        }
        for (host, sets) in by_host {
            let Some(&e) = hosts.get(host) else {
                return Err(invalid(
                    host,
                    "reinforcement host is not a structural element",
                ));
            };
            let mut mass = 0.0;
            let mut bars = 0u32;
            let mut text = vec![];
            for r in sets {
                let len = f64::from(r.cut_length_mm) / 1000.0;
                mass += f64::from(r.count) * len * bar_kg_per_m(r.diameter_mm);
                bars += r.count;
                text.push(format!(
                    "{}: {}x{} mm shape {} L={} mm {}",
                    r.mark, r.count, r.diameter_mm, r.shape_code, r.cut_length_mm, r.layer
                ));
            }
            self.pset(
                &format!("rebar:{host}"),
                "Pset_VastuReinforcement",
                &[
                    ("TotalMassKg", Pv::Real((mass * 1000.0).round() / 1000.0)),
                    ("BarCount", Pv::Int(i64::from(bars))),
                    ("BarSets", Pv::Text(text.join("; "))),
                    ("MainFyMPa", Pv::Real(st.materials.steel_main_fy_mpa.value)),
                    ("Status", Pv::Text(st.status.clone())),
                    ("Note", Pv::Text(st.note.clone())),
                ],
                &[e],
            )?;
        }
        Ok(())
    }

    /// IfcGrid with U (x = const) and V (y = const) axes, spanning the structural members.
    fn grid(&mut self, st: &'a bim::Structure, building_place: Ref) -> Result<()> {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        let mut grow = |p: P2| {
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        };
        for c in &st.columns {
            grow(c.at);
        }
        for a in &st.grid {
            if a.direction == bim::GridDirection::X {
                grow([a.offset, 0.0]);
            } else {
                grow([0.0, a.offset]);
            }
        }
        if !min[0].is_finite() || !min[1].is_finite() {
            min = [0.0; 2];
            max = [1.0; 2];
        }
        let m = 1.5;
        let (x0, y0, x1, y1) = (min[0] - m, min[1] - m, max[0] + m, max[1] + m);
        let mut u = vec![];
        let mut v = vec![];
        let mut curves = vec![];
        for a in &st.grid {
            let (p, q) = if a.direction == bim::GridDirection::X {
                ([a.offset, y0], [a.offset, y1])
            } else {
                ([x0, a.offset], [x1, a.offset])
            };
            let curve = self.polyline(&[p, q], false);
            let axis = self
                .s
                .add("IFCGRIDAXIS", &format!("{},{curve},.T.", string(&a.name)));
            curves.push(curve);
            if a.direction == bim::GridDirection::X {
                u.push(axis);
            } else {
                v.push(axis);
            }
        }
        self.finite("grid")?;
        let set = self.s.add("IFCGEOMETRICCURVESET", &list(&curves));
        let axis_ctx = self.ctx().axis;
        let rep = self.s.add(
            "IFCSHAPEREPRESENTATION",
            &format!("{axis_ctx},'FootPrint','GeometricCurveSet',({set})"),
        );
        let shape = self
            .s
            .add("IFCPRODUCTDEFINITIONSHAPE", &format!("$,$,({rep})"));
        let place = self.placement(Some(building_place), [0.0; 3], None);
        let g = self.guid("grid")?;
        let grid = self.s.add(
            "IFCGRID",
            &format!(
                "{g},$,'Structural grid',$,$,{place},{shape},{},{},$",
                list(&u),
                list(&v)
            ),
        );
        self.in_building.push(grid);
        Ok(())
    }
}
