use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn run(root: &Path, store: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .current_dir(root)
        .env("DOCATLAS_METRICS", "1")
        .env("DOCATLAS_METRICS_DIR", store)
        .env_remove("DOCATLAS_CACHE_DIR")
        .args(args)
        .output()
        .unwrap()
}

fn good(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        )
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn fixture(base: &Path) -> std::path::PathBuf {
    let root = base.join("synthetic-project");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/README.md"), "---\ndocumentation_schema: 2\n---\n\n# Docs\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n| Example | Example feature | [Feature](feature.md) |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(
        root.join("docs/feature.md"),
        format!(
            "# Feature\n\n{} needleword redblue greenword.\n",
            "filler ".repeat(600)
        ),
    )
    .unwrap();
    root
}

#[test]
fn long_line_tail_is_searchable_without_false_scan_incomplete() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    let r = good(run(
        &root,
        &store,
        &[
            "find",
            "--indexed",
            "--query",
            "needleword redblue",
            "--max-chars",
            "1000",
            "--limit",
            "1",
        ],
    ));
    assert_eq!(r["incomplete"], false, "{r}");
    assert_eq!(r["index"]["incomplete_documents"], 0);
    assert_eq!(r["index"]["clipped_documents"], 1);
    let hit = &r["groups"][0]["hits"][0];
    assert!(
        hit["text"].as_str().unwrap().contains("needleword"),
        "{hit}"
    );
    assert_eq!(hit["start_line"], 3);
    assert_eq!(hit["end_line"], 3);
    assert_eq!(hit["truncated"], true);
    let r = good(run(
        &root,
        &store,
        &[
            "context",
            "--query",
            "needleword redblue",
            "--query",
            "needleword redblue",
        ],
    ));
    let text = r["text"].as_str().unwrap();
    assert!(
        text.contains("needleword") && !text.contains("scan incomplete"),
        "{text}"
    );
    assert_eq!(text.matches("needleword").count(), 1);
    let r = good(run(&root, &store, &["gain", "--json"]));
    let c = &r["by_operation"]["project_context"];
    assert_eq!(c["comparable_calls"], 1, "{c}");
    assert_eq!(c["selected_evidence_calls"], 1);
    assert_eq!(c["deduplicated_items"], 1);
    assert_eq!(c["limit_reasons"]["bounded_excerpt"], 1);
}

#[test]
fn partial_evidence_compression_is_not_counted_as_strict_gain() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    let r = good(run(
        &root,
        &store,
        &[
            "context",
            "--query",
            "needleword redblue greenword missingterm",
        ],
    ));
    let text = r["text"].as_str().unwrap();
    assert!(
        text.contains("partial") && text.contains("needleword"),
        "{text}"
    );
    let r = good(run(&root, &store, &["gain", "--json"]));
    let t = &r["total"];
    assert_eq!(t["comparable_calls"], 0, "{t}");
    assert_eq!(t["selected_evidence_calls"], 1, "{t}");
    assert_eq!(t["incomplete_selected_calls"], 1);
    assert_eq!(t["estimated_saved_tokens"], 0);
    assert!(t["estimated_reduction_percent"].is_null());
    assert!(t["selected_evidence_compression_percent"].is_number());
    assert_eq!(t["limit_reasons"]["partial_match"], 1);
    assert_eq!(r["by_surface"]["cli"]["calls"], 1);
}

#[test]
fn older_metrics_database_remains_readable_and_is_extended_on_write() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    let q = ["context", "--query", "needleword redblue"];
    good(run(&root, &store, &q));
    let path = store.join("usage-v1.sqlite3");
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        for field in [
            "detail_flags",
            "selected_evidence_bytes",
            "docs_restored",
            "source_restored",
            "deduplicated_items",
            "artifact_bytes",
        ] {
            db.execute_batch(&format!("ALTER TABLE operations DROP COLUMN {field}"))
                .unwrap();
        }
    }
    let r = good(run(&root, &store, &["gain", "--json"]));
    assert_eq!(r["total"]["calls"], 1);
    assert_eq!(r["total"]["comparable_calls"], 1);
    assert_eq!(r["total"]["detailed_calls"], 0);
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        assert!(db.prepare("SELECT detail_flags FROM operations").is_err());
    }
    good(run(&root, &store, &q));
    let r = good(run(&root, &store, &["gain", "--json"]));
    assert_eq!(r["total"]["calls"], 2);
    assert_eq!(r["total"]["detailed_calls"], 1);
    assert_eq!(r["total"]["selected_evidence_calls"], 2);
    assert_eq!(r["total"]["comparable_calls"], 2);
    assert_eq!(r["total"]["exact_repeats_24h"], 1);
}

#[test]
fn host_opt_in_cache_restores_and_checks_changed_content() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    let cache = base.join("cache");
    let config = base.join("policy");
    let enabled = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .current_dir(&root)
        .env("DOCATLAS_CACHE_CONFIG_DIR", &config)
        .env("DOCATLAS_CACHE_DIR", &cache)
        .args(["cache", "enable", "--yes"])
        .output()
        .unwrap();
    assert!(
        enabled.status.success(),
        "{}",
        String::from_utf8_lossy(&enabled.stderr)
    );
    let call = |query: &str| {
        good(
            Command::new(env!("CARGO_BIN_EXE_docatlas"))
                .current_dir(&root)
                .env("DOCATLAS_METRICS", "1")
                .env("DOCATLAS_METRICS_DIR", &store)
                .env("DOCATLAS_CACHE_DIR", &cache)
                .env("DOCATLAS_CACHE_CONFIG_DIR", &config)
                .args(["context", "--query", query])
                .output()
                .unwrap(),
        )
    };
    call("needleword");
    call("needleword");
    let r = good(run(&root, &store, &["stats", "--json"]));
    assert!(r["total"]["docs_restored"].as_u64().unwrap() > 0, "{r}");
    assert!(r["total"]["docs_reused"].as_u64().unwrap() > 0);
    assert_eq!(r["total"]["limit_reasons"]["persistent_cache"], 2);
    fs::write(
        root.join("docs/feature.md"),
        "# Feature\n\nreplacementword.\n",
    )
    .unwrap();
    let r = call("replacementword");
    assert!(r["text"].as_str().unwrap().contains("replacementword"));
    let r = call("needleword");
    assert!(r["text"].as_str().unwrap().contains("No matching evidence"));
}

#[test]
fn artifact_export_preserves_full_data_and_only_returns_summary() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    let reports = base.join("reports");
    fs::create_dir(&reports).unwrap();
    let report = reports.join("validation.json");
    let catalog = reports.join("catalog.json");
    let r = good(run(
        &root,
        &store,
        &[
            "validate",
            "--max-issues",
            "10000",
            "--report-file",
            report.to_str().unwrap(),
        ],
    ));
    assert_eq!(r["artifact_saved"], true);
    assert_eq!(r["issues"].as_array().unwrap().len(), 0);
    let full: Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(full["diagnostic_schema"], 1);
    assert_eq!(full["error_count"], r["error_count"]);
    let view = good(run(
        &root,
        &store,
        &["diagnostics", "--report", report.to_str().unwrap()],
    ));
    assert_eq!(view["error_count"], 0);
    let r = good(run(
        &root,
        &store,
        &[
            "catalog-inspect",
            "--file",
            "docs/README.md",
            "--rows",
            "--output-file",
            catalog.to_str().unwrap(),
        ],
    ));
    assert_eq!(r["artifact_saved"], true);
    assert!(r.get("tables").is_none());
    let full: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
    assert!(full["tables"][0]["rows"].is_array());
    let old = fs::read(&report).unwrap();
    let denied = run(
        &root,
        &store,
        &["validate", "--report-file", report.to_str().unwrap()],
    );
    assert!(!denied.status.success());
    assert_eq!(old, fs::read(&report).unwrap());
    let inside = root.join("should-not-write.json");
    let denied = run(
        &root,
        &store,
        &["validate", "--report-file", inside.to_str().unwrap()],
    );
    assert!(!denied.status.success());
    assert!(!inside.exists());
    let other_repo = base.join("another-repository");
    fs::create_dir_all(other_repo.join(".git")).unwrap();
    let denied_path = other_repo.join("private-report.json");
    let denied = run(
        &root,
        &store,
        &["validate", "--report-file", denied_path.to_str().unwrap()],
    );
    assert!(!denied.status.success());
    assert!(!denied_path.exists());
    let r = good(run(&root, &store, &["stats", "--json"]));
    assert!(r["total"]["artifact_bytes"].as_u64().unwrap() > 0, "{r}");
}

#[test]
fn ambiguous_evidence_remains_excluded_from_strict_gain() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = fixture(&base);
    let store = base.join("metrics");
    for (name, marker) in [("tie-a.md", "TIE-100"), ("tie-b.md", "TIE-101")] {
        fs::write(
            root.join("docs").join(name),
            format!("# Queue\nQueue policy {marker}\n"),
        )
        .unwrap();
    }
    let result = good(run(&root, &store, &["context", "--query", "queue policy"]));
    let text = result["text"].as_str().unwrap();
    assert!(text.contains("[match: ambiguous]"), "{text}");
    let result = good(run(&root, &store, &["gain", "--json"]));
    assert_eq!(result["total"]["comparable_calls"], 0, "{result}");
    assert_eq!(
        result["total"]["limit_reasons"]["partial_match"], 1,
        "{result}"
    );
}

#[test]
fn alias_only_hits_are_qualified_without_crediting_strict_gain() {
    let tmp = TempDir::new().unwrap();
    let root = fixture(tmp.path());
    fs::write(
        root.join("docs/feature.md"),
        "---\naliases: [authentication]\n---\n# Session\n\nA session has an identity.",
    )
    .unwrap();
    let store = tmp.path().join("metrics");
    let result = good(run(
        &root,
        &store,
        &["context", "--query", "authentication"],
    ));
    assert!(
        result["text"]
            .as_str()
            .unwrap()
            .contains("[match: exact_alias]"),
        "{result}"
    );
    let stats = good(run(&root, &store, &["gain", "--json"]));
    assert_eq!(stats["total"]["limit_reasons"]["alias_only"], 1);
    assert_eq!(stats["total"]["comparable_calls"], 0);
    assert_eq!(stats["total"]["selected_evidence_calls"], 1);
    assert!(stats["total"]["limit_reasons"]
        .get("partial_match")
        .is_none());
}
