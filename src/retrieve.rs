use crate::markdown;
use crate::scope::{self, Project};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub files_read: usize,
    pub total_matches: usize,
    pub truncated: bool,
    pub problem_count: usize,
    pub problems: Vec<String>,
}

pub fn search(
    project: &Project,
    query: &str,
    case_sensitive: bool,
    limit: usize,
    max_chars: usize,
) -> SearchResult {
    let inventory = project.inventory(false);
    let mut problems = inventory.problems;
    let needle = if case_sensitive {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    let mut result = SearchResult {
        hits: Vec::new(),
        files_read: 0,
        total_matches: 0,
        truncated: false,
        problem_count: 0,
        problems: vec![],
    };
    for path in inventory.paths {
        let text = match project.read(&path) {
            Ok(s) => s,
            Err(e) => {
                problems.push(e);
                continue;
            }
        };
        result.files_read += 1;
        for (i, line) in text.lines().enumerate() {
            let matched = if case_sensitive {
                line.contains(&needle)
            } else {
                line.to_lowercase().contains(&needle)
            };
            if matched {
                result.total_matches += 1;
                if result.hits.len() < limit {
                    let (value, clipped) = scope::clip(line, max_chars);
                    result.hits.push(Hit {
                        path: scope::display(&path),
                        line: i + 1,
                        text: value.to_owned(),
                        truncated: clipped,
                    });
                    result.truncated |= clipped;
                } else {
                    result.truncated = true;
                }
            }
        }
    }
    result.problem_count = problems.len();
    result.problems = problems.into_iter().take(10).collect();
    result
}

#[derive(Debug, Serialize)]
pub struct Section {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub section_end_line: usize,
    pub text: String,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_line: Option<usize>,
}

pub fn section(
    project: &Project,
    path: &Path,
    anchor: Option<&str>,
    start: Option<usize>,
    max_lines: usize,
    max_chars: usize,
) -> Result<Section, String> {
    if !scope::markdown(path) {
        return Err("section requires a Markdown file".into());
    }
    let text = project.read(path)?;
    let lines: Vec<_> = text.lines().collect();
    let (first, last) = if let Some(anchor) = anchor {
        let doc = markdown::parse(&text);
        let wanted = anchor.trim_start_matches('#');
        let heading = doc
            .headings
            .iter()
            .find(|h| h.anchor == wanted)
            .ok_or_else(|| format!("heading not found: {wanted}"))?;
        (heading.line, heading.end_line)
    } else {
        (1, lines.len())
    };
    let start = start.unwrap_or(first);
    if start < first || (start > last && !(last == 0 && start == 1)) {
        return Err("start line is outside the selected section".into());
    }
    let mut output = String::new();
    let mut end = start.saturating_sub(1);
    let mut clipped = false;
    let max_end = last.min(start.saturating_add(max_lines - 1));
    if start <= max_end {
        for n in start..=max_end {
            let line = lines[n - 1];
            let used = output.chars().count();
            let separator = usize::from(!output.is_empty());
            let remaining = max_chars.saturating_sub(used + separator);
            if remaining == 0 {
                break;
            }
            let (value, partial) = scope::clip(line, remaining);
            if partial && end >= start {
                break;
            }
            if separator == 1 {
                output.push('\n');
            }
            output.push_str(value);
            end = n;
            if partial {
                clipped = true;
                break;
            }
        }
    }
    let truncated = clipped || end < last;
    Ok(Section {
        path: scope::display(path),
        start_line: start,
        end_line: end,
        section_end_line: last,
        text: output,
        truncated,
        next_line: if end < last { Some(end + 1) } else { None },
    })
}

pub fn headings(project: &Project, path: &Path) -> Result<Vec<markdown::Heading>, String> {
    if !scope::markdown(path) {
        return Err("headings requires a Markdown file".into());
    }
    Ok(markdown::parse(&project.read(path)?).headings)
}
