//! Local, best-effort numeric usage telemetry. Never writes to the project,
//! sends network traffic, or retains prompts, excerpts, paths or tool results.
use clap::Args;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// These are fixed numeric flags, never prompts, paths or diagnostic text.
const INCOMPLETE: u64 = 1;
const OUTPUT_LIMIT: u64 = 2;
const PARTIAL_MATCH: u64 = 4;
const UNAVAILABLE: u64 = 8;
const EXCERPT: u64 = 16;
const NO_BASELINE: u64 = 32;
const CACHE_FALLBACK: u64 = 64;
const PERSISTENT_CACHE: u64 = 128;
const SCAN_LIMIT: u64 = 256;
const DOCUMENT_LIMIT: u64 = 512;
const GRAPH_LIMIT: u64 = 1024;
const READ_PROBLEM: u64 = 2048;
const ALIAS_ONLY: u64 = 4096;
const OUTCOME_KNOWN: u64 = 8192;
const VALIDATION_FINDINGS: u64 = 16384;

const DETAIL_COLUMNS: &[(&str, &str)] = &[
    ("detail_flags", "INTEGER"),
    ("selected_evidence_bytes", "INTEGER"),
    ("docs_restored", "INTEGER"),
    ("source_restored", "INTEGER"),
    ("deduplicated_items", "INTEGER"),
    ("artifact_bytes", "INTEGER"),
];

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value BLOB NOT NULL);
INSERT OR IGNORE INTO metadata VALUES ('salt', randomblob(32));
CREATE TABLE IF NOT EXISTS operations (
    id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, project TEXT NOT NULL,
    surface TEXT NOT NULL, operation TEXT NOT NULL, version TEXT NOT NULL,
    ok INTEGER NOT NULL, elapsed_us INTEGER NOT NULL, response_bytes INTEGER NOT NULL,
    evidence_bytes INTEGER, evidence_files INTEGER NOT NULL,
    docs_reused INTEGER NOT NULL, docs_changed INTEGER NOT NULL, docs_removed INTEGER NOT NULL,
    source_reused INTEGER NOT NULL, source_changed INTEGER NOT NULL, source_removed INTEGER NOT NULL,
    ast_reused INTEGER NOT NULL, ast_parsed INTEGER NOT NULL,
    groups INTEGER NOT NULL, empty_groups INTEGER NOT NULL, limited INTEGER NOT NULL,
    refined INTEGER NOT NULL, unchanged_setup INTEGER NOT NULL,
    fingerprint TEXT NOT NULL, repeated INTEGER NOT NULL,
    detail_flags INTEGER, selected_evidence_bytes INTEGER,
    docs_restored INTEGER, source_restored INTEGER,
    deduplicated_items INTEGER, artifact_bytes INTEGER
);
CREATE INDEX IF NOT EXISTS operations_ts ON operations(ts);
CREATE INDEX IF NOT EXISTS operations_project_ts ON operations(project,ts);
CREATE INDEX IF NOT EXISTS operations_fingerprint ON operations(project,operation,fingerprint,ts);
";
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn enabled() -> bool {
    !env::var("DOCATLAS_METRICS")
        .is_ok_and(|v| matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off"))
}
fn directory() -> Option<PathBuf> {
    if let Some(path) = env::var_os("DOCATLAS_METRICS_DIR") {
        let path = PathBuf::from(path);
        return path.is_absolute().then_some(path);
    }
    #[cfg(windows)]
    {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("DocAtlas").join("metrics"))
    }
    #[cfg(not(windows))]
    {
        env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|p| p.join(".local/state"))
            })
            .map(|p| p.join("docatlas").join("metrics"))
    }
}
fn storage_path(root: Option<&Path>, create: bool) -> Result<Option<PathBuf>, String> {
    database_path(root, create, "usage-v1.sqlite3")
}
pub(crate) fn database_path(
    root: Option<&Path>,
    create: bool,
    name: &str,
) -> Result<Option<PathBuf>, String> {
    let dir = directory().ok_or("metrics directory unavailable or not absolute")?;
    if !dir.is_absolute()
        || dir.parent().is_none()
        || dir.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        })
    {
        return Err("invalid metrics directory".into());
    }
    // Refuse symlink/reparse points, including directory ancestors and the database.
    let files = ["", "-wal", "-shm", "-journal"].map(|suffix| dir.join(format!("{name}{suffix}")));
    for path in dir.ancestors().chain(files.iter().map(PathBuf::as_path)) {
        if let Ok(m) = fs::symlink_metadata(path) {
            if m.file_type().is_symlink() {
                return Err("metrics storage must not traverse a symlink".into());
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    return Err("metrics storage must not traverse a reparse point".into());
                }
            }
        }
    }
    if let Some(root) = root {
        // Compare the canonical nearest existing ancestor before creating anything.
        let mut existing = dir.as_path();
        while !existing.exists() {
            existing = existing.parent().ok_or("invalid metrics directory")?;
        }
        let resolved = existing
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(dir.strip_prefix(existing).map_err(|e| e.to_string())?);
        if crate::scope::link_strip_prefix(&resolved, root).is_some() {
            return Err("metrics directory must be outside the project".into());
        }
    }
    if create && !dir.is_dir() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).map_err(|e| e.to_string())?;
    }
    let [db, ..] = files;
    if !create && !db.is_file() {
        return Ok(None);
    }
    Ok(Some(db))
}
fn connection(path: &Path, writable: bool) -> Result<Connection, String> {
    let flags = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let c = Connection::open_with_flags(path, flags).map_err(|e| e.to_string())?;
    c.busy_timeout(Duration::from_millis(100))
        .map_err(|e| e.to_string())?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let app_id: i64 = c
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if writable && version == 0 && app_id == 0 {
        let objects: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if objects != 0 {
            return Err("refusing to modify an unknown database".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        c.execute_batch("PRAGMA journal_mode=WAL; BEGIN IMMEDIATE;")
            .map_err(|e| e.to_string())?;
        c.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        c.execute_batch("PRAGMA application_id=1145132108; PRAGMA user_version=1; COMMIT;")
            .map_err(|e| e.to_string())?;
    } else if version != 1 || app_id != 1145132108 {
        return Err("unsupported DocAtlas metrics database".into());
    }
    if writable {
        // Additive schema evolution: older releases still insert/read the
        // original named columns. Old rows remain NULL (unknown), not zero.
        if detail_columns(&c)?.len() != DETAIL_COLUMNS.len() {
            c.execute_batch("BEGIN IMMEDIATE;")
                .map_err(|e| e.to_string())?;
            let present = detail_columns(&c)?;
            for (name, ty) in DETAIL_COLUMNS {
                if !present.contains(*name) {
                    c.execute_batch(&format!("ALTER TABLE operations ADD COLUMN {name} {ty};"))
                        .map_err(|e| e.to_string())?;
                }
            }
            c.execute_batch("COMMIT;").map_err(|e| e.to_string())?;
        }
        c.execute_batch("PRAGMA synchronous=NORMAL;")
            .map_err(|e| e.to_string())?;
    }
    Ok(c)
}
fn detail_columns(c: &Connection) -> Result<BTreeSet<String>, String> {
    let mut stmt = c
        .prepare("PRAGMA table_info(operations)")
        .map_err(|e| e.to_string())?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<BTreeSet<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(DETAIL_COLUMNS
        .iter()
        .filter(|(name, _)| names.contains(*name))
        .map(|(name, _)| (*name).to_owned())
        .collect())
}
fn debug_failure(error: &str) {
    if env::var("DOCATLAS_METRICS_DEBUG").as_deref() == Ok("1") {
        eprintln!("DocAtlas metrics skipped: {error}");
    }
}
fn digest(salt: &[u8], domain: &[u8], data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(salt);
    h.update(domain);
    h.update(data);
    format!("{:x}", h.finalize())
}
fn salt(c: &Connection) -> Result<Vec<u8>, String> {
    c.query_row("SELECT value FROM metadata WHERE key='salt'", [], |r| {
        r.get(0)
    })
    .map_err(|e| e.to_string())
}
fn project_id(salt: &[u8], root: &Path) -> String {
    digest(salt, b"project-v1", root.as_os_str().as_encoded_bytes())
}
#[derive(Default)]
struct Sample {
    evidence: BTreeMap<PathBuf, u64>,
    response_bytes: u64,
    docs_reused: u64,
    docs_changed: u64,
    docs_removed: u64,
    source_reused: u64,
    source_changed: u64,
    source_removed: u64,
    ast_reused: u64,
    ast_parsed: u64,
    groups: u64,
    empty_groups: u64,
    limited: bool,
    refined: bool,
    unchanged_setup: bool,
    detail_flags: u64,
    docs_restored: u64,
    source_restored: u64,
    deduplicated_items: u64,
    artifact_bytes: u64,
}
struct Active {
    root: PathBuf,
    sample: Sample,
}
thread_local! { static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) }; }
fn update(f: impl FnOnce(&mut Sample)) {
    ACTIVE.with(|a| {
        if let Some(active) = a.borrow_mut().as_mut() {
            f(&mut active.sample)
        }
    });
}
pub fn output(text: &str) {
    update(|s| s.response_bytes = s.response_bytes.saturating_add(text.len() as u64));
}
pub fn group(empty: bool) {
    update(|s| {
        s.groups += 1;
        s.empty_groups += u64::from(empty);
    });
}
fn flag(bit: u64, value: bool, limits_comparison: bool) {
    if value {
        update(|s| {
            s.detail_flags |= bit;
            s.limited |= limits_comparison;
        });
    }
}
pub fn limited(value: bool) {
    flag(INCOMPLETE, value, true);
}
pub fn output_limited(value: bool) {
    flag(OUTPUT_LIMIT, value, true);
}
pub fn alias_only(value: bool) {
    flag(ALIAS_ONLY, value, true);
}
pub fn partial_match(value: bool) {
    flag(PARTIAL_MATCH, value, true);
}
pub fn unavailable(value: bool) {
    flag(UNAVAILABLE, value, true);
}
pub fn excerpt_limited(value: bool) {
    flag(EXCERPT, value, false);
}
pub fn no_baseline() {
    flag(NO_BASELINE, true, false);
}
pub fn deduplicated(n: usize) {
    update(|s| s.deduplicated_items += n as u64);
}
pub fn artifact_bytes(n: usize) {
    update(|s| s.artifact_bytes += n as u64);
}

pub fn refinement(value: bool) {
    update(|s| s.refined |= value);
}
pub fn validation_findings(found: bool) {
    flag(VALIDATION_FINDINGS, found, false);
}
pub fn setup_status(value: &serde_json::Value) {
    validation_findings(value["error_count"].as_u64().is_some_and(|count| count > 0));
    update(|s| s.unchanged_setup |= value["status"] == "up_to_date");
}
pub fn evidence(path: &str) {
    ACTIVE.with(|a| {
        let mut a = a.borrow_mut();
        let Some(active) = a.as_mut() else { return };
        let Ok(relative) = crate::scope::relative(Path::new(path)) else {
            return;
        };
        if active.sample.evidence.contains_key(&relative) {
            return;
        }
        // Only known result paths are supplied. Do not open file content.
        let file = active.root.join(&relative);
        let Ok(canonical) = file.canonicalize() else {
            return;
        };
        if !canonical.starts_with(&active.root) {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(&file) else {
            return;
        };
        if meta.is_file() && !crate::scope::unsafe_metadata(&meta) {
            active.sample.evidence.insert(relative, meta.len());
        }
    });
}
pub fn docs_index(s: &crate::knowledge::RefreshStats) {
    update(|o| {
        o.docs_reused += s.reused as u64;
        o.docs_changed += s.changed as u64;
        o.docs_removed += s.removed as u64;
        o.docs_restored += s.restored as u64;
    });
    flag(PERSISTENT_CACHE, s.persistent, false);
    flag(CACHE_FALLBACK, s.cache_note.is_some(), false);
    flag(SCAN_LIMIT, s.scan_limited, false);
    flag(DOCUMENT_LIMIT, s.incomplete_documents > 0, false);
    flag(GRAPH_LIMIT, s.graph_limited, false);
    flag(READ_PROBLEM, s.read_problems > 0, false);
}
pub fn source_index(s: &crate::code::IndexStats) {
    update(|o| {
        o.source_reused += s.reused as u64;
        o.source_changed += s.reindexed as u64;
        o.source_removed += s.removed as u64;
        o.ast_reused += s.reused_asts as u64;
        o.ast_parsed += s.parsed as u64;
        o.source_restored += s.restored as u64;
    });
    flag(PERSISTENT_CACHE, s.persistent, false);
    flag(CACHE_FALLBACK, s.cache_note.is_some(), false);
}
pub fn find_result(result: &crate::find::FindResult) {
    limited(result.incomplete);
    for g in &result.groups {
        group(g.hits.is_empty());
        for h in &g.hits {
            excerpt_limited(h.truncated);
            alias_only(h.alias_only);
            partial_match(
                g.match_status.needs_qualification()
                    || h.match_note
                        .as_ref()
                        .is_some_and(|n| n.starts_with("partial")),
            );
            if !h.text.is_empty() {
                evidence(&h.path);
            }
        }
    }
}
pub fn locate_result(result: &crate::code::LocateReport) {
    source_index(&result.index);
    limited(result.incomplete);
    for g in &result.groups {
        group(g.hits.is_empty());
        partial_match(g.qualification_missing || g.ambiguous);
        for h in &g.hits {
            evidence(&h.path);
        }
    }
}
/// No metrics failure may alter a tool's result. The timer excludes DB writes.
pub fn measure<T>(
    root: &Path,
    surface: &str,
    operation: &str,
    fingerprint: &[u8],
    f: impl FnOnce() -> T,
    ok: impl FnOnce(&T) -> bool,
) -> T {
    if !enabled() || ACTIVE.with(|a| a.borrow().is_some()) {
        return f();
    }
    let Ok(root) = root.canonicalize() else {
        return f();
    };
    if !root.is_dir() {
        return f();
    }
    let path = match storage_path(Some(&root), true) {
        Ok(Some(path)) => path,
        Ok(None) => return f(),
        Err(e) => {
            debug_failure(&e);
            return f();
        }
    };
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(Active {
            root: root.clone(),
            sample: Sample::default(),
        })
    });
    let start = Instant::now();
    let result = f();
    let elapsed = start.elapsed().as_micros().min(i64::MAX as u128) as u64;
    let active = ACTIVE.with(|a| a.borrow_mut().take());
    if let Some(active) = active {
        if let Err(error) = record(
            &path,
            &root,
            surface,
            operation,
            fingerprint,
            active.sample,
            elapsed,
            ok(&result),
        ) {
            debug_failure(&error);
        }
    }
    result
}
#[allow(clippy::too_many_arguments)]
fn record(
    path: &Path,
    root: &Path,
    surface: &str,
    operation: &str,
    fingerprint: &[u8],
    s: Sample,
    elapsed: u64,
    ok: bool,
) -> Result<(), String> {
    let c = connection(path, true)?;
    let salt = salt(&c)?;
    let project = project_id(&salt, root);
    let fingerprint = digest(&salt, b"request-v1", fingerprint);
    let ts = now();
    let selected_evidence_bytes: Option<u64> =
        (!s.evidence.is_empty() && ok && s.response_bytes > 0 && s.detail_flags & NO_BASELINE == 0)
            .then(|| s.evidence.values().copied().sum());
    let evidence_bytes = selected_evidence_bytes.filter(|_| !s.limited && s.empty_groups == 0);
    // Repetition is exact request equality in this project within 24h, not semantic redundancy.
    c.execute("INSERT INTO operations(ts,project,surface,operation,version,ok,elapsed_us,response_bytes,evidence_bytes,evidence_files,
        docs_reused,docs_changed,docs_removed,source_reused,source_changed,source_removed,ast_reused,ast_parsed,groups,empty_groups,limited,refined,unchanged_setup,fingerprint,repeated,
        detail_flags,selected_evidence_bytes,docs_restored,source_restored,deduplicated_items,artifact_bytes)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,
        EXISTS(SELECT 1 FROM operations WHERE project=?2 AND operation=?4 AND fingerprint=?24 AND ts>=?25),?26,?27,?28,?29,?30,?31)",
        params![ts,project,surface,operation,env!("CARGO_PKG_VERSION"),ok,elapsed,s.response_bytes,evidence_bytes,s.evidence.len(),
        s.docs_reused,s.docs_changed,s.docs_removed,s.source_reused,s.source_changed,s.source_removed,s.ast_reused,s.ast_parsed,s.groups,s.empty_groups,s.limited,s.refined,s.unchanged_setup,fingerprint,ts.saturating_sub(86400),
        s.detail_flags | OUTCOME_KNOWN,selected_evidence_bytes,s.docs_restored,s.source_restored,s.deduplicated_items,s.artifact_bytes])
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[derive(Args, Debug)]
pub struct StatsArgs {
    /// All projects (default).
    #[arg(long, conflicts_with = "project")]
    pub global: bool,
    /// Only the current project (or --root).
    #[arg(long, conflicts_with = "global")]
    pub project: bool,
    /// Project root for --project.
    #[arg(long, default_value = ".", requires = "project")]
    pub root: PathBuf,
    /// Rolling UTC period, in days. Omit for all history.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=36500))]
    pub days: Option<u32>,
    /// Filter local operations by exact DocAtlas version. Agent logs are independent.
    #[arg(long, visible_alias = "version", value_name = "VERSION")]
    pub operation_version: Option<String>,
    /// Report comparable observed usage for this agent in a separate section.
    #[arg(long, value_enum, conflicts_with = "project")]
    pub client: Option<crate::usage::Client>,
    /// Explicit Codex JSONL (exec --json or rollout); read locally, never imported.
    #[arg(long, value_name = "FILE")]
    pub codex_log: Vec<PathBuf>,
    /// Treat completed turns in explicitly selected logs as protocol-eligible.
    #[arg(long, requires = "codex_log")]
    pub eligible: bool,
}
#[derive(Default, Serialize)]
struct Totals {
    calls: u64,
    errors: u64,
    classified_calls: u64,
    operational_errors: u64,
    validation_findings: u64,
    incomplete_results: u64,
    legacy_unclassified_errors: u64,
    response_bytes: u64,
    comparable_calls: u64,
    comparable_response_bytes: u64,
    full_evidence_file_bytes: u64,
    evidence_files: u64,
    docs_reused: u64,
    docs_changed: u64,
    docs_removed: u64,
    source_reused: u64,
    source_changed: u64,
    source_removed: u64,
    ast_reused: u64,
    ast_parsed: u64,
    groups: u64,
    empty_groups: u64,
    limited_calls: u64,
    refined_calls: u64,
    setup_up_to_date: u64,
    exact_repeats_24h: u64,
    mcp_calls: u64,
    cli_calls: u64,
    detailed_calls: u64,
    selected_evidence_calls: u64,
    selected_evidence_bytes: u64,
    selected_response_bytes: u64,
    incomplete_selected_calls: u64,
    limit_reasons: BTreeMap<&'static str, u64>,
    docs_restored: u64,
    source_restored: u64,
    deduplicated_items: u64,
    artifact_bytes: u64,
    #[serde(skip)]
    durations: Vec<u64>,
    #[serde(skip)]
    saved_bytes: Vec<i64>,
}
#[derive(Serialize)]
struct Summary {
    #[serde(flatten)]
    totals: Totals,
    mean_ms: Option<f64>,
    median_ms: Option<f64>,
    p95_ms: Option<f64>,
    full_file_tokens_estimate: u64,
    comparable_response_tokens_estimate: u64,
    context_tokens_estimate_all: u64,
    estimated_saved_tokens: i64,
    median_saved_tokens: Option<f64>,
    top1_positive_gain_percent: Option<f64>,
    top5_positive_gain_percent: Option<f64>,
    estimated_reduction_percent: Option<f64>,
    docs_reuse_percent: Option<f64>,
    source_reuse_percent: Option<f64>,
    ast_reuse_percent: Option<f64>,
    comparable_coverage_percent: Option<f64>,
    selected_evidence_compression_percent: Option<f64>,
}
fn ratio(n: u64, d: u64) -> Option<f64> {
    (d != 0).then(|| 100.0 * n as f64 / d as f64)
}
fn tokens(bytes: u64) -> u64 {
    bytes.div_ceil(4)
}
impl Totals {
    fn add(&mut self, r: &rusqlite::Row<'_>) -> rusqlite::Result<()> {
        self.calls += 1;
        let failed = !r.get::<_, bool>(2)?;
        self.errors += u64::from(failed);
        let outcome = r.get::<_, Option<u64>>(22)?.unwrap_or_default();
        if outcome & OUTCOME_KNOWN != 0 {
            self.classified_calls += 1;
            self.operational_errors += u64::from(failed);
            self.validation_findings += u64::from(outcome & VALIDATION_FINDINGS != 0);
            self.incomplete_results +=
                u64::from(outcome & (INCOMPLETE | OUTPUT_LIMIT | UNAVAILABLE) != 0);
        } else {
            self.legacy_unclassified_errors += u64::from(failed);
        }
        self.durations.push(r.get(3)?);
        let response: u64 = r.get(4)?;
        self.response_bytes += response;
        if let Some(full) = r.get::<_, Option<u64>>(5)? {
            self.comparable_calls += 1;
            self.full_evidence_file_bytes += full;
            self.comparable_response_bytes += response;
            self.saved_bytes.push(full as i64 - response as i64);
        }
        self.evidence_files += r.get::<_, u64>(6)?;
        self.docs_reused += r.get::<_, u64>(7)?;
        self.docs_changed += r.get::<_, u64>(8)?;
        self.docs_removed += r.get::<_, u64>(9)?;
        self.source_reused += r.get::<_, u64>(10)?;
        self.source_changed += r.get::<_, u64>(11)?;
        self.source_removed += r.get::<_, u64>(12)?;
        self.ast_reused += r.get::<_, u64>(13)?;
        self.ast_parsed += r.get::<_, u64>(14)?;
        self.groups += r.get::<_, u64>(15)?;
        self.empty_groups += r.get::<_, u64>(16)?;
        self.limited_calls += r.get::<_, u64>(17)?;
        self.refined_calls += r.get::<_, u64>(18)?;
        self.setup_up_to_date += r.get::<_, u64>(19)?;
        self.exact_repeats_24h += r.get::<_, u64>(20)?;
        if let Some(flags) = r.get::<_, Option<u64>>(22)? {
            self.detailed_calls += 1;
            for (bit, label) in [
                (INCOMPLETE, "incomplete_search"),
                (OUTPUT_LIMIT, "output_budget"),
                (PARTIAL_MATCH, "partial_match"),
                (UNAVAILABLE, "unavailable_group"),
                (EXCERPT, "bounded_excerpt"),
                (NO_BASELINE, "mixed_or_no_baseline"),
                (CACHE_FALLBACK, "cache_fallback"),
                (PERSISTENT_CACHE, "persistent_cache"),
                (SCAN_LIMIT, "scan_budget"),
                (DOCUMENT_LIMIT, "incomplete_document"),
                (GRAPH_LIMIT, "graph_budget"),
                (READ_PROBLEM, "read_problem"),
                (ALIAS_ONLY, "alias_only"),
            ] {
                if flags & bit != 0 {
                    *self.limit_reasons.entry(label).or_default() += 1;
                }
            }
        }
        if let Some(full) = r.get::<_, Option<u64>>(23)? {
            self.selected_evidence_calls += 1;
            self.selected_evidence_bytes += full;
            self.selected_response_bytes += response;
            if r.get::<_, Option<u64>>(5)?.is_none() {
                self.incomplete_selected_calls += 1;
            }
        } else if let Some(full) = r.get::<_, Option<u64>>(5)? {
            // A historical strict sample is also valid selected evidence.
            self.selected_evidence_calls += 1;
            self.selected_evidence_bytes += full;
            self.selected_response_bytes += response;
        }
        self.docs_restored += r.get::<_, Option<u64>>(24)?.unwrap_or(0);
        self.source_restored += r.get::<_, Option<u64>>(25)?.unwrap_or(0);
        self.deduplicated_items += r.get::<_, Option<u64>>(26)?.unwrap_or(0);
        self.artifact_bytes += r.get::<_, Option<u64>>(27)?.unwrap_or(0);
        if r.get::<_, String>(1)? == "mcp" {
            self.mcp_calls += 1;
        } else {
            self.cli_calls += 1;
        }
        Ok(())
    }
    fn summary(mut self) -> Summary {
        self.durations.sort_unstable();
        let n = self.durations.len();
        let quantile =
            |q: usize| (n > 0).then(|| self.durations[(n * q).div_ceil(100) - 1] as f64 / 1000.0);
        let full = tokens(self.full_evidence_file_bytes);
        let response = tokens(self.comparable_response_bytes);
        let saved = full as i64 - response as i64;
        // Retain losses for the median. Concentration uses positive contributions
        // only, so losses never inflate a single call's share beyond 100%.
        self.saved_bytes.sort_unstable();
        let count = self.saved_bytes.len();
        let median_saved_tokens = (count > 0).then(|| {
            let left = self.saved_bytes[(count - 1) / 2] as f64;
            let right = self.saved_bytes[count / 2] as f64;
            (left + right) / 8.0
        });
        let positive = self
            .saved_bytes
            .iter()
            .rev()
            .take_while(|&&v| v > 0)
            .map(|&v| v as u64);
        let total_positive: u64 = positive.clone().sum();
        let share = |k| ratio(positive.clone().take(k).sum(), total_positive);
        Summary {
            mean_ms: (n > 0)
                .then(|| self.durations.iter().map(|&d| d as f64).sum::<f64>() / n as f64 / 1000.0),
            median_ms: quantile(50),
            p95_ms: quantile(95),
            full_file_tokens_estimate: full,
            comparable_response_tokens_estimate: response,
            context_tokens_estimate_all: tokens(self.response_bytes),
            estimated_saved_tokens: saved,
            median_saved_tokens,
            top1_positive_gain_percent: share(1),
            top5_positive_gain_percent: share(5),
            estimated_reduction_percent: (full != 0).then(|| 100.0 * saved as f64 / full as f64),
            docs_reuse_percent: ratio(self.docs_reused, self.docs_reused + self.docs_changed),
            source_reuse_percent: ratio(
                self.source_reused,
                self.source_reused + self.source_changed,
            ),
            ast_reuse_percent: ratio(self.ast_reused, self.ast_reused + self.ast_parsed),
            comparable_coverage_percent: ratio(self.comparable_calls, self.calls),
            selected_evidence_compression_percent: (self.selected_evidence_bytes > 0).then(|| {
                100.0
                    * (1.0
                        - self.selected_response_bytes as f64 / self.selected_evidence_bytes as f64)
            }),
            totals: self,
        }
    }
}
#[derive(Serialize)]
pub struct Report {
    schema: u32,
    collection_enabled: bool,
    database_present: bool,
    scope: &'static str,
    days: Option<u32>,
    projects: usize,
    operation_version: Option<String>,
    by_version: BTreeMap<String, Summary>,
    total: Summary,
    by_operation: BTreeMap<String, Summary>,
    by_surface: BTreeMap<String, Summary>,
    codex: Option<crate::codex_usage::Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actual_usage: Option<serde_json::Value>,
    methodology: &'static str,
}
pub fn report(args: &StatsArgs) -> Result<Report, String> {
    let root = if args.project {
        Some(args.root.canonicalize().map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut total = Totals::default();
    let mut groups: BTreeMap<String, Totals> = BTreeMap::new();
    let mut surfaces: BTreeMap<String, Totals> = BTreeMap::new();
    let mut projects = BTreeSet::new();
    let mut versions: BTreeMap<String, Totals> = BTreeMap::new();
    let path = storage_path(root.as_deref(), false)?;
    let database_present = path.is_some();
    if let Some(path) = path {
        let c = connection(&path, false)?;
        let filter = root
            .as_ref()
            .map(|r| salt(&c).map(|s| project_id(&s, r)))
            .transpose()?;
        let since = args
            .days
            .map_or(0, |d| now().saturating_sub(u64::from(d) * 86400));
        let present = detail_columns(&c)?;
        let fields = DETAIL_COLUMNS
            .iter()
            .map(|(name, _)| {
                if present.contains(*name) {
                    (*name).to_owned()
                } else {
                    "NULL".to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("SELECT operation,surface,ok,elapsed_us,response_bytes,evidence_bytes,evidence_files,
            docs_reused,docs_changed,docs_removed,source_reused,source_changed,source_removed,ast_reused,ast_parsed,groups,empty_groups,limited,refined,unchanged_setup,repeated,project,{fields},version
            FROM operations WHERE ts>=?1 AND (?2 IS NULL OR project=?2) AND (?3 IS NULL OR version=?3)");
        let mut stmt = c.prepare(&sql).map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query(params![since, filter, args.operation_version])
            .map_err(|e| e.to_string())?;
        while let Some(r) = rows.next().map_err(|e| e.to_string())? {
            let operation: String = r.get(0).map_err(|e| e.to_string())?;
            let version: String = r
                .get(22 + DETAIL_COLUMNS.len())
                .map_err(|e| e.to_string())?;
            versions
                .entry(version)
                .or_default()
                .add(r)
                .map_err(|e| e.to_string())?;
            projects.insert(r.get::<_, String>(21).map_err(|e| e.to_string())?);
            total.add(r).map_err(|e| e.to_string())?;
            let surface: String = r.get(1).map_err(|e| e.to_string())?;
            surfaces
                .entry(surface)
                .or_default()
                .add(r)
                .map_err(|e| e.to_string())?;
            groups
                .entry(operation)
                .or_default()
                .add(r)
                .map_err(|e| e.to_string())?;
        }
    }
    let codex = if args.codex_log.is_empty() {
        None
    } else {
        Some(crate::codex_usage::analyze(&args.codex_log, args.eligible)?)
    };
    let actual_usage = args
        .client
        .map(|client| crate::usage::compare(Some(client), args.days))
        .transpose()?;
    Ok(Report { schema: 1, collection_enabled: enabled(), database_present, scope: if args.project { "project" } else { "global" }, days: args.days,
        operation_version: args.operation_version.clone(),
        by_version: versions.into_iter().map(|(k,v)| (k,v.summary())).collect(),
        projects: projects.len(), total: total.summary(), by_operation: groups.into_iter().map(|(k,v)| (k,v.summary())).collect(),
        by_surface: surfaces.into_iter().map(|(k,v)| (k,v.summary())).collect(), codex, actual_usage,
        methodology: "Local measurements. Strict estimated context reduction compares full evidence files vs response (UTF-8 bytes / 4), not actual model tokens. Selected-evidence compression also includes partial retrieval and is NOT a savings estimate. Older errors may be unclassified. Median uses signed comparable byte differences / 4. Top shares use positive gains only. The version filter applies to operations only. Setup, audit and graph-only operations have no baseline. Codex log usage is separate." })
}
pub fn print(r: &Report, gain: bool) {
    let t = &r.total;
    if !r.database_present {
        println!("No local history found; collection begins on supported operations.");
    }
    let n = &t.totals;
    let fmt = |v: Option<f64>| v.map_or("n/a".to_owned(), |v| format!("{v:.1}"));
    println!(
        "DocAtlas {} ({})",
        if gain {
            "Context Gain - estimate"
        } else {
            "Usage Statistics"
        },
        r.scope
    );
    println!(
        "Collection: {} | Projects: {} | Days: {}",
        if r.collection_enabled {
            "enabled"
        } else {
            "disabled"
        },
        r.projects,
        r.days.map_or("all".into(), |v| v.to_string())
    );
    println!(
        "Operation version: {} | Calls: {} (MCP {}, CLI {})",
        r.operation_version.as_deref().unwrap_or("all"),
        n.calls,
        n.mcp_calls,
        n.cli_calls
    );
    println!("Classified: {}/{} | operational errors: {} | validation findings: {} | incomplete results: {} | unclassified historical failures: {}",
        n.classified_calls, n.calls, n.operational_errors, n.validation_findings, n.incomplete_results, n.legacy_unclassified_errors);
    println!(
        "Response bytes: {} (~{} context tokens)",
        n.response_bytes, t.context_tokens_estimate_all
    );
    println!("Comparable calls: {} / {}", n.comparable_calls, n.calls);
    if n.comparable_calls > 0 {
        println!("Comparable coverage: {}% | median estimated tokens saved: {} | positive gain share (top 1 / top 5, %): {} / {}",
            fmt(t.comparable_coverage_percent),fmt(t.median_saved_tokens),fmt(t.top1_positive_gain_percent),fmt(t.top5_positive_gain_percent));
        println!(
            "Full selected files: ~{} tokens | Responses: ~{}",
            t.full_file_tokens_estimate, t.comparable_response_tokens_estimate
        );
        println!(
            "Estimated context reduction: {} tokens ({}%)",
            t.estimated_saved_tokens,
            fmt(t.estimated_reduction_percent)
        );
    } else {
        println!("Estimated context reduction: n/a (no comparable evidence yet)");
    }
    if n.selected_evidence_calls > 0 {
        println!("Selected evidence compression (NOT token savings): {}% across {} calls; {} non-comparable",
            fmt(t.selected_evidence_compression_percent), n.selected_evidence_calls, n.incomplete_selected_calls);
    }
    println!(
        "Detailed samples: {} / {} | deduplicated items: {} | bytes saved to private artifacts: {}",
        n.detailed_calls, n.calls, n.deduplicated_items, n.artifact_bytes
    );
    if !n.limit_reasons.is_empty() {
        println!("Detail flags (overlapping counts): {:?}", n.limit_reasons);
    }
    println!(
        "Cache restored entries: docs {} | source {}",
        n.docs_restored, n.source_restored
    );
    println!(
        "Latency ms (mean/median/p95): {}/{}/{}",
        fmt(t.mean_ms),
        fmt(t.median_ms),
        fmt(t.p95_ms)
    );
    println!(
        "Index reuse: docs {}% | source {}% | AST {}%",
        fmt(t.docs_reuse_percent),
        fmt(t.source_reuse_percent),
        fmt(t.ast_reuse_percent)
    );
    println!(
        "Reindexed: docs {} | source {} | parsed AST {}",
        n.docs_changed, n.source_changed, n.ast_parsed
    );
    println!(
        "Setup already current: {} | exact repeats (24h): {} | refinements: {}",
        n.setup_up_to_date, n.exact_repeats_24h, n.refined_calls
    );
    println!(
        "Empty evidence groups: {}/{} | limited calls: {}",
        n.empty_groups, n.groups, n.limited_calls
    );
    println!("\nBy operation");
    println!(
        "{:<23} {:>8} {:>8} {:>10} {:>10}",
        "Operation", "Calls", "Op.Err", "P95 ms", "Gain est."
    );
    for (op, s) in &r.by_operation {
        println!(
            "{:<23} {:>8} {:>8} {:>10} {:>10}",
            op,
            s.totals.calls,
            s.totals.operational_errors,
            fmt(s.p95_ms),
            if s.totals.comparable_calls > 0 {
                s.estimated_saved_tokens.to_string()
            } else {
                "n/a".into()
            }
        );
    }
    println!("\n{}", r.methodology);
    if let Some(c) = &r.codex {
        crate::codex_usage::print(c);
    }
    if let Some(actual_usage) = &r.actual_usage {
        println!("\nObserved model usage (selected client)\n{actual_usage}");
    }
}
