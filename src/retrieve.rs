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
    search_many(
        project,
        &[query.to_owned()],
        case_sensitive,
        limit,
        max_chars,
    )
    .pop()
    .expect("one query")
    .1
}

/// Search all literal queries with one inventory and one read of each document.
pub fn search_many(
    project: &Project,
    queries: &[String],
    case_sensitive: bool,
    limit: usize,
    max_chars: usize,
) -> Vec<(String, SearchResult)> {
    let inventory = project.inventory(false);
    let mut problems = inventory.problems;
    let needles: Vec<String> = queries
        .iter()
        .map(|q| {
            if case_sensitive {
                q.clone()
            } else {
                q.to_lowercase()
            }
        })
        .collect();
    let mut results: Vec<_> = queries
        .iter()
        .map(|query| {
            (
                query.clone(),
                SearchResult {
                    hits: Vec::new(),
                    files_read: 0,
                    total_matches: 0,
                    truncated: false,
                    problem_count: 0,
                    problems: Vec::new(),
                },
            )
        })
        .collect();
    let mut files_read = 0;
    for path in inventory.paths {
        let text = match project.read(&path) {
            Ok(s) => s,
            Err(e) => {
                problems.push(e);
                continue;
            }
        };
        files_read += 1;
        for (i, line) in text.lines().enumerate() {
            let normalized = if case_sensitive {
                std::borrow::Cow::Borrowed(line)
            } else {
                std::borrow::Cow::Owned(line.to_lowercase())
            };
            for (needle, (_, result)) in needles.iter().zip(results.iter_mut()) {
                if !normalized.contains(needle.as_str()) {
                    continue;
                }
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
    let problem_count = problems.len();
    problems.truncate(10);
    for (_, result) in &mut results {
        result.files_read = files_read;
        result.problem_count = problem_count;
        result.problems = problems.clone();
    }
    results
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
    /// One-based Unicode scalar position on next_line when that line was clipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_column: Option<usize>,
}

pub fn section(
    project: &Project,
    path: &Path,
    anchor: Option<&str>,
    start: Option<usize>,
    max_lines: usize,
    max_chars: usize,
) -> Result<Section, String> {
    section_selected(
        project,
        path,
        anchor,
        None,
        (start, None),
        max_lines,
        max_chars,
    )
}

pub fn section_selected(
    project: &Project,
    path: &Path,
    anchor: Option<&str>,
    title: Option<&str>,
    position: (Option<usize>, Option<usize>),
    max_lines: usize,
    max_chars: usize,
) -> Result<Section, String> {
    if !scope::markdown(path) {
        return Err("section requires a Markdown file".into());
    }
    let text = project.read(path)?;
    let lines: Vec<_> = text.lines().collect();
    let (first, last) = if anchor.is_some() || title.is_some() {
        let doc = markdown::parse(&text);
        let heading = if let Some(anchor) = anchor {
            let wanted = anchor.trim_start_matches('#');
            doc.headings
                .iter()
                .find(|h| h.anchor == wanted)
                .ok_or_else(|| format!("heading not found: {wanted}"))?
        } else {
            let wanted = crate::find::canonical(title.unwrap_or_default());
            if wanted.is_empty() {
                return Err("heading title must not be empty".into());
            }
            let exact: Vec<_> = doc
                .headings
                .iter()
                .filter(|h| crate::find::canonical(&h.title) == wanted)
                .collect();
            let matches = if exact.is_empty() {
                doc.headings
                    .iter()
                    .filter(|h| crate::find::canonical(&h.title).contains(&wanted))
                    .collect()
            } else {
                exact
            };
            match matches.as_slice() {
                [heading] => *heading,
                [] => return Err(format!("heading not found: {wanted}")),
                _ => return Err(format!("ambiguous heading: {wanted}; use --anchor")),
            }
        };
        (heading.line, heading.end_line)
    } else {
        (1, lines.len())
    };
    let start = position.0.unwrap_or(first);
    let column = position.1.unwrap_or(1);
    if column == 0 || (column > 1 && start > last) {
        return Err("start column is outside the selected line".into());
    }
    if start < first || (start > last && !(last == 0 && start == 1)) {
        return Err("start line is outside the selected section".into());
    }
    let mut output = String::new();
    let mut used = 0usize;
    let mut end = start.saturating_sub(1);
    let mut next_column = None;
    let max_end = last.min(start.saturating_add(max_lines - 1));
    if start <= max_end {
        for n in start..=max_end {
            let mut line = lines[n - 1];
            if n == start && column > 1 {
                let (byte, _) = line
                    .char_indices()
                    .nth(column - 1)
                    .ok_or("start column is outside the selected line")?;
                line = &line[byte..];
            }
            let separator = usize::from(n > start);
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
            used += value.chars().count() + separator;
            end = n;
            if partial {
                next_column = Some(column + value.chars().count());
                break;
            }
        }
    }
    let truncated = next_column.is_some() || end < last;
    Ok(Section {
        path: scope::display(path),
        start_line: start,
        end_line: end,
        section_end_line: last,
        text: output,
        truncated,
        next_line: if next_column.is_some() {
            Some(end)
        } else if end < last {
            Some(end + 1)
        } else {
            None
        },
        next_column,
    })
}

pub fn headings(project: &Project, path: &Path) -> Result<Vec<markdown::Heading>, String> {
    if !scope::markdown(path) {
        return Err("headings requires a Markdown file".into());
    }
    Ok(markdown::parse(&project.read(path)?).headings)
}
