//! Explicit, local inspection of selected Codex JSONL logs. No log is copied or stored.
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufRead, BufReader},
    path::PathBuf,
};

#[derive(Default, Clone, Serialize)]
struct Usage {
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
    total_tokens: u64,
    uncached_tokens: u64,
}
impl Usage {
    fn from(v: &Value) -> Option<Self> {
        let input = v["input_tokens"].as_u64()?;
        let cached = v["cached_input_tokens"].as_u64()?;
        let output = v["output_tokens"].as_u64()?;
        if cached > input {
            return None;
        }
        Some(Self {
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
            total_tokens: input.saturating_add(output),
            uncached_tokens: input.saturating_sub(cached).saturating_add(output),
        })
    }
    fn add(&mut self, other: &Self) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.cached_input_tokens = self
            .cached_input_tokens
            .saturating_add(other.cached_input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
        self.uncached_tokens = self.uncached_tokens.saturating_add(other.uncached_tokens);
    }
}
#[derive(Default)]
struct Turn {
    usage: Option<Usage>,
    first: Option<&'static str>,
    completed: bool,
    mcp: u64,
    first_context_ok: bool,
}
fn observe(turn: &mut Turn, item: &Value, completed: bool) {
    let kind = item["type"].as_str().unwrap_or("");
    if matches!(kind, "mcp_tool_call" | "McpToolCall") {
        let server = item["server"].as_str().unwrap_or("");
        if server == "docatlas" || server.ends_with(":docatlas") {
            let tool = item["tool"].as_str().unwrap_or("");
            if completed {
                turn.mcp += 1;
            }
            let lane = if tool == "project_context" {
                "project_context"
            } else {
                "other_docatlas"
            };
            if turn.first.is_none() {
                turn.first = Some(lane);
            }
            if lane == "project_context" && turn.first == Some(lane) && completed && turn.mcp == 1 {
                turn.first_context_ok = item["status"].as_str() == Some("completed")
                    && item["error"].is_null()
                    && item["result"]["isError"] != true
                    && item["result"]["is_error"] != true;
            }
        }
    } else if matches!(kind, "command_execution" | "CommandExecution") {
        let command = item["command"].as_str().unwrap_or("").to_ascii_lowercase();
        let kind = if command.contains("docatlas")
            && (command.contains(" context")
                || command.contains(" find")
                || command.contains(" section"))
        {
            Some("docatlas_cli")
        } else if command.contains("env:psmodulepath")
            || command.contains("get-command ")
            || command.contains("which docatlas")
        {
            None
        } else if [
            "rg ",
            "rg.exe",
            "ripgrep",
            "get-content",
            "select-string",
            "get-childitem",
            "cat ",
            "grep ",
            "findstr ",
            "git grep",
            "git show",
        ]
        .iter()
        .any(|p| command.contains(p))
        {
            Some("local_retrieval")
        } else {
            None
        };
        if turn.first.is_none() {
            turn.first = kind;
        }
    }
}
#[derive(Serialize)]
pub struct Report {
    files: usize,
    observed_turns: u64,
    completed_turns: u64,
    interrupted_or_open_turns: u64,
    turns_with_usage: u64,
    usage: Usage,
    interrupted_usage: Usage,
    observed_docatlas_calls: u64,
    first_project_context_success: u64,
    first_other_docatlas: u64,
    first_local_or_cli: u64,
    first_unknown: u64,
    eligible_turns: Option<u64>,
    first_context_percent: Option<f64>,
    malformed_lines: u64,
    note: &'static str,
}
pub fn analyze(paths: &[PathBuf], eligible: bool) -> Result<Report, String> {
    let mut report = Report { files:0,observed_turns:0,completed_turns:0,interrupted_or_open_turns:0,turns_with_usage:0,usage:Usage::default(),interrupted_usage:Usage::default(),
        observed_docatlas_calls:0,first_project_context_success:0,first_other_docatlas:0,
        first_local_or_cli:0,first_unknown:0,eligible_turns:None,first_context_percent:None,malformed_lines:0,
        note:"Selected logs only, independent of --days/--project. Actual recorded Codex usage including interrupted/open turns; not DocAtlas-attributed savings. First-retrieval proxy: recognized commands/MCP only, not full protocol correctness; --eligible explicitly asserts the selected completed turns needed retrieval." };
    let mut seen_paths = BTreeSet::new();
    let mut seen_turns = BTreeSet::new();
    for path in paths {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if !seen_paths.insert(path.clone()) {
            continue;
        }
        let file = File::open(&path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Codex log must be a regular JSONL file".into());
        }
        report.files += 1;
        let mut turns: BTreeMap<String, Turn> = BTreeMap::new();
        let mut session = String::new();
        let mut cli_turn = 0u64;
        let mut current = String::new();
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|e| e.to_string())?;
            if line.trim().is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                report.malformed_lines += 1;
                continue;
            };
            let ty = v["type"].as_str().unwrap_or("");
            match ty {
                "thread.started" => session = v["thread_id"].as_str().unwrap_or("").to_owned(),
                "turn.started" => {
                    cli_turn += 1;
                    current = format!("cli-{cli_turn}");
                    turns.entry(current.clone()).or_default();
                }
                "item.started" | "item.completed" => {
                    if !current.is_empty() {
                        observe(
                            turns.entry(current.clone()).or_default(),
                            &v["item"],
                            ty == "item.completed",
                        );
                    }
                }
                "turn.completed" => {
                    if current.is_empty() {
                        cli_turn += 1;
                        current = format!("cli-{cli_turn}");
                    }
                    let turn = turns.entry(current.clone()).or_default();
                    turn.usage = Usage::from(&v["usage"]);
                    turn.completed = true;
                }
                "session_meta" => {
                    session = v["payload"]["id"].as_str().unwrap_or("").to_owned();
                }
                "token_usage_record" => {
                    let p = &v["payload"];
                    if let Some(id) = p["turn_id"].as_str() {
                        if let Some(u) = Usage::from(&p["turn_token_usage"]) {
                            turns.entry(id.to_owned()).or_default().usage = Some(u);
                        }
                    }
                }
                "event_msg" => {
                    let p = &v["payload"];
                    let Some(id) = p["turn_id"].as_str() else {
                        continue;
                    };
                    let turn = turns.entry(id.to_owned()).or_default();
                    match p["type"].as_str().unwrap_or("") {
                        "item_completed" => observe(turn, &p["item"], true),
                        "task_complete" => turn.completed = p["error"].is_null(),
                        _ => (),
                    }
                }
                _ => (),
            }
        }
        for (id, t) in turns {
            if !session.is_empty() && !seen_turns.insert((session.clone(), id)) {
                continue;
            }
            report.observed_turns += 1;
            report.observed_docatlas_calls += t.mcp;
            if let Some(u) = &t.usage {
                report.turns_with_usage += 1;
                report.usage.add(u);
                if !t.completed {
                    report.interrupted_usage.add(u);
                }
            }
            if !t.completed {
                report.interrupted_or_open_turns += 1;
                continue;
            }
            report.completed_turns += 1;
            match t.first {
                Some("project_context") if t.first_context_ok => {
                    report.first_project_context_success += 1
                }
                Some("project_context" | "other_docatlas") => report.first_other_docatlas += 1,
                Some(_) => report.first_local_or_cli += 1,
                None => report.first_unknown += 1,
            }
        }
    }
    if eligible {
        report.eligible_turns = Some(report.completed_turns);
        if report.completed_turns > 0 {
            report.first_context_percent = Some(
                100.0 * report.first_project_context_success as f64 / report.completed_turns as f64,
            );
        }
    }
    Ok(report)
}
pub fn print(r: &Report) {
    println!("\nCodex - observed whole-turn tokens (selected logs)");
    println!(
        "Observed turns: {} | completed: {} | interrupted/open: {} | turns with usage: {}",
        r.observed_turns, r.completed_turns, r.interrupted_or_open_turns, r.turns_with_usage
    );
    println!(
        "Actual total tokens: {} | actual uncached: {} | interrupted/open tokens: {}",
        r.usage.total_tokens, r.usage.uncached_tokens, r.interrupted_usage.total_tokens
    );
    println!("DocAtlas MCP calls: {} | successful first context: {} | other/failed DocAtlas first: {} | local/CLI first: {} | unknown: {}",r.observed_docatlas_calls,r.first_project_context_success,r.first_other_docatlas,r.first_local_or_cli,r.first_unknown);
    if let Some(p) = r.first_context_percent {
        println!("First-context proxy on explicitly eligible turns: {p:.2}%");
    }
    println!("{}", r.note);
}
