//! Rule-pack engine for Vastu.
//!
//! Rule packs are TOML data files (`rules/<pack>.toml`) that load into
//! [`vastu_bim::RulePack`]. Each value carries a `source` and a `status`; each check pairs
//! an `applies_to` selector with a small expression (see [`expr`]) evaluated per element.
//! [`check_building`] returns one [`RuleResult`] per element and check.
//!
//! Results for rules whose status is not `verified` are labelled advisory. Nothing here
//! claims code compliance. [`NOT_FOR_CONSTRUCTION`] must accompany any printed report.

pub mod expr;
pub mod model;
mod pack;

pub use pack::{RuleError, load_pack, parse_pack, validate_pack};

use expr::{Dim, Env, EvalError, Val};
use model::{Context, prop_dim};
use pack::{base_value, compile_check, value_dims};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vastu_bim::{Building, Id, RulePack, RuleStatus};

/// Footer for any engineering output produced from these results.
pub const NOT_FOR_CONSTRUCTION: &str =
    "Not for construction: requires review and stamp by a licensed engineer";

/// Label put in front of messages for rules that are not `verified`.
pub const ADVISORY: &str = "advisory, not verified";

/// Source text of the generic pack shipped in `rules/generic.toml`.
pub const GENERIC_TOML: &str = include_str!("../../../rules/generic.toml");

/// Parse the shipped generic pack.
pub fn generic_pack() -> RulePack {
    parse_pack("rules/generic.toml", GENERIC_TOML).expect("the shipped generic pack is valid")
}

/// Load and stack the named packs the way `vastu check` does: `rules/<name>.toml` in `root`,
/// then in its ancestors and next to the executable; `generic` falls back to the shipped
/// pack. Packs that cannot be found or parsed are skipped (the rule check reports them).
/// An empty list means `generic`.
pub fn load_named(root: &std::path::Path, names: &[Id]) -> RulePack {
    let names: Vec<Id> = if names.is_empty() {
        vec!["generic".into()]
    } else {
        names.to_vec()
    };
    let start = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let packs: Vec<RulePack> = names
        .iter()
        .filter_map(|n| {
            let file = format!("rules/{n}.toml");
            let local = root.join(&file);
            if local.is_file() {
                return load_pack(&local).ok();
            }
            if n == "generic" {
                return Some(generic_pack());
            }
            let mut found: Vec<std::path::PathBuf> = vec![];
            found.extend(start.ancestors().skip(1).map(|d| d.join(&file)));
            if let Ok(exe) = std::env::current_exe() {
                found.extend(exe.ancestors().skip(1).map(|d| d.join(&file)));
            }
            found
                .into_iter()
                .find(|p| p.is_file())
                .and_then(|p| load_pack(&p).ok())
        })
        .collect();
    merge_packs(&packs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    NotApplicable,
}

/// The result of one check on one element. `measured` and `limit` are in base units
/// (metres, square metres, degrees; ratios and counts are plain numbers).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleResult {
    pub rule: Id,
    /// Element id, or `*` when the selector matched nothing.
    pub element: Id,
    pub status: Outcome,
    pub measured: Option<f64>,
    pub limit: Option<f64>,
    pub message: String,
    /// The least trusted status among the values the check uses; `default` if it uses none.
    pub rule_status: RuleStatus,
}

/// Stack packs in order: later values replace earlier ones with the same id, later checks
/// replace earlier checks with the same id (keeping the earlier position).
pub fn merge_packs(packs: &[RulePack]) -> RulePack {
    let mut out = RulePack {
        id: packs
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>()
            .join("_"),
        name: packs
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(" + "),
        jurisdiction: packs.iter().rev().find_map(|p| p.jurisdiction.clone()),
        version: packs
            .iter()
            .map(|p| p.version.as_str())
            .collect::<Vec<_>>()
            .join("+"),
        values: BTreeMap::new(),
        checks: Vec::new(),
        texts: BTreeMap::new(),
    };
    for p in packs {
        out.values.extend(p.values.clone());
        out.texts.extend(p.texts.clone());
        for c in &p.checks {
            match out.checks.iter_mut().find(|x| x.id == c.id) {
                Some(slot) => *slot = c.clone(),
                None => out.checks.push(c.clone()),
            }
        }
    }
    out
}

fn weakest(statuses: impl Iterator<Item = RuleStatus>) -> RuleStatus {
    let mut s = RuleStatus::Default;
    let mut any = false;
    let mut all_verified = true;
    for x in statuses {
        any = true;
        match x {
            RuleStatus::Unverified => return RuleStatus::Unverified,
            RuleStatus::Default => all_verified = false,
            RuleStatus::Verified => {}
        }
    }
    if any && all_verified {
        s = RuleStatus::Verified;
    }
    s
}

fn fmt_num(v: f64, d: Dim) -> String {
    let r = (v * 1e4).round() / 1e4;
    format!("{r}{}", d.suffix())
}

fn label(status: RuleStatus, text: String) -> String {
    if status == RuleStatus::Verified {
        text
    } else {
        format!("{ADVISORY}: {text}")
    }
}

/// Evaluate the packs (stacked in order) against a building.
///
/// Returns the pack errors if the stacked pack is invalid. Results are ordered by check
/// (pack order) then by element order in the building, so output is deterministic.
pub fn check_building(b: &Building, packs: &[RulePack]) -> Result<Vec<RuleResult>, Vec<RuleError>> {
    let merged = merge_packs(packs);
    let errors = validate_pack(&merged);
    if !errors.is_empty() {
        return Err(errors);
    }
    let dims = value_dims(&merged.values).expect("units validated");
    let values: BTreeMap<String, f64> = merged
        .values
        .iter()
        .map(|(k, v)| (k.clone(), base_value(v)))
        .collect();
    let ctx = Context::new(b);
    let mut out = Vec::new();
    for check in &merged.checks {
        let Ok(c) = compile_check(check, &dims) else {
            continue;
        };
        let mut refs = Vec::new();
        expr::value_refs(&c.expr, &mut refs);
        let rule_status = weakest(
            refs.iter()
                .filter_map(|r| merged.values.get(r))
                .map(|v| v.status),
        );
        let kind = c.selector.kind;
        let elements = ctx.select(&c.selector);
        if elements.is_empty() {
            out.push(RuleResult {
                rule: check.id.clone(),
                element: "*".into(),
                status: Outcome::NotApplicable,
                measured: None,
                limit: None,
                message: label(
                    rule_status,
                    format!("{}: no matching elements in this building", check.id),
                ),
                rule_status,
            });
            continue;
        }
        let pd = move |n: &str| prop_dim(kind, n);
        for el in elements {
            let env = Env {
                values: &values,
                props: &el.props,
                value_dims: &dims,
                prop_dims: &pd,
            };
            let (status, measured, limit, text) = match expr::eval(&c.expr, &env) {
                Ok(Val::Bool { b: true, ev }) => (
                    Outcome::Pass,
                    ev.map(|e| e.measured),
                    ev.map(|e| e.limit),
                    match ev {
                        Some(e) => format!(
                            "{}: ok, measured {} against {}",
                            check.id,
                            fmt_num(e.measured, e.dim),
                            fmt_num(e.limit, e.dim)
                        ),
                        None => format!("{}: ok", check.id),
                    },
                ),
                Ok(Val::Bool { b: false, ev }) => (
                    Outcome::Fail,
                    ev.map(|e| e.measured),
                    ev.map(|e| e.limit),
                    match ev {
                        Some(e) => format!(
                            "{} (measured {}, limit {})",
                            check.message,
                            fmt_num(e.measured, e.dim),
                            fmt_num(e.limit, e.dim)
                        ),
                        None => check.message.clone(),
                    },
                ),
                Ok(Val::Num { .. }) => (
                    Outcome::NotApplicable,
                    None,
                    None,
                    format!("{}: not a true/false check", check.id),
                ),
                Err(
                    e @ (EvalError::MissingProperty(_)
                    | EvalError::MissingValue(_)
                    | EvalError::DivideByZero),
                ) => (
                    Outcome::NotApplicable,
                    None,
                    None,
                    format!("{}: not evaluated, {e}", check.id),
                ),
            };
            out.push(RuleResult {
                rule: check.id.clone(),
                element: el.id,
                status,
                measured,
                limit,
                message: label(rule_status, text),
                rule_status,
            });
        }
    }
    Ok(out)
}

/// Plain-text report of results, ending with the engineering disclaimer.
pub fn format_report(results: &[RuleResult]) -> String {
    let count = |o: Outcome| results.iter().filter(|r| r.status == o).count();
    let mut s = format!(
        "Rule check: {} pass, {} fail, {} not applicable\n",
        count(Outcome::Pass),
        count(Outcome::Fail),
        count(Outcome::NotApplicable)
    );
    for r in results {
        let tag = match r.status {
            Outcome::Pass => "pass",
            Outcome::Fail => "FAIL",
            Outcome::NotApplicable => "n/a ",
        };
        s.push_str(&format!(
            "{tag}  {:<26} {:<18} {}\n",
            r.rule, r.element, r.message
        ));
    }
    s.push_str(NOT_FOR_CONSTRUCTION);
    s.push('\n');
    s
}
