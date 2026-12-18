use std::collections::{BTreeMap, BTreeSet};

use vastu_mesh::{Aabb, Scene};

use crate::{Error, Measurement, MeasurementInstance, Result, geometry};

/// Build provenance used to measure named voids and placed assemblies.
/// Callers can reuse it for both measurements and assertions.
#[derive(Default)]
pub struct MeasurementScope<'a> {
    targets: Option<&'a BTreeMap<String, Vec<String>>>,
    roots: BTreeMap<&'a str, &'a str>,
    openings: Vec<Opening<'a>>,
}

struct Opening<'a> {
    id: &'a str,
    host: &'a str,
    bounds: Aabb,
    width: f64,
    height: f64,
}

impl<'a> MeasurementScope<'a> {
    /// Use a build's mapping from logical IDs to placed assembly roots.
    pub fn new(targets: &'a BTreeMap<String, Vec<String>>) -> Self {
        let roots = targets
            .iter()
            .filter(|(key, roots)| roots.first() == Some(*key))
            .flat_map(|(key, roots)| roots.iter().map(|root| (root.as_str(), key.as_str())))
            .collect();
        Self {
            targets: Some(targets),
            roots,
            openings: Vec::new(),
        }
    }

    /// Register one removed volume using its canonical cutter ID and its host.
    /// Width is along the facade tangent, while height is vertical.
    pub fn add_opening(
        &mut self,
        id: &'a str,
        host: &'a str,
        bounds: Aabb,
        width: f64,
        height: f64,
    ) {
        self.openings.push(Opening {
            id,
            host,
            bounds,
            width,
            height,
        });
    }

    /// Measure a scene node, logical assembly, or named opening.
    /// The original structure ID includes every copy when provenance is available.
    /// A generated ID addresses one copy, and a glob matches physical scene nodes.
    pub fn measure(&self, scene: &Scene, id: &str) -> Result<Measurement> {
        if let Some(roots) = self.targets.and_then(|targets| targets.get(id)) {
            return geometry::measure_assemblies(scene, id, roots.iter().map(String::as_str));
        }
        if self.roots.contains_key(id) {
            return geometry::measure_assemblies(scene, id, std::iter::once(id));
        }
        match geometry::measure(scene, id) {
            Err(Error::Unknown(_)) => self.measure_opening(id),
            other => other,
        }
    }

    fn measure_opening(&self, id: &str) -> Result<Measurement> {
        let exact = self.openings.iter().any(|opening| opening.id == id);
        let mut families = BTreeSet::new();
        let openings: Vec<_> = self
            .openings
            .iter()
            .filter(|opening| {
                if exact {
                    return opening.id == id;
                }
                let Some((root, tail)) = opening.id.split_once("/openings/") else {
                    return false;
                };
                let (name, _) = tail.split_once('/').unwrap_or((tail, ""));
                let family = format!("{root}/openings/{name}");
                let primary = opening
                    .id
                    .rsplit('/')
                    .next()
                    .is_some_and(|last| last != "hood" && !last.starts_with("step"));
                if !primary || (name != id && family != id) {
                    return false;
                }
                if name == id {
                    let source = self.roots.get(root).copied().unwrap_or(root);
                    families.insert(source);
                }
                true
            })
            .collect();
        if families.len() > 1 {
            return Err(Error::Geometry(
                id.into(),
                format!(
                    "opening name is ambiguous across hosts {}. Use a qualified cutter path.",
                    families.into_iter().collect::<Vec<_>>().join(", ")
                ),
            ));
        }
        if openings.is_empty() {
            return Err(Error::Unknown(id.into()));
        }
        let mut out = Measurement {
            id: id.into(),
            ..Default::default()
        };
        let mut bounds = Aabb::EMPTY;
        let mut hosts = BTreeSet::new();
        let mut width = f64::INFINITY;
        let mut height = f64::INFINITY;
        for opening in openings {
            if opening.bounds.is_empty()
                || opening
                    .bounds
                    .min
                    .iter()
                    .chain(&opening.bounds.max)
                    .any(|v| !v.is_finite())
                || [opening.width, opening.height]
                    .iter()
                    .any(|v| !v.is_finite() || *v <= 0.)
            {
                return Err(Error::Geometry(
                    id.into(),
                    format!(
                        "invalid cut in {}. Supply a finite nonempty opening intersection.",
                        opening.host
                    ),
                ));
            }
            bounds = bounds.union(&opening.bounds);
            hosts.insert(opening.host.to_owned());
            width = width.min(opening.width);
            height = height.min(opening.height);
            out.placements.push(MeasurementInstance {
                node: opening.id.into(),
                index: out.placements.len(),
                bounds: opening.bounds,
                parts: vec![opening.host.into()],
            });
        }
        out.instances = out.placements.len();
        out.hosts = hosts.into_iter().collect();
        out.clear_width = Some(width);
        out.clear_height = Some(height);
        out.set_bounds(bounds);
        Ok(out)
    }
}
