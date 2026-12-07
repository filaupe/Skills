//! In-memory BM25 search and explicit document knowledge graph.
//! The caller owns the workspace. Every refresh rechecks the inventory and
//! hashes file contents, so deleted, ignored and changed files cannot be reused.
use crate::{find, lexicon, markdown, metadata, scope};
use serde::{Deserialize, Serialize};
#[path = "knowledge_persist.rs"]
mod persistent;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tantivy::{
    collector::TopDocs,
    query::{BooleanQuery, BoostQuery, Occur, Query, TermQuery},
    schema::{Field, IndexRecordOption, Schema, TantivyDocument, Value as _, STORED, STRING, TEXT},
    Index, IndexReader, IndexWriter, ReloadPolicy, Term,
};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_CHUNKS: usize = 50_000;
const MAX_EDGES: usize = 100_000;
const CHUNK_CHARS: usize = 1800;
const CHUNK_LINES: usize = 36;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Chunk {
    first: usize,
    last: usize,
    anchor: String,
    title: String,
    text: String,
    normalized: String,
    clipped: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Route {
    target: PathBuf,
    anchor: String,
    text: String,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    digest: [u8; 32],
    doc: markdown::Document,
    chunks: Vec<Chunk>,
    routes: Vec<Route>,
    #[serde(skip)]
    hints: Vec<(&'static str, String)>,
    incomplete: bool,
}

impl Entry {
    fn new(path: &Path, text: &str, digest: [u8; 32]) -> Self {
        let doc = markdown::parse(text);
        let (offset, _, _) = markdown::frontmatter(text);
        let skip = text[..offset].bytes().filter(|&b| b == b'\n').count();
        let lines: Vec<_> = text.lines().collect();
        let mut routes = Vec::new();
        let mut chunks = Vec::new();
        let mut incomplete = !doc.problems.is_empty();
        if let Some(Ok(rows)) = &doc.index {
            for row in rows {
                if let Ok(markdown::Target::Local {
                    path: target,
                    anchor,
                }) = markdown::resolve(path, &row.target)
                {
                    if target != path && scope::markdown(&target) && !scope::in_archive(&target) {
                        if let Some(line) = lines.get(row.line.saturating_sub(1)) {
                            routes.push(Route {
                                target,
                                anchor,
                                text: find::normalize(line),
                            });
                        }
                    }
                }
            }
        } else {
            // Split at real parsed Markdown headings, not lines inside code fences.
            let mut boundaries: Vec<(usize, String, String)> = Vec::new();
            let mut hierarchy: Vec<(u8, String)> = Vec::new();
            for h in &doc.headings {
                while hierarchy.last().is_some_and(|(level, _)| *level >= h.level) {
                    hierarchy.pop();
                }
                hierarchy.push((h.level, h.title.clone()));
                let title = hierarchy
                    .iter()
                    .map(|(_, s)| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                boundaries.push((h.line.saturating_sub(1), h.anchor.clone(), title));
            }
            if boundaries.first().is_none_or(|b| b.0 > skip) {
                boundaries.insert(0, (skip, String::new(), String::new()));
            }
            for (i, (start, anchor, title)) in boundaries.iter().enumerate() {
                let end = boundaries
                    .get(i + 1)
                    .map_or(lines.len(), |b| b.0)
                    .min(lines.len());
                let mut pos = (*start).max(skip).min(end);
                // Avoid empty headings and whitespace-only snippets when a heading
                // just introduces subsections. Heading context is indexed on children.
                let meaningful = lines[pos..end].iter().any(|line| {
                    let s = line.trim();
                    !s.is_empty() && !s.starts_with('#')
                });
                if !meaningful && end < lines.len() {
                    continue;
                }
                while pos < end {
                    while pos < end && lines[pos].trim().is_empty() {
                        pos += 1;
                    }
                    if pos == end {
                        break;
                    }
                    if lines[pos].chars().count() > CHUNK_CHARS {
                        // A line can contain a large table cell or a long
                        // paragraph. Index every bounded fragment, with overlap
                        // to retain words crossing a boundary. Each fragment
                        // retains the actual source line and is an excerpt.
                        let mut tail = lines[pos];
                        while !tail.is_empty() {
                            if chunks.len() >= MAX_CHUNKS {
                                incomplete = true;
                                break;
                            }
                            const FRAGMENT_CHARS: usize = 720;
                            const OVERLAP_CHARS: usize = 96;
                            let (fragment, cut) = scope::clip(tail, FRAGMENT_CHARS);
                            if !fragment.trim().is_empty() {
                                chunks.push(Chunk {
                                    first: pos + 1,
                                    last: pos + 1,
                                    anchor: anchor.clone(),
                                    title: title.clone(),
                                    text: fragment.to_owned(),
                                    normalized: find::normalize(fragment),
                                    clipped: true,
                                });
                            }
                            if !cut {
                                break;
                            }
                            let advance = tail
                                .char_indices()
                                .nth(FRAGMENT_CHARS - OVERLAP_CHARS)
                                .map(|(byte, _)| byte)
                                .unwrap_or(tail.len());
                            tail = &tail[advance..];
                        }
                        pos += 1;
                        if incomplete && chunks.len() >= MAX_CHUNKS {
                            break;
                        }
                        continue;
                    }
                    let first = pos;
                    let mut body = String::new();
                    let mut chars = 0;
                    let mut clipped = false;
                    while pos < end && pos - first < CHUNK_LINES {
                        let line = lines[pos];
                        let count = line.chars().count();
                        let sep = usize::from(pos > first);
                        if pos > first && chars + sep + count > CHUNK_CHARS {
                            break;
                        }
                        if sep > 0 {
                            body.push('\n');
                        }
                        let (part, cut) =
                            scope::clip(line, CHUNK_CHARS.saturating_sub(chars + sep));
                        body.push_str(part);
                        chars += sep + part.chars().count();
                        pos += 1;
                        clipped |= cut;
                        if cut {
                            incomplete = true;
                            break;
                        }
                    }
                    if pos == first {
                        pos += 1;
                        continue;
                    }
                    if !body.trim().is_empty() {
                        chunks.push(Chunk {
                            first: first + 1,
                            last: pos,
                            anchor: anchor.clone(),
                            title: title.clone(),
                            normalized: find::normalize(&body),
                            text: body,
                            clipped,
                        });
                    }
                    if chunks.len() >= MAX_CHUNKS {
                        incomplete = true;
                        break;
                    }
                }
                if chunks.len() >= MAX_CHUNKS {
                    break;
                }
            }
        }
        let hints = metadata::hints(&doc.metadata);
        Self {
            digest,
            doc,
            chunks,
            routes,
            hints,
            incomplete,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Node {
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
}

impl Node {
    fn new(path: &Path, anchor: &str) -> Self {
        Self {
            path: scope::display(path),
            anchor: anchor.to_owned(),
        }
    }
    pub fn label(&self) -> String {
        if self.anchor.is_empty() {
            self.path.clone()
        } else {
            format!("{}#{}", self.path, self.anchor)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    DependsOn,
    Link,
    CodeRef,
    Contains,
    Catalog,
}

impl Relation {
    pub fn name(self) -> &'static str {
        match self {
            Self::DependsOn => "depends_on",
            Self::Link => "link",
            Self::CodeRef => "code_ref",
            Self::Contains => "contains",
            Self::Catalog => "catalog",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Edge {
    pub from: Node,
    pub to: Node,
    pub kind: Relation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

#[derive(Default)]
struct Graph {
    edges: BTreeSet<Edge>,
    incomplete: bool,
}

impl Graph {
    fn insert(&mut self, edge: Edge) {
        if self.edges.len() >= MAX_EDGES {
            self.incomplete = true;
            return;
        }
        self.edges.insert(edge);
    }
    fn build(entries: &BTreeMap<PathBuf, Entry>, project: &scope::Project) -> Self {
        let mut graph = Self::default();
        let mut ids: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for (path, entry) in entries {
            if let Some(id) = entry.doc.metadata.get("id").and_then(markdown::scalar) {
                ids.entry(id).or_default().push(path.clone());
            }
        }
        for (path, entry) in entries {
            let base = Node::new(path, "");
            for h in &entry.doc.headings {
                graph.insert(Edge {
                    from: base.clone(),
                    to: Node::new(path, &h.anchor),
                    kind: Relation::Contains,
                    line: Some(h.line),
                });
            }
            for link in &entry.doc.links {
                if link.image {
                    continue;
                }
                let Ok(markdown::Target::Local {
                    path: target,
                    anchor,
                }) = markdown::resolve(path, &link.target)
                else {
                    continue;
                };
                let Some(target_entry) = entries.get(&target) else {
                    continue;
                };
                if !anchor.is_empty() && !target_entry.doc.anchors.contains(&anchor) {
                    continue;
                }
                let catalog = entry
                    .doc
                    .index
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .is_some_and(|rows| {
                        rows.iter()
                            .any(|r| r.line == link.line && r.target == link.target)
                    });
                let source_anchor = entry
                    .doc
                    .headings
                    .iter()
                    .rev()
                    .find(|h| h.line <= link.line && h.end_line >= link.line)
                    .map_or("", |h| h.anchor.as_str());
                let from = if catalog {
                    base.clone()
                } else {
                    Node::new(path, source_anchor)
                };
                let to = Node::new(&target, &anchor);
                if from == to {
                    continue;
                }
                graph.insert(Edge {
                    from,
                    to,
                    kind: if catalog {
                        Relation::Catalog
                    } else {
                        Relation::Link
                    },
                    line: Some(link.line),
                });
            }
            for (field, value) in &entry.hints {
                if *field == "depends_on" {
                    if let Some(paths) = ids.get(value) {
                        // Ambiguous IDs never create invented graph connections.
                        if paths.len() == 1 && paths[0] != *path {
                            graph.insert(Edge {
                                from: base.clone(),
                                to: Node::new(&paths[0], ""),
                                kind: Relation::DependsOn,
                                line: None,
                            });
                        }
                    }
                } else if *field == "code_refs" {
                    if let Ok(target) = metadata::code_path(value) {
                        if !project.is_excluded(&target) {
                            // This edge is a declaration, not an inferred code dependency.
                            // The referenced source is never opened by the graph.
                            graph.insert(Edge {
                                from: base.clone(),
                                to: Node::new(&target, ""),
                                kind: Relation::CodeRef,
                                line: None,
                            });
                        }
                    }
                }
            }
        }
        graph
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RefreshStats {
    pub files_scanned: usize,
    pub bytes_read: usize,
    pub reused: usize,
    pub changed: usize,
    pub removed: usize,
    pub chunks: usize,
    pub graph_edges: usize,
    pub scan_limited: bool,
    pub incomplete_documents: usize,
    pub clipped_documents: usize,
    pub parse_problem_documents: usize,
    pub graph_limited: bool,
    pub read_problems: usize,
    pub refresh_ms: f64,
    pub persistent: bool,
    pub restored: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GraphResult {
    pub node: Node,
    pub total: usize,
    pub relations: Vec<Edge>,
    pub truncated: bool,
    pub incomplete: bool,
    pub index: RefreshStats,
}

#[derive(Debug, Serialize)]
pub struct IndexedResult {
    #[serde(flatten)]
    pub result: find::FindResult,
    pub index: RefreshStats,
}

struct Fields {
    owner: Field,
    slot: Field,
    kind: Field,
    body: Field,
    title: Field,
    hints: Field,
    dependencies: Field,
}

pub struct Engine {
    project: scope::Project,
    _index: Index,
    writer: IndexWriter<TantivyDocument>,
    reader: IndexReader,
    fields: Fields,
    entries: BTreeMap<PathBuf, Entry>,
    graph: Graph,
    stats: RefreshStats,
    problems: Vec<String>,
    incomplete: bool,
    restored: usize,
    cache_note: Option<String>,
    // Dropped after the writer and reader release the index files.
    persistent: Option<persistent::Persistent>,
}

fn error(e: impl std::fmt::Display) -> String {
    format!("index: {e}")
}

impl Engine {
    pub fn new(project: scope::Project) -> Result<Self, String> {
        Self::with_cache(project, None)
    }

    pub fn with_cache(project: scope::Project, cache: Option<&Path>) -> Result<Self, String> {
        let mut builder = Schema::builder();
        let fields = Fields {
            owner: builder.add_text_field("owner", STRING | STORED),
            slot: builder.add_u64_field("slot", STORED),
            kind: builder.add_u64_field("kind", STORED),
            body: builder.add_text_field("body", TEXT),
            title: builder.add_text_field("title", TEXT),
            hints: builder.add_text_field("hints", TEXT),
            dependencies: builder.add_text_field("dependencies", TEXT),
        };
        let schema = builder.build();
        let (persistent, index, entries, reset, cache_note) = if let Some(base) = cache {
            match persistent::Persistent::open(base, &project, schema.clone()) {
                Ok((state, index, entries, reset)) => (Some(state), index, entries, reset, None),
                Err(e) => (
                    None,
                    Index::create_in_ram(schema),
                    BTreeMap::new(),
                    false,
                    Some(e),
                ),
            }
        } else {
            (
                None,
                Index::create_in_ram(schema),
                BTreeMap::new(),
                false,
                None,
            )
        };
        let restored = entries.len();
        let mut writer = index
            .writer_with_num_threads(1, 24_000_000)
            .map_err(error)?;
        if reset {
            writer.delete_all_documents().map_err(error)?;
            writer.commit().map_err(error)?;
        }
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(error)?;
        Ok(Self {
            project,
            _index: index,
            writer,
            reader,
            fields,
            entries,
            graph: Graph::default(),
            stats: RefreshStats::default(),
            problems: Vec::new(),
            incomplete: false,
            restored,
            cache_note,
            persistent,
        })
    }

    fn add_entry(&self, path: &Path, entry: &Entry) -> Result<(), String> {
        let f = &self.fields;
        let owner = scope::display(path);
        let path_text = find::normalize(&owner);
        let mut hints = String::new();
        let mut deps = String::new();
        for (field, value) in &entry.hints {
            let dst = if *field == "depends_on" {
                &mut deps
            } else {
                &mut hints
            };
            dst.push(' ');
            dst.push_str(&find::normalize(value));
        }
        for (i, chunk) in entry.chunks.iter().enumerate() {
            let mut doc = TantivyDocument::default();
            doc.add_text(f.owner, &owner);
            doc.add_u64(f.slot, i as u64);
            doc.add_u64(f.kind, 0);
            doc.add_text(f.body, &chunk.normalized);
            doc.add_text(
                f.title,
                format!("{} {}", path_text, find::normalize(&chunk.title)),
            );
            if i == 0 {
                doc.add_text(f.hints, &hints);
                doc.add_text(f.dependencies, &deps);
            }
            self.writer.add_document(doc).map_err(error)?;
        }
        for (i, route) in entry.routes.iter().enumerate() {
            let mut doc = TantivyDocument::default();
            doc.add_text(f.owner, &owner);
            doc.add_u64(f.slot, i as u64);
            doc.add_u64(f.kind, 1);
            doc.add_text(f.hints, &route.text);
            self.writer.add_document(doc).map_err(error)?;
        }
        Ok(())
    }

    pub fn refresh(&mut self, max_files: usize) -> Result<RefreshStats, String> {
        let started = Instant::now();
        let inventory = self.project.inventory(false);
        let mut stats = RefreshStats {
            persistent: self.persistent.is_some(),
            restored: self.restored,
            cache_note: self.cache_note.clone(),
            ..Default::default()
        };
        let mut problems = inventory.problems;
        let mut incomplete = false;
        let mut seen = BTreeSet::new();
        let mut chunks = 0usize;
        // A content hash is deliberately checked on every call, even if the
        // filesystem timestamp is unchanged. No stale mtime-only shortcuts.
        for path in inventory
            .paths
            .into_iter()
            .take(max_files.saturating_add(1))
        {
            if stats.files_scanned >= max_files {
                stats.scan_limited = true;
                incomplete = true;
                break;
            }
            let text = match self.project.read(&path) {
                Ok(text) => text,
                Err(e) => {
                    problems.push(e);
                    continue;
                }
            };
            stats.files_scanned += 1;
            stats.bytes_read = stats.bytes_read.saturating_add(text.len());
            if stats.bytes_read > MAX_BYTES {
                stats.scan_limited = true;
                incomplete = true;
                break;
            }
            let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
            let unchanged = self
                .entries
                .get(&path)
                .is_some_and(|old| old.digest == digest);
            let count = if unchanged {
                let entry = &self.entries[&path];
                entry.chunks.len() + entry.routes.len()
            } else {
                let entry = Entry::new(&path, &text, digest);
                let count = entry.chunks.len() + entry.routes.len();
                if chunks.saturating_add(count) > MAX_CHUNKS {
                    stats.scan_limited = true;
                    incomplete = true;
                    break;
                }
                if self.entries.contains_key(&path) {
                    self.writer.delete_term(Term::from_field_text(
                        self.fields.owner,
                        &scope::display(&path),
                    ));
                }
                self.add_entry(&path, &entry)?;
                self.entries.insert(path.clone(), entry);
                stats.changed += 1;
                count
            };
            if chunks.saturating_add(count) > MAX_CHUNKS {
                stats.scan_limited = true;
                incomplete = true;
                break;
            }
            chunks += count;
            if unchanged {
                stats.reused += 1;
            }
            let entry = &self.entries[&path];
            stats.incomplete_documents += usize::from(entry.incomplete);
            stats.clipped_documents += usize::from(entry.chunks.iter().any(|c| c.clipped));
            stats.parse_problem_documents += usize::from(!entry.doc.problems.is_empty());
            incomplete |= entry.incomplete;
            seen.insert(path);
        }
        let removed: Vec<_> = self
            .entries
            .keys()
            .filter(|p| !seen.contains(*p))
            .cloned()
            .collect();
        for path in removed {
            self.writer.delete_term(Term::from_field_text(
                self.fields.owner,
                &scope::display(&path),
            ));
            self.entries.remove(&path);
            stats.removed += 1;
        }
        if stats.changed + stats.removed > 0 {
            self.writer.commit().map_err(error)?;
            self.reader.reload().map_err(error)?;
            if let Some(persistent) = &self.persistent {
                if let Err(e) = persistent.save(&self._index, &self.entries) {
                    self.cache_note = Some(e.clone());
                    stats.cache_note = Some(e);
                }
            }
        }
        if stats.changed + stats.removed > 0 || self.restored > 0 {
            self.graph = Graph::build(&self.entries, &self.project);
        }
        self.restored = 0;
        stats.chunks = chunks;
        stats.graph_edges = self.graph.edges.len();
        stats.refresh_ms = started.elapsed().as_secs_f64() * 1000.0;
        stats.graph_limited = self.graph.incomplete;
        stats.read_problems = problems.len();
        incomplete |= self.graph.incomplete || !problems.is_empty();
        problems.truncate(20);
        self.problems = problems;
        self.incomplete = incomplete;
        self.stats = stats.clone();
        Ok(stats)
    }

    fn terms(query: &str) -> Vec<lexicon::Concept> {
        lexicon::concepts(query)
    }

    fn query(&self, terms: &[lexicon::Concept], minimum: usize) -> BooleanQuery {
        let f = &self.fields;
        let clauses = terms
            .iter()
            .map(|concept| {
                let fields = [
                    (f.body, 1.0),
                    (f.title, 1.35),
                    (f.hints, 2.5),
                    (f.dependencies, 0.65),
                ];
                let any = concept
                    .alternatives
                    .iter()
                    .flat_map(|word| {
                        let boost = if concept.originals.contains(word) {
                            1.0
                        } else {
                            0.8
                        };
                        fields.into_iter().map(move |(field, weight)| {
                            let tq = TermQuery::new(
                                Term::from_field_text(field, word),
                                IndexRecordOption::WithFreqs,
                            );
                            (
                                Occur::Should,
                                Box::new(BoostQuery::new(Box::new(tq), weight * boost))
                                    as Box<dyn Query>,
                            )
                        })
                    })
                    .collect();
                (
                    Occur::Should,
                    Box::new(BooleanQuery::new(any)) as Box<dyn Query>,
                )
            })
            .collect();
        BooleanQuery::with_minimum_required_clauses(clauses, minimum)
    }

    fn relevant_chunk(
        entry: &Entry,
        anchor: &str,
        query: &str,
        terms: &[lexicon::Concept],
    ) -> Option<usize> {
        let phrase = find::normalize(query);
        entry
            .chunks
            .iter()
            .enumerate()
            .filter(|(_, c)| anchor.is_empty() || c.anchor == anchor)
            .max_by(|(ai, a), (bi, b)| {
                let score = |c: &Chunk| {
                    let tokens: BTreeSet<_> = c.normalized.split_whitespace().collect();
                    let count = terms.iter().filter(|t| t.matches(&tokens)).count();
                    (
                        usize::from(!phrase.is_empty() && c.normalized.contains(&phrase)),
                        count,
                    )
                };
                score(a).cmp(&score(b)).then_with(|| bi.cmp(ai))
            })
            .map(|(i, _)| i)
    }

    fn metadata_match(entry: &Entry, query: &str, terms: &[lexicon::Concept]) -> Option<String> {
        let phrase = find::normalize(query);
        entry
            .hints
            .iter()
            .filter_map(|(field, value)| {
                let normalized = find::normalize(value);
                let exact = !phrase.is_empty() && normalized == phrase;
                let words: BTreeSet<_> = normalized.split_whitespace().collect();
                let all = !terms.is_empty() && terms.iter().all(|t| t.matches(&words));
                if exact || all {
                    let (value, clipped) = scope::clip(value, 240);
                    Some((
                        (*field != "depends_on", exact),
                        format!(
                            "{field}: {value}{}",
                            if clipped { " [clipped]" } else { "" }
                        ),
                    ))
                } else {
                    None
                }
            })
            .max_by_key(|(rank, _)| *rank)
            .map(|(_, hint)| hint)
    }

    /// Choose a contiguous window around the strongest query evidence when
    /// a section cannot fit in the response budget. Never splice lines or
    /// invent a line range. For metadata-only matches keep the first excerpt.
    fn excerpt_start(
        chunk: &Chunk,
        max_chars: usize,
        query: &str,
        terms: &[lexicon::Concept],
    ) -> usize {
        if chunk.text.chars().count() <= max_chars || terms.is_empty() {
            return 0;
        }
        let lines: Vec<_> = chunk.text.split('\n').collect();
        let phrase = find::normalize(query);
        let mut best = (0usize, false, 0usize);
        let mut start = 0usize;
        for i in 0..lines.len() {
            if lines[i].trim().is_empty() {
                continue;
            }
            let mut used = 0usize;
            let mut covered = BTreeSet::new();
            let mut exact = false;
            let mut count = 0usize;
            for (j, line) in lines.iter().enumerate().skip(i) {
                let sep = usize::from(j > i);
                let remain = max_chars.saturating_sub(used + sep);
                if remain == 0 {
                    break;
                }
                let (part, cut) = scope::clip(line, remain);
                if cut && j > i {
                    break;
                }
                let normalized = find::normalize(part);
                let words: BTreeSet<_> = normalized.split_whitespace().collect();
                for (term_index, term) in terms.iter().enumerate() {
                    if term.matches(&words) {
                        covered.insert(term_index);
                    }
                }
                exact |= !phrase.is_empty() && normalized.contains(&phrase);
                used += sep + part.chars().count();
                count += 1;
                if cut {
                    break;
                }
            }
            let score = (covered.len(), exact, count);
            if !covered.is_empty() && score > best {
                best = score;
                start = i;
            }
        }
        start
    }

    fn evidence(
        &self,
        path: &Path,
        slot: usize,
        max_chars: usize,
        metadata_hint: Option<String>,
        index_hint: bool,
        relation_hint: Option<String>,
        query: &str,
        terms: &[lexicon::Concept],
    ) -> Option<find::Evidence> {
        let chunk = self.entries.get(path)?.chunks.get(slot)?;
        let offset = Self::excerpt_start(chunk, max_chars, query, terms);
        let mut result = String::new();
        let mut end = (chunk.first + offset).saturating_sub(1);
        let mut used = 0;
        let mut truncated = chunk.clipped || offset > 0;
        for (i, line) in chunk.text.split('\n').skip(offset).enumerate() {
            let sep = usize::from(i > 0);
            let remain = max_chars.saturating_sub(used + sep);
            if remain == 0 {
                truncated = true;
                break;
            }
            let (part, cut) = scope::clip(line, remain);
            if cut && i > 0 {
                truncated = true;
                break;
            }
            if sep > 0 {
                result.push('\n');
            }
            result.push_str(part);
            used += sep + part.chars().count();
            end = chunk.first + offset + i;
            if cut {
                truncated = true;
                break;
            }
        }
        Some(find::Evidence {
            path: scope::display(path),
            start_line: chunk.first + offset,
            end_line: end,
            text: result,
            truncated: truncated || end < chunk.last,
            index_hint,
            metadata_hint,
            relation_hint,
            match_note: None,
        })
    }

    fn expand(
        &self,
        seeds: &[find::Evidence],
        query: &str,
        terms: &[lexicon::Concept],
        related: usize,
        max_chars: usize,
    ) -> Vec<find::Evidence> {
        if related == 0 {
            return Vec::new();
        }
        let mut seen: BTreeSet<String> = seeds.iter().map(|h| h.path.clone()).collect();
        let mut result = Vec::new();
        // Explicit, one-hop relations only. Do not expand hub/catalog edges,
        // sections contained in the same document, or source-code contents.
        for seed in seeds {
            for edge in &self.graph.edges {
                if !matches!(edge.kind, Relation::DependsOn | Relation::Link) {
                    continue;
                }
                let target = if edge.from.path == seed.path {
                    &edge.to
                } else if edge.to.path == seed.path {
                    &edge.from
                } else {
                    continue;
                };
                if seen.contains(&target.path) {
                    continue;
                }
                let path = Path::new(&target.path);
                let Some(entry) = self.entries.get(path) else {
                    continue;
                };
                let Some(slot) = Self::relevant_chunk(entry, &target.anchor, query, terms) else {
                    continue;
                };
                let hint = format!(
                    "{} --{}--> {}",
                    edge.from.label(),
                    edge.kind.name(),
                    edge.to.label()
                );
                if let Some(hit) =
                    self.evidence(path, slot, max_chars, None, false, Some(hint), query, terms)
                {
                    seen.insert(target.path.clone());
                    result.push(hit);
                    if result.len() >= related {
                        return result;
                    }
                }
            }
        }
        result
    }

    pub fn search(
        &self,
        queries: &[String],
        limit: usize,
        max_chars: usize,
        related: usize,
    ) -> Result<IndexedResult, String> {
        let searcher = self.reader.searcher();
        let f = &self.fields;
        let mut groups = Vec::new();
        for query in queries {
            let terms = Self::terms(query);
            let mut best: BTreeMap<PathBuf, (f32, usize, bool, Option<String>)> = BTreeMap::new();
            let mut partial = false;
            if !terms.is_empty() {
                let minimum = terms.len();
                let top_limit = (limit * 32).clamp(64, 320);
                let mut top = searcher
                    .search(
                        &self.query(&terms, minimum),
                        &TopDocs::with_limit(top_limit),
                    )
                    .map_err(error)?;
                // Strict concept coverage first. Never reduce two concepts
                // to one; relaxed matches remain explicitly marked candidates.
                let relaxed = (minimum * 2).div_ceil(3).max(2);
                if top.is_empty() && relaxed < minimum {
                    partial = true;
                    top = searcher
                        .search(
                            &self.query(&terms, relaxed),
                            &TopDocs::with_limit(top_limit),
                        )
                        .map_err(error)?;
                }
                let broader = minimum.div_ceil(2).max(2);
                if top.is_empty() && broader < relaxed {
                    partial = true;
                    top = searcher
                        .search(
                            &self.query(&terms, broader),
                            &TopDocs::with_limit(top_limit),
                        )
                        .map_err(error)?;
                }
                let phrase = find::normalize(query);
                for (score, address) in top {
                    let stored: TantivyDocument = searcher.doc(address).map_err(error)?;
                    let Some(owner) = stored.get_first(f.owner).and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(slot) = stored
                        .get_first(f.slot)
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize)
                    else {
                        continue;
                    };
                    let Some(kind) = stored.get_first(f.kind).and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let Some(entry) = self.entries.get(Path::new(owner)) else {
                        continue;
                    };
                    let (path, slot, route) = if kind == 1 {
                        let Some(route) = entry.routes.get(slot) else {
                            continue;
                        };
                        let Some(target) = self.entries.get(&route.target) else {
                            continue;
                        };
                        let Some(slot) = Self::relevant_chunk(target, &route.anchor, query, &terms)
                        else {
                            continue;
                        };
                        (route.target.clone(), slot, true)
                    } else {
                        (PathBuf::from(owner), slot, false)
                    };
                    let Some(target) = self.entries.get(&path) else {
                        continue;
                    };
                    let Some(chunk) = target.chunks.get(slot) else {
                        continue;
                    };
                    let hint = Self::metadata_match(target, query, &terms);
                    let text = format!(
                        "{} {} {}",
                        chunk.normalized,
                        find::normalize(&chunk.title),
                        find::normalize(&scope::display(&path))
                    );
                    let tokens: BTreeSet<_> = text.split_whitespace().collect();
                    let mut rank = score
                        + 3.0 * terms.iter().filter(|t| t.matches(&tokens)).count() as f32
                        + 0.25 * terms.iter().filter(|t| t.literal(&tokens)).count() as f32;
                    if !phrase.is_empty() && chunk.normalized.contains(&phrase) {
                        rank += 5.0;
                    }
                    if hint.as_ref().is_some_and(|h| !h.starts_with("depends_on:")) && slot == 0 {
                        rank += 8.0;
                    }
                    if route {
                        rank += 2.0;
                    }
                    if best
                        .get(&path)
                        .is_none_or(|old| rank > old.0 || (rank == old.0 && slot < old.1))
                    {
                        best.insert(path, (rank, slot, route, hint));
                    }
                }
            }
            let count = best.len();
            let mut ranked: Vec<_> = best.into_iter().collect();
            ranked.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0).then_with(|| a.0.cmp(&b.0)));
            let mut hits: Vec<_> = ranked
                .into_iter()
                .take(limit)
                .filter_map(|(path, (_, slot, route, hint))| {
                    let mut hit =
                        self.evidence(&path, slot, max_chars, hint, route, None, query, &terms)?;
                    let text = find::normalize(&hit.text);
                    let tokens: BTreeSet<_> = text.split_whitespace().collect();
                    let missing: Vec<_> = terms.iter().filter(|t| !t.matches(&tokens)).collect();
                    if !missing.is_empty() {
                        let list = missing.iter().take(6)
                            .map(|t| t.originals.join("/"))
                            .collect::<Vec<_>>().join(", ");
                        let more = if missing.len() > 6 { ", …" } else { "" };
                        hit.match_note = Some(format!(
                            "partial evidence; terms not in excerpt: {list}{more}; refine missing evidence"
                        ));
                    } else if partial {
                        hit.match_note = Some("partial lexical match; verify evidence".into());
                    } else if terms
                        .iter()
                        .any(|t| t.matches(&tokens) && !t.literal(&tokens))
                    {
                        hit.match_note =
                            Some("technical vocabulary match (PT/EN); verify meaning".into());
                    }
                    Some(hit)
                })
                .collect();
            let extra = self.expand(&hits, query, &terms, related, max_chars);
            hits.extend(extra);
            groups.push(find::Group {
                query: query.clone(),
                candidates: count,
                hits,
            });
        }
        Ok(IndexedResult {
            result: find::FindResult {
                groups,
                files_read: self.stats.files_scanned,
                // Plain lexical retrieval does not depend on the relationship graph.
                // A graph-only cap is relevant only when expanding related evidence.
                incomplete: self.stats.scan_limited
                    || self.stats.incomplete_documents > 0
                    || self.stats.read_problems > 0
                    || (related > 0 && self.stats.graph_limited),
                problem_count: self.stats.read_problems,
                problems: self.problems.iter().take(5).cloned().collect(),
            },
            index: self.stats.clone(),
        })
    }

    pub fn relations(
        &self,
        file: &Path,
        anchor: Option<&str>,
        limit: usize,
    ) -> Result<GraphResult, String> {
        let path = scope::relative(file)?;
        let node = Node::new(&path, anchor.unwrap_or_default().trim_start_matches('#'));
        if self.project.is_excluded(&path) || scope::in_archive(&path) {
            return Err("excluded graph node".into());
        }
        let matches =
            |n: &Node| n.path == node.path && (node.anchor.is_empty() || n.anchor == node.anchor);
        let mut relations = Vec::new();
        let mut total = 0;
        for edge in &self.graph.edges {
            if matches(&edge.from) || matches(&edge.to) {
                total += 1;
                if relations.len() < limit {
                    relations.push(edge.clone());
                }
            }
        }
        if total == 0 {
            let known = self
                .entries
                .get(&path)
                .is_some_and(|e| node.anchor.is_empty() || e.doc.anchors.contains(&node.anchor));
            if !known {
                return Err("graph node not found in current documentation scope".into());
            }
        }
        Ok(GraphResult {
            node,
            total,
            relations,
            truncated: total > limit,
            incomplete: self.incomplete,
            index: self.stats.clone(),
        })
    }
}

// Explicit and conservative potential-impact report. Never modifies docs.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct ImpactReason {
    pub changed: String,
    pub relation: String,
    pub via: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}
#[derive(Debug, Serialize)]
pub struct ImpactFinding {
    pub path: String,
    pub reasons: Vec<ImpactReason>,
}
#[derive(Debug, Serialize)]
pub struct ImpactReport {
    pub changed: Vec<String>,
    pub findings: Vec<ImpactFinding>,
    pub total: usize,
    pub incomplete: bool,
    pub truncated: bool,
    pub source_analysis: crate::code::CodeReport,
}
impl Engine {
    pub fn impact(
        &self,
        changed: &[PathBuf],
        limit: usize,
        depth: usize,
    ) -> Result<ImpactReport, String> {
        if changed.len() > 32 || !(1..=100).contains(&limit) || depth > 3 {
            return Err(
                "impact requires at most 32 changed paths, limit 1..100, depth 0..3".into(),
            );
        }
        let paths: BTreeSet<_> = changed
            .iter()
            .map(|p| {
                let p = scope::relative(p)?;
                if p.as_os_str().is_empty() || self.project.is_excluded(&p) || scope::in_archive(&p)
                {
                    return Err(format!("excluded changed path: {}", scope::display(&p)));
                }
                Ok(p)
            })
            .collect::<Result<_, String>>()?;
        let changed: Vec<_> = paths.iter().map(|p| scope::display(p)).collect();
        let code_paths: Vec<_> = paths
            .iter()
            .filter(|p| crate::code::supported(p))
            .cloned()
            .collect();
        let source_analysis = if code_paths.is_empty() {
            crate::code::CodeReport {
                files: Vec::new(),
                unavailable: Vec::new(),
                incomplete: false,
            }
        } else {
            crate::code::inspect(&self.project, &code_paths, 300)?
        };
        let mut found: BTreeMap<String, BTreeSet<ImpactReason>> = BTreeMap::new();
        let mut incomplete = self.incomplete || source_analysis.incomplete;
        let add = |found: &mut BTreeMap<String, BTreeSet<ImpactReason>>,
                   path: String,
                   reason: ImpactReason| {
            let list = found.entry(path).or_default();
            if list.len() < 16 {
                list.insert(reason);
            }
        };
        for edge in &self.graph.edges {
            if edge.kind == Relation::CodeRef && changed.contains(&edge.to.path) {
                add(
                    &mut found,
                    edge.from.path.clone(),
                    ImpactReason {
                        changed: edge.to.path.clone(),
                        relation: "declared_code_ref".into(),
                        via: edge.to.label(),
                        line: edge.line,
                    },
                );
            }
        }
        // Bound the mention join by indexing extracted declarations once.
        let mut symbols =
            BTreeMap::<&str, Vec<(&crate::code::CodeFile, &crate::code::Symbol)>>::new();
        for file in &source_analysis.files {
            for symbol in &file.symbols {
                symbols
                    .entry(&symbol.name)
                    .or_default()
                    .push((file, symbol));
            }
        }
        let mut mention_matches = 0usize;
        // Source hyperlinks and inline-code symbol mentions are independent
        // evidence. Mentions are candidates, never semantic dependency claims.
        for (path, entry) in &self.entries {
            if entry.doc.index.as_ref().is_some_and(|i| i.is_ok()) {
                continue;
            }
            let name = scope::display(path);
            for link in &entry.doc.links {
                if link.image {
                    continue;
                }
                if let Ok(markdown::Target::Local { path: target, .. }) =
                    markdown::resolve(path, &link.target)
                {
                    if paths.contains(&target) && !scope::markdown(&target) {
                        add(
                            &mut found,
                            name.clone(),
                            ImpactReason {
                                changed: scope::display(&target),
                                relation: "explicit_source_link".into(),
                                via: link.target.clone(),
                                line: Some(link.line),
                            },
                        );
                    }
                }
            }
            if entry.doc.code_mentions.len() >= 1000 {
                incomplete = true
            }
            for (line, raw) in &entry.doc.code_mentions {
                let text = raw.trim().trim_end_matches("()").replace("::", ".");
                if text.chars().count() < 3
                    || !text
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                {
                    continue;
                }
                let Some(matches) = symbols.get(text.rsplit('.').next().unwrap_or("")) else {
                    continue;
                };
                for (file, symbol) in matches.iter().take(16) {
                    if mention_matches >= 100_000 {
                        incomplete = true;
                        break;
                    }
                    mention_matches += 1;
                    let qualified = symbol.qualified_name.replace("::", ".");
                    add(
                        &mut found,
                        name.clone(),
                        ImpactReason {
                            changed: file.path.clone(),
                            relation: "possible_symbol_mention".into(),
                            via: format!(
                                "{raw} -> {qualified} (declaration line {})",
                                symbol.start_line
                            ),
                            line: Some(*line),
                        },
                    );
                }
                if matches.len() > 16 {
                    incomplete = true;
                }
            }
        }
        // Only propagate along explicit depends_on edges. Do not propagate
        // speculative name matches, catalog edges, or generic hyperlinks.
        let mut frontier: BTreeSet<(String, String)> = found
            .iter()
            .flat_map(|(path, reasons)| {
                reasons
                    .iter()
                    .filter(|r| r.relation != "possible_symbol_mention")
                    .map(move |r| (path.clone(), r.changed.clone()))
            })
            .collect();
        for path in &changed {
            if scope::markdown(Path::new(path)) {
                frontier.insert((path.clone(), path.clone()));
            }
        }
        let mut reverse = BTreeMap::<&str, Vec<&str>>::new();
        for edge in &self.graph.edges {
            if edge.kind == Relation::DependsOn {
                reverse
                    .entry(&edge.to.path)
                    .or_default()
                    .push(&edge.from.path);
            }
        }
        let mut visited = frontier.clone();
        for _ in 0..depth {
            let mut next = BTreeSet::new();
            for (target, origin) in &frontier {
                let Some(dependents) = reverse.get(target.as_str()) else {
                    continue;
                };
                for dependent in dependents {
                    if visited.len() >= 100_000 {
                        incomplete = true;
                        break;
                    }
                    let key = (dependent.to_string(), origin.clone());
                    if visited.insert(key.clone()) {
                        add(
                            &mut found,
                            dependent.to_string(),
                            ImpactReason {
                                changed: origin.clone(),
                                relation: "dependent_document".into(),
                                via: self
                                    .entries
                                    .get(Path::new(target))
                                    .and_then(|entry| entry.doc.metadata.get("id"))
                                    .and_then(markdown::scalar)
                                    .map_or_else(
                                        || target.clone(),
                                        |id| format!("{target} (id: {id})"),
                                    ),
                                line: None,
                            },
                        );
                        next.insert(key);
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            frontier = next;
        }
        let total = found.len();
        let mut findings: Vec<_> = found
            .into_iter()
            .map(|(path, reasons)| ImpactFinding {
                path,
                reasons: reasons.into_iter().collect(),
            })
            .collect();
        // Explicit links first, then documented dependencies, then speculative mentions.
        findings.sort_by_key(|f| {
            (
                !f.reasons.iter().any(|r| {
                    matches!(
                        r.relation.as_str(),
                        "declared_code_ref" | "explicit_source_link"
                    )
                }),
                !f.reasons.iter().any(|r| r.relation == "dependent_document"),
                f.path.clone(),
            )
        });
        findings.truncate(limit);
        Ok(ImpactReport {
            changed,
            findings,
            total,
            incomplete,
            truncated: total > limit,
            source_analysis,
        })
    }
}

/// Explicit host opt-in only. Never infer a persistent cache from a project
/// document or from model-supplied MCP arguments.
pub(crate) fn host_cache_dir(explicit: Option<PathBuf>) -> Option<PathBuf> {
    explicit.or_else(|| std::env::var_os("DOCATLAS_CACHE_DIR").map(PathBuf::from))
}

/// Single workspace/scope cache. Drop the entire index on a refresh failure
/// or scope switch rather than returning results from a previous authorization.
#[derive(Default)]
pub struct Cache {
    engine: Option<Engine>,
    symbols: Option<crate::code::SymbolIndex>,
    cache_dir: Option<PathBuf>,
}
impl Cache {
    pub fn persistent(cache_dir: Option<PathBuf>) -> Self {
        Self {
            engine: None,
            symbols: None,
            cache_dir,
        }
    }
    pub fn locate_symbols(
        &mut self,
        project: scope::Project,
        names: &[String],
        limit: usize,
    ) -> Result<crate::code::LocateReport, String> {
        if self
            .symbols
            .as_ref()
            .is_none_or(|e| e.project() != &project)
        {
            self.symbols = None;
            self.symbols = Some(crate::code::SymbolIndex::new(
                project,
                self.cache_dir.as_deref(),
            )?);
        }
        self.symbols
            .as_mut()
            .expect("symbol index")
            .locate(names, limit)
    }
    pub fn refresh(
        &mut self,
        project: scope::Project,
        max_files: usize,
    ) -> Result<&Engine, String> {
        if self.engine.as_ref().is_none_or(|e| e.project != project) {
            self.engine = None;
            self.engine = Some(Engine::with_cache(project, self.cache_dir.as_deref())?);
        }
        match self.engine.as_mut().expect("engine").refresh(max_files) {
            Ok(stats) => crate::metrics::docs_index(&stats),
            Err(e) => {
                self.engine = None;
                return Err(e);
            }
        }
        Ok(self.engine.as_ref().expect("engine"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn put(root: &Path, path: &str, text: &str) {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        put(d.path(),"docs/a.md","---\nid: alpha\naliases: [chave alfa]\ndepends_on: [beta]\ncode_refs: [src/a.rs]\n---\n# Alpha\n\n## Contract\n\nIssuer: blue.\nRotation: hourly.\nPolicy: ALPHA-731.\n\n[Beta details](b.md#rules)\n");
        put(
            d.path(),
            "docs/b.md",
            "---\nid: beta\n---\n# Beta\n\n## Rules\n\nCurrent rule BETA-243.\n",
        );
        put(
            d.path(),
            "docs/c.md",
            "# Other\n\nHourly operations blue historical records. No current policy.\n",
        );
        put(d.path(), "src/a.rs", "DO_NOT_RETURN_SOURCE");
        d
    }
    fn project(root: &Path) -> scope::Project {
        scope::Project::new(root, &[PathBuf::from("docs")], &[]).unwrap()
    }
    #[test]
    fn incremental_hash_update_delete_and_ignore() {
        let d = fixture();
        let mut e = Engine::new(project(d.path())).unwrap();
        let a = e.refresh(20).unwrap();
        assert_eq!(a.changed, 3);
        let b = e.refresh(20).unwrap();
        assert_eq!((b.changed, b.reused, b.removed), (0, 3, 0));
        let text = fs::read_to_string(d.path().join("docs/a.md")).unwrap();
        put(
            d.path(),
            "docs/a.md",
            &text.replace("ALPHA-731", "ALPHA-999"),
        );
        let c = e.refresh(20).unwrap();
        assert_eq!((c.changed, c.reused), (1, 2));
        let hits = e
            .search(&["chave alfa".into()], 1, 1000, 0)
            .unwrap()
            .result
            .groups
            .remove(0)
            .hits;
        assert!(hits[0].text.contains("ALPHA-999"), "{:?}", hits[0]);
        fs::remove_file(d.path().join("docs/b.md")).unwrap();
        put(d.path(), "docs/.ignore", "c.md\n");
        let s = e.refresh(20).unwrap();
        assert_eq!(s.removed, 2);
        let all = e
            .search(&["beta".into(), "other".into()], 3, 1000, 0)
            .unwrap();
        assert!(!all
            .result
            .groups
            .iter()
            .flat_map(|g| &g.hits)
            .any(|h| h.path == "docs/b.md" || h.path == "docs/c.md"));
        assert!(!e
            .relations(Path::new("docs/a.md"), None, 50)
            .unwrap()
            .relations
            .iter()
            .any(|r| r.to.path == "docs/b.md"));
    }
    #[test]
    fn graph_backlinks_sections_and_selective_expansion() {
        let d = fixture();
        let mut e = Engine::new(project(d.path())).unwrap();
        e.refresh(20).unwrap();
        let report = e
            .relations(Path::new("docs/b.md"), Some("rules"), 50)
            .unwrap();
        assert!(report.relations.iter().any(|r| r.kind == Relation::Link
            && r.from.path == "docs/a.md"
            && r.from.anchor == "contract"));
        let report = e.relations(Path::new("docs/b.md"), None, 50).unwrap();
        assert!(report
            .relations
            .iter()
            .any(|r| r.kind == Relation::DependsOn && r.from.path == "docs/a.md"));
        let report = e.relations(Path::new("src/a.rs"), None, 50).unwrap();
        assert!(report
            .relations
            .iter()
            .any(|r| r.kind == Relation::CodeRef && r.from.path == "docs/a.md"));
        let hit = e.search(&["chave alfa".into()], 1, 1000, 1).unwrap();
        let hits = &hit.result.groups[0].hits;
        assert_eq!(hits.len(), 2);
        assert!(hits[0].text.contains("ALPHA-731"));
        assert!(hits[1].text.contains("BETA-243"));
        assert!(hits[1].relation_hint.is_some());
        assert!(!hits.iter().any(|h| h.text.contains("DO_NOT_RETURN_SOURCE")));
        assert!(e.relations(Path::new("../secret.md"), None, 10).is_err());
    }
    #[test]
    fn scoped_cache_cannot_reuse_previous_workspace() {
        let d = fixture();
        let other = tempfile::tempdir().unwrap();
        put(
            other.path(),
            "docs/z.md",
            "# Other workspace\n\nOther fact ZETA-123.",
        );
        let mut cache = Cache::default();
        cache.refresh(project(d.path()), 20).unwrap();
        let e = cache.refresh(project(other.path()), 20).unwrap();
        let r = e.search(&["chave alfa".into()], 3, 1000, 0).unwrap();
        assert!(r.result.groups[0].hits.is_empty());
        assert_eq!(r.index.changed, 1);
    }
    #[test]
    fn long_document_returns_specific_section() {
        let d = tempfile::tempdir().unwrap();
        let mut s = String::from("# Runbook\n\n## History\n\n");
        for i in 0..1000 {
            s.push_str(&format!(
                "Old record {i}, generic procedures and metrics.\n"
            ));
        }
        s.push_str("\n## Revogação emergencial\n\nCurrent identifier: EMERG-731.\n");
        put(d.path(), "docs/ops.md", &s);
        let mut e = Engine::new(project(d.path())).unwrap();
        e.refresh(20).unwrap();
        let r = e
            .search(&["revogacao emergencial".into()], 1, 1000, 0)
            .unwrap();
        assert!(r.result.groups[0].hits[0].text.contains("EMERG-731"));
        assert!(r.result.groups[0].hits[0].start_line > 1000);
    }
}
