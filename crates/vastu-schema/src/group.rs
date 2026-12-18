use crate::Structure;
use std::collections::{BTreeMap, BTreeSet};

/// A group declaration whose children could not be composed.
#[derive(Debug, thiserror::Error)]
#[error("group '{group}': {message}")]
pub struct GroupError {
    /// ID of the group to fix.
    pub group: String,
    /// Reason and corrective action.
    pub message: String,
}

/// Resolve each group's child references to its unique parent.
/// Groups form a forest. A child can appear under only one parent.
pub fn group_parents(structures: &[Structure]) -> Result<BTreeMap<&str, &str>, GroupError> {
    let mut parents = BTreeMap::new();
    let ids: BTreeSet<_> = structures.iter().map(Structure::id).collect();
    for s in structures {
        let Structure::Group {
            id,
            children,
            transform,
            ..
        } = s
        else {
            continue;
        };
        let invalid = |message| GroupError {
            group: id.clone(),
            message,
        };
        if s.has_modifiers() || !s.openings().is_empty() || s.mirror_frame().is_some() {
            return Err(invalid(
                "apply openings and modifiers to the children".into(),
            ));
        }
        if children.is_empty() {
            return Err(invalid("name at least one child".into()));
        }
        if let Some(t) = transform
            && (t
                .scale
                .is_some_and(|scale| scale.iter().any(|v| !v.is_finite() || *v == 0.))
                || t.position.iter().flatten().any(|v| !v.is_finite())
                || t.rotation.is_some_and(|v| !v.is_finite()))
        {
            return Err(invalid("use finite transforms and nonzero scale".into()));
        }
        for child in children {
            if !ids.contains(child.as_str()) {
                return Err(invalid(format!(
                    "declare child '{child}' in the same scope"
                )));
            }
            if parents.insert(child.as_str(), id.as_str()).is_some() {
                return Err(invalid(format!("give child '{child}' exactly one parent")));
            }
        }
    }
    let mut checked = BTreeSet::new();
    for &child in parents.keys() {
        let mut path = BTreeSet::new();
        let mut node = child;
        while let Some(&parent) = parents.get(node) {
            if checked.contains(node) {
                break;
            }
            if !path.insert(node) {
                return Err(GroupError {
                    group: parent.into(),
                    message: format!("remove the cyclic child reference to '{node}'"),
                });
            }
            node = parent;
        }
        checked.extend(path);
    }
    Ok(parents)
}
