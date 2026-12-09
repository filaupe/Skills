//! Explicit import and paired comparison of provider-reported agent usage.
use clap::{Subcommand, ValueEnum};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DATABASE: &str = "agent/agent-usage-v1.sqlite3";
const MAX_LOG: u64 = 64 * 1024 * 1024;
const APP_ID: i64 = 0x44415553;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Client {
    Codex,
    Claude,
    Antigravity,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Import a single explicitly selected agent run into private local storage.
    Import {
        #[arg(long, value_enum)]
        client: Client,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        manifest: Option<PathBuf>,
    },
    /// Summarize observed usage and compare eligible control/DocAtlas pairs.
    Compare {
        #[arg(long, value_enum)]
        client: Option<Client>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=36500))]
        days: Option<u32>,
    },
}

pub fn run(command: Command) -> Result<Value, String> {
    match command {
        Command::Import {
            client,
            file,
            manifest,
        } => import(client, &file, manifest.as_deref()),
        Command::Compare { client, days } => compare(client, days),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Variant {
    Control,
    Docatlas,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    client_version: String,
    provider: String,
    model: String,
    effort: String,
    pair_id: String,
    task_id: String,
    variant: Variant,
    fixture_sha256: String,
    prompt_sha256: String,
    config_sha256: String,
    rtk_enabled: bool,
    task_success: Option<bool>,
    duration_ms: Option<u64>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Counts {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    cache_write_tokens: Option<u64>,
    reasoning_tokens: Option<u64>,
    tool_calls: Option<u64>,
    duration_ms: Option<u64>,
    docatlas_calls: Option<u64>,
}

fn add(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a?.checked_add(b?)
}

impl Counts {
    fn merge(&mut self, b: &Self) {
        self.input_tokens = add(self.input_tokens, b.input_tokens);
        self.output_tokens = add(self.output_tokens, b.output_tokens);
        self.cache_read_tokens = add(self.cache_read_tokens, b.cache_read_tokens);
        self.cache_write_tokens = add(self.cache_write_tokens, b.cache_write_tokens);
        self.reasoning_tokens = add(self.reasoning_tokens, b.reasoning_tokens);
        self.tool_calls = add(self.tool_calls, b.tool_calls);
        self.duration_ms = add(self.duration_ms, b.duration_ms);
        self.docatlas_calls = add(self.docatlas_calls, b.docatlas_calls);
    }

    fn tokens(&self) -> Option<u64> {
        add(self.input_tokens, self.output_tokens)
    }

    fn from_usage(client: Client, v: &Value) -> Self {
        let mut counts = Self {
            input_tokens: v["input_tokens"].as_u64(),
            output_tokens: v["output_tokens"].as_u64(),
            ..Self::default()
        };
        match client {
            Client::Codex => {
                counts.cache_read_tokens = v["cached_input_tokens"].as_u64();
                counts.reasoning_tokens = v["reasoning_output_tokens"].as_u64();
                if counts
                    .cache_read_tokens
                    .zip(counts.input_tokens)
                    .is_some_and(|(c, i)| c > i)
                {
                    counts.input_tokens = None;
                }
            }
            Client::Claude => {
                counts.cache_read_tokens = v["cache_read_input_tokens"].as_u64();
                counts.cache_write_tokens = v["cache_creation_input_tokens"].as_u64();
                counts.input_tokens = add(
                    add(counts.input_tokens, counts.cache_read_tokens),
                    counts.cache_write_tokens,
                );
            }
            Client::Antigravity => {
                counts.cache_read_tokens = v["cache_read_tokens"].as_u64();
                counts.reasoning_tokens = v["thinking_tokens"].as_u64();
                if let Some(total) = v["total_tokens"].as_u64() {
                    if counts.tokens() != Some(total) {
                        counts.input_tokens = None;
                    }
                }
            }
        }
        counts
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Observation {
    session: Option<String>,
    provider: Option<String>,
    model: Option<String>,
    completed: bool,
    counts: Counts,
    mixed_models: bool,
}

fn record_model(models: &mut BTreeSet<String>, value: &Value) {
    if let Some(model) = string(value) {
        models.insert(model);
    }
}

fn finish_models(result: &mut Observation, models: BTreeSet<String>) {
    result.mixed_models = models.len() > 1;
    result.model = if models.len() == 1 {
        models.into_iter().next()
    } else {
        None
    };
}

fn string(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn label(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 128
        && v.as_bytes()[0].is_ascii_alphanumeric()
        && !v.contains("..")
        && !v.contains(":/")
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
}

fn session_id(current: &mut Option<String>, value: &Value) -> Result<(), String> {
    if let Some(id) = value.as_str().filter(|s| !s.is_empty()) {
        if current.as_deref().is_some_and(|known| known != id) {
            return Err("selected usage log contains multiple sessions".into());
        }
        if current.is_none() {
            *current = Some(id.to_owned());
        }
    }
    Ok(())
}

fn aggregate(mut items: impl Iterator<Item = Counts>) -> Counts {
    let Some(mut result) = items.next() else {
        return Counts::default();
    };
    for item in items {
        result.merge(&item);
    }
    result
}

fn is_docatlas_mcp(name: &str) -> bool {
    name.starts_with("mcp__docatlas__")
}

fn is_docatlas_cli(command: &str) -> bool {
    let name = command
        .split_ascii_whitespace()
        .next()
        .unwrap_or_default()
        .trim_matches(['"', '\'']);
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.eq_ignore_ascii_case("docatlas") || name.eq_ignore_ascii_case("docatlas.exe")
}

fn codex_tool(v: &Value) -> Option<bool> {
    match v["type"].as_str()? {
        "mcp_tool_call" | "McpToolCall" => {
            let server = v["server"].as_str()?;
            Some(server == "docatlas" || server.ends_with(":docatlas"))
        }
        "command_execution" | "CommandExecution" => {
            Some(v["command"].as_str().is_some_and(is_docatlas_cli))
        }
        "web_search" | "file_change" | "collab_tool_call" => Some(false),
        _ => None,
    }
}

fn codex(items: Vec<Value>) -> Result<Observation, String> {
    #[derive(Default)]
    struct Turn {
        counts: Option<Counts>,
        completed: bool,
        tools: BTreeMap<String, bool>,
    }
    let mut result = Observation::default();
    let mut turns = BTreeMap::<String, Turn>::new();
    let mut current = String::from("cli-0");
    let mut ordinal = 0;
    let mut seen_exec = false;
    let mut seen_rollout = false;
    let mut models = BTreeSet::new();
    for v in items {
        match v["type"].as_str().unwrap_or_default() {
            "thread.started" => {
                session_id(&mut result.session, &v["thread_id"])?;
                seen_exec = true;
            }
            "session_meta" => {
                session_id(&mut result.session, &v["payload"]["id"])?;
                result.provider = string(&v["payload"]["model_provider"]);
                seen_rollout = true;
            }
            "turn_context" => {
                record_model(&mut models, &v["payload"]["model"]);
            }
            "turn.started" => {
                ordinal += 1;
                current = format!("cli-{ordinal}");
                turns.entry(current.clone()).or_default();
                seen_exec = true;
            }
            "turn.completed" | "turn.failed" => {
                let turn = turns.entry(current.clone()).or_default();
                turn.completed = v["type"] == "turn.completed";
                if v["usage"].is_object() {
                    turn.counts = Some(Counts::from_usage(Client::Codex, &v["usage"]));
                }
                seen_exec = true;
            }
            "item.completed" => {
                if let (Some(id), Some(docatlas)) =
                    (v["item"]["id"].as_str(), codex_tool(&v["item"]))
                {
                    turns
                        .entry(current.clone())
                        .or_default()
                        .tools
                        .insert(id.to_owned(), docatlas);
                }
            }
            "token_usage_record" | "event_msg" => {
                let p = &v["payload"];
                let Some(id) = p["turn_id"].as_str() else {
                    continue;
                };
                let turn = turns.entry(id.to_owned()).or_default();
                if v["type"] == "token_usage_record" {
                    turn.counts = Some(Counts::from_usage(Client::Codex, &p["turn_token_usage"]));
                } else {
                    match p["type"].as_str().unwrap_or_default() {
                        "task_complete" => turn.completed = p["error"].is_null(),
                        "item_completed" => {
                            if let (Some(id), Some(docatlas)) =
                                (p["item"]["id"].as_str(), codex_tool(&p["item"]))
                            {
                                turn.tools.insert(id.to_owned(), docatlas);
                            }
                        }
                        _ => {}
                    }
                }
                seen_rollout = true;
            }
            _ => {}
        }
    }
    if seen_exec == seen_rollout || turns.is_empty() {
        return Err("expected one Codex exec or rollout stream with a recorded turn".into());
    }
    finish_models(&mut result, models);
    result.completed = turns.values().all(|t| t.completed);
    result.counts = aggregate(turns.into_values().map(|turn| {
        let mut counts = turn.counts.unwrap_or_default();
        // Rollouts can omit tool events even when the usage record is available.
        if seen_exec || !turn.tools.is_empty() {
            counts.tool_calls = Some(turn.tools.len() as u64);
            counts.docatlas_calls = Some(turn.tools.values().filter(|&&v| v).count() as u64);
        }
        counts
    }));
    Ok(result)
}

fn claude(items: Vec<Value>) -> Result<Observation, String> {
    let mut summary = None;
    let mut result = Observation::default();
    let mut tools = BTreeMap::new();
    let mut streamed = false;
    let mut terminal = false;
    let mut models = BTreeSet::new();
    for v in items {
        match v["type"].as_str().unwrap_or_default() {
            "system" if v["subtype"] == "init" => {
                session_id(&mut result.session, &v["session_id"])?;
                record_model(&mut models, &v["model"]);
                streamed = true;
            }
            "assistant" => {
                terminal = false;
                record_model(&mut models, &v["message"]["model"]);
                if let Some(content) = v["message"]["content"].as_array() {
                    for tool in content.iter().filter(|v| v["type"] == "tool_use") {
                        if let Some(id) = tool["id"].as_str() {
                            let name = tool["name"].as_str().unwrap_or_default();
                            tools.insert(
                                id.to_owned(),
                                is_docatlas_mcp(name)
                                    || (name == "Bash"
                                        && tool["input"]["command"]
                                            .as_str()
                                            .is_some_and(is_docatlas_cli)),
                            );
                        }
                    }
                }
                streamed = true;
            }
            "user" => terminal = false,
            "result" => {
                session_id(&mut result.session, &v["session_id"])?;
                if let Some(usage) = v["modelUsage"].as_object() {
                    models.extend(usage.keys().cloned());
                }
                terminal = true;
                summary = Some(v);
            }
            _ => {}
        }
    }
    if summary.is_none() && !streamed {
        return Err("expected a Claude Code result or recognized event stream".into());
    }
    finish_models(&mut result, models);
    if let Some(summary) = summary {
        result.completed =
            terminal && summary["subtype"] == "success" && summary["is_error"] == false;
        result.counts = Counts::from_usage(Client::Claude, &summary["usage"]);
        result.counts.duration_ms = summary["duration_ms"].as_u64();
    }
    if streamed {
        result.counts.tool_calls = Some(tools.len() as u64);
        result.counts.docatlas_calls = Some(tools.values().filter(|&&v| v).count() as u64);
    }
    Ok(result)
}

fn antigravity(items: Vec<Value>) -> Result<Observation, String> {
    let mut summary = None;
    let mut result = Observation::default();
    let mut tools = BTreeMap::new();
    let mut streamed = false;
    let mut terminal = false;
    let mut models = BTreeSet::new();
    for v in items {
        match v["event"].as_str() {
            Some("init") => {
                session_id(&mut result.session, &v["conversation_id"])?;
                record_model(&mut models, &v["init"]["model"]);
                result.provider = string(&v["init"]["provider"]);
                streamed = true;
            }
            Some("step_update") => {
                terminal = false;
                let step = &v["step_update"];
                session_id(&mut result.session, &step["conversation_id"])?;
                if step["state"] == "DONE" && step["step_type"] == "tool" {
                    if let Some(index) = step["step_index"].as_u64() {
                        let name = step["tool_name"].as_str().unwrap_or_default();
                        let command = &step["tool_info"]["parameters"]["CommandLine"];
                        tools.insert(
                            index,
                            is_docatlas_mcp(name)
                                || (name == "run_command"
                                    && command.as_str().is_some_and(is_docatlas_cli)),
                        );
                    }
                }
                streamed = true;
            }
            Some("result") => {
                session_id(&mut result.session, &v["result"]["conversation_id"])?;
                terminal = true;
                summary = Some(v["result"].clone());
            }
            None if v["usage"].is_object() && v["status"].is_string() => {
                session_id(&mut result.session, &v["conversation_id"])?;
                terminal = true;
                summary = Some(v);
            }
            _ => {}
        }
    }
    if summary.is_none() && !streamed {
        return Err("expected an Antigravity result or recognized event stream".into());
    }
    finish_models(&mut result, models);
    if let Some(summary) = summary {
        result.completed =
            terminal && summary["status"] == "SUCCESS" && summary["finished_reason"].is_null();
        // Terminal counters are cumulative; intermediate step counters are never added.
        result.counts = Counts::from_usage(Client::Antigravity, &summary["usage"]);
        result.counts.duration_ms = summary["duration_seconds"].as_f64().and_then(|s| {
            let ms = s * 1000.0;
            (ms.is_finite() && (0.0..(u64::MAX as f64)).contains(&ms)).then(|| ms.round() as u64)
        });
    }
    if streamed {
        result.counts.tool_calls = Some(tools.len() as u64);
        result.counts.docatlas_calls = Some(tools.values().filter(|&&v| v).count() as u64);
    }
    Ok(result)
}

fn read_plain(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let info = fs::symlink_metadata(path).map_err(|_| "unable to inspect selected usage file")?;
    if !info.is_file() || crate::scope::unsafe_metadata(&info) || info.len() > max {
        return Err("selected usage input must be a regular file within the size limit".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| "unable to open selected usage file")?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "unable to read selected usage file")?;
    if bytes.len() as u64 > max {
        return Err("selected usage input exceeds the size limit".into());
    }
    Ok(bytes)
}

fn parse(client: Client, bytes: &[u8]) -> Result<Observation, String> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let values = if let Ok(v @ Value::Object(_)) = serde_json::from_slice::<Value>(bytes) {
        vec![v]
    } else {
        let mut values = Vec::new();
        for row in bytes.split(|&b| b == b'\n') {
            if row.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            if let Ok(v @ Value::Object(_)) = serde_json::from_slice::<Value>(row) {
                values.push(v);
            } else {
                return Err("selected usage log contains an invalid JSON record".into());
            }
        }
        values
    };
    match client {
        Client::Codex => codex(values),
        Client::Claude => claude(values),
        Client::Antigravity => antigravity(values),
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Run {
    client: Client,
    provider: Option<String>,
    model: Option<String>,
    counts: Counts,
    completed: bool,
    task_success: Option<bool>,
    pair: Option<String>,
    match_key: Option<String>,
    variant: Option<Variant>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn store_path(create: bool) -> Result<Option<PathBuf>, String> {
    let cwd = env::current_dir()
        .and_then(|p| p.canonicalize())
        .map_err(|_| "unable to resolve current workspace")?;
    let root = cwd
        .ancestors()
        .find(|p| p.join(".git").exists())
        .unwrap_or(&cwd);
    crate::metrics::database_path(Some(root), create, DATABASE)
}

fn database(path: &Path, writable: bool) -> Result<Connection, String> {
    let flags = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let parent = path
            .parent()
            .ok_or("invalid agent usage database directory")?;
        if writable {
            match fs::DirBuilder::new().mode(0o700).create(parent) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("unable to create private agent usage directory".into()),
            }
        }
        let dir =
            fs::symlink_metadata(parent).map_err(|_| "agent usage directory is unavailable")?;
        if !dir.is_dir() || !crate::mcp_link_policy::private_unix(&dir, true) {
            return Err("agent usage database requires a private directory".into());
        }
        if writable {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
            {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("unable to create private agent usage database".into()),
            }
        }
        let info = fs::symlink_metadata(path).map_err(|_| "agent usage database is unavailable")?;
        if !info.is_file() || !crate::mcp_link_policy::private_unix(&info, false) {
            return Err("agent usage database must be a private regular file".into());
        }
    }
    #[cfg(windows)]
    let (_directory_handle, real_directory) = {
        use crate::mcp_link_policy::windows;
        let directory = path
            .parent()
            .ok_or("invalid agent usage database directory")?;
        if writable {
            windows::create_private_directory(directory)
                .map_err(|_| "unable to create private agent usage directory")?;
        }
        windows::open_directory(directory)
            .map_err(|_| "agent usage database requires a private directory")?
    };
    // Windows returns a verbatim canonical path for the verified directory.
    // Bind the database and its sidecars to that directory before inspecting
    // or opening them. Never canonicalize the file itself (it may be a link).
    #[cfg(windows)]
    let canonical_path = real_directory.join(
        path.file_name()
            .ok_or("invalid agent usage database name")?,
    );
    #[cfg(windows)]
    let path = canonical_path.as_path();

    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let candidate = PathBuf::from(name);
        match fs::symlink_metadata(&candidate) {
            Ok(_) => crate::index_cache::check_file(&candidate)
                .map_err(|_| "agent usage database and sidecars must be private regular files")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err("unable to inspect agent usage storage".into()),
        }
    }
    let mut conn = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)
        .map_err(db_error)?;
    #[cfg(windows)]
    {
        let input = File::open(path).map_err(|_| "agent usage database is unavailable")?;
        let name = path
            .file_name()
            .ok_or("invalid agent usage database name")?;
        crate::mcp_link_policy::windows::check_file(&input, &real_directory.join(name))
            .map_err(|_| "agent usage database must be a private regular file")?;
    }
    conn.busy_timeout(Duration::from_secs(2))
        .map_err(db_error)?;
    if writable {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let id: i64 = tx
            .query_row("PRAGMA application_id", [], |row| row.get(0))
            .map_err(db_error)?;
        let version: i64 = tx
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(db_error)?;
        if id == 0 && version == 0 {
            let count: i64 = tx
                .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
                .map_err(db_error)?;
            if count != 0 {
                return Err("refusing to modify an unknown agent usage database".into());
            }
            tx.execute_batch("CREATE TABLE salt (value BLOB NOT NULL);
                INSERT INTO salt VALUES (randomblob(32));
                CREATE TABLE runs (identity TEXT PRIMARY KEY, imported_at INTEGER NOT NULL, result TEXT NOT NULL);
                CREATE INDEX runs_time ON runs(imported_at);").map_err(db_error)?;
            tx.pragma_update(None, "application_id", APP_ID)
                .map_err(db_error)?;
            tx.pragma_update(None, "user_version", 1)
                .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
    }
    let id: i64 = conn
        .query_row("PRAGMA application_id", [], |row| row.get(0))
        .map_err(db_error)?;
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)?;
    if id != APP_ID || version != 1 {
        return Err("unsupported agent usage database".into());
    }
    Ok(conn)
}

fn db_error(_: rusqlite::Error) -> String {
    "agent usage database operation failed".into()
}

fn protected(salt: &[u8], domain: &str, value: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(salt);
    digest.update(domain);
    digest.update([0]);
    digest.update(value);
    format!("{:x}", digest.finalize())
}

fn import(client: Client, file: &Path, manifest: Option<&Path>) -> Result<Value, String> {
    let bytes = read_plain(file, MAX_LOG)?;
    let mut observed = parse(client, &bytes)?;
    let manifest = manifest
        .map(|p| {
            let contents = read_plain(p, 16 * 1024)?;
            let m: Manifest = serde_json::from_slice(
                contents
                    .strip_prefix(&[0xef, 0xbb, 0xbf])
                    .unwrap_or(&contents),
            )
            .map_err(|_| "invalid agent usage manifest")?;
            let hashes = [&m.fixture_sha256, &m.prompt_sha256, &m.config_sha256];
            let labels = [
                &m.client_version,
                &m.provider,
                &m.model,
                &m.effort,
                &m.pair_id,
                &m.task_id,
            ];
            if m.schema != 1
                || !hashes
                    .iter()
                    .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                || !labels.iter().all(|s| label(s))
            {
                return Err("invalid agent usage manifest fields".to_owned());
            }
            if observed.mixed_models {
                return Err(
                    "a single-model manifest cannot certify a run with multiple observed models"
                        .into(),
                );
            }
            if observed
                .model
                .as_ref()
                .is_some_and(|model| model != &m.model)
                || observed
                    .provider
                    .as_ref()
                    .is_some_and(|provider| provider != &m.provider)
            {
                return Err(
                    "agent usage manifest differs from the observed provider or model".into(),
                );
            }
            Ok(m)
        })
        .transpose()?;
    if observed.counts.duration_ms.is_none() {
        observed.counts.duration_ms = manifest.as_ref().and_then(|m| m.duration_ms);
    }
    let path = store_path(true)?.ok_or("agent usage storage unavailable")?;
    let mut db = database(&path, true)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let salt: Vec<u8> = tx
        .query_row("SELECT value FROM salt", [], |row| row.get(0))
        .map_err(db_error)?;
    let client_key = format!("{client:?}");
    let identity = protected(
        &salt,
        &client_key,
        observed.session.as_deref().map_or(&bytes, str::as_bytes),
    );
    let (pair, match_key, variant) = if let Some(m) = &manifest {
        (
            Some(protected(&salt, &client_key, m.pair_id.as_bytes())),
            Some(protected(
                &salt,
                "usage-pair",
                json!([
                    m.client_version,
                    m.provider,
                    m.model,
                    m.effort,
                    m.task_id,
                    m.fixture_sha256.to_ascii_lowercase(),
                    m.prompt_sha256.to_ascii_lowercase(),
                    m.config_sha256.to_ascii_lowercase(),
                    m.rtk_enabled
                ])
                .to_string()
                .as_bytes(),
            )),
            Some(m.variant),
        )
    } else {
        (None, None, None)
    };
    let run = Run {
        client,
        provider: manifest
            .as_ref()
            .map(|m| m.provider.clone())
            .or(observed.provider.filter(|p| label(p))),
        model: manifest
            .as_ref()
            .map(|m| m.model.clone())
            .or(observed.model.filter(|m| label(m))),
        counts: observed.counts,
        completed: observed.completed,
        task_success: manifest.as_ref().and_then(|m| m.task_success),
        pair,
        match_key,
        variant,
    };
    let record = serde_json::to_string(&run).map_err(|_| "unable to encode agent usage")?;
    let previous: Option<String> = tx
        .query_row(
            "SELECT result FROM runs WHERE identity=?",
            [&identity],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    let mut reviewed = false;
    if let Some(before) = previous.as_ref().filter(|before| *before != &record) {
        let mut before: Run =
            serde_json::from_str(before).map_err(|_| "invalid agent usage record")?;
        if before.pair.is_none() || before.task_success.is_some() || run.task_success.is_none() {
            return Err("agent run was already imported with different data or manifest".into());
        }
        before.task_success = run.task_success;
        if before != run {
            return Err("agent run was already imported with different data or manifest".into());
        }
        tx.execute(
            "UPDATE runs SET result=? WHERE identity=?",
            params![record, identity],
        )
        .map_err(db_error)?;
        reviewed = true;
    }
    if previous.is_none() {
        tx.execute(
            "INSERT INTO runs VALUES (?, ?, ?)",
            params![identity, now(), record],
        )
        .map_err(db_error)?;
    }
    tx.commit().map_err(db_error)?;
    Ok(
        json!({"schema":1,"client":client,"imported":previous.is_none(),"reviewed":reviewed,"completed":run.completed,
        "provider":run.provider,"model":run.model,"task_success":run.task_success,"usage":run.counts}),
    )
}

#[derive(Default, Serialize)]
struct Group {
    runs: usize,
    runs_with_tokens: usize,
    observed_tokens: Option<u64>,
    failed_or_interrupted: usize,
    pending_review: usize,
    without_manifest: usize,
    comparable_pairs: usize,
    excluded_pairs: usize,
    control: Option<Counts>,
    docatlas: Option<Counts>,
    savings_percent: Option<f64>,
}

pub fn compare(client: Option<Client>, days: Option<u32>) -> Result<Value, String> {
    let mut runs = Vec::new();
    if let Some(path) = store_path(false)? {
        let db = database(&path, false)?;
        let cutoff = days.map_or(0, |d| now().saturating_sub(u64::from(d) * 86_400));
        let mut statement = db
            .prepare("SELECT result FROM runs WHERE imported_at >= ?")
            .map_err(db_error)?;
        let records = statement
            .query_map([cutoff], |row| row.get::<_, String>(0))
            .map_err(db_error)?;
        for record in records {
            let run: Run = serde_json::from_str(&record.map_err(db_error)?)
                .map_err(|_| "invalid agent usage record")?;
            if client.is_none_or(|c| c == run.client) {
                runs.push(run);
            }
        }
    }
    Ok(compare_runs(client, days, &runs))
}

fn compare_runs(client: Option<Client>, days: Option<u32>, runs: &[Run]) -> Value {
    fn key(run: &Run) -> (Client, Option<&str>, Option<&str>) {
        (run.client, run.provider.as_deref(), run.model.as_deref())
    }
    let mut groups = BTreeMap::<_, Group>::new();
    let mut pairs = BTreeMap::<_, Vec<&Run>>::new();
    for run in runs {
        let group = groups.entry(key(run)).or_default();
        group.runs += 1;
        if let Some(total) = run.counts.tokens() {
            group.observed_tokens = if group.runs_with_tokens == 0 {
                Some(total)
            } else {
                add(group.observed_tokens, Some(total))
            };
            group.runs_with_tokens += 1;
        }
        if !run.completed || run.task_success == Some(false) {
            group.failed_or_interrupted += 1;
        }
        if run.completed && run.pair.is_some() && run.task_success.is_none() {
            group.pending_review += 1;
        }
        if let Some(pair) = &run.pair {
            pairs.entry((run.client, pair)).or_default().push(run);
        } else {
            group.without_manifest += 1;
        }
    }
    for pair in pairs.into_values() {
        let eligible =
            |r: &Run| r.completed && r.task_success == Some(true) && r.counts.tokens().is_some();
        if let [first, second] = pair.as_slice() {
            if eligible(first)
                && eligible(second)
                && first.match_key == second.match_key
                && first.variant != second.variant
            {
                let (control, docatlas) = if first.variant == Some(Variant::Control) {
                    (*first, *second)
                } else {
                    (*second, *first)
                };
                let group = groups
                    .get_mut(&(
                        first.client,
                        first.provider.as_deref(),
                        first.model.as_deref(),
                    ))
                    .unwrap();
                group.comparable_pairs += 1;
                for (target, counts) in [
                    (&mut group.control, &control.counts),
                    (&mut group.docatlas, &docatlas.counts),
                ] {
                    if let Some(previous) = target {
                        previous.merge(counts);
                    } else {
                        *target = Some(counts.clone());
                    }
                }
                continue;
            }
        }
        for key in pair.into_iter().map(key).collect::<BTreeSet<_>>() {
            groups.get_mut(&key).unwrap().excluded_pairs += 1;
        }
    }
    let groups: Vec<_> = groups
        .into_iter()
        .map(|((client, provider, model), mut group)| {
            if let (Some(control), Some(docatlas)) = (&group.control, &group.docatlas) {
                group.savings_percent =
                    control
                        .tokens()
                        .zip(docatlas.tokens())
                        .and_then(|(before, after)| {
                            (before > 0).then(|| (1.0 - after as f64 / before as f64) * 100.0)
                        });
            }
            json!({"client":client,"provider":provider,"model":model,"summary":group})
        })
        .collect();
    json!({"schema":1,"client":client,"days":days,"groups":groups,
        "methodology":"Observed model usage. Savings use complete and correct pairs with matching manifests. Days filter by local import time. Unknown counters are null."})
}
