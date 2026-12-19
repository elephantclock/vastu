//! A small, safe expression language for rule checks.
//!
//! Grammar (lowest to highest precedence): `or`, `and`, `not`, comparison
//! (`< <= > >= == !=`, not chainable), `+ -`, `* /`, unary minus, primary.
//! A primary is a number with an optional unit (`2.4m`, `700mm`, `7m2`, `7m²`,
//! `45deg`, `10%`), `$rule.value.id`, a property name, a call to `min`, `max` or `abs`,
//! or a parenthesised expression. There is no assignment, loop or host access.
//! Values carry a dimension (length and angle exponents) and mixing dimensions is a
//! type error found when the pack loads.

use std::collections::BTreeMap;
use std::fmt;

/// Dimension exponents. Lengths are metres, angles degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dim {
    pub len: i8,
    pub ang: i8,
}

impl Dim {
    pub const NONE: Dim = Dim { len: 0, ang: 0 };
    pub const LEN: Dim = Dim { len: 1, ang: 0 };
    pub const AREA: Dim = Dim { len: 2, ang: 0 };
    pub const ANGLE: Dim = Dim { len: 0, ang: 1 };

    fn mul(self, o: Dim) -> Dim {
        Dim {
            len: self.len + o.len,
            ang: self.ang + o.ang,
        }
    }

    fn div(self, o: Dim) -> Dim {
        Dim {
            len: self.len - o.len,
            ang: self.ang - o.ang,
        }
    }

    /// Unit suffix for messages.
    pub fn suffix(self) -> String {
        match (self.len, self.ang) {
            (0, 0) => String::new(),
            (1, 0) => " m".into(),
            (2, 0) => " m²".into(),
            (0, 1) => " deg".into(),
            (l, a) => format!(" m^{l} deg^{a}"),
        }
    }
}

/// Convert a unit name used by rule values or literals to a factor into base units.
pub fn unit_factor(unit: &str) -> Option<(f64, Dim)> {
    Some(match unit {
        "" | "ratio" | "count" | "-" => (1.0, Dim::NONE),
        "%" => (0.01, Dim::NONE),
        "m" => (1.0, Dim::LEN),
        "cm" => (0.01, Dim::LEN),
        "mm" => (0.001, Dim::LEN),
        "m2" | "m²" => (1.0, Dim::AREA),
        "cm2" | "cm²" => (1e-4, Dim::AREA),
        "mm2" | "mm²" => (1e-6, Dim::AREA),
        "deg" => (1.0, Dim::ANGLE),
        // Structural intensities and stresses are plain numbers in these units.
        "kN/m2" | "kN/m²" | "kPa" | "MPa" => (1.0, Dim::NONE),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrKind {
    Parse,
    Unknown,
    Type,
}

/// A problem in an expression at a byte offset.
#[derive(Clone, Debug)]
pub struct ExprError {
    pub at: usize,
    pub kind: ErrKind,
    pub message: String,
}

fn err<T>(at: usize, kind: ErrKind, message: impl Into<String>) -> Result<T, ExprError> {
    Err(ExprError {
        at,
        kind,
        message: message.into(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub enum Node {
    Num(f64, Dim),
    /// `$id` reference to a rule value.
    Value(String),
    /// Element property.
    Prop(String),
    Call(String, Vec<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub node: Node,
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64, Dim),
    Ident(String),
    Value(String),
    Op(&'static str),
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, ExprError> {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(|x| x.1.is_ascii_digit()))
        {
            let start = i;
            while i < chars.len() && (chars[i].1.is_ascii_digit() || chars[i].1 == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().map(|x| x.1).collect();
            let Ok(mut value) = text.parse::<f64>() else {
                return err(at, ErrKind::Parse, format!("invalid number `{text}`"));
            };
            let mut dim = Dim::NONE;
            let ustart = i;
            while i < chars.len()
                && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '²' || chars[i].1 == '%')
            {
                i += 1;
            }
            if i > ustart {
                let unit: String = chars[ustart..i].iter().map(|x| x.1).collect();
                match unit_factor(&unit) {
                    Some((f, d)) if !unit.is_empty() => {
                        value *= f;
                        dim = d;
                    }
                    _ => {
                        return err(
                            chars[ustart].0,
                            ErrKind::Parse,
                            format!("unknown unit `{unit}`; use m, cm, mm, m2, deg or %"),
                        );
                    }
                }
            }
            out.push((Tok::Num(value, dim), at));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '_') {
                i += 1;
            }
            out.push((
                Tok::Ident(chars[start..i].iter().map(|x| x.1).collect()),
                at,
            ));
        } else if c == '$' {
            i += 1;
            let start = i;
            while i < chars.len()
                && (chars[i].1.is_ascii_lowercase()
                    || chars[i].1.is_ascii_digit()
                    || chars[i].1 == '_'
                    || chars[i].1 == '.')
            {
                i += 1;
            }
            if i == start {
                return err(
                    at,
                    ErrKind::Parse,
                    "`$` must be followed by a rule value id",
                );
            }
            out.push((
                Tok::Value(chars[start..i].iter().map(|x| x.1).collect()),
                at,
            ));
        } else {
            let next = chars.get(i + 1).map(|x| x.1);
            let (op, len): (&'static str, usize) = match (c, next) {
                ('<', Some('=')) => ("<=", 2),
                ('>', Some('=')) => (">=", 2),
                ('=', Some('=')) => ("==", 2),
                ('!', Some('=')) => ("!=", 2),
                ('<', _) => ("<", 1),
                ('>', _) => (">", 1),
                ('+', _) => ("+", 1),
                ('-', _) => ("-", 1),
                ('*', _) => ("*", 1),
                ('/', _) => ("/", 1),
                ('(', _) => ("(", 1),
                (')', _) => (")", 1),
                (',', _) => (",", 1),
                ('−', _) => ("-", 1),
                ('×', _) => ("*", 1),
                ('÷', _) => ("/", 1),
                _ => return err(at, ErrKind::Parse, format!("unexpected character `{c}`")),
            };
            out.push((Tok::Op(op), at));
            i += len;
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    end: usize,
}

impl Parser {
    fn at(&self) -> usize {
        self.toks.get(self.pos).map_or(self.end, |t| t.1)
    }

    fn peek_op(&self) -> Option<&'static str> {
        match self.toks.get(self.pos) {
            Some((Tok::Op(o), _)) => Some(o),
            _ => None,
        }
    }

    fn peek_word(&self, w: &str) -> bool {
        matches!(self.toks.get(self.pos), Some((Tok::Ident(i), _)) if i == w)
    }

    fn or(&mut self) -> Result<Expr, ExprError> {
        let mut l = self.and()?;
        while self.peek_word("or") {
            let at = self.at();
            self.pos += 1;
            let r = self.and()?;
            l = Expr {
                node: Node::Bin(BinOp::Or, Box::new(l), Box::new(r)),
                at,
            };
        }
        Ok(l)
    }

    fn and(&mut self) -> Result<Expr, ExprError> {
        let mut l = self.not()?;
        while self.peek_word("and") {
            let at = self.at();
            self.pos += 1;
            let r = self.not()?;
            l = Expr {
                node: Node::Bin(BinOp::And, Box::new(l), Box::new(r)),
                at,
            };
        }
        Ok(l)
    }

    fn not(&mut self) -> Result<Expr, ExprError> {
        if self.peek_word("not") {
            let at = self.at();
            self.pos += 1;
            let e = self.not()?;
            return Ok(Expr {
                node: Node::Not(Box::new(e)),
                at,
            });
        }
        self.cmp()
    }

    fn cmp(&mut self) -> Result<Expr, ExprError> {
        let l = self.sum()?;
        let op = match self.peek_op() {
            Some("<") => BinOp::Lt,
            Some("<=") => BinOp::Le,
            Some(">") => BinOp::Gt,
            Some(">=") => BinOp::Ge,
            Some("==") => BinOp::Eq,
            Some("!=") => BinOp::Ne,
            _ => return Ok(l),
        };
        let at = self.at();
        self.pos += 1;
        let r = self.sum()?;
        if matches!(self.peek_op(), Some("<" | "<=" | ">" | ">=" | "==" | "!=")) {
            return err(
                self.at(),
                ErrKind::Parse,
                "comparisons cannot be chained; use `and`",
            );
        }
        Ok(Expr {
            node: Node::Bin(op, Box::new(l), Box::new(r)),
            at,
        })
    }

    fn sum(&mut self) -> Result<Expr, ExprError> {
        let mut l = self.product()?;
        while let Some(o @ ("+" | "-")) = self.peek_op() {
            let at = self.at();
            self.pos += 1;
            let r = self.product()?;
            let op = if o == "+" { BinOp::Add } else { BinOp::Sub };
            l = Expr {
                node: Node::Bin(op, Box::new(l), Box::new(r)),
                at,
            };
        }
        Ok(l)
    }

    fn product(&mut self) -> Result<Expr, ExprError> {
        let mut l = self.unary()?;
        while let Some(o @ ("*" | "/")) = self.peek_op() {
            let at = self.at();
            self.pos += 1;
            let r = self.unary()?;
            let op = if o == "*" { BinOp::Mul } else { BinOp::Div };
            l = Expr {
                node: Node::Bin(op, Box::new(l), Box::new(r)),
                at,
            };
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr, ExprError> {
        if self.peek_op() == Some("-") {
            let at = self.at();
            self.pos += 1;
            let e = self.unary()?;
            return Ok(Expr {
                node: Node::Neg(Box::new(e)),
                at,
            });
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, ExprError> {
        let at = self.at();
        let Some((tok, _)) = self.toks.get(self.pos).cloned() else {
            return err(at, ErrKind::Parse, "expression ends early");
        };
        self.pos += 1;
        match tok {
            Tok::Num(v, d) => Ok(Expr {
                node: Node::Num(v, d),
                at,
            }),
            Tok::Value(id) => Ok(Expr {
                node: Node::Value(id),
                at,
            }),
            Tok::Ident(name) if matches!(name.as_str(), "and" | "or" | "not") => {
                err(at, ErrKind::Parse, format!("`{name}` is not allowed here"))
            }
            Tok::Ident(name) => {
                if self.peek_op() == Some("(") {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if self.peek_op() != Some(")") {
                        loop {
                            args.push(self.or()?);
                            if self.peek_op() == Some(",") {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if self.peek_op() != Some(")") {
                        return err(self.at(), ErrKind::Parse, "expected `)` after arguments");
                    }
                    self.pos += 1;
                    Ok(Expr {
                        node: Node::Call(name, args),
                        at,
                    })
                } else {
                    Ok(Expr {
                        node: Node::Prop(name),
                        at,
                    })
                }
            }
            Tok::Op("(") => {
                let e = self.or()?;
                if self.peek_op() != Some(")") {
                    return err(self.at(), ErrKind::Parse, "expected `)`");
                }
                self.pos += 1;
                Ok(e)
            }
            Tok::Op(o) => err(at, ErrKind::Parse, format!("unexpected `{o}`")),
        }
    }
}

/// Parse an expression. Errors carry byte offsets into `src`.
pub fn parse(src: &str) -> Result<Expr, ExprError> {
    let toks = lex(src)?;
    let mut p = Parser {
        toks,
        pos: 0,
        end: src.len(),
    };
    let e = p.or()?;
    if p.pos < p.toks.len() {
        return err(p.at(), ErrKind::Parse, "unexpected trailing input");
    }
    Ok(e)
}

/// Static type of an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Num(Dim),
    Bool,
}

/// Name lookups for type checking.
pub trait Names {
    fn value_dim(&self, id: &str) -> Option<Dim>;
    fn prop_dim(&self, name: &str) -> Option<Dim>;
}

pub fn typecheck(e: &Expr, names: &dyn Names) -> Result<Ty, ExprError> {
    let num = |x: &Expr| -> Result<Dim, ExprError> {
        match typecheck(x, names)? {
            Ty::Num(d) => Ok(d),
            Ty::Bool => err(
                x.at,
                ErrKind::Type,
                "expected a number, found a true/false value",
            ),
        }
    };
    let boolean = |x: &Expr| -> Result<(), ExprError> {
        match typecheck(x, names)? {
            Ty::Bool => Ok(()),
            Ty::Num(_) => err(
                x.at,
                ErrKind::Type,
                "expected a true/false value, found a number",
            ),
        }
    };
    Ok(match &e.node {
        Node::Num(_, d) => Ty::Num(*d),
        Node::Value(id) => match names.value_dim(id) {
            Some(d) => Ty::Num(d),
            None => {
                return err(
                    e.at,
                    ErrKind::Unknown,
                    format!("unknown rule value `${id}`"),
                );
            }
        },
        Node::Prop(n) => match names.prop_dim(n) {
            Some(d) => Ty::Num(d),
            None => {
                return err(
                    e.at,
                    ErrKind::Unknown,
                    format!("unknown property `{n}` for this selector"),
                );
            }
        },
        Node::Call(name, args) => {
            if !matches!(name.as_str(), "min" | "max" | "abs") {
                return err(e.at, ErrKind::Unknown, format!("unknown function `{name}`"));
            }
            let want_one = name == "abs";
            if args.is_empty() || (want_one && args.len() != 1) {
                return err(
                    e.at,
                    ErrKind::Type,
                    format!("wrong number of arguments to `{name}`"),
                );
            }
            let d0 = num(&args[0])?;
            for a in &args[1..] {
                if num(a)? != d0 {
                    return err(a.at, ErrKind::Type, "arguments have different units");
                }
            }
            Ty::Num(d0)
        }
        Node::Neg(x) => Ty::Num(num(x)?),
        Node::Not(x) => {
            boolean(x)?;
            Ty::Bool
        }
        Node::Bin(op, l, r) => match op {
            BinOp::And | BinOp::Or => {
                boolean(l)?;
                boolean(r)?;
                Ty::Bool
            }
            BinOp::Add | BinOp::Sub => {
                let (a, b) = (num(l)?, num(r)?);
                if a != b {
                    return err(
                        e.at,
                        ErrKind::Type,
                        "cannot add or subtract values with different units",
                    );
                }
                Ty::Num(a)
            }
            BinOp::Mul => Ty::Num(num(l)?.mul(num(r)?)),
            BinOp::Div => Ty::Num(num(l)?.div(num(r)?)),
            _ => {
                let (a, b) = (num(l)?, num(r)?);
                if a != b {
                    return err(
                        e.at,
                        ErrKind::Type,
                        "cannot compare values with different units",
                    );
                }
                Ty::Bool
            }
        },
    })
}

/// The comparison that decided a boolean result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evidence {
    pub measured: f64,
    pub limit: f64,
    pub dim: Dim,
}

#[derive(Clone, Copy, Debug)]
pub enum Val {
    Num { v: f64, dim: Dim, dynamic: bool },
    Bool { b: bool, ev: Option<Evidence> },
}

/// Why an expression could not be evaluated for one element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    MissingProperty(String),
    MissingValue(String),
    DivideByZero,
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingProperty(p) => write!(f, "property `{p}` is not defined for this element"),
            Self::MissingValue(v) => write!(f, "rule value `${v}` is not defined"),
            Self::DivideByZero => write!(f, "division by zero"),
        }
    }
}

/// Resolved values and properties for one evaluation.
pub struct Env<'a> {
    pub values: &'a BTreeMap<String, f64>,
    pub props: &'a BTreeMap<&'static str, f64>,
    /// Dimensions of rule values (for the dynamic flag only; types were checked earlier).
    pub value_dims: &'a BTreeMap<String, Dim>,
    pub prop_dims: &'a dyn Fn(&str) -> Option<Dim>,
}

const EPS: f64 = 1e-9;

pub fn eval(e: &Expr, env: &Env) -> Result<Val, EvalError> {
    let num = |x: &Expr| -> Result<(f64, Dim, bool), EvalError> {
        match eval(x, env)? {
            Val::Num { v, dim, dynamic } => Ok((v, dim, dynamic)),
            Val::Bool { .. } => Ok((f64::NAN, Dim::NONE, false)),
        }
    };
    Ok(match &e.node {
        Node::Num(v, d) => Val::Num {
            v: *v,
            dim: *d,
            dynamic: false,
        },
        Node::Value(id) => Val::Num {
            v: *env
                .values
                .get(id)
                .ok_or_else(|| EvalError::MissingValue(id.clone()))?,
            dim: env.value_dims.get(id).copied().unwrap_or(Dim::NONE),
            dynamic: false,
        },
        Node::Prop(name) => Val::Num {
            v: *env
                .props
                .get(name.as_str())
                .ok_or_else(|| EvalError::MissingProperty(name.clone()))?,
            dim: (env.prop_dims)(name).unwrap_or(Dim::NONE),
            dynamic: true,
        },
        Node::Call(name, args) => {
            let mut acc: Option<(f64, Dim, bool)> = None;
            for a in args {
                let (v, d, dy) = num(a)?;
                acc = Some(match acc {
                    None => (if name == "abs" { v.abs() } else { v }, d, dy),
                    Some((c, _, cdy)) => (
                        if name == "min" { c.min(v) } else { c.max(v) },
                        d,
                        cdy || dy,
                    ),
                });
            }
            let (v, dim, dynamic) = acc.unwrap_or((0.0, Dim::NONE, false));
            Val::Num { v, dim, dynamic }
        }
        Node::Neg(x) => {
            let (v, dim, dynamic) = num(x)?;
            Val::Num {
                v: -v,
                dim,
                dynamic,
            }
        }
        Node::Not(x) => match eval(x, env)? {
            Val::Bool { b, ev } => Val::Bool { b: !b, ev },
            n => n,
        },
        Node::Bin(op, l, r) => match op {
            BinOp::And | BinOp::Or => {
                let (Val::Bool { b: lb, ev: le }, Val::Bool { b: rb, ev: re }) =
                    (eval(l, env)?, eval(r, env)?)
                else {
                    unreachable!("typechecked");
                };
                if *op == BinOp::And {
                    // The first failing side explains a failure.
                    let ev = if !lb {
                        le
                    } else if !rb {
                        re
                    } else {
                        le
                    };
                    Val::Bool { b: lb && rb, ev }
                } else {
                    let ev = if lb {
                        le
                    } else if rb {
                        re
                    } else {
                        le
                    };
                    Val::Bool { b: lb || rb, ev }
                }
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                let ((a, da, xa), (b, db, xb)) = (num(l)?, num(r)?);
                let (v, dim) = match op {
                    BinOp::Add => (a + b, da),
                    BinOp::Sub => (a - b, da),
                    BinOp::Mul => (a * b, da.mul(db)),
                    _ => {
                        if b.abs() < f64::MIN_POSITIVE {
                            return Err(EvalError::DivideByZero);
                        }
                        (a / b, da.div(db))
                    }
                };
                Val::Num {
                    v,
                    dim,
                    dynamic: xa || xb,
                }
            }
            _ => {
                let ((a, dim, xa), (b, _, xb)) = (num(l)?, num(r)?);
                let b_out = match op {
                    BinOp::Lt => a < b - EPS,
                    BinOp::Le => a <= b + EPS,
                    BinOp::Gt => a > b + EPS,
                    BinOp::Ge => a >= b - EPS,
                    BinOp::Eq => (a - b).abs() <= EPS,
                    _ => (a - b).abs() > EPS,
                };
                // The measured side is the one that depends on the element.
                let (measured, limit) = if !xa && xb { (b, a) } else { (a, b) };
                Val::Bool {
                    b: b_out,
                    ev: Some(Evidence {
                        measured,
                        limit,
                        dim,
                    }),
                }
            }
        },
    })
}

/// Names of rule values referenced by an expression.
pub fn value_refs(e: &Expr, out: &mut Vec<String>) {
    match &e.node {
        Node::Value(id) => out.push(id.clone()),
        Node::Call(_, args) => args.iter().for_each(|a| value_refs(a, out)),
        Node::Neg(x) | Node::Not(x) => value_refs(x, out),
        Node::Bin(_, l, r) => {
            value_refs(l, out);
            value_refs(r, out);
        }
        Node::Num(..) | Node::Prop(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct N;
    impl Names for N {
        fn value_dim(&self, id: &str) -> Option<Dim> {
            (id == "lim.m").then_some(Dim::LEN)
        }
        fn prop_dim(&self, name: &str) -> Option<Dim> {
            match name {
                "w" | "h" => Some(Dim::LEN),
                "a" => Some(Dim::AREA),
                "n" => Some(Dim::NONE),
                _ => None,
            }
        }
    }

    fn run(src: &str, w: f64) -> Result<Val, EvalError> {
        let e = parse(src).unwrap();
        typecheck(&e, &N).unwrap();
        let values = BTreeMap::from([("lim.m".to_string(), 0.9)]);
        let dims = BTreeMap::from([("lim.m".to_string(), Dim::LEN)]);
        let props = BTreeMap::from([("w", w), ("h", 2.0), ("a", 7.5), ("n", 3.0)]);
        let pd = |n: &str| N.prop_dim(n);
        eval(
            &e,
            &Env {
                values: &values,
                props: &props,
                value_dims: &dims,
                prop_dims: &pd,
            },
        )
    }

    fn truth(src: &str, w: f64) -> bool {
        match run(src, w).unwrap() {
            Val::Bool { b, .. } => b,
            Val::Num { .. } => panic!("not boolean"),
        }
    }

    #[test]
    fn arithmetic_units_and_precedence() {
        assert!(truth("2 + 3 * 4 == 14", 0.0));
        assert!(truth("(2 + 3) * 4 == 20", 0.0));
        assert!(truth("700mm == 0.7m", 0.0));
        assert!(truth("w * h == a - 7.5m2 + w * h", 1.0));
        assert!(truth("10% == 0.1", 0.0));
        assert!(truth("7m² <= a", 0.0));
        assert!(truth("2 * 0.18m + 0.285m <= 0.7m", 0.0));
        assert!(truth("-w < 0m", 1.0));
        assert!(truth("12 / 4 / 3 == 1", 0.0));
        assert!(truth("10 - 4 - 3 == 3", 0.0));
        assert!(truth("2 × 3 − 1 == 5", 0.0));
    }

    #[test]
    fn logic_and_functions() {
        assert!(truth("min(w, 2m) <= 1m", 1.0));
        assert!(truth("max(w, 2m) == 2m", 1.0));
        assert!(truth("abs(-w) == w", 1.5));
        assert!(truth("w >= $lim.m and h >= 2m", 1.0));
        assert!(!truth("w >= $lim.m and h >= 2m", 0.5));
        assert!(truth("w >= $lim.m or h >= 2m", 0.5));
        assert!(truth("not w >= $lim.m", 0.5));
        assert!(truth("not (w < 1m) or n == 3", 0.5));
    }

    #[test]
    fn evidence_names_the_deciding_comparison() {
        let Val::Bool { b, ev } = run("h >= 2m and w >= $lim.m", 0.5).unwrap() else {
            panic!()
        };
        assert!(!b);
        let ev = ev.unwrap();
        assert_eq!((ev.measured, ev.limit), (0.5, 0.9));
        let Val::Bool { ev, .. } = run("$lim.m <= w", 0.5).unwrap() else {
            panic!()
        };
        assert_eq!(ev.unwrap().measured, 0.5);
    }

    #[test]
    fn tolerance_absorbs_float_noise() {
        assert!(truth("3.8m / 20 <= 0.19m", 0.0));
    }

    #[test]
    fn parse_errors_have_offsets() {
        let e = parse("w >= ").unwrap_err();
        assert_eq!(e.kind, ErrKind::Parse);
        assert_eq!(e.at, 5);
        assert_eq!(parse("w >= 1m ) ").unwrap_err().at, 8);
        assert!(parse("1 < w < 3").unwrap_err().message.contains("chained"));
        assert!(
            parse("5furlong < w")
                .unwrap_err()
                .message
                .contains("unknown unit")
        );
        assert!(parse("w # 1").is_err());
        assert!(parse("$ < 1").is_err());
        assert!(parse("min(w, 1m").is_err());
        assert!(parse("and").is_err());
        assert!(parse("w and").is_err());
    }

    #[test]
    fn type_errors() {
        let ty = |s: &str| typecheck(&parse(s).unwrap(), &N);
        assert_eq!(ty("w < 1m").unwrap(), Ty::Bool);
        assert_eq!(ty("w * h").unwrap(), Ty::Num(Dim::AREA));
        assert_eq!(ty("a / w").unwrap(), Ty::Num(Dim::LEN));
        assert_eq!(ty("a / (w * h) < 1").unwrap(), Ty::Bool);
        assert_eq!(ty("w < a").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("w + a < 1m").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("w and h").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("not w").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("(w < 1m) + 1 < 2").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("nope < 1m").unwrap_err().kind, ErrKind::Unknown);
        assert_eq!(ty("$no.such < 1m").unwrap_err().kind, ErrKind::Unknown);
        assert_eq!(ty("sqrt(w) < 1m").unwrap_err().kind, ErrKind::Unknown);
        assert_eq!(ty("min(w, a) < 1m").unwrap_err().kind, ErrKind::Type);
        assert_eq!(ty("abs(w, h) < 1m").unwrap_err().kind, ErrKind::Type);
    }

    #[test]
    fn runtime_failures_are_values_not_panics() {
        assert_eq!(
            run("w / (h - 2m) < 1", 1.0).err(),
            Some(EvalError::DivideByZero)
        );
        let e = parse("w < 1m").unwrap();
        let (values, dims) = (BTreeMap::new(), BTreeMap::new());
        let props = BTreeMap::new();
        let pd = |_: &str| Some(Dim::LEN);
        let r = eval(
            &e,
            &Env {
                values: &values,
                props: &props,
                value_dims: &dims,
                prop_dims: &pd,
            },
        );
        assert_eq!(r.err(), Some(EvalError::MissingProperty("w".into())));
    }
}
