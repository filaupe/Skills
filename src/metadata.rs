//! Optional schema-2 metadata. No inference, source-code parsing, or writes.
use crate::{markdown, scope};
use serde_yaml_ng::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const DOC_TYPES: [&str; 4] = ["tutorial", "how-to", "reference", "explanation"];

pub fn nonempty_string(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) if !text.trim().is_empty() && !text.chars().any(char::is_control) => {
            Some(text.as_str())
        }
        _ => None,
    }
}

/// Optional lists are sequences of real, nonempty strings. Existing nulls are
/// treated as absent; callers never create missing or empty fields.
pub fn string_list(value: &Value) -> Result<Vec<&str>, &'static str> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Sequence(items) => items
            .iter()
            .map(|item| nonempty_string(item).ok_or("entries must be nonempty strings"))
            .collect(),
        _ => Err("must be a YAML sequence of strings"),
    }
}

/// Literal project-relative file paths, not URLs, globs, or symbol selectors.
/// Paths are validated without opening the referenced source file.
pub fn code_path(value: &str) -> Result<PathBuf, String> {
    if value.contains(['\\', '\0', ':', '*', '?']) || value.chars().any(char::is_control) {
        return Err("expected a literal project-relative file path with / separators".into());
    }
    let path = scope::relative(Path::new(value))?;
    if path.as_os_str().is_empty() || scope::in_archive(&path) {
        return Err("expected a non-archive project-relative file path".into());
    }
    Ok(path)
}

/// Only declared metadata values serve as retrieval hints. They are not proof
/// of a semantic or runtime dependency; callers return the document body.
pub fn hints(fields: &BTreeMap<String, Value>) -> Vec<(&'static str, String)> {
    let mut result = Vec::new();
    if let Some(id) = fields.get("id").and_then(markdown::scalar) {
        result.push(("id", id));
    }
    if let Some(values) = fields.get("aliases").and_then(|v| string_list(v).ok()) {
        result.extend(values.into_iter().map(|v| ("aliases", v.to_owned())));
    }
    if let Some(values) = fields.get("code_refs").and_then(|v| string_list(v).ok()) {
        result.extend(
            values
                .into_iter()
                .filter(|v| code_path(v).is_ok())
                .map(|v| ("code_refs", v.to_owned())),
        );
    }
    // Retain support for numeric IDs in the existing schema-2 dependency field.
    if let Some(Value::Sequence(values)) = fields.get("depends_on") {
        result.extend(
            values
                .iter()
                .filter_map(markdown::scalar)
                .map(|v| ("depends_on", v)),
        );
    }
    result
}

/// Validate optional additions conservatively. Unknown or malformed existing
/// optional metadata is reported, never rewritten or required for adoption.
pub fn warnings(project: &scope::Project, fields: &BTreeMap<String, Value>) -> Vec<String> {
    let mut issues = Vec::new();
    if let Some(value) = fields.get("doc_type") {
        if !value.is_null() && !nonempty_string(value).is_some_and(|s| DOC_TYPES.contains(&s)) {
            issues.push("doc_type must be tutorial, how-to, reference, or explanation".into());
        }
    }
    for name in ["aliases", "code_refs"] {
        let Some(value) = fields.get(name) else {
            continue;
        };
        let values = match string_list(value) {
            Ok(values) => values,
            Err(problem) => {
                issues.push(format!("{name}: {problem}"));
                continue;
            }
        };
        let mut seen = BTreeSet::new();
        for value in values {
            let key = if name == "aliases" {
                crate::find::normalize(value)
            } else {
                value.to_owned()
            };
            if !seen.insert(key) {
                issues.push(format!("duplicate {name} entry: {value}"));
            }
            if name == "code_refs" {
                match code_path(value).and_then(|p| {
                    project.metadata(&p).and_then(|m| {
                        if m.is_file() {
                            Ok(())
                        } else {
                            Err("target is not a file".into())
                        }
                    })
                }) {
                    Ok(()) => (),
                    Err(e) => {
                        issues.push(format!("unresolved or unsafe code_refs entry {value}: {e}"))
                    }
                }
            }
        }
    }
    issues
}
