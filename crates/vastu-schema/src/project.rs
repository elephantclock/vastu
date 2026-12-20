//! `[project]`, `[[revision]]` and the top-level `format` number.
use crate::{Revision, SceneModel};
use vastu_bim as bim;
use vastu_core::{self as code, Code};

/// The one file format this Vastu reads.
pub const FORMAT: i64 = 1;

/// Status spellings that mean issue for construction, which Vastu never produces.
const CONSTRUCTION: [&str; 4] = [
    "for-construction",
    "construction",
    "ifc",
    "issued-for-construction",
];

/// One finding: registry entry, which key to point at and the message.
pub(crate) struct Finding {
    pub code: Code,
    /// `(section, key, index)`: the nth key named `key` inside `section`.
    pub at: (&'static str, &'static str, usize),
    pub message: String,
}

/// Message for a `format` value this Vastu cannot read, or `None` when it is readable.
pub(crate) fn format_problem(n: i64) -> Option<String> {
    match n {
        n if n > FORMAT => Some(format!(
            "this file needs format {n}; this Vastu reads format {FORMAT}. Update Vastu."
        )),
        n if n < 1 => Some(format!(
            "format {n} is not valid; formats start at 1 and this Vastu reads format {FORMAT}"
        )),
        _ => None,
    }
}

/// `YYYY-MM-DD` naming a real calendar day.
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = &s[r];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (Some(y), Some(m), Some(d)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// All problems in the project block and the revision list, in a fixed order.
pub(crate) fn check(scene: &SceneModel) -> Vec<Finding> {
    let mut out = vec![];
    if let Some(p) = &scene.project {
        if let Some(status) = &p.status
            && bim::ProjectStatus::parse(status).is_none()
        {
            out.push(if CONSTRUCTION.contains(&status.as_str()) {
                Finding {
                    code: code::PROJECT_CONSTRUCTION,
                    at: ("project", "status", 0),
                    message: format!(
                        "status '{status}' is not available: issue for construction needs a licensed engineer's review and stamp, which is outside Vastu. Use preliminary, for-review or for-permit"
                    ),
                }
            } else {
                Finding {
                    code: code::PROJECT_STATUS,
                    at: ("project", "status", 0),
                    message: format!(
                        "status '{status}' is not valid; use preliminary, for-review or for-permit"
                    ),
                }
            });
        }
        if let Some(date) = &p.date
            && !valid_date(date)
        {
            out.push(bad_date("project", 0, "project date", date));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for (i, r) in scene.revision.iter().enumerate() {
        if r.id.trim().is_empty() {
            out.push(Finding {
                code: code::PROJECT_REVISION_DUP,
                at: ("revision", "id", i),
                message: "revision id must not be empty".into(),
            });
        } else if !seen.insert(r.id.as_str()) {
            out.push(Finding {
                code: code::PROJECT_REVISION_DUP,
                at: ("revision", "id", i),
                message: format!("duplicate revision id '{}'", r.id),
            });
        }
        if !valid_date(&r.date) {
            out.push(bad_date(
                "revision",
                i,
                &format!("date of revision '{}'", r.id),
                &r.date,
            ));
        }
    }
    if let Some(p) = &scene.project
        && let Some(rev) = &p.revision
        && (rev.trim().is_empty() || (!scene.revision.is_empty() && !seen.contains(rev.as_str())))
    {
        let listed: Vec<_> = scene.revision.iter().map(|r| r.id.as_str()).collect();
        out.push(Finding {
            code: code::PROJECT_REVISION_UNKNOWN,
            at: ("project", "revision", 0),
            message: if rev.trim().is_empty() {
                "project revision must not be empty".into()
            } else {
                format!(
                    "project revision '{rev}' is not in the [[revision]] list ({})",
                    listed.join(", ")
                )
            },
        });
    }
    out
}

fn bad_date(section: &'static str, index: usize, what: &str, value: &str) -> Finding {
    Finding {
        code: code::PROJECT_DATE,
        at: (section, "date", index),
        message: format!("{what} '{value}' is not a YYYY-MM-DD date"),
    }
}

impl SceneModel {
    /// Revision, status and date for drawings and exports. The date defaults to the date of the
    /// current revision when that revision is listed. Call only on a validated model.
    pub fn project_info(&self) -> bim::Project {
        let p = self.project.as_ref();
        let revision = p.and_then(|p| p.revision.clone());
        let listed = |id: &str| self.revision.iter().find(|r| r.id == id);
        let date = p.and_then(|p| p.date.clone()).or_else(|| {
            let id = revision
                .as_deref()
                .or(self.revision.last().map(|r| &*r.id))?;
            listed(id).map(|r| r.date.clone())
        });
        bim::Project {
            revision: revision.or_else(|| self.revision.last().map(|r| r.id.clone())),
            status: p
                .and_then(|p| p.status.as_deref())
                .and_then(bim::ProjectStatus::parse)
                .unwrap_or_default(),
            date,
            revisions: self
                .revision
                .iter()
                .map(|Revision { id, date, note }| bim::Revision {
                    id: id.clone(),
                    date: date.clone(),
                    note: note.clone().unwrap_or_default(),
                })
                .collect(),
        }
    }
}

impl SceneModel {
    /// Non-fatal findings of a valid model, in source order: currently a `[world].name` that
    /// `[project].name` replaced.
    pub fn warnings(&self) -> Vec<code::Diagnostic> {
        let Some((written, at)) = &self.name_conflict else {
            return vec![];
        };
        let mut d = code::PROJECT_NAME.diagnostic(
            &at.file,
            "",
            None,
            format!(
                "[world].name '{written}' differs from [project].name '{}'; '{}' is used",
                self.world.name, self.world.name
            ),
        );
        d.source = Some(code::SourceLoc {
            file: at.file.clone(),
            line: at.line,
            col: at.col,
        });
        vec![d]
    }
}

#[cfg(test)]
mod tests {
    use super::valid_date;

    #[test]
    fn dates() {
        for ok in ["2026-12-20", "2024-02-29", "2000-02-29"] {
            assert!(valid_date(ok), "{ok}");
        }
        for bad in [
            "2026-13-01",
            "2026-02-29",
            "1900-02-29",
            "2026-1-01",
            "20/12/2026",
            "2026-12-2x",
            "",
            "+026-12-20",
        ] {
            assert!(!valid_date(bad), "{bad}");
        }
    }
}
