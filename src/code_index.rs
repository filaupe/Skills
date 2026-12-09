//! Incremental lexical file index and lazily cached Tree-sitter declarations.
//! Recheck hashes and ignore rules before every lookup; retain no source text.
use super::{
    identifier, parse, supported, LocateReport, Located, LocatedGroup, Symbol, SymbolChoice,
};
use crate::scope::{self, Project};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::fs::OpenOptions;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
const FILTER_WORDS: usize = 64;
const MAX_FILES: usize = 100_000;
const MAX_VISITED: usize = 1_000_000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_DECLARATIONS: usize = 4096;
const MAX_CACHED_DECLARATIONS: usize = 250_000;
const MAX_CACHE_AST_BYTES: usize = 64 * 1024 * 1024;
const MAX_SNAPSHOT: u64 = 128 * 1024 * 1024;
const MAX_JOURNAL_BYTES: usize = 8 * 1024 * 1024;
const MAX_JOURNAL_RECORDS: usize = 32;
const MAX_DELTA_FILES: usize = 512;
const CHECKSUM_BYTES: usize = 32;
const FORMAT: u32 = 3;
const CACHE_REFRESH_REQUIRED: &str = "persistent symbol index needs a refresh";
const CSHARP_AST_REVISION: u32 = 1;

#[derive(Debug, Default, Clone, Serialize)]
pub struct IndexStats {
    pub files: usize,
    pub reused: usize,
    pub reindexed: usize,
    pub removed: usize,
    pub skipped: usize,
    pub candidates: usize,
    pub parsed: usize,
    pub reused_asts: usize,
    pub evicted_asts: usize,
    pub restored: usize,
    pub bytes_read: u64,
    pub elapsed_ms: f64,
    pub inventory_ms: f64,
    pub processing_ms: f64,
    pub persistence_ms: f64,
    pub targeted: bool,
    pub workers: usize,
    pub persistent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_note: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Ast {
    #[serde(default)]
    revision: u32,
    symbols: Vec<Symbol>,
    incomplete: bool,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    digest: [u8; 32],
    filter: Vec<u64>,
    ast: Option<Ast>,
}

fn ast_size(ast: &Ast) -> usize {
    ast.symbols
        .iter()
        .map(|s| {
            std::mem::size_of::<Symbol>()
                + s.name.capacity()
                + s.qualified_name.capacity()
                + s.kind.capacity()
        })
        .sum()
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .filter(|s| !s.is_empty())
}
// Stable Bloom filter. Collisions can add candidates, never exclude an exact token.
fn positions(s: &str) -> [usize; 3] {
    let mut h = 0xcbf29ce484222325u64;
    for b in s.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    let h2 = (h ^ (h >> 33)).wrapping_mul(0xff51afd7ed558ccd);
    let mask = FILTER_WORDS * 64 - 1;
    [
        h as usize & mask,
        h2 as usize & mask,
        h.wrapping_add(h2.rotate_left(17)) as usize & mask,
    ]
}
fn filter(text: &str) -> Vec<u64> {
    let mut bits = vec![0; FILTER_WORDS];
    for s in tokens(text) {
        for p in positions(s) {
            bits[p / 64] |= 1u64 << (p % 64);
        }
    }
    bits
}
fn possible(bits: &[u64], s: &str) -> bool {
    bits.len() == FILTER_WORDS
        && positions(s)
            .iter()
            .all(|p| bits[p / 64] & (1u64 << (p % 64)) != 0)
}
#[derive(Serialize, Deserialize)]
struct Snapshot<E> {
    format: u32,
    key: String,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    checksum: Option<[u8; 32]>,
    entries: E,
}

fn snapshot_checksum<E: Serialize>(
    format: u32,
    key: &str,
    revision: u64,
    entries: &E,
) -> Result<[u8; 32], String> {
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &(format, key, revision, entries))
        .map_err(|e| e.to_string())?;
    Ok(digest.finalize().into())
}

#[derive(Serialize, Deserialize)]
struct Delta<E> {
    key: String,
    revision: u64,
    entries: E,
}
struct DeltaBuffer {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for DeltaBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
struct Disk {
    dir: PathBuf,
    key: String,
    records: BTreeSet<u64>,
    revision: u64,
    journal_bytes: usize,
    ready: bool,
    lock: Option<File>,
    writable: bool,
}

impl Disk {
    #[cfg(test)]
    fn open(base: &Path, project: &Project) -> Result<Self, String> {
        Self::open_mode(base, project, true)
    }

    fn open_mode(base: &Path, project: &Project, write: bool) -> Result<Self, String> {
        let base = base.canonicalize().map_err(|e| e.to_string())?;
        if scope::link_strip_prefix(&base, &project.root).is_some() {
            return Err("symbol cache must be outside the project".into());
        }
        let mut hash = Sha256::new();
        hash.update(b"docatlas-symbol-index-v1\0");
        hash.update(serde_json::to_vec(project).map_err(|e| e.to_string())?);
        let key = format!("{:x}", hash.finalize());
        let dir = base.join(format!("docatlas-symbols-v{FORMAT}-{key}"));
        crate::index_cache::private_directory(&dir, write)?;
        let lock = crate::index_cache::lock_file(&dir.join("index.lock"), write, write)?;
        let mut records = BTreeSet::new();
        for item in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let name = item.map_err(|e| e.to_string())?.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_prefix("symbols-"))
                .and_then(|name| name.strip_suffix(".delta"))
                .and_then(|number| {
                    number
                        .parse::<u64>()
                        .ok()
                        .filter(|id| *id > 0 && number == id.to_string())
                })
            {
                records.insert(id);
                if records.len() > MAX_JOURNAL_RECORDS {
                    return Err("too many symbol journal records".into());
                }
            }
        }
        Ok(Self {
            dir,
            key,
            records,
            revision: 0,
            journal_bytes: 0,
            ready: false,
            lock: Some(lock),
            writable: write,
        })
    }

    fn record_path(&self, revision: u64) -> PathBuf {
        self.dir.join(format!("symbols-{revision}.delta"))
    }

    fn load(&mut self, project: &Project) -> Result<BTreeMap<PathBuf, Entry>, String> {
        let p = self.dir.join("symbols.json");
        if self.records.is_empty()
            && fs::symlink_metadata(&p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Ok(BTreeMap::new());
        }
        crate::index_cache::check_file(&p)?;
        if fs::metadata(&p).map_err(|e| e.to_string())?.len() > MAX_SNAPSHOT {
            return Err("symbol snapshot too large".into());
        }
        let mut s: Snapshot<BTreeMap<PathBuf, Entry>> =
            serde_json::from_reader(BufReader::new(File::open(p).map_err(|e| e.to_string())?))
                .map_err(|e| e.to_string())?;
        if s.format != FORMAT || s.key != self.key || s.entries.len() > MAX_FILES {
            return Err("symbol snapshot key/format mismatch".into());
        }
        if s.checksum != Some(snapshot_checksum(s.format, &s.key, s.revision, &s.entries)?) {
            return Err("invalid symbol snapshot checksum".into());
        }
        self.revision = s.revision;
        for &id in self.records.iter().filter(|&&id| id > s.revision) {
            if self.revision.checked_add(1) != Some(id) {
                return Err("symbol journal has missing records".into());
            }
            let p = self.record_path(id);
            crate::index_cache::check_file(&p)?;
            let available = MAX_JOURNAL_BYTES - self.journal_bytes;
            let mut bytes = Vec::new();
            File::open(p)
                .map_err(|e| e.to_string())?
                .take((available + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() <= CHECKSUM_BYTES || bytes.len() > available {
                return Err("invalid symbol journal record size".into());
            }
            let (checksum, body) = bytes.split_at(CHECKSUM_BYTES);
            if checksum != &Sha256::digest(body)[..] {
                return Err("invalid symbol journal checksum".into());
            }
            let delta: Delta<BTreeMap<PathBuf, Option<Entry>>> =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            if delta.key != self.key
                || delta.revision != id
                || delta.entries.len() > MAX_DELTA_FILES
            {
                return Err("symbol journal key/revision mismatch".into());
            }
            for (path, entry) in delta.entries {
                validate_entry_path(project, &path)?;
                if let Some(entry) = entry {
                    s.entries.insert(path, entry);
                } else {
                    s.entries.remove(&path);
                }
            }
            if s.entries.len() > MAX_FILES {
                return Err("too many symbol cache entries".into());
            }
            self.revision = id;
            self.journal_bytes += bytes.len();
        }
        let mut count = 0usize;
        let mut bytes = 0usize;
        for (p, e) in &mut s.entries {
            validate_entry_path(project, p)?;
            if e.filter.len() != FILTER_WORDS {
                return Err("invalid source snapshot entry".into());
            }
            if let Some(ast) = &e.ast {
                if p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cs"))
                    && ast.revision != CSHARP_AST_REVISION
                {
                    e.ast = None;
                    continue;
                }
                count = count.saturating_add(ast.symbols.len());
                bytes = bytes.saturating_add(ast_size(ast));
                if bytes > MAX_CACHE_AST_BYTES
                    || count > MAX_CACHED_DECLARATIONS
                    || ast.symbols.len() > MAX_DECLARATIONS
                    || ast.symbols.iter().any(|s| {
                        s.start_line == 0
                            || s.end_line < s.start_line
                            || s.name.len() > 640
                            || s.qualified_name.len() > 8192
                    })
                {
                    return Err("invalid cached declaration".into());
                }
            }
        }
        self.ready = true;
        Ok(s.entries)
    }

    fn save(
        &mut self,
        entries: &BTreeMap<PathBuf, Entry>,
        changed: &BTreeSet<PathBuf>,
    ) -> Result<(), String> {
        let result = self.try_append(entries, changed).and_then(|appended| {
            if appended {
                Ok(())
            } else {
                self.save_snapshot(entries)
            }
        });
        // A failed refresh may have in-memory changes absent from the next delta.
        self.ready = result.is_ok();
        result
    }

    fn try_append(
        &mut self,
        entries: &BTreeMap<PathBuf, Entry>,
        changed: &BTreeSet<PathBuf>,
    ) -> Result<bool, String> {
        if !self.ready
            || self.records.len() >= MAX_JOURNAL_RECORDS
            || changed.len() > MAX_DELTA_FILES
        {
            return Ok(false);
        }
        let Some(limit) = (MAX_JOURNAL_BYTES - self.journal_bytes).checked_sub(CHECKSUM_BYTES)
        else {
            return Ok(false);
        };
        let Some(revision) = self.revision.checked_add(1) else {
            return Ok(false);
        };
        let delta = Delta {
            key: self.key.clone(),
            revision,
            entries: changed
                .iter()
                .map(|p| (p, entries.get(p)))
                .collect::<BTreeMap<_, _>>(),
        };
        let mut body = DeltaBuffer {
            bytes: Vec::new(),
            limit,
        };
        if let Err(e) = serde_json::to_writer(&mut body, &delta) {
            return if e.io_error_kind() == Some(io::ErrorKind::FileTooLarge) {
                Ok(false)
            } else {
                Err(e.to_string())
            };
        }
        let path = self.record_path(revision);
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(|e| e.to_string())?;
        tmp.write_all(&Sha256::digest(&body.bytes))
            .and_then(|_| tmp.write_all(&body.bytes))
            .map_err(|e| e.to_string())?;
        self.records.insert(revision);
        self.commit(tmp, &path)?;
        self.revision = revision;
        self.journal_bytes += CHECKSUM_BYTES + body.bytes.len();
        Ok(true)
    }

    fn save_snapshot(&mut self, entries: &BTreeMap<PathBuf, Entry>) -> Result<(), String> {
        let revision = self.revision.max(self.records.last().copied().unwrap_or(0));
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(|e| e.to_string())?;
        let mut writer = BufWriter::new(tmp.as_file_mut());
        serde_json::to_writer(
            &mut writer,
            &Snapshot {
                format: FORMAT,
                key: self.key.clone(),
                revision,
                checksum: Some(snapshot_checksum(FORMAT, &self.key, revision, entries)?),
                entries,
            },
        )
        .map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        drop(writer);
        if tmp.as_file().metadata().map_err(|e| e.to_string())?.len() > MAX_SNAPSHOT {
            return Err("symbol snapshot too large".into());
        }
        self.commit(tmp, &self.dir.join("symbols.json"))?;
        self.revision = revision;
        self.journal_bytes = 0;
        // The snapshot revision fences records left by interrupted compaction.
        let dir = &self.dir;
        self.records.retain(|id| {
            fs::remove_file(dir.join(format!("symbols-{id}.delta")))
                .is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
        });
        Ok(())
    }

    fn commit(&self, tmp: tempfile::NamedTempFile, path: &Path) -> Result<(), String> {
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(path).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        File::open(&self.dir)
            .and_then(|dir| dir.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn validate_entry_path(project: &Project, p: &Path) -> Result<(), String> {
    if scope::relative(p)? != p
        || project.is_excluded(p)
        || scope::in_archive(p)
        || !supported(p)
        || (!project.scopes.is_empty() && !project.scopes.iter().any(|s| p.starts_with(s)))
    {
        return Err("invalid source snapshot entry".into());
    }
    Ok(())
}
#[derive(Debug)]
struct Selection {
    name: String,
    key: String,
    file: Option<PathBuf>,
}
fn selection(project: &Project, query: &str) -> Result<Selection, String> {
    let (file, name) = if let Some((raw, name)) = query.split_once('#') {
        let file = scope::relative(Path::new(raw))?;
        if !supported(&file)
            || project.is_excluded(&file)
            || scope::in_archive(&file)
            || (!project.scopes.is_empty() && !project.scopes.iter().any(|s| file.starts_with(s)))
        {
            return Err(
                "symbol file selector must be an allowed project-relative source file".into(),
            );
        }
        (Some(file), name)
    } else {
        (None, query)
    };
    let key = identifier(name)
        .ok_or("symbol names must be identifiers or qualified identifiers (at least 2 characters)")?
        .to_owned();
    Ok(Selection {
        name: name.trim().replace("::", "."),
        key,
        file,
    })
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Rank {
    quality: u8,
    file_hint: u8,
    test_hint: u8,
}
fn normalized_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn declaration_rank(path: &Path, s: &Symbol, query: &Selection) -> Rank {
    let qualified = query.name.contains('.');
    let quality = if !qualified || s.qualified_name == query.name {
        0
    } else if s.qualified_name.ends_with(&format!(".{}", query.name)) {
        1
    } else {
        2
    };
    let stem = normalized_name(path.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
    let owner = s.qualified_name.rsplit('.').nth(1).unwrap_or("");
    let file_hint = u8::from(
        stem.is_empty()
            || (stem != normalized_name(&s.name)
                && (owner.is_empty() || stem != normalized_name(owner))),
    );
    let is_test = path.components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        matches!(
            part.as_str(),
            "test" | "tests" | "__tests__" | "spec" | "specs" | "fixtures" | "mocks" | "__mocks__"
        ) || part.contains(".test.")
            || part.contains(".spec.")
            || part.ends_with("_test.py")
    });
    Rank {
        quality,
        file_hint,
        test_hint: u8::from(is_test),
    }
}
type Ranked = (Rank, Located);
fn best(hits: &mut Vec<Ranked>, limit: usize) {
    hits.sort_by(|a, b| {
        (a.0, &a.1.path, a.1.start_line, &a.1.name).cmp(&(
            b.0,
            &b.1.path,
            b.1.start_line,
            &b.1.name,
        ))
    });
    hits.dedup_by(|a, b| {
        a.1.path == b.1.path && a.1.start_line == b.1.start_line && a.1.name == b.1.name
    });
    hits.truncate(limit);
}
fn excerpt(lines: &[&str], start: usize, end: usize, cap: usize) -> (String, usize) {
    let mut out = String::new();
    let mut last = start;
    for (i, line) in lines
        .iter()
        .enumerate()
        .skip(start.saturating_sub(1))
        .take(end.saturating_sub(start) + 1)
    {
        let room = cap.saturating_sub(out.chars().count());
        if room < 12 {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(scope::clip(line, room - 1).0);
        last = i + 1;
    }
    (out, last)
}
#[derive(Default)]
struct Work {
    entry: Option<Entry>,
    declarations: Vec<Vec<Ranked>>,
    references: Vec<Vec<Ranked>>,
    counts: Vec<[usize; 3]>,
    changed: bool,
    parsed: bool,
    reused_ast: bool,
    candidate: bool,
    incomplete: bool,
    bytes: u64,
}
#[allow(deprecated)] // fetch_update retains support for the declared Rust 1.90 MSRV.
fn process(
    project: &Project,
    path: &Path,
    old: Option<Entry>,
    names: &[String],
    queries: &[Selection],
    limit: usize,
    budget: &AtomicU64,
) -> Work {
    let mut w = Work::default();
    let Ok(meta) = project.metadata(path) else {
        w.incomplete = true;
        return w;
    };
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        w.incomplete = true;
        return w;
    }
    if budget
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            n.checked_add(meta.len()).filter(|v| *v <= MAX_TOTAL_BYTES)
        })
        .is_err()
    {
        w.incomplete = true;
        return w;
    }
    let Ok(file) = File::open(project.root.join(path)) else {
        w.incomplete = true;
        return w;
    };
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    if file
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        w.incomplete = true;
        return w;
    }
    w.bytes = bytes.len() as u64;
    if w.bytes > MAX_FILE_BYTES
        || (w.bytes > meta.len()
            && budget
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                    n.checked_add(w.bytes - meta.len())
                        .filter(|v| *v <= MAX_TOTAL_BYTES)
                })
                .is_err())
    {
        w.incomplete = true;
        return w;
    }
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let Ok(text) = std::str::from_utf8(&bytes) else {
        w.incomplete = true;
        return w;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entry = match old {
        Some(e) if e.digest == digest => e,
        _ => {
            w.changed = true;
            Entry {
                digest,
                filter: filter(text),
                ast: None,
            }
        }
    };
    // One token pass for all possible query keys, rather than one scan per key.
    let possible_keys: Vec<_> = queries
        .iter()
        .enumerate()
        .filter(|(_, q)| {
            q.file.as_ref().is_none_or(|p| p == path)
                && possible(&entry.filter, &q.key)
                && text.contains(q.key.as_str())
        })
        .map(|(i, _)| i)
        .collect();
    let mut active = Vec::new();
    if !possible_keys.is_empty() {
        for token in tokens(text) {
            for &i in &possible_keys {
                if token == queries[i].key && !active.contains(&i) {
                    active.push(i);
                }
            }
            if active.len() == possible_keys.len() {
                break;
            }
        }
    }
    if active.is_empty() {
        w.entry = Some(entry);
        return w;
    }
    w.candidate = true;
    if let Some(ast) = &entry.ast {
        w.reused_ast = true;
        w.incomplete |= ast.incomplete;
    } else {
        match parse(path, text, MAX_DECLARATIONS) {
            Ok(f) => {
                w.parsed = true;
                w.incomplete |= f.parse_errors || f.truncated;
                entry.ast = Some(Ast {
                    revision: if f.language == "csharp" {
                        CSHARP_AST_REVISION
                    } else {
                        0
                    },
                    symbols: f.symbols,
                    incomplete: f.parse_errors || f.truncated,
                });
            }
            Err(_) => w.incomplete = true,
        }
    }
    let lines: Vec<_> = text.lines().collect();
    let display = scope::display(path);
    w.declarations = (0..names.len()).map(|_| Vec::new()).collect();
    w.references = (0..names.len()).map(|_| Vec::new()).collect();
    w.counts = vec![[0; 3]; names.len()];
    for i in active {
        let query = &queries[i];
        if let Some(ast) = &entry.ast {
            for s in ast
                .symbols
                .iter()
                .filter(|s| s.name == query.key && s.start_line <= lines.len())
            {
                let rank = declaration_rank(path, s, query);
                w.counts[i][rank.quality as usize] += 1;
                let (body, end) =
                    excerpt(&lines, s.start_line, s.end_line.min(s.start_line + 11), 650);
                w.declarations[i].push((
                    rank,
                    Located {
                        path: display.clone(),
                        name: s.qualified_name.clone(),
                        kind: s.kind.clone(),
                        start_line: s.start_line,
                        end_line: end,
                        excerpt: body,
                    },
                ));
                if w.declarations[i].len() > limit * 2 {
                    best(&mut w.declarations[i], limit);
                }
            }
            best(&mut w.declarations[i], limit);
        }
        if !w.declarations[i].is_empty() {
            continue;
        }
        for (n, line) in lines.iter().enumerate() {
            if !tokens(line).any(|s| s == query.key) {
                continue;
            }
            let t = line.trim_start();
            let key = &query.key;
            let rank =
                if t.starts_with(key.as_str()) && t[key.len()..].trim_start().starts_with('=') {
                    0
                } else if t.starts_with("const ") || t.starts_with("static ") {
                    1
                } else {
                    2
                };
            let (body, end) = excerpt(&lines, n + 1, (n + 3).min(lines.len()), 480);
            w.references[i].push((
                Rank {
                    quality: rank,
                    file_hint: 0,
                    test_hint: 0,
                },
                Located {
                    path: display.clone(),
                    name: names[i].clone(),
                    kind: "literal_reference".into(),
                    start_line: n + 1,
                    end_line: end,
                    excerpt: body,
                },
            ));
            if w.references[i].len() > limit * 2 {
                best(&mut w.references[i], limit);
            }
        }
        best(&mut w.references[i], limit);
    }
    w.entry = Some(entry);
    w
}

pub struct SymbolIndex {
    project: Project,
    entries: BTreeMap<PathBuf, Entry>,
    pool: rayon::ThreadPool,
    disk: Option<Disk>,
    restored: usize,
    note: Option<String>,
    cache_dir: Option<PathBuf>,
    #[cfg(test)]
    test_cache: bool,
}
impl SymbolIndex {
    pub fn new(project: Project, cache_dir: Option<&Path>) -> Result<Self, String> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 8)))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            project,
            entries: BTreeMap::new(),
            pool,
            disk: None,
            restored: 0,
            note: None,
            cache_dir: cache_dir.map(Path::to_path_buf),
            #[cfg(test)]
            test_cache: false,
        })
    }

    #[cfg(test)]
    fn with_test_cache(project: Project, path: &Path) -> Result<Self, String> {
        let mut index = Self::new(project, Some(path))?;
        index.test_cache = true;
        Ok(index)
    }

    fn use_disk(&mut self, base: &Path, write: bool) -> Result<(), String> {
        let mut disk = Disk::open_mode(base, &self.project, write)?;
        self.entries = disk.load(&self.project)?;
        self.restored = self.entries.len();
        self.disk = Some(disk);
        Ok(())
    }

    pub fn project(&self) -> &Project {
        &self.project
    }
    fn inventory(&self) -> (Vec<PathBuf>, bool) {
        let project = self.project.clone();
        let fp = project.clone();
        let mut walker = ignore::WalkBuilder::new(&project.root);
        walker
            .hidden(true)
            .follow_links(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .require_git(false)
            .sort_by_file_path(|a, b| a.cmp(b))
            .filter_entry(move |e| {
                let Ok(p) = e.path().strip_prefix(&fp.root) else {
                    return false;
                };
                if fp.is_excluded(p)
                    || scope::in_archive(p)
                    || (!fp.scopes.is_empty()
                        && !fp
                            .scopes
                            .iter()
                            .any(|s| p.starts_with(s) || s.starts_with(p)))
                {
                    return false;
                }
                e.depth() == 0
                    || e.file_type().is_some_and(|t| t.is_file())
                    || fs::symlink_metadata(e.path()).is_ok_and(|m| !scope::unsafe_metadata(&m))
            });
        let mut paths = Vec::new();
        let mut incomplete = false;
        for (i, item) in walker.build().enumerate() {
            if i >= MAX_VISITED {
                incomplete = true;
                break;
            }
            let e = match item {
                Ok(e) => e,
                Err(_) => {
                    incomplete = true;
                    continue;
                }
            };
            incomplete |= e.error().is_some();
            if !e.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let Ok(p) = e.path().strip_prefix(&project.root) else {
                continue;
            };
            if !supported(p)
                || (!project.scopes.is_empty() && !project.scopes.iter().any(|s| p.starts_with(s)))
            {
                continue;
            }
            if scope::relative(p).is_err() {
                incomplete = true;
                continue;
            }
            if paths.len() >= MAX_FILES {
                incomplete = true;
                break;
            }
            paths.push(p.to_owned());
        }
        (paths, incomplete)
    }
    pub fn locate(&mut self, names: &[String], limit: usize) -> Result<LocateReport, String> {
        if names.is_empty() || names.len() > 8 || !(1..=5).contains(&limit) {
            return Err("provide 1 to 8 symbol names and limit 1..5".into());
        }
        let queries = names
            .iter()
            .map(|q| selection(&self.project, q))
            .collect::<Result<Vec<_>, _>>()?;
        self.disk.take();
        self.note = None;
        if queries.iter().all(|q| q.file.is_some()) {
            return self.locate_index(names, limit, &queries, true);
        }
        // The consent lease also prevents cleanup or revocation during an operation.
        let authorization =
            crate::index_cache::authorized(&self.project, self.cache_dir.as_deref());
        let mut note = None;
        let lease = match authorization {
            Ok(lease) => lease,
            Err(error) => {
                note = Some(error);
                None
            }
        };
        let base = lease.as_ref().map(|lease| lease.directory.clone());
        #[cfg(test)]
        let base = if self.test_cache {
            self.cache_dir.clone()
        } else {
            base
        };
        if let Some(base) = base {
            let mut update = |write| {
                self.use_disk(&base, write)?;
                let result = self.locate_index(names, limit, &queries, false);
                self.disk.as_mut().expect("disk opened").lock.take();
                result
            };
            match update(false).or_else(|_| update(true)) {
                Ok(report) => return Ok(report),
                Err(error) => {
                    self.disk.take();
                    self.restored = 0;
                    self.entries.clear();
                    note = Some(error);
                }
            }
        }
        if note.is_none() {
            note = Some("symbol cache requires consent for this project".into());
        }
        self.note = note.map(|e| format!("symbol cache unavailable; using memory: {e}"));
        self.locate_index(names, limit, &queries, false)
    }

    fn locate_index(
        &mut self,
        names: &[String],
        limit: usize,
        queries: &[Selection],
        targeted: bool,
    ) -> Result<LocateReport, String> {
        let start = Instant::now();
        let (paths, mut incomplete) = if targeted {
            let requested = queries
                .iter()
                .filter_map(|q| q.file.clone())
                .collect::<std::collections::BTreeSet<_>>();
            let found = self.project.authorized_files(&requested);
            let incomplete = !found.problems.is_empty() || found.paths.len() != requested.len();
            (found.paths.into_iter().collect(), incomplete)
        } else {
            self.inventory()
        };
        let inventory_ms = start.elapsed().as_secs_f64() * 1000.0;
        // Cold hashing/filtering benefits from parallel CPU work; warm refresh
        // is mainly small-file I/O. Avoid oversubscribing that workload.
        if !targeted && !self.entries.is_empty() && self.pool.current_num_threads() > 4 {
            self.pool = rayon::ThreadPoolBuilder::new()
                .num_threads(4)
                .build()
                .map_err(|e| e.to_string())?;
        }
        // Keep compact alternate declarations even when one excerpt was requested.
        let keep = limit.max(3);
        let budget = AtomicU64::new(0);
        let mut stats = IndexStats {
            persistent: self.disk.is_some() && !targeted,
            restored: if targeted { 0 } else { self.restored },
            inventory_ms,
            targeted,
            workers: self.pool.current_num_threads(),
            cache_note: self.note.clone(),
            ..Default::default()
        };
        if !targeted {
            self.restored = 0;
        }
        let mut declarations: Vec<Vec<Ranked>> = (0..names.len()).map(|_| Vec::new()).collect();
        let mut references: Vec<Vec<Ranked>> = (0..names.len()).map(|_| Vec::new()).collect();
        let mut next = BTreeMap::new();
        let mut counts = vec![[0usize; 3]; names.len()];
        let mut cached_count = 0usize;
        let mut cached_bytes = 0usize;
        let mut changed = BTreeSet::new();
        // Keep full hash checks and scope protections. Larger I/O batches reduce scheduling overhead.
        let processing = Instant::now();
        for batch in paths.chunks(512) {
            let jobs: Vec<_> = batch
                .iter()
                .map(|p| {
                    (
                        p,
                        if targeted {
                            None
                        } else {
                            self.entries.remove(p)
                        },
                    )
                })
                .collect();
            let project = &self.project;
            let work: Vec<_> = self.pool.install(|| {
                jobs.into_par_iter()
                    .map(|(p, old)| {
                        let existed = old.is_some();
                        let w = process(project, p, old, names, &queries, keep, &budget);
                        (p, existed, w)
                    })
                    .collect()
            });
            for (p, existed, w) in work {
                stats.bytes_read = stats.bytes_read.saturating_add(w.bytes);
                incomplete |= w.incomplete;
                if let Some(mut e) = w.entry {
                    stats.files += 1;
                    stats.reindexed += usize::from(w.changed);
                    stats.reused += usize::from(!w.changed);
                    stats.candidates += usize::from(w.candidate);
                    stats.parsed += usize::from(w.parsed);
                    stats.reused_asts += usize::from(w.reused_ast);
                    let mut entry_changed = w.changed || w.parsed;
                    if let Some(ast) = &e.ast {
                        let count = ast.symbols.len();
                        let bytes = ast_size(ast);
                        if cached_count.saturating_add(count) > MAX_CACHED_DECLARATIONS
                            || cached_bytes.saturating_add(bytes) > MAX_CACHE_AST_BYTES
                        {
                            e.ast = None;
                            stats.evicted_asts += 1;
                            entry_changed = w.changed || !w.parsed;
                        } else {
                            cached_count += count;
                            cached_bytes += bytes;
                        }
                    }
                    if entry_changed && self.disk.is_some() && !targeted {
                        changed.insert(p.clone());
                    }
                    next.insert(p.clone(), e);
                } else {
                    stats.skipped += 1;
                    stats.removed += usize::from(existed);
                    if existed && self.disk.is_some() {
                        changed.insert(p.clone());
                    }
                }
                for (i, ranks) in w.counts.into_iter().enumerate() {
                    for (j, n) in ranks.into_iter().enumerate() {
                        counts[i][j] = counts[i][j].saturating_add(n);
                    }
                }
                for (i, v) in w.declarations.into_iter().enumerate() {
                    declarations[i].extend(v);
                    best(&mut declarations[i], keep);
                }
                for (i, v) in w.references.into_iter().enumerate() {
                    references[i].extend(v);
                    best(&mut references[i], keep);
                }
            }
        }
        stats.processing_ms = processing.elapsed().as_secs_f64() * 1000.0;
        let persistence = Instant::now();
        // Targeted lookups are independent of the full-project cache. They cannot
        // remove or replace unscanned entries, and do not load/store source text.
        if !targeted {
            stats.removed += self.entries.len();
            let prior = std::mem::replace(&mut self.entries, next);
            if let Some(disk) = &mut self.disk {
                changed.extend(prior.into_keys());
                if !changed.is_empty() || !disk.ready {
                    if !disk.writable {
                        return Err(CACHE_REFRESH_REQUIRED.into());
                    }
                    disk.save(&self.entries, &changed)
                        .map_err(|e| format!("symbol cache not saved: {e}"))?;
                    self.note = None;
                }
            }
        }
        stats.persistence_ms = persistence.elapsed().as_secs_f64() * 1000.0;
        stats.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        let groups = names
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let hits = if declarations[i].is_empty() {
                    &mut references[i]
                } else {
                    &mut declarations[i]
                };
                let total = counts[i].iter().sum::<usize>();
                let qualified = queries[i].name.contains('.');
                let exact = counts[i][0] + counts[i][1];
                let matching = if qualified && exact > 0 { exact } else { total };
                if qualified && exact > 0 {
                    hits.retain(|(rank, _)| rank.quality < 2);
                }
                let alternatives = if matching > 1 {
                    hits.iter()
                        .skip(limit)
                        .take(3)
                        .map(|(_, h)| SymbolChoice {
                            path: h.path.clone(),
                            name: h.name.clone(),
                            kind: h.kind.clone(),
                            start_line: h.start_line,
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                LocatedGroup {
                    query: q.clone(),
                    hits: hits.drain(..).take(limit).map(|(_, h)| h).collect(),
                    declarations: matching,
                    ambiguous: matching > 1,
                    qualification_missing: qualified && total > 0 && exact == 0,
                    alternatives,
                }
            })
            .collect();
        Ok(LocateReport {
            groups,
            files_scanned: stats.files,
            incomplete,
            index: stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(root: &Path, p: &str, s: &str) {
        let f = root.join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, s).unwrap();
    }
    fn project(root: &Path) -> Project {
        Project::new(root, &[], &[]).unwrap()
    }
    fn name(n: &str) -> Vec<String> {
        vec![n.into()]
    }
    #[test]
    fn late_files_and_many_candidates_are_not_dropped() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..1600 {
            put(
                d.path(),
                &format!("a/file{i:04}.py"),
                if i < 140 {
                    "def reference(): return TargetSymbol()\n"
                } else {
                    "def unrelated(): return 0\n"
                },
            );
        }
        put(
            d.path(),
            "z/last.py",
            "class Canonical:\n    def TargetSymbol(self):\n        return 731\n",
        );
        let mut idx = SymbolIndex::new(project(d.path()), None).unwrap();
        let r = idx.locate(&name("Canonical.TargetSymbol"), 1).unwrap();
        assert_eq!(r.index.files, 1601);
        assert_eq!(r.index.parsed, 141);
        assert!(!r.incomplete);
        assert_eq!(r.groups[0].hits[0].path, "z/last.py");
        let r = idx.locate(&name("TargetSymbol"), 1).unwrap();
        assert_eq!(r.index.reused, 1601);
        assert_eq!(r.index.parsed, 0);
        assert_eq!(r.index.reused_asts, 141);
    }
    #[test]
    fn same_timestamp_edits_and_deleted_ignored_files_invalidate() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "src/a.py", "def OldName(): return 731\n");
        put(d.path(), "src/b.py", "def StableName(): return 9\n");
        let mut idx = SymbolIndex::new(project(d.path()), None).unwrap();
        let r = idx
            .locate(&["OldName".into(), "StableName".into()], 1)
            .unwrap();
        assert_eq!(r.index.parsed, 2);
        let p = d.path().join("src/a.py");
        let m = fs::metadata(&p).unwrap().modified().unwrap();
        put(d.path(), "src/a.py", "def NewName(): return 852\n");
        OpenOptions::new()
            .write(true)
            .open(&p)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(m))
            .unwrap();
        let r = idx
            .locate(
                &["OldName".into(), "NewName".into(), "StableName".into()],
                1,
            )
            .unwrap();
        assert_eq!(r.index.reindexed, 1);
        assert_eq!(r.index.parsed, 1);
        assert_eq!(r.index.reused_asts, 1);
        assert!(r.groups[0].hits.is_empty());
        assert!(r.groups[1].hits[0].excerpt.contains("852"));
        fs::remove_file(p).unwrap();
        put(d.path(), ".ignore", "src/b.py\n");
        let r = idx
            .locate(&["NewName".into(), "StableName".into()], 1)
            .unwrap();
        assert_eq!(r.index.removed, 2);
        assert!(r.groups.iter().all(|g| g.hits.is_empty()));
    }
    #[test]
    fn persistent_cache_reopens_and_isolates_projects() {
        let d = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        put(d.path(), "src/a.py", "def CacheSymbol(): return 1\n");
        {
            let mut idx = SymbolIndex::with_test_cache(project(d.path()), cache.path()).unwrap();
            let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
            assert!(r.index.persistent);
            assert_eq!(r.index.parsed, 1);
        }
        let mut idx = SymbolIndex::with_test_cache(project(d.path()), cache.path()).unwrap();
        let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
        assert_eq!(r.index.restored, 1);
        assert_eq!(r.index.parsed, 0);
        assert_eq!(r.index.reused_asts, 1);
        put(d.path(), "src/a.py", "def CacheSymbol(): return 2\n");
        let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
        assert_eq!(r.index.reindexed, 1);
        assert!(r.groups[0].hits[0].excerpt.contains("2"));
        let other = tempfile::tempdir().unwrap();
        let mut idx = SymbolIndex::with_test_cache(project(other.path()), cache.path()).unwrap();
        assert!(idx.locate(&name("CacheSymbol"), 1).unwrap().groups[0]
            .hits
            .is_empty());
        let mut idx = SymbolIndex::new(project(d.path()), Some(&d.path().join("cache"))).unwrap();
        assert!(
            !idx.locate(&name("CacheSymbol"), 1)
                .unwrap()
                .index
                .persistent
        );
        assert!(!d.path().join("cache").exists());
    }
    #[test]
    fn legacy_v2_reparses_csharp_ast_and_keeps_other_entries() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        put(
            root.path(),
            "src/Policy.CS",
            "class Policy {\n    public const int InvoiceRetryLimit = 481;\n}\n",
        );
        put(root.path(), "src/other.py", "def Stable(): return 1\n");
        let names = ["Policy.InvoiceRetryLimit", "Stable"].map(str::to_owned);
        let snapshot = {
            let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
            assert_eq!(idx.locate(&names, 1).unwrap().index.parsed, 2);
            idx.disk.as_ref().unwrap().dir.join("symbols.json")
        };
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
        let entry = legacy["entries"]
            .as_object_mut()
            .unwrap()
            .iter_mut()
            .find(|(path, _)| path.ends_with("Policy.CS"))
            .unwrap()
            .1;
        let ast = entry["ast"].as_object_mut().unwrap();
        ast.remove("revision");
        ast.get_mut("symbols")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .retain(|symbol| symbol["kind"] == "class");
        let decoded: Snapshot<BTreeMap<PathBuf, Entry>> =
            serde_json::from_value(legacy.clone()).unwrap();
        legacy["checksum"] = serde_json::json!(snapshot_checksum(
            decoded.format,
            &decoded.key,
            decoded.revision,
            &decoded.entries
        )
        .unwrap());
        let legacy = serde_json::to_vec(&legacy).unwrap();
        fs::write(&snapshot, &legacy).unwrap();

        for expected_parses in [1, 0] {
            let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
            let report = idx.locate(&names, 1).unwrap();
            assert_eq!(report.index.restored, 2);
            assert_eq!(report.index.reindexed, 0);
            assert_eq!(report.index.parsed, expected_parses);
            assert_eq!(report.index.reused_asts, 2 - expected_parses);
            let hits = &report.groups[0].hits;
            assert_eq!(hits[0].kind, "constant");
            assert_eq!(hits[0].name, "Policy.InvoiceRetryLimit");
            assert!(hits[0].excerpt.contains("481"));
            assert_eq!(fs::read(&snapshot).unwrap(), legacy);
        }
    }
    #[test]
    fn persistent_update_keeps_the_snapshot_and_replays_edits_and_removals() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        put(root.path(), "a.py", "def Before(): return 731\n");
        put(root.path(), "b.py", "def Removed(): return 9\n");
        put(root.path(), "c.py", "def Stable(): return 5\n");
        let names = ["Before", "After", "Removed", "Stable"].map(str::to_owned);
        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        assert_eq!(idx.locate(&names, 1).unwrap().index.parsed, 3);
        let snapshot = idx.disk.as_ref().unwrap().dir.join("symbols.json");
        let original = fs::read(&snapshot).unwrap();
        put(root.path(), "a.py", "def After(): return 852\n");
        fs::remove_file(root.path().join("b.py")).unwrap();
        assert_eq!(idx.locate(&names, 1).unwrap().index.removed, 1);
        assert!(
            fs::read(snapshot).unwrap() == original,
            "rewrote the snapshot"
        );
        let disk = idx.disk.as_ref().unwrap();
        let bytes = fs::read(disk.record_path(1)).unwrap();
        let delta: Delta<BTreeMap<PathBuf, Option<Entry>>> =
            serde_json::from_slice(&bytes[CHECKSUM_BYTES..]).unwrap();
        assert_eq!(delta.entries.len(), 2);
        assert!(delta.entries[Path::new("a.py")].is_some());
        assert!(delta.entries[Path::new("b.py")].is_none());
        drop(idx);

        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        let r = idx.locate(&names, 1).unwrap();
        assert_eq!(r.index.restored, 2);
        assert_eq!(r.index.reindexed, 0);
        assert_eq!(r.index.reused_asts, 2);
        assert!(r.groups[0].hits.is_empty());
        assert!(r.groups[1].hits[0].excerpt.contains("852"));
        assert!(r.groups[2].hits.is_empty());
        assert_eq!(r.groups[3].hits[0].path, "c.py");
    }
    #[test]
    fn legacy_snapshot_compacts_and_ignores_records_left_after_compaction() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let names = name("Cached");
        put(root.path(), "a.py", "def Cached(): return 0\n");
        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        idx.locate(&names, 1).unwrap();
        let disk = idx.disk.as_ref().unwrap();
        let snapshot = disk.dir.join("symbols.json");
        let first_record = disk.record_path(1);
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
        legacy.as_object_mut().unwrap().remove("revision");
        fs::write(&snapshot, serde_json::to_vec(&legacy).unwrap()).unwrap();
        drop(idx);

        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        assert_eq!(idx.locate(&names, 1).unwrap().index.restored, 1);
        let mut contender =
            SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        assert_eq!(contender.locate(&names, 1).unwrap().index.restored, 1);
        for n in 1..=MAX_JOURNAL_RECORDS {
            put(root.path(), "a.py", &format!("def Cached(): return {n}\n"));
            idx.locate(&names, 1).unwrap();
        }
        assert_eq!(
            idx.disk.as_ref().unwrap().records.len(),
            MAX_JOURNAL_RECORDS
        );
        let stale = fs::read(&first_record).unwrap();
        put(root.path(), "a.py", "def Cached(): return 852\n");
        idx.locate(&names, 1).unwrap();
        assert!(idx.disk.as_ref().unwrap().records.is_empty());
        assert!(!first_record.exists());
        fs::write(first_record, stale).unwrap();
        drop(idx);

        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        let r = idx.locate(&names, 1).unwrap();
        assert_eq!(r.index.restored, 1);
        assert_eq!(r.index.reindexed, 0);
        assert!(r.groups[0].hits[0].excerpt.contains("852"));
    }
    #[test]
    fn damaged_journal_falls_back_then_recovers_after_removal() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let names = name("Cached");
        put(root.path(), "a.py", "def Cached(): return 1\n");
        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        idx.locate(&names, 1).unwrap();
        put(root.path(), "a.py", "def Cached(): return 2\n");
        idx.locate(&names, 1).unwrap();
        let record = idx.disk.as_ref().unwrap().record_path(1);
        let mut bytes = fs::read(&record).unwrap();
        bytes[0] ^= 1;
        fs::write(&record, bytes).unwrap();
        drop(idx);

        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        let r = idx.locate(&names, 1).unwrap();
        assert_eq!(r.index.restored, 0);
        assert_eq!(r.index.reindexed, 1);
        assert!(!r.index.persistent);
        assert!(r.index.cache_note.unwrap().contains("using memory"));
        assert!(r.groups[0].hits[0].excerpt.contains("return 2"));
        assert!(record.exists());
        drop(idx);
        fs::remove_file(record).unwrap();
        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        assert_eq!(idx.locate(&names, 1).unwrap().index.reindexed, 1);
        assert_eq!(idx.locate(&names, 1).unwrap().index.restored, 1);
    }
    #[test]
    fn failed_journal_write_retries_all_changes_in_the_next_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let names = name("Cached");
        put(root.path(), "a.py", "def Cached(): return 1\n");
        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        idx.locate(&names, 1).unwrap();
        drop(idx);
        let mut disk = Disk::open(cache.path(), &project(root.path())).unwrap();
        disk.load(&project(root.path())).unwrap();
        // Inject a collision after the writer has reopened the latest generation.
        let blocked = disk.record_path(1);
        fs::create_dir(&blocked).unwrap();
        put(root.path(), "a.py", "def Cached(): return 2\n");
        let mut memory = SymbolIndex::new(project(root.path()), None).unwrap();
        let report = memory.locate(&names, 1).unwrap();
        assert!(report.groups[0].hits[0].excerpt.contains("return 2"));
        let changed = BTreeSet::from([PathBuf::from("a.py")]);
        assert!(disk.save(&memory.entries, &changed).is_err());
        assert!(!disk.ready);
        fs::remove_dir(blocked).unwrap();
        disk.save(&memory.entries, &changed).unwrap();
        drop(disk);

        let mut idx = SymbolIndex::with_test_cache(project(root.path()), cache.path()).unwrap();
        let r = idx.locate(&names, 1).unwrap();
        assert_eq!(r.index.restored, 1);
        assert_eq!(r.index.reindexed, 0);
        assert!(r.index.cache_note.is_none());
    }
    #[test]
    #[ignore = "comparative disk benchmark; run in release with --ignored --nocapture"]
    fn benchmark_symbol_persistence() {
        let root = tempfile::tempdir().unwrap();
        let snapshot_cache = tempfile::tempdir().unwrap();
        let journal_cache = tempfile::tempdir().unwrap();
        let project = project(root.path());
        let mut snapshot = Disk::open(snapshot_cache.path(), &project).unwrap();
        let mut journal = Disk::open(journal_cache.path(), &project).unwrap();
        let mut sample = 1u64;
        let mut entries: BTreeMap<_, _> = (0..4200)
            .map(|i| {
                let path = PathBuf::from(format!("src/module{i:04}.py"));
                let entry = Entry {
                    digest: Sha256::digest(path.to_str().unwrap()).into(),
                    filter: (0..FILTER_WORDS)
                        .map(|_| {
                            sample = sample.wrapping_mul(6364136223846793005).wrapping_add(1);
                            sample
                        })
                        .collect(),
                    ast: None,
                };
                (path, entry)
            })
            .collect();
        snapshot.save_snapshot(&entries).unwrap();
        journal.save(&entries, &BTreeSet::new()).unwrap();
        let snapshot_bytes = fs::metadata(snapshot.dir.join("symbols.json"))
            .unwrap()
            .len();
        let iterations = 2 * MAX_JOURNAL_RECORDS + 1;
        let mut changed = BTreeSet::new();
        for n in [1, 4] {
            journal.save_snapshot(&entries).unwrap();
            changed.extend((0..n).map(|i| PathBuf::from(format!("src/module{i:04}.py"))));
            let mut snapshot_times = Vec::new();
            let mut journal_times = Vec::new();
            for revision in 0..iterations {
                for path in &changed {
                    entries.get_mut(path).unwrap().digest =
                        Sha256::digest([n as u8, revision as u8]).into();
                }
                let journal_first = revision % 2 == 0;
                for use_journal in [journal_first, !journal_first] {
                    let start = Instant::now();
                    if use_journal {
                        journal.save(&entries, &changed).unwrap();
                        journal_times.push(start.elapsed().as_secs_f64() * 1000.0);
                    } else {
                        snapshot.save_snapshot(&entries).unwrap();
                        snapshot_times.push(start.elapsed().as_secs_f64() * 1000.0);
                    }
                }
            }
            snapshot_times.sort_by(f64::total_cmp);
            journal_times.sort_by(f64::total_cmp);
            let snapshot_ms = snapshot_times[iterations / 2];
            let journal_ms = journal_times[iterations / 2];
            let record_bytes = fs::metadata(journal.record_path(journal.revision))
                .unwrap()
                .len();
            println!("{iterations} edits of {n} files with periodic compaction: {snapshot_bytes} bytes, full rewrite median {snapshot_ms:.3} ms; {record_bytes} bytes, delta median {journal_ms:.3} ms");
            println!(
                "{:.2}% lower median, {:.2}% lower total persistence time",
                100.0 * (1.0 - journal_ms / snapshot_ms),
                100.0
                    * (1.0
                        - journal_times.iter().sum::<f64>() / snapshot_times.iter().sum::<f64>())
            );
        }
        drop(journal);
        let reopened = Disk::open(journal_cache.path(), &project)
            .unwrap()
            .load(&project)
            .unwrap();
        assert_eq!(reopened.len(), entries.len());
        for path in changed {
            assert_eq!(reopened[&path].digest, entries[&path].digest);
        }
    }
    #[test]
    fn explicit_source_scope_and_ignore_rules() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "a/visible.py", "def ScopedSymbol(): return 1\n");
        put(d.path(), "b/outside.py", "def ScopedSymbol(): return 2\n");
        put(d.path(), "a/ignored.py", "def ScopedSymbol(): return 3\n");
        put(d.path(), ".gitignore", "a/ignored.py\n");
        let p = Project::new(d.path(), &["a".into()], &[]).unwrap();
        let mut idx = SymbolIndex::new(p, None).unwrap();
        let r = idx.locate(&name("ScopedSymbol"), 5).unwrap();
        assert_eq!(r.index.files, 1);
        assert_eq!(r.groups[0].hits[0].path, "a/visible.py");
        assert_eq!(r.groups[0].hits.len(), 1);
        assert!(idx.locate(&name("../outside.py"), 1).is_err());
    }

    #[test]
    fn ambiguity_and_new_or_renamed_files_are_reported() {
        let d = tempfile::tempdir().unwrap();
        put(
            d.path(),
            "a/first.py",
            "class First:\n    def SharedSymbol(self): return 1\n",
        );
        let mut idx = SymbolIndex::new(project(d.path()), None).unwrap();
        let r = idx.locate(&name("SharedSymbol"), 1).unwrap();
        assert_eq!(r.groups[0].declarations, 1);
        put(
            d.path(),
            "b/second.py",
            "class Second:\n    def SharedSymbol(self): return 2\n",
        );
        let r = idx.locate(&name("SharedSymbol"), 1).unwrap();
        assert_eq!(r.index.reindexed, 1);
        assert_eq!(r.groups[0].declarations, 2);
        assert!(r.groups[0].ambiguous);
        let r = idx.locate(&name("Second.SharedSymbol"), 1).unwrap();
        assert!(!r.groups[0].ambiguous);
        assert_eq!(r.groups[0].hits[0].path, "b/second.py");
        let r = idx.locate(&name("Absent.SharedSymbol"), 1).unwrap();
        assert!(r.groups[0].qualification_missing);
        fs::rename(d.path().join("b/second.py"), d.path().join("b/renamed.py")).unwrap();
        let r = idx.locate(&name("Second.SharedSymbol"), 1).unwrap();
        assert_eq!(r.index.removed, 1);
        assert_eq!(r.index.reindexed, 1);
        assert_eq!(r.groups[0].hits[0].path, "b/renamed.py");
    }

    #[test]
    fn qualified_file_selectors_and_alternatives_are_explicit() {
        let d = tempfile::tempdir().unwrap();
        put(
            d.path(),
            "a/tests/Widget.test.ts",
            "export function Widget(){return 1;}\n",
        );
        put(
            d.path(),
            "z/Widget.ts",
            "export function Widget(){return 2;}\n",
        );
        put(
            d.path(),
            "z/Other.ts",
            "export function Widget(){return 3;}\n",
        );
        let mut idx = SymbolIndex::new(project(d.path()), None).unwrap();
        let r = idx.locate(&name("Widget"), 1).unwrap();
        assert!(r.groups[0].ambiguous);
        assert_eq!(r.groups[0].hits[0].path, "z/Widget.ts");
        assert_eq!(r.groups[0].alternatives.len(), 2);
        let r = idx
            .locate(&name("a/tests/Widget.test.ts#Widget"), 1)
            .unwrap();
        assert!(r.index.targeted);
        assert_eq!(r.index.files, 1);
        assert!(!r.groups[0].ambiguous);
        assert_eq!(r.groups[0].hits[0].path, "a/tests/Widget.test.ts");
        let r = idx.locate(&name("Widget"), 1).unwrap();
        assert_eq!(r.index.reused, 3);
        assert_eq!(r.index.parsed, 0);
        assert!(idx.locate(&name("../outside.ts#Widget"), 1).is_err());
        put(d.path(), ".gitignore", "a/tests/\n");
        let r = idx
            .locate(&name("a/tests/Widget.test.ts#Widget"), 1)
            .unwrap();
        assert!(r.incomplete);
        assert!(r.groups[0].hits.is_empty());
    }
    #[test]
    fn csharp_file_scoped_namespace_qualifies_member_without_guessing() {
        let d = tempfile::tempdir().unwrap();
        put(
            d.path(),
            "first/Worker.cs",
            "namespace First.Core;\npublic class Worker { public void Run() {} }\n",
        );
        put(
            d.path(),
            "second/Worker.cs",
            "namespace Second.Core;\npublic class Worker { public void Run() {} }\n",
        );
        let mut idx = SymbolIndex::new(project(d.path()), None).unwrap();
        let r = idx.locate(&name("Second.Core.Worker.Run"), 3).unwrap();
        assert_eq!(r.groups[0].hits.len(), 1);
        assert_eq!(r.groups[0].hits[0].path, "second/Worker.cs");
        assert!(!r.groups[0].qualification_missing);
        assert!(!r.groups[0].ambiguous);
    }
}
