use std::str::FromStr;

use serde::Deserialize;

use crate::checks::{CheckResult, Measurements};
use crate::geometry::center_distances;
use crate::{Error, Result};

/// Parsed assertion from a check string, with one-based syntax error columns.
/// Distance assertions compare horizontal center separation in metres.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub struct Assert {
    node: String,
    predicate: Predicate,
}

#[derive(Debug, Clone)]
enum Predicate {
    Watertight,
    Inside(String),
    Compare {
        metric: Metric,
        op: Operator,
        target: f64,
        tolerance: f64,
    },
}

#[derive(Debug, Clone)]
enum Metric {
    Top,
    Size(usize),
    Distance(String),
    ClearWidth,
    ClearHeight,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Operator {
    Equal,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Operator {
    fn accepts(self, actual: f64, target: f64, tolerance: f64) -> bool {
        match self {
            Self::Equal => (actual - target).abs() <= tolerance,
            Self::Less => actual < target,
            Self::LessEqual => actual <= target,
            Self::Greater => actual > target,
            Self::GreaterEqual => actual >= target,
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    rest: &'a str,
}

impl<'a> Parser<'a> {
    fn error(&self, expected: &'static str) -> Error {
        let consumed = self.input.len() - self.rest.len();
        Error::Parse {
            column: self.input[..consumed].chars().count() + 1,
            expected,
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        if let Some(tail) = self.rest.strip_prefix(token) {
            self.rest = tail.trim_start();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &'static str) -> Result<()> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.error(token))
        }
    }

    fn identifier(&mut self) -> Result<&'a str> {
        let end = self
            .rest
            .find(|c: char| {
                !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '_' && c != '*' && c != '/'
            })
            .unwrap_or(self.rest.len());
        if end == 0 {
            return Err(self.error("a node id or glob"));
        }
        let (word, tail) = self.rest.split_at(end);
        self.rest = tail.trim_start();
        Ok(word)
    }

    fn number(&mut self, tolerance: bool) -> Result<f64> {
        // Stop before "+-" even when the author omitted surrounding spaces.
        let before_tol = self.rest.split_once("+-").map_or(self.rest, |(n, _)| n);
        let text = before_tol.split_whitespace().next().unwrap_or_default();
        let value = text
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| self.error("a finite number"))?;
        if tolerance && value < 0.0 {
            return Err(self.error("a nonnegative tolerance"));
        }
        self.rest = self.rest[text.len()..].trim_start();
        Ok(value)
    }

    fn operator(&mut self) -> Result<Operator> {
        for (token, op) in [
            ("==", Operator::Equal),
            ("<=", Operator::LessEqual),
            (">=", Operator::GreaterEqual),
            ("<", Operator::Less),
            (">", Operator::Greater),
        ] {
            if self.eat(token) {
                return Ok(op);
            }
        }
        Err(self.error("==, <, <=, > or >="))
    }

    fn comparison(&mut self, metric: Metric) -> Result<Predicate> {
        let op = self.operator()?;
        let target = self.number(false)?;
        let tolerance = if op == Operator::Equal && self.eat("+-") {
            self.number(true)?
        } else {
            0.0
        };
        Ok(Predicate::Compare {
            metric,
            op,
            target,
            tolerance,
        })
    }
}

impl TryFrom<String> for Assert {
    type Error = Error;

    fn try_from(input: String) -> Result<Self> {
        input.parse()
    }
}

impl FromStr for Assert {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self> {
        let mut parser = Parser {
            input,
            rest: input.trim_start(),
        };
        let unknown = parser.error("watertight, inside, distance, top, size_x, size_y, size_z, clear_width or clear_height");
        let function = parser
            .identifier()
            .map_err(|_| parser.error("a check function"))?;
        if !matches!(
            function,
            "watertight"
                | "inside"
                | "distance"
                | "top"
                | "size_x"
                | "size_y"
                | "size_z"
                | "clear_width"
                | "clear_height"
        ) {
            return Err(unknown);
        }
        parser.expect("(")?;
        let node = parser.identifier()?.to_owned();
        let predicate = match function {
            "watertight" => {
                parser.expect(")")?;
                Predicate::Watertight
            }
            "inside" => {
                parser.expect(",")?;
                let container = parser.identifier()?.to_owned();
                parser.expect(".footprint")?;
                parser.expect(")")?;
                Predicate::Inside(container)
            }
            _ => {
                let metric = match function {
                    "distance" => {
                        parser.expect(",")?;
                        Metric::Distance(parser.identifier()?.to_owned())
                    }
                    "top" => Metric::Top,
                    "size_x" => Metric::Size(0),
                    "size_y" => Metric::Size(1),
                    "size_z" => Metric::Size(2),
                    "clear_width" => Metric::ClearWidth,
                    "clear_height" => Metric::ClearHeight,
                    _ => return Err(unknown),
                };
                parser.expect(")")?;
                parser.comparison(metric)?
            }
        };
        if !parser.rest.is_empty() {
            return Err(parser.error("end of assertion"));
        }
        Ok(Self { node, predicate })
    }
}

impl Assert {
    pub(crate) fn check(&self, index: usize, measurements: &mut Measurements<'_>) -> CheckResult {
        let mut row = CheckResult::new("assert", index);
        if let Err(error) = self.evaluate(measurements, &mut row) {
            row.error(error, Some(&self.node));
        }
        row
    }

    fn evaluate(&self, measurements: &mut Measurements<'_>, row: &mut CheckResult) -> Result<()> {
        let node = measurements.get(&self.node)?;
        row.hosts.clone_from(&node.hosts);
        let opening_required = || {
            Error::Geometry(
                self.node.clone(),
                "choose a named opening for clearance".into(),
            )
        };
        match &self.predicate {
            Predicate::Watertight => {
                if !node.hosts.is_empty() {
                    return Err(Error::Geometry(
                        self.node.clone(),
                        format!(
                            "opening cuts {}. Apply watertight to the host solid.",
                            node.hosts.join(", ")
                        ),
                    ));
                }
                if let Some(problem) = node.first_defect {
                    row.fail(
                        "E-GEOM-010",
                        Some(&self.node),
                        format!("{problem}. Expected zero of each. Repair mesh edges and faces."),
                    );
                }
            }
            Predicate::Inside(container) => {
                let outer = measurements.get(container)?;
                for (i, axis) in ["X", "Y"].into_iter().enumerate() {
                    let low = outer.bounds_min[i] - node.bounds_min[i];
                    let high = node.bounds_max[i] - outer.bounds_max[i];
                    let excess = low.max(high);
                    if excess > 0.0 {
                        row.fail("E-ASSERT-001", Some(&self.node), format!(
                            "{axis} bounds [{}, {}] exceed {container} footprint [{}, {}] by {excess} m. Move or resize the node.",
                            node.bounds_min[i], node.bounds_max[i], outer.bounds_min[i], outer.bounds_max[i]
                        ));
                        break;
                    }
                }
            }
            Predicate::Compare {
                metric,
                op,
                target,
                tolerance,
            } => {
                let (label, actual) = match metric {
                    Metric::Top => ("top".to_owned(), node.top),
                    Metric::Size(axis) => (
                        ["size_x", "size_y", "size_z"][*axis].to_owned(),
                        node.size[*axis],
                    ),
                    Metric::ClearWidth => (
                        "clear_width".into(),
                        node.clear_width.ok_or_else(opening_required)?,
                    ),
                    Metric::ClearHeight => (
                        "clear_height".into(),
                        node.clear_height.ok_or_else(opening_required)?,
                    ),
                    Metric::Distance(other) => (
                        format!("XY distance to {other}"),
                        center_distances(&node, &measurements.get(other)?).0,
                    ),
                };
                row.actual = Some(actual);
                row.target = Some(*target);
                if *op == Operator::Equal {
                    row.tol = Some(*tolerance);
                }
                if !op.accepts(actual, *target, *tolerance) {
                    let tol = if *op == Operator::Equal {
                        format!(" +- {tolerance}")
                    } else {
                        String::new()
                    };
                    let host = if node.hosts.is_empty() {
                        String::new()
                    } else {
                        format!(" in {}", node.hosts.join(", "))
                    };
                    row.fail("E-ASSERT-001", Some(&self.node), format!(
                        "{label}{host} is {actual} m, expected {} {target}{tol} m, difference {} m. Adjust the placement or dimensions.",
                        op.symbol(), (actual - target).abs()
                    ));
                }
            }
        }
        Ok(())
    }
}
