//! Parse each file in its own TOML scope. Rebase token offsets into a virtual
//! document, so serde errors and semantic checks can share one source map.
use crate::{Location, ValidationError};
use std::{
    fs,
    path::{Path, PathBuf},
};
use toml::{
    Spanned,
    de::{DeTable, DeValue},
};
use vastu_core::{self as code, Code, Diagnostic};

#[derive(Default)]
pub(super) struct Document {
    pub text: String,
    files: Vec<(usize, String)>,
}

impl Document {
    pub fn load(file: &str, text: &str) -> Result<Self, ValidationError> {
        let mut doc = Self::default();
        let path = Path::new(file);
        let root = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        doc.read(
            path,
            text,
            &root.canonicalize().unwrap_or_else(|_| root.into()),
            &mut Vec::new(),
        )?;
        Ok(doc)
    }

    fn read(
        &mut self,
        path: &Path,
        text: &str,
        root: &Path,
        stack: &mut Vec<PathBuf>,
    ) -> Result<(), ValidationError> {
        // Forward slashes on every OS so diagnostics and outputs do not depend on the platform.
        let file = path
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let error = |at: usize, c: Code, msg: String| {
            ValidationError::Invalid(vec![c.diagnostic(&file, &text[..at], None, msg)])
        };
        let doc = DeTable::parse(text).map_err(|e| {
            error(
                e.span().map_or(0, |s| s.start),
                code::PARSE,
                e.message().into(),
            )
        })?;
        stack.push(path.canonicalize().unwrap_or_else(|_| path.into()));
        if let Some(value) = doc.get_ref().get("include")
            && let DeValue::Array(items) = value.get_ref()
        {
            for item in items {
                let Some(name) = item.get_ref().as_str() else {
                    continue;
                };
                let at = item.span().start;
                if Path::new(name).is_absolute() {
                    return Err(error(at, code::TYPE, "use a relative include path".into()));
                }
                let next = path.parent().unwrap_or(Path::new(".")).join(name);
                let canonical = next
                    .canonicalize()
                    .map_err(|e| error(at, code::IO, format!("include '{name}': {e}")))?;
                if !canonical.starts_with(root) {
                    return Err(error(
                        at,
                        code::TYPE,
                        format!("include '{name}' must stay inside the world directory"),
                    ));
                }
                if stack.contains(&canonical) || stack.len() >= 64 {
                    return Err(error(
                        at,
                        code::CHOICE,
                        format!(
                            "include cycle or excessive nesting at '{name}': remove this include"
                        ),
                    ));
                }
                let data = fs::read_to_string(&canonical)
                    .map_err(|e| error(at, code::IO, format!("include '{name}': {e}")))?;
                self.read(&next, &data, root, stack)?;
            }
        }
        stack.pop();
        self.files.push((self.text.len(), file));
        self.text.push_str(text);
        self.text.push('\n');
        Ok(())
    }

    fn source(&self, at: usize) -> (&str, &str) {
        let index = self.files.partition_point(|(start, _)| *start <= at) - 1;
        let (start, name) = &self.files[index];
        (name, &self.text[*start..at])
    }

    pub fn diagnostic(&self, c: Code, at: usize, node: Option<&str>, msg: String) -> Diagnostic {
        let (file, before) = self.source(at);
        c.diagnostic(file, before, node, msg)
    }

    pub fn location(&self, at: usize) -> Location {
        let (file, before) = self.source(at);
        Location {
            file: file.into(),
            line: before.matches('\n').count() + 1,
            col: before.rsplit('\n').next().unwrap_or("").chars().count() + 1,
        }
    }

    pub fn table(&self) -> Result<Spanned<DeTable<'_>>, ValidationError> {
        let mut out = DeTable::new();
        for (i, &(start, _)) in self.files.iter().enumerate() {
            let end = self.files.get(i + 1).map_or(self.text.len(), |f| f.0) - 1;
            let part = DeTable::parse(&self.text[start..end]).map_err(|e| {
                ValidationError::Invalid(vec![self.diagnostic(
                    code::PARSE,
                    start,
                    None,
                    e.to_string(),
                )])
            })?;
            self.merge(&mut out, rebase(part.into_inner(), start))?;
        }
        Ok(Spanned::new(0..self.text.len(), out))
    }

    fn merge<'a>(&self, dest: &mut DeTable<'a>, part: DeTable<'a>) -> Result<(), ValidationError> {
        for (key, value) in part {
            if let Some(previous) = dest.get_mut(key.get_ref().as_ref()) {
                match (previous.get_mut(), value.into_inner()) {
                    (DeValue::Table(a), DeValue::Table(b)) => self.merge(a, b)?,
                    (DeValue::Array(a), DeValue::Array(b)) => {
                        for item in b {
                            a.push(item);
                        }
                    }
                    _ => {
                        return Err(ValidationError::Invalid(vec![self.diagnostic(
                            code::DUPLICATE,
                            key.span().start,
                            None,
                            format!("field '{}' defined in multiple files", key.get_ref()),
                        )]));
                    }
                }
            } else {
                dest.insert(key, value);
            }
        }
        Ok(())
    }
}

fn rebase(table: DeTable<'_>, offset: usize) -> DeTable<'_> {
    if offset == 0 {
        return table;
    }
    table
        .into_iter()
        .map(|(k, v)| {
            let span = k.span();
            let key = Spanned::new(span.start + offset..span.end + offset, k.into_inner());
            (key, rebase_value(v, offset))
        })
        .collect()
}

fn rebase_value(item: Spanned<DeValue<'_>>, offset: usize) -> Spanned<DeValue<'_>> {
    let span = item.span();
    let value = match item.into_inner() {
        DeValue::Table(t) => DeValue::Table(rebase(t, offset)),
        DeValue::Array(items) => {
            DeValue::Array(items.into_iter().map(|v| rebase_value(v, offset)).collect())
        }
        v => v,
    };
    Spanned::new(span.start + offset..span.end + offset, value)
}
