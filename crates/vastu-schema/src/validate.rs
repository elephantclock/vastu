use super::*;
use toml::{
    Spanned,
    de::{DeTable, DeValue, DeValue::*},
};
use vastu_core::{self as code, Code, Diagnostic};

/// A decode error or all semantic findings in source order.
#[derive(Debug, thiserror::Error)]
pub enum ValidationError {
    /// The document cannot be used for construction.
    #[error("invalid world: {}", .0.first().map_or("unknown error", |d| &d.message))]
    Invalid(Vec<Diagnostic>),
}

#[derive(Clone, Copy)]
struct Field<'a> {
    parent: &'a str,
    key: &'a str,
    start: usize,
    node: Option<&'a str>,
    value: &'a Spanned<DeValue<'a>>,
}

impl<'a> Field<'a> {
    // Preserve key and value spans through nested arrays and inline tables.
    fn walk(mut self, out: &mut Vec<Self>) {
        // A bounds map key is an arbitrary structure ID, never a schema field.
        let key = if self.parent == "bounds" {
            "bound"
        } else {
            self.key
        };
        if self.parent == "bounds" {
            self.node = Some(self.key);
        }
        let v = self.value.get_ref();
        if let Some(id) = v.get("id").and_then(|v| v.get_ref().as_str()) {
            self.node = Some(id);
        }
        out.push(self);
        match v {
            Array(items) => {
                for value in items.iter() {
                    Self { value, ..self }.walk(out);
                }
            }
            Table(t) => {
                for (k, value) in t {
                    let child = Self {
                        parent: key,
                        key: k.get_ref(),
                        start: k.span().start,
                        value,
                        node: self.node,
                    };
                    child.walk(out);
                }
            }
            _ => {}
        }
    }

    fn problem(&self, ids: &BTreeMap<&str, &str>) -> Option<Code> {
        let k = self.key;
        let v = self.value.get_ref();
        let s = v.as_str().unwrap_or_default();
        let target = ids.get(s).copied();
        if self.parent == "bounds" {
            return (ids.get(k) != Some(&"structure")).then_some(code::STRUCTURE);
        }
        Some(match (k, v) {
            ("id", String(_)) if s.is_empty() || !s.bytes().all(valid_id) => code::ID,
            ("units", _) if s != "m" => code::UNITS,
            ("path" | "along", String(_)) if target != Some("path") => code::PATH,
            ("children" | "use", String(_)) if target != Some("structure") => code::STRUCTURE,
            ("cameras", String(_)) if target != Some("camera") => code::CAMERA,
            ("face", _) if !valid_face(s) => code::FACE,
            ("look", Table(t)) if !valid_light(t) => code::CHOICE,
            ("along" | "children", Array(a)) if a.is_empty() => code::REQUIRED,
            ("scatter", Table(t)) if t.contains_key("along") == t.contains_key("area") => {
                code::CHOICE
            }
            ("array", Table(t)) if t.contains_key("spacing") == t.contains_key("angle") => {
                code::CHOICE
            }
            ("polygon" | "outline" | "area", Array(a))
                if a.len() < 3 && a.first().is_none_or(|p| p.get_ref().is_array()) =>
            {
                code::POINTS
            }
            ("points" | "profile" | "dome", Array(a)) if a.len() < 2 => code::POINTS,
            ("height" | "depth", Array(a)) if number(&a[0]) > number(&a[1]) => code::RANGE,
            ("depth", Array(a)) if number(&a[0]) == number(&a[1]) => code::RANGE,
            (_, Integer(_) | Float(_)) => return self.numeric_problem(number(self.value)),
            _ => return None,
        })
    }

    fn numeric_problem(&self, n: f64) -> Option<Code> {
        if !n.is_finite() {
            return Some(code::FINITE);
        }
        let valid = match self.key {
            "size" | "size_xy" | "width" | "height" | "radius" | "max_radius" | "base_radius"
            | "top_radius" | "dome_height" | "half_width" | "resolution" | "wavelength"
            | "spacing" | "tol" | "tile_m" | "count" | "columns" | "octaves" | "triangles"
            | "memory_mb" | "share_mb" | "textures_mb" | "build_seconds" => n > 0.0,
            "depth" if self.parent != "openings" => n > 0.0,
            "bank" | "falloff" | "amplitude" => n >= 0.0,
            "segments" => n >= 3.0,
            "fov" => n > 0.0 && n < 180.0,
            "sun_elevation" | "elevation" | "lat" => (-90.0..=90.0).contains(&n),
            "lon" => (-180.0..=180.0).contains(&n),
            "roughness" | "metallic" | "alpha_cutoff" | "max_diff" => (0.0..=1.0).contains(&n),
            _ => true,
        };
        (!valid).then_some(code::RANGE)
    }
}

fn valid_light(t: &DeTable<'_>) -> bool {
    let az = t.contains_key("sun_azimuth") || t.contains_key("azimuth");
    let el = t.contains_key("sun_elevation") || t.contains_key("elevation");
    az == el
        && [az, t.contains_key("sun"), t.contains_key("preset")]
            .into_iter()
            .filter(|&v| v)
            .count()
            <= 1
}

fn number(v: &Spanned<DeValue<'_>>) -> f64 {
    f64::deserialize(toml::de::ValueDeserializer::from(v.clone())).unwrap_or(f64::NAN)
}

fn valid_id(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
}

fn valid_face(s: &str) -> bool {
    let angle = s.strip_prefix("angle(").and_then(|a| a.strip_suffix(')'));
    matches!(s, "all" | "cardinal" | "north" | "south" | "east" | "west")
        || angle.is_some_and(|a| a.parse::<f64>().is_ok_and(f64::is_finite))
}

/// Decode a world, resolving forward references and locating errors in `file`.
pub fn validate(file: &str, text: &str) -> Result<SceneModel, ValidationError> {
    let before = |at| &text[..at];
    let doc = DeTable::parse(text).map_err(|e| {
        let prefix = before(e.span().map_or(0, |s| s.start));
        let d = code::PARSE.diagnostic(file, prefix, None, e.message().into());
        ValidationError::Invalid(vec![d])
    })?;
    let mut all = vec![];
    let root = Spanned::new(doc.span(), Table(doc.clone().into_inner()));
    let field = Field {
        parent: "",
        key: "",
        start: 0,
        node: None,
        value: &root,
    };
    field.walk(&mut all);
    all.sort_by_key(|f| f.value.span().start);
    let scene = SceneModel::deserialize(toml::Deserializer::from(doc))
        .map_err(|e| decode_error(file, text, &all, e))?;
    let mut errors = vec![];
    let mut ids = BTreeMap::new();
    for f in &all {
        if let ("id", Some(id)) = (f.key, f.value.get_ref().as_str())
            && ids.insert(id, f.parent).is_some()
        {
            let at = before(f.value.span().start);
            errors.push(code::DUPLICATE.diagnostic(
                file,
                at,
                Some(id),
                format!("duplicate ID '{id}'"),
            ));
        }
    }
    for f in all {
        if let Some(c) = f.problem(&ids) {
            let at = if f.parent == "bounds" {
                f.start
            } else {
                f.value.span().start
            };
            let msg = match f.key {
                _ if f.parent == "bounds" => format!("unknown structure '{}'", f.key),
                "scatter" => "choose either along or area".into(),
                "array" => "choose either spacing or angle".into(),
                "look" => "choose a preset, sun, or both sun angles".into(),
                _ => format!("{} for {} = {}", c.title, f.key, &text[f.value.span()]),
            };
            errors.push(c.diagnostic(file, before(at), f.node, msg));
        }
    }
    errors.sort_by_key(|d| d.source.as_ref().map(|s| (s.line, s.col)));
    if errors.is_empty() {
        Ok(scene)
    } else {
        Err(ValidationError::Invalid(errors))
    }
}

fn decode_error(file: &str, text: &str, all: &[Field<'_>], e: toml::de::Error) -> ValidationError {
    let mut at = e.span().map_or(0, |s| s.start);
    let mut msg = e.message().to_owned();
    let mut kind = code::TYPE;
    if msg.starts_with("unknown field") {
        kind = code::FIELD;
        let mut names = e.message().split('`').skip(1).step_by(2);
        let bad = names.next().unwrap_or_default();
        // Tagged enums may report only the table header.
        if let Some(f) = all.iter().find(|f| f.key == bad && f.start >= at) {
            at = f.start;
        }
        if let Some(best) = names.min_by_key(|s| strsim::levenshtein(bad, s)) {
            msg = format!("unknown field `{bad}`, did you mean `{best}`?");
        }
    } else if msg.starts_with("missing field") {
        kind = code::REQUIRED;
    }
    let node = all
        .iter()
        .filter(|f| f.start == at || f.value.span().start == at)
        .find_map(|f| f.node);
    ValidationError::Invalid(vec![kind.diagnostic(file, &text[..at], node, msg)])
}
