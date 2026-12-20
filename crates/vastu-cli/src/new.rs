//! The `vastu new` starter-world scaffold command.

use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use vastu_core::{self as core, Report};

const DESTINATION: core::Code = core::Code {
    code: "E-CLI-001",
    title: "Destination is not empty",
    explanation: "Scaffolding only writes into a new or empty directory.",
    example: "vastu new courtyard-house --dir existing-project",
    fix_hint: "Choose a new or empty --dir path, or move the existing files before scaffolding.",
};

const NAME: core::Code = core::Code {
    code: "E-CLI-002",
    title: "Invalid world name",
    explanation: "The world name must be a non-empty single-line TOML string.",
    example: "vastu new minaret --name \"my tower\"",
    fix_hint: "Supply a non-empty --name without quotes or line breaks.",
};

/// Diagnostics emitted by the scaffold command, exposed through `vastu explain`.
pub(super) static CODES: &[core::Code] = &[DESTINATION, NAME];

struct Template {
    name: &'static str,
    description: &'static str,
    world: &'static str,
    readme: &'static str,
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "courtyard-house",
        description: "A shaded courtyard house with a fountain, trees, doors and windows.",
        world: include_str!("../../../templates/courtyard-house/build.toml"),
        readme: include_str!("../../../templates/courtyard-house/README.md"),
    },
    Template {
        name: "hill-fort",
        description: "A compact hill fort with path-following crenellated walls and towers.",
        world: include_str!("../../../templates/hill-fort/build.toml"),
        readme: include_str!("../../../templates/hill-fort/README.md"),
    },
    Template {
        name: "pavilion-garden",
        description: "An octagonal domed pavilion in four garden quarters beside water.",
        world: include_str!("../../../templates/pavilion-garden/build.toml"),
        readme: include_str!("../../../templates/pavilion-garden/README.md"),
    },
    Template {
        name: "river-village",
        description: "A riverside village of parameterised cottages, trees and open ground.",
        world: include_str!("../../../templates/river-village/build.toml"),
        readme: include_str!("../../../templates/river-village/README.md"),
    },
    Template {
        name: "villa-starter",
        description: "A small, complete G+1 house with services, drawings and rule checks to learn the building tables from.",
        world: include_str!("../../../templates/villa-starter/build.toml"),
        readme: include_str!("../../../templates/villa-starter/README.md"),
    },
    Template {
        name: "minaret",
        description: "A small, readable tower study with two balconies and a cap.",
        world: include_str!("../../../templates/minaret/build.toml"),
        readme: include_str!("../../../templates/minaret/README.md"),
    },
];

/// Execute `vastu new`, returning the normal CLI JSON report.
pub(super) fn run(
    template_name: Option<&str>,
    requested_dir: Option<&Path>,
    requested_name: Option<&str>,
    list: bool,
) -> Report {
    if list {
        if template_name.is_some() || requested_dir.is_some() || requested_name.is_some() {
            return usage("--list cannot be combined with a template, --dir or --name");
        }
        return Report::new(
            "new",
            json!({
                "templates": TEMPLATES.iter().map(|t| json!({
                    "name": t.name,
                    "description": t.description,
                })).collect::<Vec<_>>(),
            }),
            vec![],
        );
    }

    let Some(name) = template_name else {
        return usage("supply a template name, or use --list");
    };
    let Some(template) = TEMPLATES.iter().find(|t| t.name == name) else {
        return usage(format!("unknown template '{name}', use 'vastu new --list'"));
    };
    let world_name = requested_name.unwrap_or(template.name);
    if world_name.is_empty()
        || world_name.contains(['\n', '\r', '"'])
        || world_name.chars().any(char::is_control)
    {
        return Report::new(
            "new",
            json!({"template": template.name}),
            vec![NAME.diagnostic("<argv>", "", None, "invalid world name".into())],
        );
    }

    let directory = requested_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(template.name));
    if let Err(error) = prepare_directory(&directory) {
        let diagnostic = match error {
            DirectoryError::NonEmpty => DESTINATION.diagnostic(
                &directory.to_string_lossy(),
                "",
                None,
                format!("destination '{}' is not empty", directory.display()),
            ),
            DirectoryError::Io(error) => core::IO.diagnostic(
                &directory.to_string_lossy(),
                "",
                None,
                format!("cannot prepare destination: {error}"),
            ),
        };
        return Report::new("new", json!({"template": template.name}), vec![diagnostic]);
    }

    let world = match set_world_name(template.world, world_name) {
        Ok(world) => world,
        Err(message) => {
            return Report::new(
                "new",
                json!({"template": template.name}),
                vec![NAME.diagnostic("<template>", "", None, message)],
            );
        }
    };
    let files = [
        ("build.toml", world),
        ("README.md", template.readme.to_owned()),
    ];
    for (relative, contents) in &files {
        if let Err(error) = fs::write(directory.join(relative), contents) {
            let diagnostic = core::IO.diagnostic(
                &directory.join(relative).to_string_lossy(),
                "",
                None,
                format!("cannot write starter file: {error}"),
            );
            return Report::new("new", json!({"template": template.name}), vec![diagnostic]);
        }
    }

    Report::new(
        "new",
        json!({
            "template": template.name,
            "world": world_name,
            "directory": directory,
            "files": files.iter().map(|(path, _)| directory.join(path)).collect::<Vec<_>>(),
        }),
        vec![],
    )
}

enum DirectoryError {
    NonEmpty,
    Io(std::io::Error),
}

fn prepare_directory(directory: &Path) -> Result<(), DirectoryError> {
    if directory.exists() {
        if !directory.is_dir() {
            return Err(DirectoryError::NonEmpty);
        }
        let mut entries = fs::read_dir(directory).map_err(DirectoryError::Io)?;
        if entries
            .next()
            .transpose()
            .map_err(DirectoryError::Io)?
            .is_some()
        {
            return Err(DirectoryError::NonEmpty);
        }
    } else {
        fs::create_dir_all(directory).map_err(DirectoryError::Io)?;
    }
    Ok(())
}

/// Set `[world].name`, and `[project].name` when the template has one, so a scaffolded
/// building does not start with a name-mismatch warning.
fn set_world_name(source: &str, name: &str) -> Result<String, String> {
    let mut in_world = false;
    let mut in_project = false;
    let mut replaced = false;
    let mut output = String::with_capacity(source.len() + name.len());
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_world = trimmed == "[world]";
            in_project = trimmed == "[project]";
        }
        if (in_world || in_project) && trimmed.starts_with("name") && trimmed.contains('=') {
            let indentation = &line[..line.len() - line.trim_start().len()];
            output.push_str(indentation);
            output.push_str("name = \"");
            output.push_str(name);
            output.push('"');
            replaced |= in_world;
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    if !replaced {
        return Err("embedded template has no [world].name field".into());
    }
    if !source.ends_with('\n') {
        output.pop();
    }
    Ok(output)
}

fn usage(message: impl Into<String>) -> Report {
    Report::new(
        "new",
        json!({}),
        vec![core::USAGE.diagnostic("<argv>", "", None, message.into())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_the_world_name() {
        let source = "[world]\nname = \"old\"\n[look]\nname = \"untouched\"\n";
        let result = set_world_name(source, "new place").unwrap();
        assert!(result.contains("name = \"new place\""));
        assert!(result.contains("[look]\nname = \"untouched\""));
    }

    #[test]
    fn replaces_the_project_name_too() {
        let source = "[project]\nname = \"Old\"\n[world]\nname = \"Old\"\n";
        let result = set_world_name(source, "my villa").unwrap();
        assert_eq!(result.matches("name = \"my villa\"").count(), 2);
    }

    #[test]
    fn lists_every_embedded_template() {
        assert_eq!(TEMPLATES.len(), 6);
        assert!(
            TEMPLATES
                .iter()
                .all(|t| !t.world.is_empty() && !t.readme.is_empty())
        );
    }
}
