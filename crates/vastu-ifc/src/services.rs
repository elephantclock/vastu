//! Building services in IFC4: distribution systems, pipe, duct and cable segments, fittings,
//! equipment, and terminal-to-system assignment.
//!
//! Choices (all documented here, none silent):
//! - One `IfcDistributionSystem` per `System`, plus one per circuit group (lighting, power)
//!   for final circuits. `PredefinedType` follows the IFC4 enumeration; kinds it lacks
//!   (condensate, fire alarm) use `USERDEFINED` with `ObjectType`.
//! - One segment element per straight piece (see `vastu_services::takeoff`), swept with an
//!   `IfcExtrudedAreaSolid` of a circle (pipes, cables) or rectangle (ducts) along the piece.
//!   Not one `IfcCompositeCurve` sweep per segment: per-piece elements keep every element
//!   a simple extrusion and match the bill of quantities one to one.
//! - Fittings: `IfcPipeFitting` / `IfcDuctFitting` (`BEND`, `JUNCTION`) as small boxes at
//!   bends and tees, from the same take-off as the BOQ. Cables get no fittings.
//! - Size, material and system go in `Pset_VastuServiceSegment` (one set shared by all pieces
//!   of equal size and material in a system). Cable sizes of final circuits go in
//!   `Pset_VastuCircuit`.
//! - Elements are contained in the storey of their lowest point (drains below ground go to
//!   the lowest storey) and assigned to their system with `IfcRelAssignsToGroup`; systems are
//!   tied to the building with `IfcRelServicesBuildings`.
//! - Ports and `IfcRelConnectsPorts` are NOT written: connectivity is in the group and the
//!   shared end points only.
//!
//! Preliminary: requires MEP engineer design and stamp. Not for construction: requires review
//! and stamp by a licensed engineer.

use super::{Result, Writer, invalid};
use crate::step::{Ref, list, string};
use crate::structural::Pv;
use std::collections::BTreeMap;
use vastu_bim::{
    self as bim, CircuitPurpose, EquipmentKind, NodeKind, P3, SegmentSize, System, SystemKind,
};
use vastu_services::takeoff::{self, FittingKind};

/// Label written into every system and segment property set.
pub const PRELIMINARY: &str = "Preliminary: requires MEP engineer design and stamp";

/// `(PredefinedType, ObjectType)` of the distribution system for a kind.
fn system_type(k: SystemKind) -> (&'static str, &'static str) {
    match k {
        SystemKind::ColdWater => (".DOMESTICCOLDWATER.", "cold_water"),
        SystemKind::HotWater => (".DOMESTICHOTWATER.", "hot_water"),
        SystemKind::Drainage => (".SEWAGE.", "drainage"),
        SystemKind::Vent => (".VENT.", "vent"),
        SystemKind::Rainwater => (".STORMWATER.", "rainwater"),
        SystemKind::Power => (".ELECTRICAL.", "power"),
        SystemKind::Lighting => (".LIGHTING.", "lighting"),
        SystemKind::Data => (".DATA.", "data"),
        SystemKind::HvacSupply => (".AIRCONDITIONING.", "hvac_supply"),
        SystemKind::HvacReturn => (".AIRCONDITIONING.", "hvac_return"),
        SystemKind::Refrigerant => (".REFRIGERATION.", "refrigerant"),
        SystemKind::Condensate => (".USERDEFINED.", "CONDENSATE"),
        SystemKind::FireAlarm => (".USERDEFINED.", "FIREALARM"),
    }
}

fn is_cable(k: SystemKind) -> bool {
    matches!(
        k,
        SystemKind::Power | SystemKind::Lighting | SystemKind::Data | SystemKind::FireAlarm
    )
}

fn is_duct(k: SystemKind) -> bool {
    matches!(k, SystemKind::HvacSupply | SystemKind::HvacReturn)
}

/// Overall cable diameter in mm: copper fills a quarter of the section (practice).
pub fn cable_od_mm(cores: u32, csa_mm2: f64) -> f64 {
    (2.0 * (f64::from(cores) * csa_mm2 / (std::f64::consts::PI * 0.25)).sqrt()).max(5.0)
}

/// Section of a piece.
#[derive(Clone, Copy)]
enum Section {
    Round(f64),
    Rect(f64, f64),
}

/// Pipe and duct section in metres from a size; `default_mm` when unsized.
fn section(size: &Option<SegmentSize>, cable: bool) -> Section {
    match size {
        Some(SegmentSize::Pipe { nominal_mm }) => Section::Round(nominal_mm / 1000.0),
        Some(SegmentSize::RoundDuct { diameter_mm }) => Section::Round(diameter_mm / 1000.0),
        Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) => Section::Rect(width_mm / 1000.0, height_mm / 1000.0),
        Some(SegmentSize::Cable { cores, csa_mm2 }) => {
            Section::Round(cable_od_mm(*cores, *csa_mm2) / 1000.0)
        }
        None => Section::Round(if cable { 0.006 } else { 0.02 }),
    }
}

fn size_label(size: &Option<SegmentSize>) -> String {
    match size {
        Some(SegmentSize::Pipe { nominal_mm }) => format!("DN {nominal_mm}"),
        Some(SegmentSize::RoundDuct { diameter_mm }) => format!("dia {diameter_mm} mm"),
        Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) => format!("{width_mm} x {height_mm} mm"),
        Some(SegmentSize::Cable { cores, csa_mm2 }) => format!("{cores}C x {csa_mm2} mm2"),
        None => "size not set".into(),
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Entity, predefined type and body size `[x, y, z]` of an equipment kind.
fn equipment_entity(k: &EquipmentKind) -> (&'static str, &'static str, String, [f64; 3]) {
    use EquipmentKind::*;
    match k {
        DistributionBoard { .. } => (
            "IFCELECTRICDISTRIBUTIONBOARD",
            ".DISTRIBUTIONBOARD.",
            "Distribution board".into(),
            [0.5, 0.15, 0.7],
        ),
        Meter => (
            "IFCFLOWMETER",
            ".ENERGYMETER.",
            "Meter".into(),
            [0.2, 0.12, 0.3],
        ),
        WaterTank { litres } => {
            let side = (litres / 1000.0 / 1.5).sqrt().clamp(0.4, 3.0);
            (
                "IFCTANK",
                ".STORAGE.",
                "Water tank".into(),
                [side, side, 1.5],
            )
        }
        Pump { .. } => ("IFCPUMP", ".ENDSUCTION.", "Pump".into(), [0.4, 0.25, 0.3]),
        WaterHeater { .. } => (
            "IFCBOILER",
            ".WATER.",
            "Water heater".into(),
            [0.45, 0.45, 0.9],
        ),
        AcIndoor { .. } => (
            "IFCUNITARYEQUIPMENT",
            ".SPLITSYSTEM.",
            "AC indoor unit".into(),
            [0.9, 0.25, 0.3],
        ),
        AcOutdoor { .. } => (
            "IFCUNITARYEQUIPMENT",
            ".SPLITSYSTEM.",
            "AC outdoor unit".into(),
            [0.9, 0.35, 0.7],
        ),
        Manhole | InspectionChamber { .. } => (
            "IFCDISTRIBUTIONCHAMBERELEMENT",
            ".INSPECTIONCHAMBER.",
            "Inspection chamber".into(),
            [0.6, 0.6, 0.05],
        ),
        FireAlarmPanel => (
            "IFCCONTROLLER",
            ".PROGRAMMABLE.",
            "Fire alarm control panel".into(),
            [0.4, 0.15, 0.5],
        ),
        SolarWaterHeater { .. } => (
            "IFCSOLARDEVICE",
            ".SOLARCOLLECTOR.",
            "Solar water heater".into(),
            [2.0, 1.0, 0.3],
        ),
        ElvRack => (
            "IFCCOMMUNICATIONSAPPLIANCE",
            ".NETWORKAPPLIANCE.",
            "ELV rack".into(),
            [0.6, 0.6, 1.8],
        ),
        Other { name } => ("IFCDISTRIBUTIONELEMENT", "", name.clone(), [0.5, 0.5, 0.5]),
    }
}

impl<'a> Writer<'a> {
    /// Level whose storey holds an element with lowest point `z`.
    fn level_for_z(&self, z: f64) -> &'a bim::Level {
        let b = self.b;
        b.levels
            .iter()
            .filter(|l| l.elevation <= z + 0.05)
            .max_by(|a, c| a.elevation.total_cmp(&c.elevation))
            .or_else(|| {
                b.levels
                    .iter()
                    .min_by(|a, c| a.elevation.total_cmp(&c.elevation))
            })
            .expect("a building with services has levels")
    }

    /// Placement relative to the storey at world point `p`, with the local Z along `dir`.
    fn along(&mut self, level: &bim::Level, p: P3, dir: [f64; 3]) -> Ref {
        let (_, storey) = self.storey(&level.id);
        let loc = self.pt3([p[0], p[1], p[2] - level.elevation]);
        let d = norm(dir);
        let r = if d[2].abs() > 0.99 {
            [1.0, 0.0, 0.0]
        } else {
            norm(cross([0.0, 0.0, 1.0], d))
        };
        let (axis, refd) = (self.dir3(d), self.dir3(r));
        let a = self
            .s
            .add("IFCAXIS2PLACEMENT3D", &format!("{loc},{axis},{refd}"));
        self.s.add("IFCLOCALPLACEMENT", &format!("{storey},{a}"))
    }

    fn profile(&mut self, s: Section) -> Ref {
        let c = self.pt2([0.0, 0.0]);
        let pos = self.s.add("IFCAXIS2PLACEMENT2D", &format!("{c},$"));
        match s {
            Section::Round(d) => {
                let a = format!(".AREA.,$,{pos},{}", self.s.r(d / 2.0));
                self.s.add("IFCCIRCLEPROFILEDEF", &a)
            }
            Section::Rect(w, h) => {
                let a = format!(".AREA.,$,{pos},{},{}", self.s.r(w), self.s.r(h));
                self.s.add("IFCRECTANGLEPROFILEDEF", &a)
            }
        }
    }

    /// One straight piece as a segment element; returns it and its level id.
    #[allow(clippy::too_many_arguments)]
    fn piece(
        &mut self,
        entity: &str,
        predefined: &str,
        key: &str,
        name: &str,
        object_type: &str,
        a: P3,
        b: P3,
        sec: Section,
    ) -> Result<Ref> {
        let level = self.level_for_z(a[2].min(b[2]));
        let dir = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let place = self.along(level, a, dir);
        let profile = self.profile(sec);
        let solid = self.extrude(profile, 0.0, len);
        let shape = self.shape(&[solid], None);
        let e = self.element(
            entity,
            key,
            name,
            Some(object_type),
            place,
            Some(shape),
            &format!(",{predefined}"),
        )?;
        self.finite(key)?;
        self.contained.entry(&level.id).or_default().push(e);
        Ok(e)
    }

    #[allow(clippy::too_many_arguments)]
    fn fitting(
        &mut self,
        entity: &str,
        predefined: &str,
        key: &str,
        name: &str,
        object_type: &str,
        at: P3,
        size_m: f64,
    ) -> Result<Ref> {
        let level = self.level_for_z(at[2] - size_m);
        let (_, storey) = self.storey(&level.id);
        let place = self.placement(Some(storey), [at[0], at[1], at[2] - level.elevation], None);
        let h = (size_m * 0.6).max(0.015);
        let body = self.block([-h, -h, -h], [h, h, h]);
        let shape = self.shape(&[body], None);
        let e = self.element(
            entity,
            key,
            name,
            Some(object_type),
            place,
            Some(shape),
            &format!(",{predefined}"),
        )?;
        self.finite(key)?;
        self.contained.entry(&level.id).or_default().push(e);
        Ok(e)
    }

    /// Plant and equipment as placed boxes, contained in their storey.
    pub(crate) fn equipment(&mut self) -> Result<()> {
        let b = self.b;
        for e in &b.equipment {
            let level = self.level(&e.id, &e.level)?;
            let (entity, predefined, name, size) = equipment_entity(&e.kind);
            let (_, storey) = self.storey(&level.id);
            let place = self.placement(
                Some(storey),
                e.position,
                Some(super::dir_of(e.rotation_deg)),
            );
            let body = self.block(
                [-size[0] / 2.0, -size[1] / 2.0, 0.0],
                [size[0] / 2.0, size[1] / 2.0, size[2]],
            );
            let shape = self.shape(&[body], None);
            let tail = if predefined.is_empty() {
                String::new()
            } else {
                format!(",{predefined}")
            };
            let r = self.element(
                entity,
                &format!("equipment:{}", e.id),
                &e.id,
                Some(&name),
                place,
                Some(shape),
                &tail,
            )?;
            self.finite(&e.id)?;
            self.contained.entry(&level.id).or_default().push(r);
            self.elem_refs.entry(e.id.clone()).or_insert(r);
            if let Some(room) = e.room.as_deref().filter(|r| self.spaces.contains_key(r)) {
                self.in_space.entry(room).or_default().push(r);
            }
        }
        Ok(())
    }

    /// `IfcDistributionSystem` for `key`, tied to the building.
    fn dist_system(
        &mut self,
        key: &str,
        name: &str,
        description: &str,
        kind: (&str, &str),
    ) -> Result<Ref> {
        let g = self.guid(&format!("system:{key}"))?;
        let sys = self.s.add(
            "IFCDISTRIBUTIONSYSTEM",
            &format!(
                "{g},$,{},{},{},$,{}",
                string(name),
                string(description),
                string(kind.1),
                kind.0
            ),
        );
        let (building, _) = self.building.expect("building is written first");
        self.rel(
            "IFCRELSERVICESBUILDINGS",
            &format!("servicesbuilding:{key}"),
            &format!("{sys},({building})"),
        )?;
        Ok(sys)
    }

    fn assign(&mut self, key: &str, group: Ref, members: &[Ref]) -> Result<()> {
        if members.is_empty() {
            return Ok(());
        }
        self.rel(
            "IFCRELASSIGNSTOGROUP",
            &format!("assign:{key}"),
            &format!("{},$,{group}", list(members)),
        )?;
        Ok(())
    }

    pub(crate) fn services(&mut self) -> Result<()> {
        let b = self.b;
        for sys in &b.systems {
            self.network(sys)?;
        }
        self.circuits()
    }

    fn network(&mut self, sys: &System) -> Result<()> {
        let b = self.b;
        let kind = system_type(sys.kind);
        let desc = format!("{PRELIMINARY}. Not for construction.");
        let group = self.dist_system(&sys.id, &sys.name, &desc, kind)?;
        let cable = is_cable(sys.kind);
        let duct = is_duct(sys.kind);
        let (seg_entity, seg_type) = if cable {
            ("IFCCABLESEGMENT", ".CABLESEGMENT.")
        } else if duct {
            ("IFCDUCTSEGMENT", ".RIGIDSEGMENT.")
        } else {
            ("IFCPIPESEGMENT", ".RIGIDSEGMENT.")
        };
        let by_id: BTreeMap<&str, &bim::Segment> =
            sys.segments.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut members: Vec<Ref> = vec![];
        // (size label, material) -> elements, for shared property sets.
        let mut psets: BTreeMap<(String, String), (Option<SegmentSize>, Vec<Ref>)> =
            BTreeMap::new();
        for p in takeoff::pieces(sys) {
            let seg = by_id[p.segment.as_str()];
            let key = format!("seg:{}:{}:{}", sys.id, seg.id, p.index);
            let e = self.piece(
                seg_entity,
                seg_type,
                &key,
                &format!("{} {}.{}", sys.id, seg.id, p.index),
                kind.1,
                p.a,
                p.b,
                section(&seg.size, cable),
            )?;
            if !seg.material.is_empty() {
                self.uses_material(&seg.material, e);
            }
            members.push(e);
            psets
                .entry((size_label(&seg.size), seg.material.clone()))
                .or_insert_with(|| (seg.size.clone(), vec![]))
                .1
                .push(e);
        }
        for ((label, material), (size, els)) in psets {
            let mut props = vec![
                ("System", Pv::Text(sys.id.clone())),
                ("SystemKind", Pv::Text(kind.1.to_string())),
                ("Material", Pv::Text(material.clone())),
                ("SizeLabel", Pv::Text(label.clone())),
                ("Status", Pv::Text(PRELIMINARY.into())),
            ];
            match size {
                Some(SegmentSize::Pipe { nominal_mm }) => {
                    props.push(("NominalDiameter_mm", Pv::Real(nominal_mm)));
                }
                Some(SegmentSize::RoundDuct { diameter_mm }) => {
                    props.push(("NominalDiameter_mm", Pv::Real(diameter_mm)));
                }
                Some(SegmentSize::Duct {
                    width_mm,
                    height_mm,
                }) => {
                    props.push(("NominalWidth_mm", Pv::Real(width_mm)));
                    props.push(("NominalHeight_mm", Pv::Real(height_mm)));
                }
                Some(SegmentSize::Cable { cores, csa_mm2 }) => {
                    props.push(("Cores", Pv::Int(i64::from(cores))));
                    props.push(("CrossSectionArea_mm2", Pv::Real(csa_mm2)));
                }
                None => {}
            }
            self.pset(
                &format!("svc:{}:{label}:{material}", sys.id),
                "Pset_VastuServiceSegment",
                &props,
                &els,
            )?;
        }
        // Fittings (pipes and ducts only).
        if !cable {
            let (fit_entity, what) = if duct {
                ("IFCDUCTFITTING", "Duct")
            } else {
                ("IFCPIPEFITTING", "Pipe")
            };
            for f in takeoff::fittings(sys) {
                let (pre, nm) = match f.kind {
                    FittingKind::Bend => (".BEND.", "bend"),
                    FittingKind::Tee => (".JUNCTION.", "tee"),
                };
                let size_m = match section(&f.size, false) {
                    Section::Round(d) => d,
                    Section::Rect(w, h) => w.max(h),
                };
                let e = self.fitting(
                    fit_entity,
                    pre,
                    &format!("fit:{}", f.id),
                    &format!("{what} {nm} {}", f.id),
                    kind.1,
                    f.at,
                    size_m,
                )?;
                if let Some(m) = f.segments.first().and_then(|s| by_id.get(s.as_str()))
                    && !m.material.is_empty()
                {
                    self.uses_material(&m.material, e);
                }
                members.push(e);
            }
        }
        // Terminals and sources already exported as elements.
        let mut seen = vec![];
        for n in &sys.nodes {
            let (NodeKind::Source { element } | NodeKind::Terminal { element }) = &n.kind else {
                continue;
            };
            if let Some(&r) = self.elem_refs.get(element)
                && !seen.contains(&r)
            {
                seen.push(r);
                members.push(r);
            }
        }
        let _ = b;
        self.assign(&sys.id, group, &members)
    }

    /// Final circuits: cable pieces along each route, grouped by purpose.
    fn circuits(&mut self) -> Result<()> {
        let b = self.b;
        if b.circuits.is_empty() {
            return Ok(());
        }
        let groups = [
            ("lighting", "Final circuits: lighting", SystemKind::Lighting),
            ("power", "Final circuits: power", SystemKind::Power),
        ];
        let mut refs: BTreeMap<&str, (Ref, Vec<Ref>)> = BTreeMap::new();
        for (key, name, kind) in groups {
            if b.circuits
                .iter()
                .any(|c| (c.purpose == CircuitPurpose::Lighting) == (key == "lighting"))
            {
                let desc = format!("{PRELIMINARY}. Not for construction.");
                let g =
                    self.dist_system(&format!("circuits:{key}"), name, &desc, system_type(kind))?;
                refs.insert(key, (g, vec![]));
            }
        }
        for c in &b.circuits {
            let key = if c.purpose == CircuitPurpose::Lighting {
                "lighting"
            } else {
                "power"
            };
            let kind = if key == "lighting" {
                system_type(SystemKind::Lighting)
            } else {
                system_type(SystemKind::Power)
            };
            let sec = section(&c.cable, true);
            let mut els = vec![];
            for (i, (a, z)) in takeoff::polyline_pieces(&c.route).into_iter().enumerate() {
                let e = self.piece(
                    "IFCCABLESEGMENT",
                    ".CABLESEGMENT.",
                    &format!("circuit:{}:{i}", c.id),
                    &format!("{} {i}", c.id),
                    kind.1,
                    a,
                    z,
                    sec,
                )?;
                self.uses_material("lszh_cable", e);
                els.push(e);
            }
            let mut props = vec![
                ("Circuit", Pv::Text(c.id.clone())),
                ("Board", Pv::Text(c.board.clone())),
                ("Way", Pv::Int(i64::from(c.way))),
                (
                    "ProtectiveDevice_A",
                    Pv::Int(i64::from(c.protective_device_a)),
                ),
                ("SizeLabel", Pv::Text(size_label(&c.cable))),
                ("Status", Pv::Text(PRELIMINARY.into())),
            ];
            if let Some(SegmentSize::Cable { cores, csa_mm2 }) = c.cable {
                props.push(("Cores", Pv::Int(i64::from(cores))));
                props.push(("CrossSectionArea_mm2", Pv::Real(csa_mm2)));
            }
            if !els.is_empty() {
                self.pset(
                    &format!("circuit:{}", c.id),
                    "Pset_VastuCircuit",
                    &props,
                    &els,
                )?;
            }
            let entry = refs
                .get_mut(key)
                .ok_or_else(|| invalid(&c.id, "circuit group missing"))?;
            entry.1.extend(els);
            let extra: Vec<Ref> = c
                .devices
                .iter()
                .chain(std::iter::once(&c.board))
                .filter_map(|d| self.elem_refs.get(d).copied())
                .collect();
            let entry = refs.get_mut(key).expect("group exists");
            for r in extra {
                if !entry.1.contains(&r) {
                    entry.1.push(r);
                }
            }
        }
        for (key, (g, members)) in refs {
            self.assign(&format!("circuits:{key}"), g, &members)?;
        }
        Ok(())
    }
}
