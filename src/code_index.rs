//! Incremental lexical file index and lazily cached Tree-sitter declarations.
//! Recheck hashes and ignore rules before every lookup; retain no source text.
use super::{
    identifier, parse, supported, LocateReport, Located, LocatedGroup, Symbol, SymbolChoice,
};
use crate::scope::{self, Project};
use fs2::FileExt;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufReader, Read, Write},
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
const FORMAT: u32 = 2;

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
#[derive(Deserialize)]
struct Snapshot {
    format: u32,
    key: String,
    entries: BTreeMap<PathBuf, Entry>,
}
struct Disk {
    dir: PathBuf,
    key: String,
    _lock: File,
}

fn plain(p: &Path, dir: bool) -> Result<(), String> {
    let m = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    if scope::unsafe_metadata(&m) || (if dir { !m.is_dir() } else { !m.is_file() }) {
        return Err("unsafe symbol cache entry".into());
    }
    Ok(())
}
impl Disk {
    fn open(base: &Path, project: &Project) -> Result<Self, String> {
        if !base.is_absolute()
            || base
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("cache directory must be an absolute host path".into());
        }
        let mut ancestor = base;
        let mut suffix = Vec::new();
        while !ancestor.exists() {
            suffix.push(ancestor.file_name().ok_or("invalid cache path")?.to_owned());
            ancestor = ancestor.parent().ok_or("invalid cache path")?;
        }
        let mut base = ancestor.canonicalize().map_err(|e| e.to_string())?;
        for part in suffix.iter().rev() {
            base.push(part);
        }
        if base.starts_with(&project.root) {
            return Err("symbol cache must be outside the project".into());
        }
        fs::create_dir_all(&base).map_err(|e| e.to_string())?;
        let base = base.canonicalize().map_err(|e| e.to_string())?;
        if base.starts_with(&project.root) {
            return Err("symbol cache must be outside the project".into());
        }
        let mut hash = Sha256::new();
        hash.update(b"docatlas-symbol-index-v1\0");
        hash.update(serde_json::to_vec(project).map_err(|e| e.to_string())?);
        let key = format!("{:x}", hash.finalize());
        let dir = base.join(format!("docatlas-symbols-v{FORMAT}-{key}"));
        if !dir.exists() {
            #[allow(unused_mut)]
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            match b.create(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.to_string()),
            }
        }
        plain(&dir, true)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::metadata(&dir)
                .map_err(|e| e.to_string())?
                .permissions()
                .mode()
                & 0o077
                != 0
            {
                return Err("symbol cache directory must be private".into());
            }
        }
        let p = dir.join("session.lock");
        if fs::symlink_metadata(&p).is_ok() {
            plain(&p, false)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(p)
            .map_err(|e| e.to_string())?;
        FileExt::try_lock_exclusive(&lock).map_err(|_| "symbol cache already in use".to_owned())?;
        Ok(Self {
            dir,
            key,
            _lock: lock,
        })
    }
    fn load(&self, project: &Project) -> Result<BTreeMap<PathBuf, Entry>, String> {
        let p = self.dir.join("symbols.json");
        if !p.exists() {
            return Ok(BTreeMap::new());
        }
        plain(&p, false)?;
        if fs::metadata(&p).map_err(|e| e.to_string())?.len() > MAX_SNAPSHOT {
            return Err("symbol snapshot too large".into());
        }
        let s: Snapshot =
            serde_json::from_reader(BufReader::new(File::open(p).map_err(|e| e.to_string())?))
                .map_err(|e| e.to_string())?;
        if s.format != FORMAT || s.key != self.key || s.entries.len() > MAX_FILES {
            return Err("symbol snapshot key/format mismatch".into());
        }
        let mut count = 0usize;
        let mut bytes = 0usize;
        for (p, e) in &s.entries {
            if scope::relative(p)? != *p
                || project.is_excluded(p)
                || scope::in_archive(p)
                || !supported(p)
                || e.filter.len() != FILTER_WORDS
                || (!project.scopes.is_empty() && !project.scopes.iter().any(|s| p.starts_with(s)))
            {
                return Err("invalid source snapshot entry".into());
            }
            if let Some(ast) = &e.ast {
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
        Ok(s.entries)
    }
    fn save(&self, entries: &BTreeMap<PathBuf, Entry>) -> Result<(), String> {
        #[derive(Serialize)]
        struct Borrowed<'a> {
            format: u32,
            key: &'a str,
            entries: &'a BTreeMap<PathBuf, Entry>,
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(|e| e.to_string())?;
        serde_json::to_writer(
            tmp.as_file_mut(),
            &Borrowed {
                format: FORMAT,
                key: &self.key,
                entries,
            },
        )
        .map_err(|e| e.to_string())?;
        tmp.as_file_mut().flush().map_err(|e| e.to_string())?;
        if tmp.as_file().metadata().map_err(|e| e.to_string())?.len() > MAX_SNAPSHOT {
            return Err("symbol snapshot too large".into());
        }
        tmp.as_file_mut().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(self.dir.join("symbols.json"))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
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
}
impl SymbolIndex {
    pub fn new(project: Project, cache_dir: Option<&Path>) -> Result<Self, String> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 8)))
            .build()
            .map_err(|e| e.to_string())?;
        let mut s = Self {
            project,
            entries: BTreeMap::new(),
            pool,
            disk: None,
            restored: 0,
            note: None,
        };
        if let Some(base) = cache_dir {
            match Disk::open(base, &s.project) {
                Ok(disk) => {
                    match disk.load(&s.project) {
                        Ok(e) => {
                            s.restored = e.len();
                            s.entries = e;
                        }
                        Err(_) => s.note = Some("symbol snapshot rejected; rebuilding".into()),
                    }
                    s.disk = Some(disk);
                }
                Err(e) => s.note = Some(e),
            }
        }
        Ok(s)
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
        let start = Instant::now();
        let targeted = queries.iter().all(|q| q.file.is_some());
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
        let mut dirty = false;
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
                    dirty |= w.changed || w.parsed;
                    if let Some(ast) = &e.ast {
                        let count = ast.symbols.len();
                        let bytes = ast_size(ast);
                        if cached_count.saturating_add(count) > MAX_CACHED_DECLARATIONS
                            || cached_bytes.saturating_add(bytes) > MAX_CACHE_AST_BYTES
                        {
                            e.ast = None;
                            stats.evicted_asts += 1;
                            dirty = true;
                        } else {
                            cached_count += count;
                            cached_bytes += bytes;
                        }
                    }
                    next.insert(p.clone(), e);
                } else {
                    stats.skipped += 1;
                    stats.removed += usize::from(existed);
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
            dirty |= stats.removed > 0;
            self.entries = next;
            if dirty {
                if let Some(disk) = &self.disk {
                    if let Err(e) = disk.save(&self.entries) {
                        stats.cache_note = Some(format!("symbol snapshot not saved: {e}"));
                    }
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
            let mut idx = SymbolIndex::new(project(d.path()), Some(cache.path())).unwrap();
            let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
            assert!(r.index.persistent);
            assert_eq!(r.index.parsed, 1);
        }
        let mut idx = SymbolIndex::new(project(d.path()), Some(cache.path())).unwrap();
        let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
        assert_eq!(r.index.restored, 1);
        assert_eq!(r.index.parsed, 0);
        assert_eq!(r.index.reused_asts, 1);
        put(d.path(), "src/a.py", "def CacheSymbol(): return 2\n");
        let r = idx.locate(&name("CacheSymbol"), 1).unwrap();
        assert_eq!(r.index.reindexed, 1);
        assert!(r.groups[0].hits[0].excerpt.contains("2"));
        let other = tempfile::tempdir().unwrap();
        let mut idx = SymbolIndex::new(project(other.path()), Some(cache.path())).unwrap();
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
