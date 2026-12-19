//! ISO 10303-21 (STEP physical file) primitives: entity instances, REAL and STRING
//! encoding, and IFC GlobalIds. Written from the public ISO 10303-21 and IFC4 texts.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt::{self, Write as _};

/// An entity instance name (`#n`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Ref(pub u32);

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A STEP REAL: always has a decimal point, never an exponent, rounded to 1e-9.
/// `None` for NaN or infinity, which STEP cannot represent.
pub(crate) fn real(v: f64) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    let mut s = format!("{v:.9}");
    while s.ends_with('0') {
        s.pop();
    }
    if s == "-0." {
        s = "0.".into();
    }
    Some(s)
}

/// A STEP STRING literal with quotes. Apostrophes and backslashes are doubled; characters
/// outside printable ASCII use the `\X2\` (UCS-2) or `\X4\` (UCS-4) control directives.
pub(crate) fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ if (c as u32) <= 0xFFFF => {
                let _ = write!(out, "\\X2\\{:04X}\\X0\\", c as u32);
            }
            _ => {
                let _ = write!(out, "\\X4\\{:08X}\\X0\\", c as u32);
            }
        }
    }
    out.push('\'');
    out
}

/// Optional string: `$` when absent.
pub(crate) fn opt_string(text: Option<&str>) -> String {
    text.map_or_else(|| "$".into(), string)
}

/// A list of references: `(#1,#2)`.
pub(crate) fn list(refs: &[Ref]) -> String {
    let items: Vec<String> = refs.iter().map(Ref::to_string).collect();
    format!("({})", items.join(","))
}

const GUID_CHARS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// A 22-character IFC GlobalId (the IFC base-64 compression of 128 bits) derived from a
/// BLAKE3 hash of `key`. The first character carries 2 bits, so it is always `0`–`3`.
pub(crate) fn guid(key: &str) -> String {
    let hex = vastu_core::content_hash(key.as_bytes());
    let bits = u128::from_str_radix(&hex[..32], 16).expect("hash is hexadecimal");
    let mut out = String::with_capacity(22);
    out.push(GUID_CHARS[(bits >> 126) as usize & 3] as char);
    for i in 0..21 {
        out.push(GUID_CHARS[(bits >> (120 - 6 * i)) as usize & 63] as char);
    }
    out
}

/// Accumulates the DATA section. Non-finite numbers are recorded and reported by the
/// caller per element, so geometry code can format values without threading errors.
pub(crate) struct Step {
    data: String,
    next: u32,
    nonfinite: Cell<bool>,
    guids: BTreeSet<String>,
    prefix: String,
}

impl Step {
    pub(crate) fn new(prefix: &str) -> Self {
        Self {
            data: String::new(),
            next: 1,
            nonfinite: Cell::new(false),
            guids: BTreeSet::new(),
            prefix: prefix.into(),
        }
    }

    /// Adds `#n=ENTITY(args);` and returns `#n`.
    pub(crate) fn add(&mut self, entity: &str, args: &str) -> Ref {
        let id = Ref(self.next);
        self.next += 1;
        let _ = writeln!(self.data, "{id}={entity}({args});");
        id
    }

    /// Formats a REAL, remembering non-finite input.
    pub(crate) fn r(&self, v: f64) -> String {
        real(v).unwrap_or_else(|| {
            self.nonfinite.set(true);
            "0.".into()
        })
    }

    /// Returns and clears the non-finite flag.
    pub(crate) fn take_nonfinite(&self) -> bool {
        self.nonfinite.replace(false)
    }

    /// Quoted GlobalId for `key`; `None` if the key was already used (duplicate model id).
    pub(crate) fn guid(&mut self, key: &str) -> Option<String> {
        let g = guid(&format!("{}/{key}", self.prefix));
        self.guids.insert(g.clone()).then(|| format!("'{g}'"))
    }

    pub(crate) fn finish(self) -> String {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_always_have_a_point() {
        assert_eq!(real(1.0).unwrap(), "1.");
        assert_eq!(real(0.0).unwrap(), "0.");
        assert_eq!(real(-0.0).unwrap(), "0.");
        assert_eq!(real(-1e-12).unwrap(), "0.");
        assert_eq!(real(0.25).unwrap(), "0.25");
        assert_eq!(real(1e-5).unwrap(), "0.00001");
        assert_eq!(real(0.1 + 0.2).unwrap(), "0.3");
        assert_eq!(real(-3.6).unwrap(), "-3.6");
        assert_eq!(real(1e12).unwrap(), "1000000000000.");
        assert!(real(f64::NAN).is_none());
        assert!(real(f64::INFINITY).is_none());
    }

    #[test]
    fn strings_escape_quotes_backslashes_and_unicode() {
        assert_eq!(string("Maid's room"), "'Maid''s room'");
        assert_eq!(string(r"a\b"), r"'a\\b'");
        assert_eq!(string("é"), r"'\X2\00E9\X0\'");
        assert_eq!(string("😀"), r"'\X4\0001F600\X0\'");
        assert_eq!(opt_string(None), "$");
    }

    #[test]
    fn guids_are_22_ifc_base64_chars() {
        let g = guid("wall:north");
        assert_eq!(g.len(), 22);
        assert!(matches!(g.as_bytes()[0], b'0'..=b'3'));
        assert!(g.bytes().all(|c| GUID_CHARS.contains(&c)));
        assert_eq!(g, guid("wall:north"));
        assert_ne!(g, guid("wall:south"));
    }
}
