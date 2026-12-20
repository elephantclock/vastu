//! Keep symbolic values until planning. Validate the same tagged structure
//! type for both literal structures and evaluated prefab bodies.
use super::{Prefab, PrefabUse, SceneModel, Structure};
use schemars::{Schema, generate::SchemaSettings};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use toml::{
    Spanned,
    de::{DeTable, DeValue},
};

/// Invalid template, arguments or arithmetic in a prefab.
#[derive(Debug, thiserror::Error)]
pub enum PrefabError {
    /// Parameters must be declared once and supplied exactly once.
    #[error("invalid prefab parameters: {0}")]
    Parameters(String),
    /// A numeric field did not produce a finite number.
    #[error("invalid expression '{0}': {1}")]
    Expression(String, String),
    /// The expanded body does not match a structure kind.
    #[error("invalid prefab structure: {0}")]
    Structure(String),
}

// Normalize {id, use, s=...} to the tagged representation. Arguments are
// checked against the declaration, never accepted as arbitrary extra fields.
pub(super) fn normalize(table: &mut DeTable<'_>) {
    let Some(DeValue::Array(items)) = table.get_mut("structure").map(Spanned::get_mut) else {
        return;
    };
    for item in items.iter_mut() {
        let DeValue::Table(t) = item.get_mut() else {
            continue;
        };
        let Some(span) = t.get("use").map(Spanned::span) else {
            continue;
        };
        if t.contains_key("kind") {
            continue;
        }
        t.insert(
            Spanned::new(span.clone(), "kind".into()),
            Spanned::new(span.clone(), DeValue::String("use".into())),
        );
        if t.contains_key("params") {
            continue;
        }
        let mut args = DeTable::new();
        for (key, value) in std::mem::take(t) {
            match key.get_ref().as_ref() {
                "kind" | "id" | "use" | "position" | "rotation" | "material" => {
                    t.insert(key, value)
                }
                _ => args.insert(key, value),
            };
        }
        t.insert(
            Spanned::new(span.clone(), "params".into()),
            Spanned::new(span, DeValue::Table(args)),
        );
    }
}

impl Prefab {
    pub(super) fn check(&self) -> Result<(), PrefabError> {
        let mut names = BTreeSet::new();
        for name in &self.params {
            if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || !names.insert(name)
            {
                return Err(PrefabError::Parameters(format!(
                    "use unique identifiers, found '{name}'"
                )));
            }
        }
        if self.structures.is_empty() {
            return Err(PrefabError::Structure(
                "provide at least one structure".into(),
            ));
        }
        let mut structures = Vec::new();
        for (i, item) in self.structures.iter().enumerate() {
            let mut v = json!(item);
            v.as_object_mut()
                .ok_or_else(|| PrefabError::Structure("expected a table".into()))?
                .entry("id")
                .or_insert(json!(format!("template_{i}")));
            replace_numbers(&mut v, "", &|_| Ok(1.0))?;
            structures.push(decode(v)?);
        }
        let mut ids = BTreeSet::new();
        for part in &structures {
            if !ids.insert(part.id()) {
                return Err(PrefabError::Structure(format!(
                    "duplicate child ID '{}'",
                    part.id()
                )));
            }
        }
        super::group_parents(&structures).map_err(|e| PrefabError::Structure(e.to_string()))?;
        Ok(())
    }

    /// Evaluate numeric expressions, compose placements and namespace children.
    /// A single child takes the instance ID. Multiple children use id_suffix.
    pub fn expand(&self, instance: &PrefabUse) -> Result<Vec<Structure>, PrefabError> {
        if self.params.len() != instance.params.len()
            || self.params.iter().any(|p| !instance.params.contains_key(p))
        {
            return Err(PrefabError::Parameters(format!(
                "'{}' expects {:?}",
                self.id, self.params
            )));
        }
        let name = |i: usize, id: Option<&str>| {
            if self.structures.len() == 1 {
                instance.id.clone()
            } else {
                let suffix = i.to_string();
                format!("{}_{}", instance.id, id.unwrap_or(&suffix))
            }
        };
        let names: BTreeMap<_, _> = self
            .structures
            .iter()
            .enumerate()
            .filter_map(|(i, body)| {
                let id = body.get("id")?.as_str()?;
                Some((id, name(i, Some(id))))
            })
            .collect();
        let grouped: BTreeSet<_> = self
            .structures
            .iter()
            .filter_map(|body| body.get("children")?.as_array())
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        self.structures
            .iter()
            .enumerate()
            .map(|(i, body)| {
                let mut v = json!(body);
                replace_numbers(&mut v, "", &|s| Parser::evaluate(s, &instance.params))?;
                let original = v["id"].as_str();
                let inherit = !original.is_some_and(|id| grouped.contains(id));
                let id = name(i, original);
                v["id"] = json!(id);
                if let Some(children) = v.get_mut("children").and_then(Value::as_array_mut) {
                    for child in children {
                        let local = child.as_str().unwrap_or_default();
                        let child_id = names.get(local).ok_or_else(|| {
                            PrefabError::Structure(format!("unknown group child '{local}'"))
                        })?;
                        *child = json!(child_id);
                    }
                }
                if let Some(material) = &instance.material {
                    v["material"] = json!(material);
                }
                if inherit && (instance.position.is_some() || instance.rotation.is_some()) {
                    let [dx, dy, dz] = instance.position.unwrap_or_default();
                    let rotation = instance.rotation.unwrap_or_default();
                    let (s, c) = vastu_math::sin_cos(rotation.to_radians());
                    let pos = &v["position"];
                    let [x, y, z] = [0, 1, 2].map(|k| pos[k].as_f64().unwrap_or_default());
                    v["position"] = json!([dx + c * x - s * y, dy + s * x + c * y, dz + z]);
                    v["rotation"] = json!(rotation + v["rotation"].as_f64().unwrap_or_default());
                }
                decode(v)
            })
            .collect()
    }
}

fn decode(value: Value) -> Result<Structure, PrefabError> {
    match serde_json::from_value(value).map_err(|e| PrefabError::Structure(e.to_string()))? {
        Structure::Use(_) => Err(PrefabError::Structure(
            "use concrete kinds inside prefabs".into(),
        )),
        s => Ok(s),
    }
}

fn replace_numbers(
    value: &mut Value,
    key: &str,
    eval: &impl Fn(&str) -> Result<f64, PrefabError>,
) -> Result<(), PrefabError> {
    match value {
        Value::Array(a) => {
            for v in a {
                replace_numbers(v, key, eval)?;
            }
        }
        Value::Object(t) => {
            for (k, v) in t {
                if matches!(k.as_str(), "profile" | "dome") && v.is_string() {
                    continue;
                }
                replace_numbers(v, k, eval)?;
            }
        }
        Value::String(expr)
            if !matches!(
                key,
                "id" | "kind"
                    | "material"
                    | "path"
                    | "use"
                    | "finial"
                    | "face"
                    | "faces"
                    | "around"
                    | "above"
                    | "font"
                    | "text_file"
                    | "children"
                    | "mirror"
                    | "frame"
                    | "mirror_frame"
            ) =>
        {
            let n = eval(expr)?;
            *value = if matches!(key, "count" | "segments" | "columns" | "sides")
                && n.fract() == 0.
                && (0.0..=u32::MAX as f64).contains(&n)
            {
                json!(n as u32)
            } else {
                json!(n)
            };
        }
        _ => {}
    }
    Ok(())
}

struct Parser<'a> {
    rest: &'a str,
    vars: &'a BTreeMap<String, f64>,
}

impl<'a> Parser<'a> {
    fn evaluate(expr: &'a str, vars: &'a BTreeMap<String, f64>) -> Result<f64, PrefabError> {
        let mut parser = Self { rest: expr, vars };
        parser
            .expr(0, 0)
            .and_then(|v| {
                if parser.rest.trim().is_empty() {
                    Ok(v)
                } else {
                    Err("unexpected trailing input".into())
                }
            })
            .map_err(|why| PrefabError::Expression(expr.into(), why))
    }

    fn take(&mut self, c: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(tail) = self.rest.strip_prefix(c) {
            self.rest = tail;
            true
        } else {
            false
        }
    }

    fn expr(&mut self, min: u8, depth: usize) -> Result<f64, String> {
        if depth > 64 {
            return Err("reduce nesting".into());
        }
        let mut left = if self.take('(') {
            let n = self.expr(0, depth + 1)?;
            if !self.take(')') {
                return Err("missing ')'".into());
            }
            n
        } else if self.take('-') {
            -self.expr(3, depth + 1)?
        } else if self.take('+') {
            self.expr(3, depth + 1)?
        } else {
            self.atom()?
        };
        while left.is_finite() {
            self.rest = self.rest.trim_start();
            let op = self.rest.as_bytes().first().copied();
            let precedence = match op {
                Some(b'+' | b'-') => 1,
                Some(b'*' | b'/') => 2,
                _ => return Ok(left),
            };
            if precedence < min {
                return Ok(left);
            }
            self.rest = &self.rest[1..];
            let right = self.expr(precedence + 1, depth + 1)?;
            left = match op {
                Some(b'+') => left + right,
                Some(b'-') => left - right,
                Some(b'*') => left * right,
                _ if right == 0.0 => return Err("division by zero".into()),
                _ => left / right,
            };
        }
        Err("non-finite result".into())
    }

    fn atom(&mut self) -> Result<f64, String> {
        let text = self.rest;
        if text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            self.rest = text.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
            let name = &text[..text.len() - self.rest.len()];
            return self
                .vars
                .get(name)
                .copied()
                .ok_or_else(|| format!("unknown parameter '{name}'"));
        }
        self.rest = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        if let Some(rest) = self.rest.strip_prefix(['e', 'E']) {
            self.rest = rest
                .strip_prefix(['+', '-'])
                .unwrap_or(rest)
                .trim_start_matches(|c: char| c.is_ascii_digit());
        }
        text[..text.len() - self.rest.len()]
            .parse()
            .map_err(|_| "expected a number or parameter".into())
    }
}

pub(super) fn world_schema() -> Schema {
    let mut schema = schemars::schema_for!(SceneModel);
    let defs = &mut schema.ensure_object()["$defs"];
    let variants = &mut defs["Structure"]["oneOf"];
    let mut settings = SchemaSettings::draft2020_12();
    settings.inline_subschemas = true;
    let body = settings
        .into_generator()
        .into_root_schema_for::<Structure>();
    let mut templates = body.as_value()["oneOf"].clone();
    for choices in [variants, &mut templates] {
        if let Some(list) = choices.as_array_mut() {
            for choice in list {
                let kind = choice["properties"]["kind"]["const"].as_str();
                if matches!(kind, Some("sweep" | "wall")) {
                    let inline = if kind == Some("wall") {
                        "points"
                    } else {
                        "points3"
                    };
                    choice["oneOf"] = json!([{"required":["path"]},{"required":[inline]}]);
                } else if kind == Some("group") {
                    let properties = choice["properties"]
                        .as_object_mut()
                        .expect("group properties");
                    for field in [
                        "array",
                        "mirror",
                        "mirror_frame",
                        "openings",
                        "bands",
                        "panels",
                    ] {
                        properties.remove(field);
                    }
                    properties["children"]["minItems"] = json!(1);
                    properties["children"]["uniqueItems"] = json!(true);
                } else if kind == Some("use") {
                    choice["required"] = json!(["id", "use"]);
                    choice["additionalProperties"] = json!({"type":"number"});
                }
            }
        }
    }
    if let Some(list) = templates.as_array_mut() {
        list.retain(|v| v["properties"]["kind"]["const"] != "use");
        for body in list {
            if let Some(array) = body.pointer_mut("/properties/array/anyOf/0") {
                constrain_array(array, false);
            } else if let Some(array) = body
                .pointer_mut("/properties/array")
                .filter(|a| a.get("properties").is_some())
            {
                constrain_array(array, false);
            }
            if let Some(array) =
                body.pointer_mut("/properties/openings/items/properties/array/anyOf/0")
            {
                constrain_array(array, true);
            } else if let Some(array) = body
                .pointer_mut("/properties/openings/items/properties/array")
                .filter(|a| a.get("properties").is_some())
            {
                constrain_array(array, true);
            }
            if let Some(required) = body["required"].as_array_mut() {
                required.retain(|key| key != "id");
            }
            allow_expressions(body);
        }
    }
    defs["Prefab"]["properties"]["structures"]["items"] = json!({"oneOf":templates});
    apply_look_schema(&mut defs["Look"]);
    let mut opening_array = defs["Array"].clone();
    constrain_array(&mut defs["Array"], false);
    constrain_array(&mut opening_array, true);
    defs["Opening"]["properties"]["array"]["anyOf"][0] = opening_array;
    schema
}

fn constrain_array(array: &mut Value, opening: bool) {
    if opening {
        array["required"] = json!(["count", "spacing"]);
        let props = array["properties"]
            .as_object_mut()
            .expect("array properties");
        props.remove("angle");
        props.remove("direction");
        props.insert("frame".into(), json!({"const":"local", "default":"local"}));
    } else {
        array["properties"]["frame"]["default"] = json!("world");
        array["oneOf"] = json!([
            {"required":["spacing"], "not":{"required":["angle"]}},
            {"required":["angle"], "not":{"anyOf":[{"required":["spacing"]},{"required":["direction"]}]}}
        ]);
    }
}

fn apply_look_schema(look: &mut Value) {
    let paired = ["sun_azimuth", "azimuth", "sun_elevation", "elevation"];
    for (alias, canonical) in [("azimuth", "sun_azimuth"), ("elevation", "sun_elevation")] {
        look["properties"][alias] = look["properties"][canonical].clone();
    }
    let forbid = |keys: &[&str]| json!({"not":{"anyOf":keys.iter().map(|key| json!({"required":[key]})).collect::<Vec<_>>()}});
    let mut preset_only = paired.to_vec();
    preset_only.extend(["sun", "date", "time"]);
    let mut sun_only = paired.to_vec();
    sun_only.extend(["preset", "date", "time"]);
    let mut date_only = paired.to_vec();
    date_only.push("sun");
    look["oneOf"] = json!([
        forbid(&preset_only),
        {"required":["sun"], "allOf":[forbid(&sun_only)]},
        {"allOf":[
            forbid(&["preset", "sun", "date", "time"]),
            {"oneOf":[{"required":["sun_azimuth"]},{"required":["azimuth"]}]},
            {"oneOf":[{"required":["sun_elevation"]},{"required":["elevation"]}]}
        ]},
        {"required":["date","time"], "allOf":[forbid(&date_only)]}
    ]);
}

fn allow_expressions(v: &mut Value) {
    match v {
        Value::Object(obj) => {
            for item in obj.values_mut() {
                allow_expressions(item);
            }
            if let Some(t) = obj.get_mut("type") {
                match t {
                    Value::String(s) if s == "number" || s == "integer" => {
                        *t = json!([s, "string"])
                    }
                    Value::Array(a) if a.iter().any(|i| i == "number" || i == "integer") => {
                        a.push(json!("string"))
                    }
                    _ => {}
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                allow_expressions(item);
            }
        }
        _ => {}
    }
}
