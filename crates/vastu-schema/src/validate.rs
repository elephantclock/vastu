use super::*;
use crate::document::Document;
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
    template: bool,
    section: &'a str,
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
                        section: if key.is_empty() {
                            k.get_ref()
                        } else {
                            self.section
                        },
                        template: self.template || key == "structures",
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

    fn is_building(&self) -> bool {
        matches!(
            self.section,
            "level"
                | "wall_type"
                | "wall"
                | "door"
                | "window"
                | "room"
                | "roof"
                | "stair"
                | "shaft"
                | "slab"
                | "fixture"
                | "device"
                | "equipment"
                | "system"
                | "circuit"
                | "rules"
                | "sheet"
                | "site"
                | "structural"
                | "grid"
                | "column"
                | "beam"
                | "footing"
        )
    }

    fn problem(&self, ids: &BTreeMap<&str, &str>) -> Option<Code> {
        let k = self.key;
        // Project and revision values are checked in project.rs; revision ids are free text.
        if matches!(self.section, "project" | "revision") {
            return None;
        }
        if self.is_building() {
            return match (k, self.value.get_ref()) {
                ("id", String(id))
                    if id.is_empty() || (self.section != "sheet" && !id.bytes().all(valid_id)) =>
                {
                    Some(code::ID)
                }
                (_, Integer(_) | Float(_)) if !number(self.value).is_finite() => Some(code::FINITE),
                ("height" | "width" | "thickness" | "scale", Integer(_) | Float(_))
                    if number(self.value) <= 0. && self.section != "device" =>
                {
                    Some(code::RANGE)
                }
                ("outline", Array(p))
                    if p.len() < 3 && p.first().is_none_or(|v| v.get_ref().is_array()) =>
                {
                    Some(code::POINTS)
                }
                _ => None,
            };
        }
        if matches!(self.parent, "look" | "sun")
            && matches!(
                k,
                "azimuth"
                    | "elevation"
                    | "sun_azimuth"
                    | "sun_elevation"
                    | "exposure"
                    | "utc_offset_hours"
            )
        {
            return None;
        }
        let v = self.value.get_ref();
        let s = v.as_str().unwrap_or_default();
        let target = ids.get(s).copied();
        if self.parent == "bounds" {
            return (ids.get(k) != Some(&"structure")).then_some(code::STRUCTURE);
        }
        if self.parent == "params" {
            return (matches!(v, Integer(_) | Float(_)) && !number(self.value).is_finite())
                .then_some(code::FINITE);
        }
        Some(match (k, v) {
            ("id", String(_)) if s.is_empty() || !s.bytes().all(valid_id) => code::ID,
            ("units", _) if s != "m" => code::UNITS,
            ("path" | "along", String(_)) if target != Some("path") => code::PATH,

            ("children", String(_)) if !self.template && target != Some("structure") => {
                code::STRUCTURE
            }
            ("use", String(_))
                if target != Some("prefab")
                    && !(self.parent == "cap" && target == Some("structure")) =>
            {
                code::STRUCTURE
            }
            ("structure" | "structures", Table(t)) if !valid_path_choice(t) => code::CHOICE,
            ("cameras", String(_)) if target != Some("camera") => code::CAMERA,
            ("face", _) if !valid_face(s) => code::FACE,
            ("along" | "children", Array(a)) if a.is_empty() => code::REQUIRED,
            ("scatter", Table(t)) if t.contains_key("along") == t.contains_key("area") => {
                code::CHOICE
            }
            ("array", Table(t)) if !valid_array(t, self.parent == "openings") => code::CHOICE,
            ("polygon" | "outline" | "area", Array(a))
                if a.len() < 3 && a.first().is_none_or(|p| p.get_ref().is_array()) =>
            {
                code::POINTS
            }
            ("points" | "points3" | "profile" | "dome", Array(a)) if a.len() < 2 => code::POINTS,
            ("height" | "depth", Array(a)) if a.len() == 2 && number(&a[0]) > number(&a[1]) => {
                code::RANGE
            }
            ("depth", Array(a)) if a.len() == 2 && number(&a[0]) == number(&a[1]) => code::RANGE,
            (_, Integer(_) | Float(_)) => return self.numeric_problem(number(self.value)),
            _ => return None,
        })
    }

    fn numeric_problem(&self, n: f64) -> Option<Code> {
        if !n.is_finite() {
            return Some(code::FINITE);
        }
        let valid = match self.key {
            "tolerance" | "tol" if self.parent == "assert" => n >= 0.,
            "height" if self.parent == "pads" => true,
            "rise" | "run" | "merlon_width" | "thickness" | "chamfer" | "projection" | "size"
            | "size_xy" | "width" | "height" | "radius" | "max_radius" | "base_radius"
            | "top_radius" | "dome_height" | "half_width" | "resolution" | "wavelength"
            | "spacing" | "tol" | "tile_m" | "count" | "columns" | "octaves" | "triangles"
            | "memory_mb" | "share_mb" | "textures_mb" | "build_seconds" => n > 0.0,
            "depth" if self.parent != "openings" => n > 0.0,
            "gap" | "bank" | "falloff" | "amplitude" => n >= 0.0,
            "segments" => n >= 3.0,
            "sides" => (3.0..=65536.0).contains(&n),
            "fov" => n > 0.0 && n < 180.0,
            "sun_elevation" | "elevation" | "lat" => (-90.0..=90.0).contains(&n),
            "lon" => (-180.0..=180.0).contains(&n),
            "roughness" | "metallic" | "alpha_cutoff" | "max_diff" => (0.0..=1.0).contains(&n),
            _ => true,
        };
        (!valid).then_some(code::RANGE)
    }
}

fn valid_array(t: &DeTable<'_>, opening: bool) -> bool {
    if opening {
        t.contains_key("spacing")
            && !t.contains_key("angle")
            && !t.contains_key("direction")
            && t.get("frame")
                .is_none_or(|f| f.get_ref().as_str() == Some("local"))
    } else {
        t.contains_key("spacing") != t.contains_key("angle")
            && !(t.contains_key("angle") && t.contains_key("direction"))
    }
}

fn valid_path_choice(t: &DeTable<'_>) -> bool {
    let inline = match t.get("kind").and_then(|v| v.get_ref().as_str()) {
        Some("wall") => "points",
        Some("sweep") => "points3",
        _ => return true,
    };
    t.contains_key("path") != t.contains_key(inline)
}

fn number(v: &Spanned<DeValue<'_>>) -> f64 {
    f64::deserialize(toml::de::ValueDeserializer::from(v.clone())).unwrap_or(f64::NAN)
}

fn valid_id(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'
}

fn valid_face(s: &str) -> bool {
    let angle = s.strip_prefix("angle(").and_then(|a| a.strip_suffix(')'));
    let segment = s.strip_prefix("segment(").and_then(|a| a.strip_suffix(')'));
    matches!(s, "all" | "cardinal" | "north" | "south" | "east" | "west")
        || segment.is_some_and(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
        || angle.is_some_and(|a| a.parse::<f64>().is_ok_and(f64::is_finite))
}

/// Decode a world, resolving forward references and locating errors in `file`.
pub fn validate(file: &str, text: &str) -> Result<SceneModel, ValidationError> {
    let source = Document::load(file, text)?;
    let text = &source.text;
    let mut doc = source.table()?;
    prefab::normalize(doc.get_mut());
    let mut all = vec![];
    let root = Spanned::new(doc.span(), Table(doc.clone().into_inner()));
    let field = Field {
        parent: "",
        key: "",
        start: 0,
        node: None,
        template: false,
        section: "",
        value: &root,
    };
    field.walk(&mut all);
    all.sort_by_key(|f| f.value.span().start);
    // Read the format number first: a file from a newer Vastu may fail to decode below, and
    // "update Vastu" is the useful answer then.
    if let Some(value) = doc.get_ref().get("format") {
        let at = value.span().start;
        match i64::deserialize(toml::de::ValueDeserializer::from(value.clone())) {
            Ok(n) => {
                if let Some(message) = project::format_problem(n) {
                    return Err(ValidationError::Invalid(vec![source.diagnostic(
                        code::FORMAT,
                        at,
                        None,
                        message,
                    )]));
                }
            }
            Err(_) => {
                return Err(ValidationError::Invalid(vec![source.diagnostic(
                    code::FORMAT,
                    at,
                    None,
                    format!(
                        "format must be a whole number; this Vastu reads format {}",
                        project::FORMAT
                    ),
                )]));
            }
        }
    }
    let world_name_written = doc
        .get_ref()
        .get("world")
        .and_then(|w| w.get_ref().get("name"))
        .is_some();
    let mut scene = SceneModel::deserialize(toml::Deserializer::from(doc))
        .map_err(|e| decode_error(&source, &all, e))?;
    let mut errors = vec![];
    let mut ids = BTreeMap::new();
    let mut building_ids = std::collections::BTreeSet::new();
    for f in &all {
        if let ("id", Some(id)) = (f.key, f.value.get_ref().as_str())
            && !f.template
            && f.section != "revision"
        {
            let at = f.value.span().start;
            let duplicate = if f.is_building() {
                scene
                    .sources
                    .insert(format!("{}/{id}", f.parent), source.location(at));
                !matches!(f.parent, "nodes" | "segments") && !building_ids.insert((f.parent, id))
            } else {
                scene.sources.insert(id.into(), source.location(at));
                ids.insert(id, f.parent).is_some()
            };
            if duplicate {
                errors.push(source.diagnostic(
                    code::DUPLICATE,
                    at,
                    Some(id),
                    format!("duplicate ID '{id}'"),
                ));
            }
        } else if matches!(f.key, "world" | "look" | "terrain") && f.parent.is_empty() {
            scene.sources.insert(f.key.into(), source.location(f.start));
        }
    }
    // The virtual document preserves declaration order across includes.
    for (index, field) in all
        .iter()
        .filter(|f| f.parent == "assert" && matches!(f.key, "expr" | "expression"))
        .enumerate()
    {
        scene.sources.insert(
            format!("assert:{index}"),
            source.location(field.value.span().start),
        );
    }
    for (index, field) in all
        .iter()
        .filter(|f| {
            f.parent == "checks" && f.key == "assert" && f.value.get_ref().as_str().is_some()
        })
        .enumerate()
    {
        scene.sources.insert(
            format!("checks.assert:{index}"),
            source.location(field.value.span().start),
        );
    }
    let locate = |(section, key, index): (&str, &str, usize)| {
        all.iter()
            .filter(|f| f.section == section && f.key == key && f.parent == section)
            .nth(index)
            .or_else(|| all.iter().find(|f| f.key == section && f.parent.is_empty()))
            .map_or(0, |f| f.value.span().start)
    };
    for finding in project::check(&scene) {
        errors.push(source.diagnostic(finding.code, locate(finding.at), None, finding.message));
    }
    match scene.project.as_ref().and_then(|p| p.name.clone()) {
        Some(name) => {
            if world_name_written && scene.world.name != name {
                let at = all
                    .iter()
                    .find(|f| f.parent == "world" && f.key == "name")
                    .map_or(0, |f| f.value.span().start);
                scene.name_conflict = Some((
                    std::mem::replace(&mut scene.world.name, name),
                    source.location(at),
                ));
            } else {
                scene.world.name = name;
            }
        }
        None if !world_name_written => {
            let at = all
                .iter()
                .find(|f| f.key == "world" && f.parent.is_empty())
                .map_or(0, |f| f.value.span().start);
            errors.push(source.diagnostic(
                code::REQUIRED,
                at,
                None,
                "missing field `name`: set [project].name (or [world].name)".into(),
            ));
        }
        None => {}
    }
    for prefab in &scene.prefab {
        if let Err(e) = prefab.check() {
            let at = all
                .iter()
                .find(|f| f.node == Some(&prefab.id) && f.key == "structures")
                .map_or(0, |f| f.value.span().start);
            errors.push(source.diagnostic(code::TYPE, at, Some(&prefab.id), e.to_string()));
        }
    }
    let mut invalid_child = false;
    for f in &all {
        if let Some(c) = f.problem(&ids) {
            invalid_child |= !f.template && f.key == "children";
            let at = if f.parent == "bounds" {
                f.start
            } else {
                f.value.span().start
            };
            let msg = match f.key {
                _ if f.parent == "bounds" => format!("unknown structure '{}'", f.key),
                "structure" | "structures" => "choose either a path or inline points".into(),
                "scatter" => "choose either along or area".into(),
                "array" if f.parent == "openings" => {
                    "use spacing along the facade tangent for an opening array".into()
                }
                "array" => "choose either spacing (with optional direction) or angle".into(),
                _ => format!("{} for {} = {}", c.title, f.key, &text[f.value.span()]),
            };
            errors.push(source.diagnostic(c, at, f.node, msg));
        }
    }
    if !invalid_child && let Err(e) = group_parents(&scene.structure) {
        let at = all
            .iter()
            .find(|f| f.node == Some(&e.group) && f.key == "children")
            .map_or(0, |f| f.value.span().start);
        errors.push(source.diagnostic(code::STRUCTURE, at, Some(&e.group), e.to_string()));
    }
    if let Err(e) = solar_input(&scene) {
        let at = all
            .iter()
            .find(|f| f.key == "look" && f.parent.is_empty())
            .or_else(|| all.iter().find(|f| f.key == "look" && f.parent == "world"))
            .map_or(0, |f| f.value.span().start);
        errors.push(source.diagnostic(e.code(), at, Some("look"), e.to_string()));
    }
    if errors.is_empty()
        && let Err(e) = scene.building()
    {
        // Single tables such as [site] carry no id; their errors use the table name.
        let matches = |f: &&Field<'_>| {
            f.section == e.table && (f.node == Some(&e.id) || (f.node.is_none() && e.id == e.table))
        };
        // Grid axes are keyed by `name` rather than `id`.
        let named = |f: &&Field<'_>| {
            f.section == e.table && f.key == "name" && f.value.get_ref().as_str() == Some(&e.id)
        };
        let at = all
            .iter()
            .filter(matches)
            .find(|f| f.key == e.field)
            .or_else(|| all.iter().find(matches))
            .or_else(|| all.iter().find(named))
            .map_or(0, |f| f.value.span().start);
        let mut diagnostic = source.diagnostic(*e.code, at, Some(&e.id), e.message);
        if let Some(fix) = &mut diagnostic.fix {
            fix.explain = e.hint.into();
        }
        errors.push(diagnostic);
    }
    errors.sort_by_key(|d| d.source.as_ref().map(|s| (s.line, s.col)));
    if errors.is_empty() {
        Ok(scene)
    } else {
        Err(ValidationError::Invalid(errors))
    }
}

fn decode_error(source: &Document, all: &[Field<'_>], e: toml::de::Error) -> ValidationError {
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
    ValidationError::Invalid(vec![source.diagnostic(kind, at, node, msg)])
}
