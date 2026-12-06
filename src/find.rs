//! Bounded, local lexical retrieval with managed-index hints. No network or embeddings.
use crate::markdown::{self, Target};
use crate::scope::{self, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const MAX_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const STOP: &[&str] = &[
    "a",
    "ao",
    "aos",
    "as",
    "com",
    "da",
    "das",
    "de",
    "do",
    "dos",
    "e",
    "em",
    "na",
    "nas",
    "no",
    "nos",
    "o",
    "os",
    "para",
    "por",
    "qual",
    "quais",
    "que",
    "se",
    "um",
    "uma",
    "the",
    "of",
    "in",
    "on",
    "for",
    "and",
    "to",
    "is",
    "what",
    "which",
    "with",
    "identifier",
    "identificador",
    "valor",
    "contrato",
    "contract",
    "politica",
    "policy",
];

/// Small deterministic Latin accent fold; retain other Unicode letters.
/// This is lexical matching, not translation or semantic embedding search.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            _ => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

struct Query {
    phrase: String,
    words: BTreeSet<String>,
}

impl Query {
    fn new(query: &str) -> Self {
        let phrase = normalize(query);
        let mut words: BTreeSet<String> = phrase
            .split_whitespace()
            .filter(|word| !STOP.contains(word))
            .map(str::to_owned)
            .collect();
        if words.is_empty() {
            words = phrase.split_whitespace().map(str::to_owned).collect();
        }
        Self { phrase, words }
    }

    fn score(&self, normalized: &str) -> u32 {
        if self.words.is_empty() {
            return 0;
        }
        let exact = !self.phrase.is_empty() && normalized.contains(&self.phrase);
        let tokens: BTreeSet<_> = normalized.split_whitespace().collect();
        let matched = self
            .words
            .iter()
            .filter(|word| tokens.contains(word.as_str()))
            .count();
        let minimum = if self.words.len() <= 2 {
            self.words.len()
        } else {
            self.words.len().saturating_mul(2).div_ceil(3)
        };
        if matched < minimum && !exact {
            return 0;
        }
        (matched as u32 * 12)
            + if matched == self.words.len() { 35 } else { 0 }
            + if exact { 80 } else { 0 }
    }
}

#[derive(Clone, Debug)]
struct Candidate {
    path: PathBuf,
    line: usize,
    score: u32,
    anchor: Option<String>,
    route: bool,
    metadata_hint: Option<String>,
}

fn prefer(map: &mut BTreeMap<PathBuf, Candidate>, candidate: Candidate) {
    let replace = map.get(&candidate.path).is_none_or(|old| {
        candidate.score > old.score
            || (candidate.score == old.score && candidate.route && !old.route)
            || (candidate.score == old.score
                && candidate.route == old.route
                && candidate.line < old.line)
    });
    if replace {
        map.insert(candidate.path.clone(), candidate);
    }
}

#[derive(Debug, Serialize)]
pub struct Evidence {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub text: String,
    pub truncated: bool,
    pub index_hint: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub query: String,
    pub candidates: usize,
    pub hits: Vec<Evidence>,
}

#[derive(Debug, Serialize)]
pub struct FindResult {
    pub groups: Vec<Group>,
    pub files_read: usize,
    pub incomplete: bool,
    pub problem_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

fn evidence(
    project: &Project,
    candidate: &Candidate,
    max_chars: usize,
) -> Result<Evidence, String> {
    let text = project.read(&candidate.path)?;
    let lines: Vec<_> = text.lines().collect();
    if lines.is_empty() {
        return Err(format!(
            "empty candidate: {}",
            scope::display(&candidate.path)
        ));
    }
    let (body_offset, _, _) = markdown::frontmatter(&text);
    let body_line = text[..body_offset].bytes().filter(|&b| b == b'\n').count() + 1;
    if body_offset == text.len() {
        return Err(format!(
            "empty document body: {}",
            scope::display(&candidate.path)
        ));
    }
    let parsed = markdown::parse(&text);
    if parsed.index.as_ref().is_some_and(|i| i.is_ok()) {
        return Err(format!(
            "catalog is not document evidence: {}",
            scope::display(&candidate.path)
        ));
    }
    if let Some(anchor) = &candidate.anchor {
        if !parsed.headings.iter().any(|h| &h.anchor == anchor) {
            return Err(format!(
                "index anchor not found: {}#{}",
                scope::display(&candidate.path),
                anchor
            ));
        }
    }
    let selected =
        candidate
            .anchor
            .as_ref()
            .and_then(|anchor| parsed.headings.iter().find(|h| &h.anchor == anchor))
            .or_else(|| {
                parsed.headings.iter().rev().find(|h| {
                    h.line <= candidate.line && h.end_line >= candidate.line && h.level > 1
                })
            });
    let (first, last) = if let Some(h) = selected {
        if h.end_line.saturating_sub(h.line) <= 35 || candidate.route {
            (h.line, h.end_line.min(h.line + 35))
        } else {
            (
                candidate.line.saturating_sub(3).max(h.line),
                (candidate.line + 5).min(h.end_line),
            )
        }
    } else {
        let n = candidate.line.max(body_line).min(lines.len());
        (
            n.saturating_sub(3).max(body_line).min(n),
            (n + 6).min(lines.len()),
        )
    };
    let mut out = String::new();
    let mut end = first.saturating_sub(1);
    let mut used = 0;
    let mut truncated = selected.is_some_and(|h| h.end_line > last);
    for number in first..=last.min(lines.len()) {
        let line = lines[number - 1];
        let separator = usize::from(number > first);
        let remaining = max_chars.saturating_sub(used + separator);
        if remaining == 0 {
            truncated = true;
            break;
        }
        let (value, clipped) = scope::clip(line, remaining);
        if clipped && number > first {
            truncated = true;
            break;
        }
        if separator > 0 {
            out.push('\n');
        }
        out.push_str(value);
        used += value.chars().count() + separator;
        end = number;
        if clipped {
            truncated = true;
            break;
        }
    }
    Ok(Evidence {
        path: scope::display(&candidate.path),
        start_line: first,
        end_line: end,
        text: out,
        truncated,
        index_hint: candidate.route,
        metadata_hint: candidate.metadata_hint.clone(),
        relation_hint: None,
        match_note: None,
    })
}

pub fn find(
    project: &Project,
    queries: &[String],
    limit: usize,
    max_chars: usize,
    max_files: usize,
) -> FindResult {
    let inventory = project.inventory(false);
    let allowed = inventory.paths;
    let mut problems = inventory.problems;
    let parsed_queries: Vec<_> = queries.iter().map(|s| Query::new(s)).collect();
    let mut candidates: Vec<BTreeMap<PathBuf, Candidate>> =
        (0..queries.len()).map(|_| BTreeMap::new()).collect();
    let mut bytes = 0usize;
    let mut files_read = 0usize;
    let mut incomplete = false;
    let mut index_paths = BTreeSet::new();

    // One bounded pass for all queries, no persistent index and no filesystem writes.
    for (position, path) in allowed.iter().enumerate() {
        if position >= max_files || bytes >= MAX_BYTES {
            incomplete = true;
            break;
        }
        let text = match project.read(path) {
            Ok(text) => text,
            Err(e) => {
                problems.push(e);
                continue;
            }
        };
        bytes = bytes.saturating_add(text.len());
        if bytes > MAX_BYTES {
            incomplete = true;
            break;
        }
        files_read += 1;
        let lines: Vec<_> = text.lines().collect();
        // Catalog rows are routing hints, never evidence. Follow only local scoped Markdown.
        if text.contains(markdown::START) {
            let document = markdown::parse(&text);
            if let Some(Ok(rows)) = document.index {
                index_paths.insert(path.clone());
                for row in rows {
                    let Some(line) = lines.get(row.line.saturating_sub(1)) else {
                        continue;
                    };
                    let Ok(Target::Local {
                        path: target,
                        anchor,
                    }) = markdown::resolve(path, &row.target)
                    else {
                        continue;
                    };
                    if target == *path || !allowed.contains(&target) || scope::in_archive(&target) {
                        continue;
                    }
                    let normalized = normalize(line);
                    for (i, q) in parsed_queries.iter().enumerate() {
                        let score = q.score(&normalized);
                        if score > 0 {
                            prefer(
                                &mut candidates[i],
                                Candidate {
                                    path: target.clone(),
                                    line: 1,
                                    score: score + 20,
                                    anchor: if anchor.is_empty() {
                                        None
                                    } else {
                                        Some(anchor.clone())
                                    },
                                    route: true,
                                    metadata_hint: None,
                                },
                            );
                        }
                    }
                }
                // Do not return index rows as factual evidence.
                continue;
            }
        }
        // Parse front matter once for typed hints; rank body lines independently.
        // A match on an alias or declared reference must lead to body evidence,
        // rather than echoing the YAML field as if it were an answer.
        let (body_offset, fields, _) = markdown::frontmatter(&text);
        let body_skip = text[..body_offset].bytes().filter(|&b| b == b'\n').count();
        if body_offset == text.len() {
            continue;
        }
        let Some(first_body) = lines
            .iter()
            .enumerate()
            .skip(body_skip)
            .find_map(|(i, line)| (!line.trim().is_empty()).then_some(i + 1))
        else {
            continue;
        };
        let hints = crate::metadata::hints(&fields);
        let path_text = normalize(&scope::display(path));
        let mut best: Vec<(u32, usize)> = parsed_queries
            .iter()
            .map(|q| (q.score(&path_text), first_body))
            .collect();
        for (line_idx, line) in lines.iter().enumerate().skip(body_skip) {
            // Avoid tokenizing huge individual lines in an agent-facing command.
            let (value, clipped) = scope::clip(line, 16_384);
            if clipped {
                incomplete = true;
            }
            let normalized = normalize(value);
            for (i, q) in parsed_queries.iter().enumerate() {
                let match_score = q.score(&normalized);
                if match_score == 0 {
                    continue;
                }
                let path_score = q.score(&path_text).min(25);
                let score = match_score
                    + path_score
                    + if line.trim_start().starts_with('#') {
                        12
                    } else {
                        0
                    };
                if score > best[i].0 {
                    best[i] = (score, line_idx + 1);
                }
            }
        }
        for (i, (body_score, line)) in best.into_iter().enumerate() {
            let q = &parsed_queries[i];
            let mut hint_score = 0;
            let mut metadata_hint = None;
            for (field, value) in &hints {
                let score = q.score(&normalize(value));
                if score == 0 {
                    continue;
                }
                // A document's own identity or declared alias outranks a
                // reference to another document, which is only a relation hint.
                let rank = if *field == "depends_on" {
                    score.saturating_sub(20).max(1)
                } else {
                    score + 45
                };
                if rank > hint_score {
                    hint_score = rank;
                    let (value, clipped) = scope::clip(value, 240);
                    metadata_hint = Some(format!(
                        "{field}: {value}{}",
                        if clipped { " [clipped]" } else { "" }
                    ));
                }
            }
            let score = body_score.max(hint_score);
            if score > 0 {
                prefer(
                    &mut candidates[i],
                    Candidate {
                        path: path.clone(),
                        line,
                        score,
                        anchor: None,
                        route: false,
                        metadata_hint,
                    },
                );
            }
        }
    }

    let mut groups = Vec::new();
    for (query, map) in queries.iter().zip(candidates) {
        let mut ranked: Vec<_> = map
            .into_values()
            .filter(|c| !index_paths.contains(&c.path))
            .collect();
        ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        let count = ranked.len();
        let mut hits = Vec::new();
        for candidate in &ranked {
            if hits.len() >= limit {
                break;
            }
            match evidence(project, candidate, max_chars) {
                Ok(hit) => hits.push(hit),
                Err(e) => problems.push(e),
            }
        }
        groups.push(Group {
            query: query.clone(),
            candidates: count,
            hits,
        });
    }
    incomplete |= !problems.is_empty();
    FindResult {
        groups,
        files_read,
        incomplete,
        problem_count: problems.len(),
        problems: problems.into_iter().take(5).collect(),
    }
}
