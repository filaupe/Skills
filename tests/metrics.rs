use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

fn command(root: &Path, store: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_docatlas"));
    c.current_dir(root)
        .env("DOCATLAS_METRICS", "1")
        .env("DOCATLAS_METRICS_DIR", store)
        .env("DOCATLAS_METRICS_DEBUG", "1");
    c
}
fn run(root: &Path, store: &Path, args: &[&str]) -> Output {
    let out = command(root, store).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
fn read(root: &Path, store: &Path, args: &[&str]) -> Value {
    serde_json::from_slice(&run(root, store, args).stdout).unwrap()
}
fn fixture(base: &Path, name: &str) -> std::path::PathBuf {
    let root = base.join(name);
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(
        root.join("docs/private-contract.md"),
        format!(
            "# Contract\n\n## Token\n\nALPHA-731 PRIVATE-CONTENT-MARKER.\n\n## Details\n\n{}",
            (0..30)
                .map(|i| format!(
                    "\n\n## Detail {i}\n\n{}",
                    "Unrelated details repeated. ".repeat(10)
                ))
                .collect::<String>()
        ),
    )
    .unwrap();
    root
}
#[test]
fn local_metrics_scope_repeat_and_privacy() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "first-private-project");
    let second = fixture(tmp.path(), "other-private-project");
    let store = tmp.path().canonicalize().unwrap().join("metrics");
    let initial = read(&root, &store, &["stats", "--json"]);
    assert_eq!(initial["total"]["calls"], 0);
    assert_eq!(initial["database_present"], false);
    assert!(!store.exists());
    let q = ["context", "--query", "ALPHA-731", "--brief"];
    run(&root, &store, &q);
    run(&root, &store, &q);
    run(&second, &store, &q);
    let out = read(
        &root,
        &store,
        &["gain", "--global", "--days", "7", "--json"],
    );
    assert_eq!(out["total"]["calls"], 3, "{out}");
    assert_eq!(out["projects"], 2);
    assert_eq!(out["total"]["exact_repeats_24h"], 1);
    assert_eq!(out["total"]["comparable_calls"], 3);
    assert!(out["total"]["estimated_saved_tokens"].as_i64().unwrap() > 0);
    assert!(out["total"]["response_bytes"].as_u64().unwrap() > 0);
    let local = read(&root, &store, &["stats", "--project", "--json"]);
    assert_eq!(local["total"]["calls"], 2);
    let explicit = command(&root, &store)
        .args(["stats", "--project", "--root"])
        .arg(&second)
        .arg("--json")
        .output()
        .unwrap();
    assert!(explicit.status.success(), "{:?}", explicit);
    assert_eq!(
        serde_json::from_slice::<Value>(&explicit.stdout).unwrap()["total"]["calls"],
        1
    );
    let disabled = command(&root, &store)
        .env("DOCATLAS_METRICS", "0")
        .args(q)
        .output()
        .unwrap();
    assert!(disabled.status.success());
    assert_eq!(
        read(&root, &store, &["stats", "--json"])["total"]["calls"],
        3
    );
    let c = rusqlite::Connection::open(store.join("usage-v1.sqlite3")).unwrap();
    let ids: Vec<(String, String)> = c
        .prepare("SELECT project,fingerprint FROM operations")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|(a, b)| a.len() == 64 && b.len() == 64));
    for entry in fs::read_dir(&store).unwrap() {
        let p = entry.unwrap().path();
        let b = fs::read(p).unwrap();
        let text = String::from_utf8_lossy(&b);
        for secret in [
            "PRIVATE-CONTENT-MARKER",
            "ALPHA-731",
            "private-contract.md",
            "first-private-project",
        ] {
            assert!(!text.contains(secret));
        }
    }
}
#[test]
fn storage_failure_is_nonfatal_and_no_workspace_write() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "project");
    let bad = root.join("do-not-create");
    run(&root, &bad, &["context", "--query", "ALPHA-731", "--brief"]);
    assert!(!bad.exists());
    let bad = tmp.path().join("not-a-directory");
    fs::write(&bad, "untouched").unwrap();
    run(&root, &bad, &["context", "--query", "ALPHA-731", "--brief"]);
    assert_eq!(fs::read_to_string(&bad).unwrap(), "untouched");
}
#[test]
fn mcp_stdio_tracks_and_reuses_index_without_changing_response() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "project");
    let store = tmp.path().canonicalize().unwrap().join("metrics");
    let mut child = command(&root, &store)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut send = |v: Value| {
        writeln!(stdin, "{v}").unwrap();
        stdin.flush().unwrap();
    };
    let mut receive = || {
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    assert_eq!(receive()["id"], 1);
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    for id in 2..=3 {
        send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"project_context","arguments":{"queries":["ALPHA-731"]}}}),
        );
        let v = receive();
        assert_eq!(v["id"], id);
        assert!(
            v["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("ALPHA-731"),
            "{v}"
        );
    }
    send(
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"audit_docs","arguments":{"index":"docs/private-contract.md"}}}),
    );
    let audit = receive();
    assert_ne!(audit["result"]["isError"], true, "{audit}");
    drop(stdin);
    assert!(child.wait().unwrap().success());
    let out = read(&root, &store, &["stats", "--json"]);
    assert_eq!(out["total"]["mcp_calls"], 3, "{out}");
    assert_eq!(out["by_operation"]["audit_docs"]["validation_findings"], 1);
    assert_eq!(out["total"]["operational_errors"], 0);
    assert_eq!(out["total"]["exact_repeats_24h"], 1);
    assert!(out["total"]["docs_reused"].as_u64().unwrap() > 0);
    assert_eq!(out["total"]["comparable_calls"], 2);
}
#[test]
fn codex_actual_usage_separate_and_eligibility_explicit() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "project");
    let store = tmp.path().canonicalize().unwrap().join("metrics");
    let log = tmp.path().join("exec.jsonl");
    let rows = [
        json!({"type":"thread.started","thread_id":"fake"}),
        json!({"type":"turn.started"}),
        json!({"type":"item.started","item":{"type":"mcp_tool_call","server":"docatlas","tool":"project_context","status":"in_progress"}}),
        json!({"type":"item.completed","item":{"type":"mcp_tool_call","server":"docatlas","tool":"project_context","status":"completed","result":{}}}),
        json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":70,"output_tokens":20}}),
        json!({"type":"turn.started"}),
        json!({"type":"item.completed","item":{"type":"command_execution","command":"rg term docs","status":"completed"}}),
        json!({"type":"turn.completed","usage":{"input_tokens":50,"cached_input_tokens":20,"output_tokens":5}}),
    ];
    fs::write(
        &log,
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let path = log.to_str().unwrap();
    let r = read(
        &root,
        &store,
        &["stats", "--json", "--codex-log", path, "--codex-log", path],
    );
    assert_eq!(r["total"]["calls"], 0);
    let c = &r["codex"];
    assert_eq!(c["completed_turns"], 2);
    assert_eq!(c["usage"]["total_tokens"], 175);
    assert_eq!(c["usage"]["uncached_tokens"], 85);
    assert_eq!(c["first_project_context_success"], 1);
    assert!(c["first_context_percent"].is_null());
    let r = read(
        &root,
        &store,
        &["stats", "--json", "--codex-log", path, "--eligible"],
    );
    assert_eq!(r["codex"]["first_context_percent"], 50.0);
    assert!(!store.exists());
}

#[test]
fn rollout_counts_interrupted_usage_without_marking_compliant() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "project");
    let store = tmp.path().canonicalize().unwrap().join("metrics");
    let log = tmp.path().join("rollout.jsonl");
    let usage = |input, cache, output| json!({"input_tokens":input,"cached_input_tokens":cache,"output_tokens":output});
    let rows = [
        json!({"type":"session_meta","payload":{"id":"rollout-test"}}),
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"turn-a"}}),
        json!({"type":"token_usage_record","payload":{"turn_id":"turn-a","turn_token_usage":usage(100,50,10)}}),
        json!({"type":"token_usage_record","payload":{"turn_id":"turn-a","turn_token_usage":usage(200,100,20)}}),
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"turn-a","error":{"message":"limit"}}}),
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"turn-b"}}),
        json!({"type":"token_usage_record","payload":{"turn_id":"turn-b","turn_token_usage":usage(40,10,5)}}),
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"turn-b","error":null}}),
    ];
    fs::write(
        &log,
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let r = read(
        &root,
        &store,
        &[
            "stats",
            "--json",
            "--codex-log",
            log.to_str().unwrap(),
            "--eligible",
        ],
    );
    let c = &r["codex"];
    assert_eq!(c["observed_turns"], 2);
    assert_eq!(c["completed_turns"], 1);
    assert_eq!(c["interrupted_or_open_turns"], 1);
    assert_eq!(c["usage"]["total_tokens"], 265);
    assert_eq!(c["interrupted_usage"]["total_tokens"], 220);
    assert_eq!(c["eligible_turns"], 1);
}

#[test]
fn paged_headings_and_outcomes_do_not_inflate_gain_or_failures() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "docs-test");
    let store = tmp.path().join("metrics");
    let headings = ["headings", "--file", "docs/private-contract.md"];
    for opts in [["--limit", "1"], ["--offset", "1"], ["--offset", "999"]] {
        run(
            &root,
            &store,
            &[headings.as_slice(), opts.as_slice()].concat(),
        );
    }
    let v = command(&root, &store)
        .args(["validate", "--index", "docs/private-contract.md"])
        .output()
        .unwrap();
    assert_eq!(v.status.code(), Some(1));
    run(
        &root,
        &store,
        &["context", "--audit-index", "docs/private-contract.md"],
    );
    let e = command(&root, &store)
        .args(["section", "--file", "docs/missing.md"])
        .output()
        .unwrap();
    assert_eq!(e.status.code(), Some(2));
    let stats = read(&root, &store, &["stats", "--json"]);
    let total = &stats["total"];
    assert_eq!(total["comparable_calls"], 0, "{stats}");
    assert_eq!(total["selected_evidence_calls"], 2);
    assert_eq!(total["validation_findings"], 2);
    assert_eq!(total["operational_errors"], 1);
    assert_eq!(total["errors"], 1);
    assert_eq!(total["legacy_unclassified_errors"], 0);
    assert_eq!(stats["by_operation"]["headings"]["incomplete_results"], 3);
    assert_eq!(stats["by_operation"]["headings"]["empty_groups"], 1);
    assert!(total["median_saved_tokens"].is_null());
    assert!(total["top1_positive_gain_percent"].is_null());
}

#[test]
fn version_scope_signed_median_and_positive_concentration() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path(), "version-test");
    let store = tmp.path().join("metrics");
    for _ in 0..5 {
        run(
            &root,
            &store,
            &["headings", "--file", "docs/private-contract.md"],
        );
    }
    let db = rusqlite::Connection::open(store.join("usage-v1.sqlite3")).unwrap();
    db.execute_batch("UPDATE operations SET response_bytes=400,evidence_bytes=CASE id WHEN 1 THEN 200 WHEN 2 THEN 440 WHEN 3 THEN 480 WHEN 4 THEN 680 ELSE 800 END;
        UPDATE operations SET version='old',ok=0,detail_flags=NULL,evidence_bytes=NULL WHERE id=5;").unwrap();
    let version = env!("CARGO_PKG_VERSION");
    for command_name in ["gain", "stats"] {
        let v = read(
            &root,
            &store,
            &[
                command_name,
                "--json",
                "--operation-version",
                version,
                "--project",
                "--days",
                "7",
            ],
        );
        assert_eq!(v["operation_version"], version);
        for section in [
            &v["total"],
            &v["by_operation"]["headings"],
            &v["by_surface"]["cli"],
            &v["by_version"][version],
        ] {
            assert_eq!(section["calls"], 4, "{section}");
            assert_eq!(section["median_saved_tokens"], 15.0);
            assert_eq!(section["top1_positive_gain_percent"], 70.0);
            assert_eq!(section["top5_positive_gain_percent"], 100.0);
            assert_eq!(section["estimated_saved_tokens"], 50);
        }
        let old = read(&root, &store, &[command_name, "--json", "--version", "old"]);
        assert_eq!(old["total"]["calls"], 1);
        assert_eq!(old["total"]["legacy_unclassified_errors"], 1);
        assert_eq!(old["total"]["operational_errors"], 0);
        let empty = read(
            &root,
            &store,
            &[command_name, "--json", "--operation-version", "other"],
        );
        assert_eq!(empty["total"]["calls"], 0);
        assert_eq!(empty["projects"], 0);
    }
    db.execute_batch("UPDATE operations SET evidence_bytes=200 WHERE id<5")
        .unwrap();
    let loss = read(&root, &store, &["gain", "--json"]);
    assert_eq!(loss["total"]["median_saved_tokens"], -50.0);
    assert!(loss["total"]["top1_positive_gain_percent"].is_null());
}
