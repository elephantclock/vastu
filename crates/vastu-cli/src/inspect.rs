//! Translate scene assertions and locations into the verifier's check report.
use crate::{Compiled, problem, usage};
use serde_json::{Value, json};
use std::{fs, time::Instant};
use vastu_core::{Diagnostic, Report, SourceLoc};
use vastu_mesh::Scene;
use vastu_schema::{Location, SceneModel};
use vastu_verify::{
    self as verify, BudgetActuals, BudgetCheck, ChecksSpec, ImageCheck, Measurement,
    MeasurementScope,
};

fn scope<'a>(input: &'a Compiled<'a>) -> MeasurementScope<'a> {
    let mut scope = MeasurementScope::new(&input.measurement_targets);
    for opening in &input.openings {
        scope.add_opening(
            &opening.id,
            &opening.host,
            opening.bounds,
            opening.clear_width,
            opening.clear_height,
        );
    }
    scope
}

fn point(
    scene: &Scene,
    measurement_scope: &MeasurementScope<'_>,
    arg: &str,
) -> Result<[f64; 3], String> {
    if arg.starts_with('[') || arg.contains(',') {
        let text = if arg.starts_with('[') {
            arg.to_owned()
        } else {
            format!("[{arg}]")
        };
        serde_json::from_str(&text)
            .map_err(|_| format!("invalid point '{arg}', use [x,y,z] in metres"))
    } else {
        measurement_scope
            .measure(scene, arg)
            .map(|m| m.center)
            .map_err(|e| e.to_string())
    }
}

fn measurement_json(measurement: &Measurement) -> Value {
    let mut value = json!(measurement);
    value["combined"] = json!({
        "min": measurement.bounds_min,
        "max": measurement.bounds_max,
    });
    value["placements"] = json!(
        measurement
            .placements
            .iter()
            .map(|placement| {
                let mut value = json!({
                    "id": placement.node,
                    "index": placement.index,
                    "bounds": placement.bounds,
                });
                if !placement.parts.is_empty() {
                    value["parts"] = json!(placement.parts);
                }
                value
            })
            .collect::<Vec<_>>()
    );
    value["height_m"] = json!(measurement.size[2]);
    value["footprint_m"] = json!([measurement.size[0], measurement.size[1]]);
    value["footprint_m2"] = json!(measurement.size[0] * measurement.size[1]);
    value["top_m"] = json!(measurement.top);
    if measurement.clear_width.is_some() {
        value["host"] = json!(measurement.hosts.first());
    }
    value
}

pub(super) fn measure(input: Compiled<'_>, a: &str, b: Option<&str>) -> Report {
    let measurement_scope = scope(&input);
    let mut body = if let Some(b) = b {
        let (start, end) = match (
            point(&input.scene, &measurement_scope, a),
            point(&input.scene, &measurement_scope, b),
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => return usage("measure", e),
        };
        let [x, y, z] = [0, 1, 2].map(|i| end[i] - start[i]);
        let xy = vastu_math::hypot(x, y);
        let distance = vastu_math::hypot(xy, z);
        if !distance.is_finite() {
            return usage(
                "measure",
                "distance exceeds finite range, use smaller coordinates".into(),
            );
        }
        json!({"a":a,"b":b,"from":start,"to":end,"distance_m":distance,"distance_xy_m":xy})
    } else {
        let m = match measurement_scope.measure(&input.scene, a) {
            Ok(m) => m,
            Err(e) => {
                return Report::new(
                    "measure",
                    json!({}),
                    vec![problem(
                        e.code(),
                        "<argv>",
                        Some(a),
                        e,
                        "Choose a built node ID or glob.",
                    )],
                );
            }
        };
        measurement_json(&m)
    };
    body["world"] = json!(input.scene.name);
    Report::new("measure", body, vec![])
}

struct Assertion {
    expr: String,
    message: Option<String>,
    loc: Location,
}

fn location(model: &SceneModel, key: &str) -> Location {
    model
        .sources
        .get(key)
        .or_else(|| model.sources.get("world"))
        .cloned()
        .unwrap_or(Location {
            file: "build.toml".into(),
            line: 1,
            col: 1,
        })
}

fn expressions(input: &Compiled<'_>, args: Vec<String>) -> Result<Vec<Assertion>, Vec<Diagnostic>> {
    let model = &input.model;
    let mut result = Vec::new();
    if let Some(c) = &model.checks {
        for (i, expr) in c.assert.iter().enumerate() {
            result.push(Assertion {
                expr: expr.clone(),
                message: None,
                loc: location(model, &format!("checks.assert:{i}")),
            });
        }
    }
    for (i, entry) in model.assert.iter().enumerate() {
        let mut expr = entry.expr.clone();
        if let Some(tol) = entry.tolerance {
            expr.push_str(&format!(" +- {tol}"));
        }
        result.push(Assertion {
            expr,
            message: entry.message.clone(),
            loc: location(model, &format!("assert:{i}")),
        });
    }
    for arg in args {
        let path = input.root.join(&arg);
        let (file, text) = if arg.contains('(') && !path.is_file() {
            ("<argv>".into(), arg)
        } else {
            let name = path.to_string_lossy().to_string();
            let text = fs::read_to_string(&path).map_err(|e| {
                vec![problem(
                    "E-ASSERT-003",
                    &name,
                    None,
                    e,
                    "Supply a readable assertion file or an expression.",
                )]
            })?;
            (name, text)
        };
        let before = result.len();
        for (i, line) in text.lines().enumerate() {
            let expr = line.split('#').next().unwrap_or("").trim();
            if !expr.is_empty() {
                result.push(Assertion {
                    expr: expr.into(),
                    message: None,
                    loc: Location {
                        file: file.clone(),
                        line: i + 1,
                        col: line.len() - line.trim_start().len() + 1,
                    },
                });
            }
        }
        if result.len() == before {
            return Err(vec![problem(
                "E-ASSERT-003",
                &file,
                None,
                "empty assertion file",
                "Provide one verification expression per line.",
            )]);
        }
    }
    Ok(result)
}

fn spec(input: &Compiled<'_>) -> ChecksSpec {
    let mut spec = ChecksSpec::default();
    if let Some(checks) = &input.model.checks {
        for (id, b) in &checks.bounds {
            spec.bounds.push(verify::BoundsCheck {
                id: id.clone(),
                top: b.top,
                size_xy: b.size_xy,
                half_width: b.half_width,
                tol: b.tol,
                ..Default::default()
            });
        }
        if let Some(b) = &checks.budget {
            spec.budget = BudgetCheck {
                triangles: b.triangles,
                memory_mb: b.memory_mb,
                textures_mb: b.textures_mb,
                build_seconds: b.build_seconds,
                share_mb: b.share_mb,
            };
        }
        if let Some(image) = &checks.image {
            spec.image = Some(ImageCheck {
                cameras: image.cameras.clone(),
                refs: input.root.join(&image.refs),
                max_diff: image.max_diff,
            });
            for id in &image.cameras {
                spec.rendered.insert(
                    id.clone(),
                    input.root.join(format!(".vastu/preview/{id}.png")),
                );
            }
        }
    }
    spec
}

fn usage_stats(input: &Compiled<'_>) -> Result<BudgetActuals, verify::Error> {
    let stats = verify::stats(&input.scene)?;
    let mut files = std::collections::BTreeSet::new();
    let mut textures = 0.;
    let library = vastu_material::library();
    let used: std::collections::BTreeSet<_> = input
        .scene
        .meshes
        .values()
        .flat_map(|m| &m.material_slots)
        .collect();
    for name in used {
        let Some(m) = input.scene.materials.get(name) else {
            continue;
        };
        files.extend(
            [
                &m.base_color_texture,
                &m.normal_texture,
                &m.roughness_texture,
            ]
            .into_iter()
            .flatten(),
        );
        if let Some(stock) = library.get(name) {
            // Count procedural maps even before the first preview writes them.
            textures += crate::preview::generated_bytes(m, stock) as f64;
        }
    }
    for map in files {
        let Ok((w, h)) = image::image_dimensions(input.root.join(".vastu/library").join(map))
        else {
            textures = f64::NAN;
            break;
        };
        textures += w as f64 * h as f64 * 4.;
    }
    Ok(BudgetActuals {
        triangles: stats.triangles as u64,
        memory_mb: (stats.gpu_bytes as f64 + textures) / 1e6,
        textures_mb: textures / 1e6,
        build_seconds: input.seconds,
        // The viewer is absent. Never pass a share budget using zero bytes.
        share_mb: f64::NAN,
    })
}

fn syntax(entry: &Assertion, e: impl ToString) -> Report {
    let mut d = problem(
        "E-ASSERT-003",
        &entry.loc.file,
        None,
        e,
        "Use a verifier expression such as top(dome) == 64 +- 0.01.",
    );
    d.source = Some(SourceLoc {
        file: entry.loc.file.clone(),
        line: entry.loc.line,
        col: entry.loc.col,
    });
    Report::new("check", json!({}), vec![d])
}

fn annotate(row: &mut Value, loc: &Location, message: Option<&str>) {
    row["source"] = json!(format!("{}:{}:{}", loc.file, loc.line, loc.col));
    if let Some(msg) = message {
        row["message"] = json!(format!("{} {}", msg, row["message"].as_str().unwrap_or("")));
    }
    row["fix"] = json!({"explain":row["message"],"patch":[]});
}

fn cli_coverage(row: &mut Value) {
    let Some(coverage) = row.get_mut("coverage") else {
        return;
    };
    let Some(excluded) = coverage.get("excluded").and_then(Value::as_object) else {
        return;
    };
    let excluded = excluded
        .iter()
        .map(|(id, reason)| json!({"id": id, "reason": reason}))
        .collect::<Vec<_>>();
    coverage["excluded"] = json!(excluded);
}

pub(super) fn check(input: Compiled<'_>, args: Vec<String>, strict_rules: bool) -> Report {
    let start = Instant::now();
    let entries = match expressions(&input, args) {
        Ok(v) => v,
        Err(ds) => return Report::new("check", json!({}), ds),
    };
    let mut spec = spec(&input);
    let mut ordinary = Vec::new();
    let mut topology = Vec::new();
    let mut budgets = Vec::new();
    for entry in &entries {
        let expr = entry.expr.trim();
        if expr
            .strip_prefix("watertight")
            .and_then(|tail| tail.trim().strip_prefix('('))
            .and_then(|tail| tail.strip_suffix(')'))
            .is_some_and(|node| node.trim() == "*")
        {
            topology.push(entry);
        } else if let Some(limit) = expr
            .strip_prefix("triangles()")
            .and_then(|s| s.trim().strip_prefix("<="))
        {
            let Ok(limit) = limit.trim().parse::<u64>() else {
                return syntax(entry, "expected triangles() <= integer");
            };
            budgets.push((entry, limit));
        } else {
            match expr.parse() {
                Ok(assertion) => spec.assert.push(assertion),
                Err(e) => return syntax(entry, e),
            }
            ordinary.push(entry);
        }
    }
    let usage = match usage_stats(&input) {
        Ok(u) => u,
        Err(e) => {
            return Report::new(
                "check",
                json!({}),
                vec![problem(
                    e.code(),
                    "build.toml",
                    None,
                    e,
                    "Repair the scene geometry.",
                )],
            );
        }
    };
    let measurement_scope = scope(&input);
    let mut rows = Vec::new();
    let mut push = |row: verify::CheckResult, entry: Option<&Assertion>| {
        let mut v = json!(row);
        if !row.pass {
            if let Some(a) = entry {
                annotate(&mut v, &a.loc, a.message.as_deref());
            } else {
                let key = row
                    .node
                    .as_deref()
                    .unwrap_or("world")
                    .split('/')
                    .next()
                    .unwrap_or("world");
                annotate(&mut v, &location(&input.model, key), None);
            }
        }
        rows.push(v);
    };
    for mut row in
        verify::run_checks_with_scope(&input.scene, &spec, &usage, &measurement_scope).checks
    {
        if row.id == "budget.share_mb" {
            row.message =
                Some("Share size is unavailable. Use a build with the viewer and server.".into());
        }
        let entry = row
            .id
            .strip_prefix("assert.")
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|i| ordinary.get(i))
            .copied();
        push(row, entry);
    }
    for (i, (entry, limit)) in budgets.into_iter().enumerate() {
        let mut budget = ChecksSpec::default();
        budget.budget.triangles = Some(limit);
        for mut row in
            verify::run_checks_with_scope(&input.scene, &budget, &usage, &measurement_scope).checks
        {
            if i > 0 || spec.budget.triangles.is_some() {
                row.id = format!("budget.triangles.assert{i}");
            }
            push(row, Some(entry));
        }
    }
    let has_solid = input
        .scene
        .nodes
        .iter()
        .any(|node| !input.watertight_exclusions.contains_key(&node.id));
    if has_solid || !topology.is_empty() {
        for i in 0..topology.len().max(1) {
            let mut row =
                verify::check_watertight_parts(&input.scene, &input.watertight_exclusions);
            row.id = if i == 0 {
                "watertight.parts".into()
            } else {
                format!("watertight.parts.{i}")
            };
            let pass = row.pass;
            let mut value = json!(row);
            cli_coverage(&mut value);
            if !pass {
                if let Some(entry) = topology.get(i).copied() {
                    annotate(&mut value, &entry.loc, entry.message.as_deref());
                } else {
                    annotate(&mut value, &location(&input.model, "world"), None);
                }
            }
            rows.push(value);
        }
    }
    let mut failed = rows.iter().filter(|v| v["pass"] == false).count();
    let mut rules_section = None;
    let services_section = input
        .building
        .as_ref()
        .and_then(|b| crate::rules::services(input.root, b));
    if let Some(building) = &input.building {
        match crate::rules::run(input.root, building) {
            Ok(section) => {
                if strict_rules {
                    failed += section.failed;
                }
                rules_section = Some(section.json);
            }
            Err(ds) => return Report::new("check", json!({}), ds),
        }
    }
    let mut payload = json!({"world":input.scene.name,"summary":{"passed":rows.len()-rows.iter().filter(|v| v["pass"] == false).count(),"failed":failed,"skipped":0},"checks":rows,"timing_ms":{"check":start.elapsed().as_secs_f64()*1000.}});
    if let Some(section) = rules_section {
        payload["rules"] = section;
        payload["rules"]["strict"] = json!(strict_rules);
    }
    if let Some(section) = services_section {
        payload["services"] = section;
    }
    let mut report = Report::new("check", payload, vec![]);
    report.ok = failed == 0;
    report
}
