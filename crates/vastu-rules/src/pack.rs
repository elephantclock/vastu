//! Loading rule packs from TOML, with spans and coded errors.

use crate::expr::{self, Dim, ErrKind, Names, Ty};
use crate::model::{Kind, Selector, prop_dim};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use toml::Spanned;
use vastu_bim::{RuleCheck, RulePack, RuleStatus, RuleText, RuleValue};
use vastu_core::{
    Code, Diagnostic, RULE_CHECK, RULE_DUPLICATE, RULE_EXPR, RULE_ID, RULE_REFERENCE, RULE_SYNTAX,
    RULE_TYPE, RULE_VALUE, Severity, SourceLoc,
};

/// A rule-pack problem with a registry code and, when known, a source position.
#[derive(Clone, Debug)]
pub struct RuleError {
    pub code: &'static Code,
    pub file: String,
    /// One-based; zero when the pack was built in code rather than parsed.
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl RuleError {
    fn new(code: &'static Code, file: &str, src: Option<(&str, usize)>, message: String) -> Self {
        let (line, col) = src.map_or((0, 0), |(text, at)| {
            let before = &text[..at.min(text.len())];
            (
                before.matches('\n').count() + 1,
                before.rsplit('\n').next().unwrap_or("").chars().count() + 1,
            )
        });
        RuleError {
            code,
            file: file.into(),
            line,
            col,
            message,
        }
    }

    /// Convert to the shared diagnostic type used by the CLI report.
    pub fn to_diagnostic(&self) -> Diagnostic {
        Diagnostic {
            code: self.code.code,
            severity: Severity::Error,
            node: None,
            source: (self.line > 0).then(|| SourceLoc {
                file: self.file.clone(),
                line: self.line,
                col: self.col,
            }),
            message: self.message.clone(),
            fix: Some(vastu_core::Fix {
                explain: self.code.fix_hint.into(),
                patch: vec![],
            }),
        }
    }
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(f, "{}:{}:{}: ", self.file, self.line, self.col)?;
        } else {
            write!(f, "{}: ", self.file)?;
        }
        write!(f, "[{}] {}", self.code.code, self.message)
    }
}

impl std::error::Error for RuleError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPack {
    id: Spanned<String>,
    name: String,
    #[serde(default)]
    jurisdiction: Option<String>,
    version: String,
    #[serde(default)]
    values: BTreeMap<String, Spanned<RawValue>>,
    #[serde(default)]
    checks: Vec<Spanned<RawCheck>>,
    #[serde(default)]
    texts: BTreeMap<String, Spanned<RawText>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawText {
    value: String,
    description: String,
    source: String,
    status: RuleStatus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawValue {
    value: f64,
    unit: String,
    description: String,
    source: String,
    status: RuleStatus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheck {
    id: String,
    applies_to: Spanned<String>,
    expr: Spanned<String>,
    message: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('.').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// Dimensions of a pack's values and of one selector kind's properties.
pub struct PackNames<'a> {
    pub dims: &'a BTreeMap<String, Dim>,
    pub kind: Kind,
}

impl Names for PackNames<'_> {
    fn value_dim(&self, id: &str) -> Option<Dim> {
        self.dims.get(id).copied()
    }
    fn prop_dim(&self, name: &str) -> Option<Dim> {
        prop_dim(self.kind, name)
    }
}

/// A check that parsed and type checked.
pub struct Compiled {
    pub selector: Selector,
    pub expr: expr::Expr,
}

/// A problem found while compiling a check, with offsets into the selector or expression.
pub struct CheckProblem {
    pub code: &'static Code,
    pub in_selector: bool,
    pub at: usize,
    pub message: String,
}

pub fn value_dims(values: &BTreeMap<String, RuleValue>) -> Result<BTreeMap<String, Dim>, String> {
    let mut out = BTreeMap::new();
    for (id, v) in values {
        let (_, d) = expr::unit_factor(&v.unit)
            .ok_or_else(|| format!("rule value `{id}` has unknown unit `{}`", v.unit))?;
        out.insert(id.clone(), d);
    }
    Ok(out)
}

/// Value in base units (metres, square metres, degrees, plain numbers).
pub fn base_value(v: &RuleValue) -> f64 {
    expr::unit_factor(&v.unit).map_or(v.value, |(f, _)| v.value * f)
}

pub fn compile_check(
    check: &RuleCheck,
    dims: &BTreeMap<String, Dim>,
) -> Result<Compiled, CheckProblem> {
    let selector = Selector::parse(&check.applies_to).map_err(|message| CheckProblem {
        code: &RULE_CHECK,
        in_selector: true,
        at: 0,
        message,
    })?;
    let e = expr::parse(&check.expr).map_err(|x| CheckProblem {
        code: &RULE_EXPR,
        in_selector: false,
        at: x.at,
        message: x.message,
    })?;
    let names = PackNames {
        dims,
        kind: selector.kind,
    };
    match expr::typecheck(&e, &names) {
        Ok(Ty::Bool) => Ok(Compiled { selector, expr: e }),
        Ok(Ty::Num(_)) => Err(CheckProblem {
            code: &RULE_TYPE,
            in_selector: false,
            at: e.at,
            message: "a check must be a comparison or logical expression, not a number".into(),
        }),
        Err(x) => Err(CheckProblem {
            code: if x.kind == ErrKind::Type {
                &RULE_TYPE
            } else {
                &RULE_REFERENCE
            },
            in_selector: false,
            at: x.at,
            message: x.message,
        }),
    }
}

/// Check a pack built in code: ids, units, duplicates and every check expression.
pub fn validate_pack(pack: &RulePack) -> Vec<RuleError> {
    let file = pack.id.as_str();
    let mut errors = Vec::new();
    let mut push = |code, message| errors.push(RuleError::new(code, file, None, message));
    if !valid_id(&pack.id) {
        push(
            &RULE_ID,
            format!("pack id `{}` must match [a-z0-9_]+", pack.id),
        );
    }
    for (id, v) in &pack.values {
        if !valid_id(id) || *id != v.id {
            push(
                &RULE_ID,
                format!(
                    "rule value key `{id}` must be a lowercase dotted id equal to its id field"
                ),
            );
        }
        if !v.value.is_finite() {
            push(&RULE_VALUE, format!("rule value `{id}` must be finite"));
        }
        if expr::unit_factor(&v.unit).is_none() {
            push(
                &RULE_VALUE,
                format!("rule value `{id}` has unknown unit `{}`", v.unit),
            );
        }
        if v.source.trim().is_empty() {
            push(&RULE_VALUE, format!("rule value `{id}` needs a source"));
        }
    }
    let dims = value_dims(&pack.values).unwrap_or_else(|_| {
        pack.values
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    expr::unit_factor(&v.unit).map_or(Dim::NONE, |x| x.1),
                )
            })
            .collect()
    });
    let mut seen = BTreeSet::new();
    for c in &pack.checks {
        if !valid_id(&c.id) {
            push(
                &RULE_ID,
                format!("check id `{}` must be a lowercase dotted id", c.id),
            );
        }
        if !seen.insert(c.id.clone()) {
            push(
                &RULE_DUPLICATE,
                format!("check id `{}` is used twice", c.id),
            );
        }
        if let Err(p) = compile_check(c, &dims) {
            push(p.code, format!("check `{}`: {}", c.id, p.message));
        }
    }
    errors
}

/// Parse and validate a rule pack. `file` is only used in messages.
/// All semantic problems are reported together; a TOML syntax error stops at the first.
pub fn parse_pack(file: &str, src: &str) -> Result<RulePack, Vec<RuleError>> {
    let raw: RawPack = toml::from_str(src).map_err(|e| {
        let at = e.span().map_or(0, |s| s.start);
        vec![RuleError::new(
            &RULE_SYNTAX,
            file,
            Some((src, at)),
            e.message().to_string(),
        )]
    })?;
    let mut errors = Vec::new();
    let mut err = |code, at: usize, message: String| {
        errors.push(RuleError::new(code, file, Some((src, at)), message));
    };
    if !valid_id(raw.id.get_ref()) {
        err(
            &RULE_ID,
            raw.id.span().start,
            format!("pack id `{}` must match [a-z0-9_]+", raw.id.get_ref()),
        );
    }
    let mut values = BTreeMap::new();
    for (id, v) in &raw.values {
        let at = v.span().start;
        let rv = v.get_ref();
        if !valid_id(id) {
            err(
                &RULE_ID,
                at,
                format!("rule value id `{id}` must be lowercase [a-z0-9_] segments joined by dots"),
            );
        }
        if !rv.value.is_finite() {
            err(&RULE_VALUE, at, format!("rule value `{id}` must be finite"));
        }
        if expr::unit_factor(&rv.unit).is_none() {
            err(
                &RULE_VALUE,
                at,
                format!(
                    "rule value `{id}` has unknown unit `{}`; use m, cm, mm, m2, deg, %, ratio, count, kN/m2, kPa or MPa",
                    rv.unit
                ),
            );
        }
        if rv.source.trim().is_empty() {
            err(
                &RULE_VALUE,
                at,
                format!("rule value `{id}` needs a non-empty source"),
            );
        }
        values.insert(
            id.clone(),
            RuleValue {
                id: id.clone(),
                value: rv.value,
                unit: rv.unit.clone(),
                description: rv.description.clone(),
                source: rv.source.clone(),
                status: rv.status,
            },
        );
    }
    let dims: BTreeMap<String, Dim> = values
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                expr::unit_factor(&v.unit).map_or(Dim::NONE, |x| x.1),
            )
        })
        .collect();
    let mut texts = BTreeMap::new();
    for (id, t) in &raw.texts {
        let at = t.span().start;
        let rt = t.get_ref();
        if !valid_id(id) {
            err(
                &RULE_ID,
                at,
                format!("rule text id `{id}` must be lowercase [a-z0-9_] segments joined by dots"),
            );
        }
        if rt.value.trim().is_empty() || rt.source.trim().is_empty() {
            err(
                &RULE_VALUE,
                at,
                format!("rule text `{id}` needs a non-empty value and source"),
            );
        }
        texts.insert(
            id.clone(),
            RuleText {
                id: id.clone(),
                value: rt.value.clone(),
                description: rt.description.clone(),
                source: rt.source.clone(),
                status: rt.status,
            },
        );
    }
    let mut seen = BTreeSet::new();
    let mut checks = Vec::new();
    for c in &raw.checks {
        let at = c.span().start;
        let rc = c.get_ref();
        if !valid_id(&rc.id) {
            err(
                &RULE_ID,
                at,
                format!(
                    "check id `{}` must be lowercase [a-z0-9_] segments joined by dots",
                    rc.id
                ),
            );
        }
        if !seen.insert(rc.id.clone()) {
            err(
                &RULE_DUPLICATE,
                at,
                format!("check id `{}` is used twice", rc.id),
            );
        }
        let check = RuleCheck {
            id: rc.id.clone(),
            applies_to: rc.applies_to.get_ref().clone(),
            expr: rc.expr.get_ref().clone(),
            message: rc.message.clone(),
        };
        if let Err(p) = compile_check(&check, &dims) {
            // +1 skips the opening quote of a basic string; exact when it has no escapes.
            let base = if p.in_selector {
                rc.applies_to.span().start
            } else {
                rc.expr.span().start
            };
            err(
                p.code,
                base + 1 + p.at,
                format!("check `{}`: {}", rc.id, p.message),
            );
        }
        checks.push(check);
    }
    if errors.is_empty() {
        Ok(RulePack {
            id: raw.id.into_inner(),
            name: raw.name,
            jurisdiction: raw.jurisdiction,
            version: raw.version,
            values,
            checks,
            texts,
        })
    } else {
        Err(errors)
    }
}

/// Read and parse a rule pack file.
pub fn load_pack(path: &std::path::Path) -> Result<RulePack, Vec<RuleError>> {
    let file = path.display().to_string();
    let src = std::fs::read_to_string(path).map_err(|e| {
        vec![RuleError::new(
            &RULE_SYNTAX,
            &file,
            None,
            format!("cannot read rule pack: {e}"),
        )]
    })?;
    parse_pack(&file, &src)
}
