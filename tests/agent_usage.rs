use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_docatlas"));
    let root = root.canonicalize().unwrap();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    cmd.current_dir(project)
        .env("DOCATLAS_METRICS_DIR", root.join("metrics"));
    cmd
}

fn parsed(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn log(root: &Path, name: &str, values: &[Value]) -> std::path::PathBuf {
    let path = root.join(name);
    let stream = values
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&path, stream).unwrap();
    path
}

fn import(root: &Path, client: &str, file: &Path, manifest: Option<&Path>) -> Output {
    let mut cmd = command(root);
    cmd.args(["usage", "import", "--client", client, "--file"])
        .arg(file);
    if let Some(manifest) = manifest {
        cmd.arg("--manifest").arg(manifest);
    }
    cmd.output().unwrap()
}

fn manifest(
    root: &Path,
    name: &str,
    pair: &str,
    variant: &str,
    correct: bool,
) -> std::path::PathBuf {
    log(
        root,
        name,
        &[json!({
            "schema":1,"client_version":"1.0","provider":"example","model":"m-test",
            "effort":"low","pair_id":pair,"task_id":"synthetic","variant":variant,
            "fixture_sha256":"1".repeat(64),"prompt_sha256":"2".repeat(64),
            "config_sha256":"3".repeat(64),"rtk_enabled":false,"task_success":correct
        })],
    )
}

#[test]
fn paired_usage_stays_separate_from_estimates_and_excludes_failed_or_mismatched_runs() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    for (i, pair, variant, correct, input) in [
        (1, "pair-1", "control", true, 100),
        (2, "pair-1", "docatlas", true, 60),
        (3, "pair-2", "control", true, 100),
        (4, "pair-2", "docatlas", false, 1),
    ] {
        let file = log(
            root,
            &format!("claude-{i}.json"),
            &[json!({
                "type":"result","subtype":"success","is_error":false,"duration_ms":15,
                "result":"PRIVATE-RESPONSE-MARKER","session_id":format!("PRIVATE-SESSION-{i}"),
                "usage":{"input_tokens":input,"output_tokens":10,
                    "cache_read_input_tokens":20,"cache_creation_input_tokens":5}
            })],
        );
        let manifest = manifest(root, &format!("manifest-{i}.json"), pair, variant, correct);
        let row = parsed(import(root, "claude", &file, Some(&manifest)));
        assert_eq!(row["usage"]["input_tokens"], input + 25);
        assert!(row["usage"]["reasoning_tokens"].is_null());
        assert_eq!(row["imported"], true);
        assert_eq!(
            parsed(import(root, "claude", &file, Some(&manifest)))["imported"],
            false
        );
    }
    let report = parsed(
        command(root)
            .args(["usage", "compare", "--client", "claude", "--days", "7"])
            .output()
            .unwrap(),
    );
    let summary = &report["groups"][0]["summary"];
    assert_eq!(summary["runs"], 4);
    assert_eq!(summary["comparable_pairs"], 1);
    assert_eq!(summary["excluded_pairs"], 1);
    assert_eq!(summary["control"]["input_tokens"], 125);
    assert_eq!(summary["docatlas"]["input_tokens"], 85);
    assert!((summary["savings_percent"].as_f64().unwrap() - 29.6296296).abs() < 0.00001);
    let gain = parsed(
        command(root)
            .args(["gain", "--client", "claude", "--json"])
            .output()
            .unwrap(),
    );
    assert_eq!(
        gain["actual_usage"]["groups"][0]["summary"]["comparable_pairs"],
        1
    );
    assert_eq!(gain["total"]["calls"], 0);
    let project_filter = command(root)
        .args(["gain", "--client", "claude", "--project"])
        .output()
        .unwrap();
    assert!(!project_filter.status.success());
    let raw_db = fs::read(root.join("metrics/agent/agent-usage-v1.sqlite3")).unwrap();
    let raw_db = String::from_utf8_lossy(&raw_db);
    for marker in [
        "PRIVATE-RESPONSE-MARKER",
        "PRIVATE-SESSION-",
        "pair-1",
        "synthetic",
    ] {
        assert!(!raw_db.contains(marker), "persisted unredacted {marker}");
    }
}

#[test]
fn stream_formats_count_terminal_usage_and_deduplicate_completed_calls() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let agy_tool = json!({"event":"step_update","step_update":{"step_type":"tool","state":"DONE",
        "step_index":1,"tool_name":"run_command","tool_info":{"parameters":{"CommandLine":"docatlas context --brief"}},
        "usage":{"input_tokens":222}}});
    let file = log(
        root,
        "agy.jsonl",
        &[
            json!({"event":"init","init":{"model":"agm"}}),
            agy_tool.clone(),
            agy_tool,
            json!({"event":"result","result":{"status":"SUCCESS","conversation_id":"agy-one","duration_seconds":0.25,
            "usage":{"input_tokens":100,"output_tokens":20,"thinking_tokens":8,"cache_read_tokens":50,"total_tokens":120}}}),
        ],
    );
    let row = parsed(import(root, "antigravity", &file, None));
    assert_eq!(row["completed"], true);
    assert_eq!(row["usage"]["input_tokens"], 100);
    assert_eq!(row["usage"]["output_tokens"], 20);
    assert_eq!(row["usage"]["reasoning_tokens"], 8);
    assert_eq!(row["usage"]["duration_ms"], 250);
    assert_eq!(row["usage"]["docatlas_calls"], 1);
    assert!(row["usage"]["cache_write_tokens"].is_null());

    let file = log(
        root,
        "codex.jsonl",
        &[
            json!({"type":"thread.started","thread_id":"codex-one"}),
            json!({"type":"turn.started"}),
            json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":30,"output_tokens":10}}),
            json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":30,"output_tokens":10}}),
        ],
    );
    let row = parsed(import(root, "codex", &file, None));
    assert_eq!(row["usage"]["input_tokens"], 100);
    assert_eq!(row["usage"]["cache_read_tokens"], 30);
    assert_eq!(row["usage"]["output_tokens"], 10);
    assert!(row["task_success"].is_null());

    let file = log(
        root,
        "interrupted.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"rollout-one"}}),
            json!({"type":"token_usage_record","payload":{"turn_id":"t-one",
            "turn_token_usage":{"input_tokens":5,"output_tokens":2}}}),
        ],
    );
    let row = parsed(import(root, "codex", &file, None));
    assert_eq!(row["completed"], false);
    assert_eq!(row["usage"]["input_tokens"], 5);
    assert!(row["usage"]["cache_read_tokens"].is_null());

    let invalid = root.join("invalid.json");
    fs::write(&invalid, b"{data_invalid}").unwrap();
    assert!(!import(root, "claude", &invalid, None).status.success());
}

#[test]
fn unreviewed_pair_is_excluded_until_both_outcomes_are_explicit() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let compare = || {
        parsed(
            command(root)
                .args(["usage", "compare", "--client", "claude"])
                .output()
                .unwrap(),
        )
    };
    for (i, variant) in ["control", "docatlas"].into_iter().enumerate() {
        let file = log(
            root,
            &format!("run-{i}.json"),
            &[json!({
                "type":"result","subtype":"success","is_error":false,"session_id":format!("run-{i}"),
                "usage":{"input_tokens":100,"output_tokens":10,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}
            })],
        );
        let manifest = manifest(root, &format!("manifest-{i}.json"), "pair", variant, true);
        let mut contents: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        contents["task_success"] = Value::Null;
        fs::write(&manifest, contents.to_string()).unwrap();
        let run = parsed(import(root, "claude", &file, Some(&manifest)));
        assert!(run["task_success"].is_null());
        let pending = compare();
        assert_eq!(pending["groups"][0]["summary"]["pending_review"], 1);
        assert_eq!(pending["groups"][0]["summary"]["comparable_pairs"], 0);

        contents["task_success"] = true.into();
        fs::write(&manifest, contents.to_string()).unwrap();
        let reviewed = parsed(import(root, "claude", &file, Some(&manifest)));
        assert_eq!(reviewed["task_success"], true);
        assert_eq!(reviewed["reviewed"], true);
        assert_eq!(reviewed["imported"], false);

        contents["task_success"] = false.into();
        fs::write(&manifest, contents.to_string()).unwrap();
        assert!(!import(root, "claude", &file, Some(&manifest))
            .status
            .success());
    }
    let report = compare();
    assert_eq!(report["groups"][0]["summary"]["comparable_pairs"], 1);
    assert_eq!(report["groups"][0]["summary"]["pending_review"], 0);
    assert_eq!(report["groups"][0]["summary"]["runs"], 2);
}

#[test]
fn interrupted_client_streams_keep_unknown_totals_and_exclude_stale_completion() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let claude = log(
        root,
        "claude-interrupted.jsonl",
        &[
            json!({"type":"system","subtype":"init","session_id":"interrupted-claude","model":"test"}),
            json!({"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"mcp__docatlas__project_context"}]}}),
        ],
    );
    let row = parsed(import(root, "claude", &claude, None));
    assert_eq!(row["completed"], false);
    assert!(row["usage"]["input_tokens"].is_null());
    assert_eq!(row["usage"]["docatlas_calls"], 1);

    let agy = log(
        root,
        "agy-interrupted.jsonl",
        &[
            json!({"event":"init","conversation_id":"interrupted-agy","init":{"model":"test"}}),
            json!({"event":"result","result":{"status":"SUCCESS","conversation_id":"interrupted-agy","usage":{"input_tokens":20,"output_tokens":5,"total_tokens":25}}}),
            json!({"event":"step_update","step_update":{"conversation_id":"interrupted-agy","step_type":"user_input","state":"DONE","step_index":3}}),
        ],
    );
    let row = parsed(import(root, "antigravity", &agy, None));
    assert_eq!(row["completed"], false);
    assert_eq!(row["usage"]["input_tokens"], 20);
    let agy = log(
        root,
        "agy-no-result.jsonl",
        &[
            json!({"event":"init","conversation_id":"no-result-agy","init":{"model":"test"}}),
            json!({"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","step_index":1,"usage":{"input_tokens":900}}}),
        ],
    );
    let row = parsed(import(root, "antigravity", &agy, None));
    assert_eq!(row["completed"], false);
    assert!(row["usage"]["input_tokens"].is_null());
}

#[test]
fn changing_models_cannot_be_certified_as_a_single_model_pair() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let file = log(
        root,
        "multiple-models.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"multiple-models","model_provider":"example"}}),
            json!({"type":"turn_context","payload":{"model":"first"}}),
            json!({"type":"token_usage_record","payload":{"turn_id":"a","turn_token_usage":{"input_tokens":10,"output_tokens":2}}}),
            json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"a"}}),
            json!({"type":"turn_context","payload":{"model":"m-test"}}),
            json!({"type":"token_usage_record","payload":{"turn_id":"b","turn_token_usage":{"input_tokens":10,"output_tokens":2}}}),
            json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"b"}}),
        ],
    );
    let row = parsed(import(root, "codex", &file, None));
    assert!(row["model"].is_null(), "{row}");
    assert_eq!(row["usage"]["input_tokens"], 20);
    let proof = manifest(
        root,
        "multiple-models-manifest.json",
        "model-pair",
        "control",
        true,
    );
    assert!(!import(root, "codex", &file, Some(&proof)).status.success());

    let claude = log(
        root,
        "claude-multiple-models.json",
        &[
            json!({"type":"result","subtype":"success","is_error":false,"session_id":"claude-multiple",
            "usage":{"input_tokens":20,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},
            "modelUsage":{"first":{"inputTokens":10},"m-test":{"inputTokens":10}}}),
        ],
    );
    assert!(!import(root, "claude", &claude, Some(&proof))
        .status
        .success());
}

#[test]
fn recognized_antigravity_totals_are_cumulative_and_missing_categories_stay_unknown() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let file = log(
        root,
        "agy-cumulative.jsonl",
        &[
            json!({"event":"init","conversation_id":"cumulative","init":{"model":"test"}}),
            json!({"event":"result","result":{"status":"SUCCESS","conversation_id":"cumulative","num_turns":1,
            "usage":{"input_tokens":100,"output_tokens":10,"total_tokens":110,"thinking_tokens":8}}}),
            json!({"event":"step_update","step_update":{"state":"DONE","step_type":"agent_response","step_index":4,
            "usage":{"input_tokens":900,"output_tokens":900}}}),
            json!({"event":"result","result":{"status":"SUCCESS","conversation_id":"cumulative","num_turns":2,
            "usage":{"input_tokens":150,"output_tokens":20,"total_tokens":170,"thinking_tokens":12}}}),
        ],
    );
    let row = parsed(import(root, "antigravity", &file, None));
    assert_eq!(row["completed"], true);
    assert_eq!(row["usage"]["input_tokens"], 150);
    assert_eq!(row["usage"]["output_tokens"], 20);
    assert_eq!(row["usage"]["reasoning_tokens"], 12);
    assert!(row["usage"]["cache_read_tokens"].is_null());
    assert!(row["usage"]["cache_write_tokens"].is_null());
}

#[test]
fn linked_usage_sidecars_are_rejected_before_sqlite_access() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let file = log(
        root,
        "private.json",
        &[json!({
            "type":"result","subtype":"success","is_error":false,"session_id":"safe-import",
            "usage":{"input_tokens":1,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}
        })],
    );
    parsed(import(root, "claude", &file, None));
    let sentinel = root.join("untouched.txt");
    fs::write(&sentinel, "must remain unchanged").unwrap();
    let sidecar = root.join("metrics/agent/agent-usage-v1.sqlite3-journal");
    fs::hard_link(&sentinel, &sidecar).unwrap();
    assert!(!import(root, "claude", &file, None).status.success());
    assert_eq!(
        fs::read_to_string(&sentinel).unwrap(),
        "must remain unchanged"
    );
}

#[cfg(windows)]
#[test]
fn ordinary_windows_usage_path_supports_reimport_and_comparison() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let plain = root
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .unwrap()
        .to_owned();
    let ordinary = std::path::PathBuf::from(plain);
    let file = log(
        &ordinary,
        "usage.jsonl",
        &[
            json!({"type":"thread.started","thread_id":"ordinary-path"}),
            json!({"type":"turn.started"}),
            json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":30,"output_tokens":10}}),
        ],
    );
    let project = ordinary.join("project");
    fs::create_dir_all(&project).unwrap();
    let execute = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .current_dir(&project)
            .env("DOCATLAS_METRICS_DIR", ordinary.join("metrics"))
            .args(args)
            .output()
            .unwrap()
    };
    let args = [
        "usage",
        "import",
        "--client",
        "codex",
        "--file",
        file.to_str().unwrap(),
    ];
    assert_eq!(parsed(execute(&args))["imported"], true);
    assert_eq!(parsed(execute(&args))["imported"], false);
    assert!(execute(&["usage", "compare", "--client", "codex"])
        .status
        .success());

    // The normal-path fix must not weaken the checks on SQLite sidecars.
    let sentinel = ordinary.join("sentinel.txt");
    fs::write(&sentinel, "unchanged").unwrap();
    let journal = ordinary.join("metrics/agent/agent-usage-v1.sqlite3-journal");
    fs::hard_link(&sentinel, &journal).unwrap();
    assert!(!execute(&args).status.success());
    assert!(!execute(&["usage", "compare", "--client", "codex"])
        .status
        .success());
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "unchanged");
    fs::remove_file(journal).unwrap();
    assert_eq!(parsed(execute(&args))["imported"], false);

    // A differently cased spelling must not let an output directory escape
    // the workspace boundary on case-insensitive Windows filesystems.
    let inside = ordinary.join("PROJECT").join("metrics");
    let denied = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .current_dir(&project)
        .env("DOCATLAS_METRICS_DIR", &inside)
        .args(args)
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(!project.join("metrics").exists());
}
