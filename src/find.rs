//! Bounded, local lexical retrieval with managed-index hints. No network or embeddings.
use crate::markdown::{self, Target};
use crate::scope::{self, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
use unicode_segmentation::UnicodeSegmentation;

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

/// Legacy folding for control vocabulary and compatibility checks only.
/// Search evidence uses `canonical` so meaningful accents and marks are preserved.
pub fn normalize(text: &str) -> String {
    if text.is_ascii() {
        return normalized_chars(text.chars(), false);
    }
    normalized_chars(text.nfc(), true).nfc().collect()
}

pub(crate) fn canonical(text: &str) -> String {
    if text.is_ascii() {
        return normalized_chars(text.chars(), false);
    }
    normalized_chars(text.nfc(), false).nfc().collect()
}

fn word_mark(c: char) -> bool {
    is_combining_mark(c) || matches!(c, '\u{200c}' | '\u{200d}')
}

fn normalized_chars(chars: impl Iterator<Item = char>, fold_latin: bool) -> String {
    let mut out = String::new();
    for c in chars.flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' if fold_latin => 'a',
            'é' | 'è' | 'ê' | 'ë' if fold_latin => 'e',
            'í' | 'ì' | 'î' | 'ï' if fold_latin => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' if fold_latin => 'o',
            'ú' | 'ù' | 'û' | 'ü' if fold_latin => 'u',
            'ç' if fold_latin => 'c',
            'ñ' if fold_latin => 'n',
            _ => c,
        };
        if c.is_alphanumeric() || (word_mark(c) && !out.is_empty() && !out.ends_with(' ')) {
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

// UAX #29 word boundaries alone do not identify searchable words in these scripts.
fn unspaced_script(c: char) -> bool {
    matches!(c,
        '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9d}'
        | '\u{20000}'..='\u{323af}'
    )
}

pub(crate) fn terms(normalized: &str, include_single_graphemes: bool) -> Vec<&str> {
    if normalized.is_ascii() {
        return normalized.split_whitespace().collect();
    }
    let mut terms = Vec::new();
    let mut run = None;
    for (offset, grapheme) in normalized.grapheme_indices(true) {
        let classified = grapheme.starts_with(unspaced_script);
        let (start, old_class) = *run.get_or_insert((offset, classified));
        if old_class != classified {
            push_terms(
                &normalized[start..offset],
                old_class,
                include_single_graphemes,
                &mut terms,
            );
            run = Some((offset, classified));
        }
    }
    if let Some((start, classified)) = run {
        push_terms(
            &normalized[start..],
            classified,
            include_single_graphemes,
            &mut terms,
        );
    }
    terms
}

fn push_terms<'a>(run: &'a str, unspaced: bool, singles: bool, terms: &mut Vec<&'a str>) {
    if !unspaced {
        terms.extend(run.unicode_words());
        return;
    }
    let mut graphemes = run.grapheme_indices(true).peekable();
    while let Some((start, current)) = graphemes.next() {
        if singles || (start == 0 && graphemes.peek().is_none()) {
            terms.push(current);
        }
        if let Some((next, grapheme)) = graphemes.peek() {
            terms.push(&run[start..next + grapheme.len()]);
        }
    }
}

pub(crate) fn phrase_match(text: &str, phrase: &str) -> bool {
    if phrase.is_empty() {
        return false;
    }
    text.match_indices(phrase).any(|(start, _)| {
        let end = start + phrase.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        let word_boundary = |neighbor: Option<char>| {
            neighbor.is_none_or(|c| !c.is_alphanumeric() && !word_mark(c))
                || neighbor.is_some_and(unspaced_script)
        };
        (phrase.starts_with(unspaced_script) || word_boundary(before))
            && (phrase.ends_with(unspaced_script) || word_boundary(after))
    })
}

/// Identifiers and paths retain punctuation and case as stronger evidence signals.
/// Lexical tokenization must not equate C# with C++, or AUTH_731 with AUTH-731.
pub(crate) fn literal_requirements(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .filter_map(|raw| {
            let quoted = raw.starts_with('\u{60}');
            let token = raw
                .trim_matches(|c: char| {
                    matches!(
                        c,
                        '\u{60}'
                            | '"'
                            | '\''
                            | '('
                            | ')'
                            | '['
                            | ']'
                            | '{'
                            | '}'
                            | ','
                            | ';'
                            | '?'
                            | '？'
                            | '؟'
                    )
                })
                .trim_end_matches('.');
            let technical = quoted
                || token.contains(['_', '/', '\\', '#'])
                || token.contains("++")
                || token.contains("::")
                || (token.contains('-') && token.chars().any(|c| c.is_ascii_digit()))
                || (token.contains('.') && token.chars().any(char::is_alphanumeric))
                || (token.chars().next().is_some_and(char::is_alphabetic)
                    && token.chars().any(char::is_lowercase)
                    && token.chars().skip(1).any(char::is_uppercase));
            (technical && !token.is_empty() && token.chars().count() <= 240)
                .then(|| token.nfc().collect::<String>())
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn literal_match(text: &str, term: &str) -> bool {
    if text.is_ascii() && term.is_ascii() {
        phrase_match(text, term)
    } else {
        phrase_match(&text.nfc().collect::<String>(), term)
    }
}

struct Query {
    phrase: String,
    exact_phrase: String,
    words: BTreeSet<String>,
    literals: Vec<String>,
}

impl Query {
    fn new(query: &str) -> Self {
        let phrase = canonical(query);
        let terms = terms(&phrase, false);
        let mut words: BTreeSet<String> = terms
            .iter()
            .copied()
            .filter(|word| !STOP.contains(word))
            .map(str::to_owned)
            .collect();
        if words.is_empty() {
            words = terms.into_iter().map(str::to_owned).collect();
        }
        Self {
            phrase,
            exact_phrase: canonical(query),
            words,
            literals: literal_requirements(query),
        }
    }

    fn score(&self, normalized: &str, original: &str) -> u32 {
        if self.words.is_empty() {
            return 0;
        }
        let exact = phrase_match(normalized, &self.phrase);
        let tokens: BTreeSet<_> = terms(normalized, true).into_iter().collect();
        let matched = self
            .words
            .iter()
            .filter(|word| crate::lexicon::orthographic_match(word, &tokens))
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
            + if exact && phrase_match(normalized, &self.exact_phrase) {
                20
            } else {
                0
            }
            + 120
                * self
                    .literals
                    .iter()
                    .filter(|term| literal_match(original, term))
                    .count() as u32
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
    #[serde(skip)]
    pub alias_only: bool,
}

impl Evidence {
    pub(crate) fn qualify(
        &mut self,
        query: &str,
        missing: &[&str],
        ambiguous: bool,
        vocabulary: bool,
    ) {
        self.alias_only = !missing.is_empty()
            && self
                .metadata_hint
                .as_deref()
                .and_then(|hint| hint.strip_prefix("aliases: "))
                .is_some_and(|alias| {
                    !alias.ends_with(" [clipped]")
                        && alias
                            .nfc()
                            .flat_map(char::to_lowercase)
                            .eq(query.trim().nfc().flat_map(char::to_lowercase))
                });
        self.match_note = if self.alias_only {
            Some("exact declared alias; verify the contract in the excerpt".into())
        } else {
            evidence_note(missing, ambiguous, vocabulary)
        };
    }
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub query: String,
    pub candidates: usize,
    pub match_status: MatchStatus,
    pub hits: Vec<Evidence>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    Complete,
    ExactAlias,
    Partial,
    Ambiguous,
    Absent,
}

impl MatchStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::ExactAlias => "exact_alias",
            Self::Partial => "partial",
            Self::Ambiguous => "ambiguous",
            Self::Absent => "absent",
        }
    }

    pub fn needs_qualification(&self) -> bool {
        matches!(self, Self::Partial | Self::Ambiguous)
    }

    pub fn from_hits(hits: &[Evidence], ambiguous: bool) -> Self {
        match hits.first() {
            None => Self::Absent,
            Some(_) if ambiguous => Self::Ambiguous,
            Some(hit) if hit.alias_only => Self::ExactAlias,
            Some(hit)
                if hit
                    .match_note
                    .as_deref()
                    .is_some_and(|n| n.starts_with("partial")) =>
            {
                Self::Partial
            }
            Some(_) => Self::Complete,
        }
    }
}

pub(crate) fn evidence_note(missing: &[&str], ambiguous: bool, vocabulary: bool) -> Option<String> {
    if !missing.is_empty() {
        let list = missing[..missing.len().min(6)].join(", ");
        let more = if missing.len() > 6 {
            format!(", … (+{} more)", missing.len() - 6)
        } else {
            String::new()
        };
        Some(format!(
            "partial evidence; terms not in excerpt: {list}{more}; refine missing evidence"
        ))
    } else if ambiguous {
        Some("ambiguous evidence; multiple candidates rank equally".into())
    } else if vocabulary {
        Some("technical vocabulary match (PT/EN); verify meaning".into())
    } else {
        None
    }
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
        alias_only: false,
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
                    let normalized = canonical(line);

                    for (i, q) in parsed_queries.iter().enumerate() {
                        let score = q.score(&normalized, line);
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
        let label = scope::display(path);
        let path_text = canonical(&label);

        let mut best: Vec<(u32, usize)> = parsed_queries
            .iter()
            .map(|q| (q.score(&path_text, &label), first_body))
            .collect();
        for (line_idx, line) in lines.iter().enumerate().skip(body_skip) {
            // Avoid tokenizing huge individual lines in an agent-facing command.
            let (value, clipped) = scope::clip(line, 16_384);
            if clipped {
                incomplete = true;
            }
            let normalized = canonical(value);

            for (i, q) in parsed_queries.iter().enumerate() {
                let match_score = q.score(&normalized, line);
                if match_score == 0 {
                    continue;
                }
                let path_score = q.score(&path_text, &label).min(25);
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
                let score = q.score(&canonical(value), value);
                if score == 0 {
                    continue;
                }
                // A document's own identity or declared alias outranks a
                // reference to another document, which is only a relation hint.
                let rank = if *field == "aliases" && canonical(value) == q.phrase {
                    score + 60
                } else if *field == "depends_on" {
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
    for ((query, parsed), map) in queries.iter().zip(parsed_queries).zip(candidates) {
        let mut ranked: Vec<_> = map
            .into_values()
            .filter(|c| !index_paths.contains(&c.path))
            .collect();
        ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        let ambiguous = ranked
            .first()
            .zip(ranked.get(1))
            .is_some_and(|(a, b)| a.score == b.score);
        let count = ranked.len();
        let mut hits = Vec::new();
        for candidate in &ranked {
            if hits.len() >= limit {
                break;
            }
            match evidence(project, candidate, max_chars) {
                Ok(mut hit) => {
                    let normalized = canonical(&hit.text);
                    let tokens: BTreeSet<_> = terms(&normalized, true).into_iter().collect();
                    let missing: Vec<_> = parsed
                        .words
                        .iter()
                        .filter(|word| !crate::lexicon::orthographic_match(word, &tokens))
                        .map(String::as_str)
                        .chain(
                            parsed
                                .literals
                                .iter()
                                .filter(|term| {
                                    !literal_match(&hit.text, term)
                                        && !literal_match(&hit.path, term)
                                })
                                .map(String::as_str),
                        )
                        .collect();
                    hit.qualify(query, &missing, ambiguous, false);
                    hits.push(hit);
                }
                Err(e) => problems.push(e),
            }
        }
        groups.push(Group {
            query: query.clone(),
            candidates: count,
            match_status: MatchStatus::from_hits(&hits, ambiguous),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_search_preserves_marks_and_join_controls() {
        assert_eq!(canonical("Café"), canonical("Cafe\u{301}"));
        assert_ne!(canonical("año"), canonical("ano"));
        assert_ne!(canonical("côté"), canonical("cote"));
        assert_ne!(canonical("بَ"), canonical("بُ"));
        assert_ne!(canonical("می\u{200c}رویم"), canonical("می رویم"));
        assert!(!phrase_match("می\u{200c}رویم", "می"));
        assert_eq!(terms("認証設定", false), ["認証", "証設", "設定"]);
        let word = canonical("क्\u{200d}ष");
        assert_eq!(word.graphemes(true).count(), 1);
        assert_eq!(terms(&word, false), [word.as_str()]);
    }

    #[test]
    fn literal_requirements_keep_identifier_punctuation_and_case() {
        let terms =
            literal_requirements("Compare C# C++ AUTH_731 AUTH-731 src/認証.rs AuthService");
        assert_eq!(
            terms,
            [
                "AUTH-731",
                "AUTH_731",
                "AuthService",
                "C#",
                "C++",
                "src/認証.rs"
            ]
        );
        assert!(!literal_match("Use C++ compiler", "C#"));
        assert!(!literal_match("AUTH_731", "AUTH-731"));
        assert!(!literal_match("authservice", "AuthService"));
        assert!(literal_match("Use AuthService here.", "AuthService"));
    }
}
