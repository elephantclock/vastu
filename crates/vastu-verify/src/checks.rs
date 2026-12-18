use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Number;
use vastu_mesh::Scene;

use crate::{Assert, Error, ImageCheck, Measurement, MeasurementScope, Result, geometry};

/// Optional bounds targets in metres. Each specified axis gets a separate result.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundsCheck {
    /// Node id or glob.
    pub id: String,
    /// Maximum world Z.
    pub top: Option<f64>,
    /// Minimum world Z.
    pub bottom: Option<f64>,
    /// X and Y extents.
    pub size_xy: Option<[f64; 2]>,
    /// X, Y and Z extents.
    pub size: Option<[f64; 3]>,
    /// Larger horizontal half-extent relative to the bounds center.
    pub half_width: Option<f64>,
    /// Inclusive absolute tolerance, zero by default.
    #[serde(default)]
    pub tol: f64,
}

/// Upper limits. Only specified resources are checked.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetCheck {
    /// Drawn triangle limit.
    pub triangles: Option<u64>,
    /// Total memory limit in MB.
    pub memory_mb: Option<f64>,
    /// Texture memory limit in MB.
    pub textures_mb: Option<f64>,
    /// Build duration limit in seconds.
    pub build_seconds: Option<f64>,
    /// Share file size limit in MB.
    pub share_mb: Option<f64>,
}

/// Usage supplied by the caller in the same units as the configured limits.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetActuals {
    /// Drawn triangle count.
    pub triangles: u64,
    /// Total memory use in MB.
    pub memory_mb: f64,
    /// Texture memory use in MB.
    pub textures_mb: f64,
    /// Measured build duration in seconds.
    pub build_seconds: f64,
    /// Size of the generated share file in MB.
    pub share_mb: f64,
}

/// Check inputs. Bounds accept either a list of records or the keyed table in DESIGN §7.5.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChecksSpec {
    /// Per-node dimensional targets.
    #[serde(deserialize_with = "deserialize_bounds")]
    pub bounds: Vec<BoundsCheck>,
    /// Resource limits.
    pub budget: BudgetCheck,
    /// Assertion strings in declaration order.
    pub assert: Vec<Assert>,
    /// Optional image regression settings.
    pub image: Option<ImageCheck>,
    /// Caller-provided preview paths, keyed by camera id.
    #[serde(skip)]
    pub rendered: BTreeMap<String, PathBuf>,
}

fn deserialize_bounds<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<BoundsCheck>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Bounds {
        List(Vec<BoundsCheck>),
        Table(BTreeMap<String, serde_json::Map<String, serde_json::Value>>),
    }
    match Bounds::deserialize(deserializer)? {
        Bounds::List(checks) => Ok(checks),
        Bounds::Table(table) => table
            .into_iter()
            .map(|(id, mut fields)| {
                if fields.insert("id".into(), id.into()).is_some() {
                    return Err(serde::de::Error::custom(
                        "specify the bounds id only as the table key",
                    ));
                }
                serde_json::from_value(fields.into()).map_err(serde::de::Error::custom)
            })
            .collect(),
    }
}

/// Check counts. Unspecified checks produce no rows.
#[derive(Debug, Default, Serialize)]
pub struct Summary {
    /// Successful checks.
    pub passed: usize,
    /// Failed checks, including missing inputs.
    pub failed: usize,
    /// Explicitly skipped checks.
    pub skipped: usize,
}

/// DESIGN §6.3 check body, without the caller's CLI envelope.
#[derive(Debug, Default, Serialize)]
pub struct CheckReport {
    /// Counts across all rows.
    pub summary: Summary,
    /// Bounds, budgets, assertions and image checks, in that order.
    pub checks: Vec<CheckResult>,
}

/// Exact scene-node scope of the solid-parts topology check.
#[derive(Debug, Default, Serialize)]
pub struct WatertightCoverage {
    /// Scene nodes inspected, in ID order.
    pub covered: Vec<String>,
    /// Scene nodes intentionally omitted, keyed by ID with the reason.
    pub excluded: BTreeMap<String, String>,
}

/// One check outcome. Optional fields are omitted from JSON when inapplicable.
#[derive(Debug, Default, Serialize)]
pub struct CheckResult {
    /// Stable check identifier.
    pub id: String,
    /// Check family.
    pub kind: &'static str,
    /// Expected dimension or numeric assertion target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    /// Observed dimension or numeric assertion value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<f64>,
    /// Inclusive equality tolerance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tol: Option<f64>,
    /// Observed resource usage or image score. Triangle counts retain integer precision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Number>,
    /// Configured resource or image ceiling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<Number>,
    /// Whether this check succeeded.
    pub pass: bool,
    /// Stable diagnostic code on failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    /// Affected node id or selector.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Failure details and corrective action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The hosts of a measured opening.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Topology check scope when checking the solid parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<WatertightCoverage>,
}

impl CheckResult {
    pub(crate) fn new(kind: &'static str, suffix: impl Display) -> Self {
        Self {
            id: format!("{kind}.{suffix}"),
            kind,
            pass: true,
            ..Default::default()
        }
    }

    pub(crate) fn fail(&mut self, code: &'static str, node: Option<&str>, message: String) {
        self.pass = false;
        self.code = Some(code);
        self.node = node.map(str::to_owned);
        self.message = Some(message);
    }

    pub(crate) fn error(&mut self, error: Error, selector: Option<&str>) {
        let node = match &error {
            Error::Unknown(id) | Error::Geometry(id, _) => Some(id.as_str()),
            _ => selector,
        };
        self.fail(error.code(), node, error.to_string());
    }
}

// Only inspect requested selectors. Repeated assertions share the same measurements.
pub(crate) struct Measurements<'a> {
    scene: &'a Scene,
    scope: &'a MeasurementScope<'a>,
    cache: BTreeMap<String, Measurement>,
}

impl Measurements<'_> {
    pub(crate) fn get(&mut self, id: &str) -> Result<Measurement> {
        if let Some(found) = self.cache.get(id) {
            return Ok(found.clone());
        }
        let measured = self.scope.measure(self.scene, id)?;
        self.cache.insert(id.into(), measured.clone());
        Ok(measured)
    }
}

impl BoundsCheck {
    fn evaluate(&self, measurements: &mut Measurements<'_>, rows: &mut Vec<CheckResult>) {
        let measured = match measurements.get(&self.id) {
            Ok(m) => m,
            Err(error) => {
                let mut row = CheckResult::new("bounds", &self.id);
                row.error(error, Some(&self.id));
                rows.push(row);
                return;
            }
        };
        let start = rows.len();
        let mut check = |field: &str, target: Option<f64>, actual: f64| {
            let Some(target) = target else { return };
            let mut row = CheckResult::new("bounds", format!("{}.{field}", self.id));
            row.hosts.clone_from(&measured.hosts);
            let difference = (actual - target).abs();
            if !target.is_finite() || !self.tol.is_finite() || self.tol < 0.0 {
                row.fail(
                    "E-BOUNDS-001",
                    Some(&self.id),
                    "Supply a finite target and a finite nonnegative tolerance.".into(),
                );
            } else {
                row.target = Some(target);
                row.actual = Some(actual);
                row.tol = Some(self.tol);
                if difference > self.tol {
                    row.fail("E-BOUNDS-001", Some(&self.id), format!(
                        "{field} is {actual} m, expected {target} +- {} m, difference {difference} m. Adjust the placement or dimensions.",
                        self.tol
                    ));
                }
            }
            rows.push(row);
        };
        check("top", self.top, measured.top);
        check("bottom", self.bottom, measured.bottom);
        check(
            "half_width",
            self.half_width,
            measured.size[0].max(measured.size[1]) / 2.0,
        );
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            check(
                &format!("size_{axis}"),
                self.size.map(|v| v[i]),
                measured.size[i],
            );
            if i < 2 {
                check(
                    &format!("size_xy.{axis}"),
                    self.size_xy.map(|v| v[i]),
                    measured.size[i],
                );
            }
        }
        if rows.len() == start {
            let mut row = CheckResult::new("bounds", &self.id);
            row.fail(
                "E-BOUNDS-001",
                Some(&self.id),
                "Specify at least one bounds target.".into(),
            );
            rows.push(row);
        }
    }
}

impl BudgetCheck {
    fn evaluate(&self, usage: &BudgetActuals, rows: &mut Vec<CheckResult>) {
        if let Some(limit) = self.triangles {
            let mut row = CheckResult::new("budget", "triangles");
            row.value = Some(usage.triangles.into());
            row.limit = Some(limit.into());
            if usage.triangles > limit {
                row.fail("E-BUDGET-001", None, format!(
                    "{} triangles exceed limit {limit} by {}. Reduce mesh detail or instance count.",
                    usage.triangles, usage.triangles - limit
                ));
            }
            rows.push(row);
        }

        for (name, code, value, limit) in [
            ("memory_mb", "E-BUDGET-002", usage.memory_mb, self.memory_mb),
            (
                "textures_mb",
                "E-BUDGET-003",
                usage.textures_mb,
                self.textures_mb,
            ),
            (
                "build_seconds",
                "E-BUDGET-004",
                usage.build_seconds,
                self.build_seconds,
            ),
            ("share_mb", "E-BUDGET-005", usage.share_mb, self.share_mb),
        ] {
            let Some(limit) = limit else { continue };
            let mut row = CheckResult::new("budget", name);
            row.value = Number::from_f64(value);
            row.limit = Number::from_f64(limit);
            if !value.is_finite() || !limit.is_finite() || value < 0.0 || limit < 0.0 {
                row.fail(
                    code,
                    None,
                    format!("Supply finite nonnegative {name} usage and limit."),
                );
            } else if value > limit {
                row.fail(
                    code,
                    None,
                    format!(
                        "{name} is {value}, limit {limit}, over by {}. Reduce {name} usage.",
                        value - limit
                    ),
                );
            }
            rows.push(row);
        }
    }
}

/// Run every check, sorting bounds by node id and preserving assertion and camera order.
/// Invalid scene references and image read errors become failures in the report.
pub fn run_checks(scene: &Scene, spec: &ChecksSpec, usage: &BudgetActuals) -> CheckReport {
    run_checks_with_scope(scene, spec, usage, &MeasurementScope::default())
}

/// Run checks using build provenance for logical assemblies and named openings.
pub fn run_checks_with_scope(
    scene: &Scene,
    spec: &ChecksSpec,
    usage: &BudgetActuals,
    scope: &MeasurementScope<'_>,
) -> CheckReport {
    let mut checks = Vec::new();
    let mut measurements = Measurements {
        scene,
        scope,
        cache: BTreeMap::new(),
    };
    let mut bounds: Vec<_> = spec.bounds.iter().collect();
    bounds.sort_by_key(|check| &check.id);
    for check in bounds {
        check.evaluate(&mut measurements, &mut checks);
    }
    spec.budget.evaluate(usage, &mut checks);
    for (index, assertion) in spec.assert.iter().enumerate() {
        checks.push(assertion.check(index, &mut measurements));
    }
    if let Some(image) = &spec.image {
        image.evaluate(&spec.rendered, &mut checks);
    }
    let passed = checks.iter().filter(|check| check.pass).count();
    let summary = Summary {
        passed,
        failed: checks.len() - passed,
        skipped: 0,
    };
    CheckReport { summary, checks }
}

/// Check the topology of every scene solid and report the exact exclusions.
/// Use the build's exclusion map to omit open terrain, river and foliage surfaces.
pub fn check_watertight_parts(scene: &Scene, exclusions: &BTreeMap<String, String>) -> CheckResult {
    let mut row = CheckResult::new("watertight", "parts");
    let mut coverage = WatertightCoverage::default();
    let mut nodes = Vec::new();
    for node in &scene.nodes {
        if let Some(reason) = exclusions.get(&node.id) {
            coverage.excluded.insert(node.id.clone(), reason.clone());
        } else {
            nodes.push(node);
        }
    }
    nodes.sort_by_key(|n| &n.id);
    coverage.covered = nodes.iter().map(|n| n.id.clone()).collect();
    match geometry::aggregate(scene, "*", nodes.into_iter()) {
        Ok(measured) => {
            if let Some(problem) = measured.first_defect {
                row.fail(
                    "E-GEOM-010",
                    Some("*"),
                    format!("{problem}. Repair mesh edges and faces."),
                );
            }
        }
        Err(error) => row.error(error, Some("*")),
    }
    row.coverage = Some(coverage);
    row
}
