//! `[site]`, `[structural]`, `[[grid]]`, `[[column]]`, `[[beam]]` and `[[footing]]`.
//!
//! The scenery array `[[structure]]` already owns the `structure` key, so the structural
//! settings table is named `[structural]`. Members are converted here; layout and design
//! run later in `vastu-structure` (called by the build), so this crate stays independent
//! of the designer.
use super::validation::{invalid, reference};
use super::*;
use geo::Validation;

tables! {
    Site {
        /// Plot boundary polygon, metres.
        plot: Option<Vec<Xy>>,
        /// Sector and plot number.
        plot_number: Option<String>,
        /// What level 0.00 means.
        datum: Option<String>,
        /// Finished ground level around the building relative to the datum.
        #[serde(default)] ground_level: f64,
        soil: Soil,
        /// Plot edges facing a street, as indices: edge i runs from plot corner i to i + 1.
        #[serde(default, skip_serializing_if = "Vec::is_empty")] street_edges: Vec<usize>,
        /// Buildings on the plot with their planning role (principal or accessory).
        #[serde(default, skip_serializing_if = "Vec::is_empty")] building: Vec<SiteBuilding>
    }
    SiteBuilding {
        id: String, name: Option<String>, role: BuildingRole,
        #[serde(rename = "use")] building_use: Option<BuildingUse>,
        /// Plan polygon enclosing the building's walls, slabs and roofs.
        outline: Vec<Xy>
    }
    Soil {
        allowable_bearing_kpa: f64,
        /// Below ground level, metres.
        groundwater_depth: f64,
        /// Backfill unit weight, kN/m3 (default 18).
        unit_weight_kn_m3: Option<f64>,
        /// Footing underside below ground level, metres (default 1.5).
        founding_depth: Option<f64>,
        source: String,
        status: ValueStatus
    }
    Structural {
        /// Lay out columns, beams and footings automatically.
        #[serde(default)] auto: bool,
        /// Largest beam span between supports, metres (default 6).
        span_limit: Option<f64>,
        /// Concrete overrides per element class.
        #[serde(default)] concrete: Vec<Concrete>,
        steel_main_fy_mpa: Option<f64>,
        steel_links_fy_mpa: Option<f64>,
        /// Live-load overrides per room use.
        #[serde(default)] live: Vec<LiveLoad>,
        /// Superimposed dead load override, kN/m2.
        superimposed_dead: Option<f64>
    }
    Concrete {
        element: ElementClass, grade: String, fck_mpa: f64, cover_mm: Option<f64>,
        exposure: Option<String>, source: Option<String>, status: Option<ValueStatus>
    }
    LiveLoad {
        #[serde(rename = "use")] room_use: RoomUse, kn_m2: f64,
        source: Option<String>, status: Option<ValueStatus>
    }
    GridAxis { name: String, direction: GridDirection, offset: f64 }
    Column {
        id: String,
        /// Plan position, or use `grid = "B/3"`.
        at: Option<Xy>, grid: Option<String>,
        /// Bottom and top storeys.
        from: String, to: String,
        b: f64, h: f64, #[serde(default)] rotation: f64
    }
    Beam {
        id: String, level: String, from: Xy, to: Xy, b: f64, h: f64,
        /// Absolute top level; defaults to 10 mm below the level's floor.
        top: Option<f64>, kind: Option<BeamKind>
    }
    Footing {
        id: String, shape: FootingShape, at: Option<Xy>, thickness: f64,
        /// Absolute founding level; defaults to ground level minus the founding depth.
        bottom: Option<f64>, #[serde(default)] supports: Vec<String>
    }
}

choices! {
    ValueStatus { Assumed, Practice, Unverified, Verified }
    GridDirection { X, Y }
    ElementClass { Foundation, GroundBeam, Column, Beam, Slab, Wall }
    BeamKind { Floor, Roof, Ground }
    BuildingRole { Principal, Accessory }
    BuildingUse { Dwelling, Majlis, Service, Utility, Garage, Other }
}

tagged! {
    FootingShape { Isolated { l: f64, w: f64 }, Combined { l: f64, w: f64 },
        Strip { path: Vec<Xy>, width: f64 }, Raft { outline: Vec<Xy> } }
}

/// Unknown reference with a did-you-mean suggestion from the declared names.
fn suggest<'a>(
    table: &'static str,
    id: &str,
    field: &'static str,
    value: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> BuildingError {
    let mut e = reference(table, id, field, value);
    if let Some(best) = names
        .into_iter()
        .min_by_key(|n| (strsim::levenshtein(value, n), n.to_string()))
        .filter(|n| strsim::levenshtein(value, n) <= 3)
    {
        e.message = format!("{}, did you mean `{best}`?", e.message);
    }
    e
}

/// Zero or more, and finite (rejects NaN).
fn nonneg(v: f64) -> bool {
    v.is_finite() && v >= 0.
}

fn positive(
    table: &'static str,
    id: &str,
    field: &'static str,
    v: f64,
) -> Result<f64, BuildingError> {
    if v > 0. && v.is_finite() {
        Ok(v)
    } else {
        Err(invalid(
            table,
            id,
            field,
            format!("{field} must be positive, got {v}"),
            "Use a positive size in metres (kPa, MPa or kN/m2 where the name says so).",
        ))
    }
}

fn elevation(
    b: &bim::Building,
    table: &'static str,
    id: &str,
    field: &'static str,
    level: &str,
) -> Result<f64, BuildingError> {
    b.levels
        .iter()
        .find(|l| l.id == level)
        .map(|l| l.elevation)
        .ok_or_else(|| {
            suggest(
                table,
                id,
                field,
                level,
                b.levels.iter().map(|l| l.id.as_str()),
            )
        })
}

impl SceneModel {
    /// Convert `[site]` and the structural tables. Runs after levels are resolved.
    pub(super) fn structural(&self, b: &mut bim::Building) -> Result<(), BuildingError> {
        if let Some(s) = &self.site {
            let soil = &s.soil;
            positive(
                "site",
                "site",
                "allowable_bearing_kpa",
                soil.allowable_bearing_kpa,
            )?;
            if !nonneg(soil.groundwater_depth) {
                return Err(invalid(
                    "site",
                    "site",
                    "groundwater_depth",
                    "groundwater depth below ground must be zero or more",
                    "Give the design groundwater depth below finished ground from the geotechnical report.",
                ));
            }
            let unit_weight = positive(
                "site",
                "site",
                "unit_weight_kn_m3",
                soil.unit_weight_kn_m3.unwrap_or(18.),
            )?;
            let founding_depth = positive(
                "site",
                "site",
                "founding_depth",
                soil.founding_depth.unwrap_or(1.5),
            )?;
            let plot = s.plot.clone().unwrap_or_default();
            if s.plot.is_some()
                && (plot.len() < 3 || !geo::Polygon::new(plot.clone().into(), vec![]).is_valid())
            {
                return Err(BuildingError {
                    code: &code::GEOMETRY,
                    ..invalid(
                        "site",
                        "site",
                        "plot",
                        "invalid plot polygon",
                        "Give at least three plot corners in order without self-intersections.",
                    )
                });
            }
            let mut plot = plot;
            let n = plot.len();
            let mut street_edges = Vec::new();
            for &e in &s.street_edges {
                if e >= n {
                    return Err(invalid(
                        "site",
                        "site",
                        "street_edges",
                        format!("street edge {e} is not an edge of the {n}-corner plot"),
                        "Edge i runs from plot corner i to corner i + 1 (counted from 0); the last edge closes the polygon.",
                    ));
                }
                street_edges.push(e);
            }
            if bim::polygon_area(&plot) < 0. {
                plot.reverse();
                // Edge i (corners i, i + 1) becomes edge n - 2 - i after the reversal.
                for e in &mut street_edges {
                    *e = (2 * n - 2 - *e) % n;
                }
            }
            street_edges.sort_unstable();
            street_edges.dedup();
            let mut buildings: Vec<bim::SiteBuilding> = Vec::new();
            for g in &s.building {
                if buildings.iter().any(|o| o.id == g.id) {
                    return Err(invalid(
                        "site.building",
                        &g.id,
                        "id",
                        format!("duplicate building id `{}`", g.id),
                        "Give each building on the plot its own id.",
                    ));
                }
                if g.outline.len() < 3
                    || !geo::Polygon::new(g.outline.clone().into(), vec![]).is_valid()
                {
                    return Err(BuildingError {
                        code: &code::GEOMETRY,
                        ..invalid(
                            "site.building",
                            &g.id,
                            "outline",
                            "invalid building outline",
                            "Give at least three corners in order without self-intersections.",
                        )
                    });
                }
                let mut outline = g.outline.clone();
                if bim::polygon_area(&outline) < 0. {
                    outline.reverse();
                }
                let role: bim::BuildingRole = g.role.clone().into();
                buildings.push(bim::SiteBuilding {
                    id: g.id.clone(),
                    name: g.name.clone().unwrap_or_default(),
                    role,
                    building_use: g.building_use.clone().map_or(
                        match role {
                            bim::BuildingRole::Principal => bim::BuildingUse::Dwelling,
                            bim::BuildingRole::Accessory => bim::BuildingUse::Other,
                        },
                        Into::into,
                    ),
                    outline,
                });
            }
            b.site = Some(bim::Site {
                plot,
                plot_number: s.plot_number.clone(),
                datum: s.datum.clone().unwrap_or_default(),
                ground_level: s.ground_level,
                soil: bim::Soil {
                    allowable_bearing_kpa: soil.allowable_bearing_kpa,
                    groundwater_depth: soil.groundwater_depth,
                    unit_weight_kn_m3: unit_weight,
                    founding_depth,
                    source: soil.source.clone(),
                    status: soil.status.clone().into(),
                },
                street_edges,
                buildings,
            });
        }
        let explicit = !self.grid.is_empty()
            || !self.column.is_empty()
            || !self.beam.is_empty()
            || !self.footing.is_empty();
        if self.structural.is_none() && !explicit {
            return Ok(());
        }
        let settings = self.structural.clone().unwrap_or(Structural {
            auto: false,
            span_limit: None,
            concrete: vec![],
            steel_main_fy_mpa: None,
            steel_links_fy_mpa: None,
            live: vec![],
            superimposed_dead: None,
        });
        if settings.auto && explicit {
            return Err(BuildingError {
                code: &code::CHOICE,
                ..invalid(
                    "structural",
                    "structural",
                    "auto",
                    "auto = true conflicts with explicit grid, column, beam or footing tables",
                    "Either set auto = true and remove the explicit members, or set auto = false and author every member.",
                )
            });
        }
        let Some(site) = &b.site else {
            return Err(BuildingError {
                code: &code::REQUIRED,
                ..invalid(
                    "structural",
                    "structural",
                    "site",
                    "structural design needs [site] soil data",
                    "Add [site] with soil.allowable_bearing_kpa and groundwater_depth from the geotechnical report (or a marked practice value).",
                )
            });
        };
        let ground = site.ground_level;
        let founding = ground - site.soil.founding_depth;
        let span_limit = positive(
            "structural",
            "structural",
            "span_limit",
            settings.span_limit.unwrap_or(6.),
        )?;
        let mut st = bim::Structure {
            status: bim::PRELIMINARY.into(),
            note: bim::NOT_FOR_CONSTRUCTION.into(),
            auto: settings.auto,
            span_limit,
            ..Default::default()
        };
        let authored = |source: Option<String>, status: Option<ValueStatus>| {
            (
                source.unwrap_or_else(|| "world.toml".into()),
                status.map_or(bim::ValueStatus::Assumed, Into::into),
            )
        };
        for c in settings.concrete {
            positive("structural", "structural", "fck_mpa", c.fck_mpa)?;
            let (source, status) = authored(c.source, c.status);
            st.materials.concrete.push(bim::ConcreteSpec {
                element: c.element.into(),
                grade: c.grade,
                fck_mpa: c.fck_mpa,
                cover_mm: c.cover_mm.unwrap_or(0.),
                exposure: c.exposure.unwrap_or_default(),
                source,
                status,
            });
        }
        for (field, value, slot) in [
            (
                "steel_main_fy_mpa",
                settings.steel_main_fy_mpa,
                &mut st.materials.steel_main_fy_mpa,
            ),
            (
                "steel_links_fy_mpa",
                settings.steel_links_fy_mpa,
                &mut st.materials.steel_links_fy_mpa,
            ),
        ] {
            if let Some(v) = value {
                *slot = bim::DesignValue::new(
                    positive("structural", "structural", field, v)?,
                    "world.toml",
                    bim::ValueStatus::Assumed,
                );
            }
        }
        if let Some(v) = settings.superimposed_dead {
            if !nonneg(v) {
                return Err(invalid(
                    "structural",
                    "structural",
                    "superimposed_dead",
                    "superimposed dead load must be zero or more",
                    "Give finishes and services in kN/m2.",
                ));
            }
            st.loads.superimposed_dead =
                bim::DesignValue::new(v, "world.toml", bim::ValueStatus::Assumed);
        }
        for l in settings.live {
            if !nonneg(l.kn_m2) {
                return Err(invalid(
                    "structural",
                    "structural",
                    "live",
                    "live load must be zero or more",
                    "Give the live load in kN/m2.",
                ));
            }
            let (source, status) = authored(l.source, l.status);
            st.loads.live.push(bim::LiveLoad {
                room_use: l.room_use.into(),
                kn_m2: l.kn_m2,
                source,
                status,
            });
        }
        // Explicit members.
        for g in &self.grid {
            if g.name.is_empty() || st.grid.iter().any(|a| a.name == g.name) {
                return Err(BuildingError {
                    code: &code::DUPLICATE,
                    ..invalid(
                        "grid",
                        &g.name,
                        "name",
                        format!("empty or duplicate grid axis '{}'", g.name),
                        "Give each axis a unique name such as A, B, 1, 2.",
                    )
                });
            }
            st.grid.push(bim::GridAxis {
                name: g.name.clone(),
                direction: g.direction.clone().into(),
                offset: g.offset,
            });
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut unique = |table: &'static str, id: &str| {
            if ids.insert(id.to_owned()) {
                Ok(())
            } else {
                Err(BuildingError {
                    code: &code::DUPLICATE,
                    ..invalid(
                        table,
                        id,
                        "id",
                        format!("duplicate structural member '{id}'"),
                        "Columns, beams and footings share one namespace; rename the later member.",
                    )
                })
            }
        };
        for c in &self.column {
            unique("column", &c.id)?;
            let at = match (c.at, &c.grid) {
                (Some(at), None) => at,
                (None, Some(g)) => grid_point(&st.grid, &c.id, g)?,
                _ => {
                    return Err(BuildingError {
                        code: &code::CHOICE,
                        ..invalid(
                            "column",
                            &c.id,
                            "at",
                            "give exactly one of at or grid",
                            "Use at = [x, y] or grid = \"B/3\" naming one X and one Y axis.",
                        )
                    });
                }
            };
            let base = elevation(b, "column", &c.id, "from", &c.from)?;
            let top = elevation(b, "column", &c.id, "to", &c.to)?;
            if top <= base {
                return Err(invalid(
                    "column",
                    &c.id,
                    "to",
                    format!("column top level '{}' is not above '{}'", c.to, c.from),
                    "Set `to` to a level above `from` (the column stops 10 mm under that floor).",
                ));
            }
            st.columns.push(bim::Column {
                id: c.id.clone(),
                line: c.id.clone(),
                level: c.from.clone(),
                at,
                grid: c.grid.clone(),
                base,
                top: top - 0.01,
                section: bim::Section::Rect {
                    b: positive("column", &c.id, "b", c.b)?,
                    h: positive("column", &c.id, "h", c.h)?,
                },
                rotation_deg: c.rotation,
            });
        }
        for m in &self.beam {
            unique("beam", &m.id)?;
            let floor = elevation(b, "beam", &m.id, "level", &m.level)?;
            if m.from == m.to {
                return Err(invalid(
                    "beam",
                    &m.id,
                    "to",
                    "zero-length beam",
                    "Give distinct end points on the support centrelines.",
                ));
            }
            st.beams.push(bim::Beam {
                id: m.id.clone(),
                kind: m.kind.clone().map_or(bim::BeamKind::Floor, Into::into),
                level: m.level.clone(),
                start: m.from,
                end: m.to,
                top: m.top.unwrap_or(floor - 0.01),
                b: positive("beam", &m.id, "b", m.b)?,
                h: positive("beam", &m.id, "h", m.h)?,
                supports: vec![],
            });
        }
        for f in &self.footing {
            unique("footing", &f.id)?;
            positive("footing", &f.id, "thickness", f.thickness)?;
            let shape: bim::FootingShape = f.shape.clone().into();
            let at = match (&shape, f.at) {
                (
                    bim::FootingShape::Isolated { l, w } | bim::FootingShape::Combined { l, w },
                    Some(at),
                ) => {
                    positive("footing", &f.id, "shape", l.min(*w))?;
                    at
                }
                (bim::FootingShape::Isolated { .. } | bim::FootingShape::Combined { .. }, None) => {
                    return Err(BuildingError {
                        code: &code::REQUIRED,
                        ..invalid(
                            "footing",
                            &f.id,
                            "at",
                            "pad footings need a plan centre",
                            "Add at = [x, y].",
                        )
                    });
                }
                (bim::FootingShape::Strip { path, width }, _) => {
                    positive("footing", &f.id, "shape", *width)?;
                    if path.len() < 2 {
                        return Err(BuildingError {
                            code: &code::POINTS,
                            ..invalid(
                                "footing",
                                &f.id,
                                "shape",
                                "strip path needs two points",
                                "Give the strip centreline as two or more points.",
                            )
                        });
                    }
                    path[0]
                }
                (bim::FootingShape::Raft { outline }, _) => {
                    if outline.len() < 3 || bim::polygon_area(outline).abs() < 1e-9 {
                        return Err(BuildingError {
                            code: &code::POINTS,
                            ..invalid(
                                "footing",
                                &f.id,
                                "shape",
                                "raft outline needs three corners",
                                "Give the raft outline as a closed polygon.",
                            )
                        });
                    }
                    outline[0]
                }
            };
            for s in &f.supports {
                if !self.column.iter().any(|c| c.id == *s) {
                    return Err(suggest(
                        "footing",
                        &f.id,
                        "supports",
                        s,
                        self.column.iter().map(|c| c.id.as_str()),
                    ));
                }
            }
            st.footings.push(bim::Footing {
                id: f.id.clone(),
                shape,
                at,
                thickness: f.thickness,
                bottom: f.bottom.unwrap_or(founding),
                supports: f.supports.clone(),
            });
        }
        b.structure = Some(st);
        Ok(())
    }
}

fn grid_point(grid: &[bim::GridAxis], id: &str, reference: &str) -> Result<Xy, BuildingError> {
    let names: Vec<_> = reference.split('/').collect();
    let axis = |name: &str| {
        grid.iter().find(|a| a.name == name).ok_or_else(|| {
            suggest(
                "column",
                id,
                "grid",
                name,
                grid.iter().map(|a| a.name.as_str()),
            )
        })
    };
    if let [p, q] = names[..] {
        let (p, q) = (axis(p)?, axis(q)?);
        match (p.direction, q.direction) {
            (bim::GridDirection::X, bim::GridDirection::Y) => return Ok([p.offset, q.offset]),
            (bim::GridDirection::Y, bim::GridDirection::X) => return Ok([q.offset, p.offset]),
            _ => {}
        }
    }
    Err(BuildingError {
        code: &code::TYPE,
        ..invalid(
            "column",
            id,
            "grid",
            format!("grid reference '{reference}' must name one X axis and one Y axis"),
            "Write the reference as \"<x axis>/<y axis>\", for example \"B/3\".",
        )
    })
}
