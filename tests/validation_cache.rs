use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn validate(root: &Path, cache: &Path, args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .args(["validate", "--root"])
        .arg(root)
        .args(args)
        .env("DOCATLAS_VALIDATION_CACHE_DIR", cache)
        .env("DOCATLAS_METRICS", "0")
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    (output.status.code().unwrap(), report)
}

#[test]
fn repeated_validation_rechecks_dirty_documents_and_link_targets() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().canonicalize().unwrap().join("project");
    let cache = temp.path().canonicalize().unwrap().join("validation");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(
        root.join("docs/README.md"),
        "---\ndocumentation_schema: 2\n---\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n| A | A | [A](a.md#title) |\n<!-- /doc-atlas:index -->\n",
    ).unwrap();
    fs::write(root.join("docs/a.md"), "# Title\n\n[asset](../asset.txt)\n").unwrap();
    fs::write(root.join("asset.txt"), "data").unwrap();

    let (exit, initial) = validate(&root, &cache, &[]);
    assert_eq!(exit, 0, "{initial}");
    assert_eq!(initial["validation_cache"]["mode"], "full");
    // The first validation primes the store. Every repeated process must skip
    // full validation while the fixture holds the same inputs.
    for _ in 0..9 {
        let (exit, cached) = validate(&root, &cache, &[]);
        assert_eq!(exit, 0);
        assert_eq!(cached["validation_cache"]["mode"], "reused");
        let (exit, summary) = validate(&root, &cache, &["--summary"]);
        assert_eq!(exit, 0);
        assert_eq!(summary["validation_cache"]["mode"], "reused");
        assert_eq!(cached["validation_cache"]["documents_parsed"], 0);
    }

    let snapshot = fs::read_dir(cache.join("docatlas-validation-v1"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.file_name().unwrap() != "write.lock")
        .unwrap();
    fs::write(snapshot, "corrupt").unwrap();
    let (exit, recovered) = validate(&root, &cache, &[]);
    assert_eq!(exit, 0, "{recovered}");
    assert_eq!(recovered["validation_cache"]["mode"], "fallback");

    fs::remove_file(root.join("asset.txt")).unwrap();
    let (exit, missing_target) = validate(&root, &cache, &[]);
    assert_eq!(exit, 1);
    assert_eq!(missing_target["error_counts"]["broken_link"], 1);
    assert_eq!(missing_target["validation_cache"]["documents_parsed"], 0);
    assert_eq!(missing_target["validation_cache"]["mode"], "incremental");

    fs::write(root.join("docs/a.md"), "# Other\n\n[asset](../asset.txt)\n").unwrap();
    let (inc_exit, mut incremental) = validate(&root, &cache, &["--changed"]);
    let (full_exit, mut full) = validate(&root, &cache, &["--force"]);
    assert_eq!(inc_exit, 1);
    assert_eq!(inc_exit, full_exit);
    assert_eq!(incremental["validation_cache"]["mode"], "incremental");
    assert_eq!(incremental["validation_cache"]["documents_reused"], 1);
    assert_eq!(incremental["error_counts"]["missing_anchor"], 1);
    assert_eq!(incremental["error_counts"]["broken_link"], 1);
    incremental
        .as_object_mut()
        .unwrap()
        .remove("validation_cache");
    full.as_object_mut().unwrap().remove("validation_cache");
    assert_eq!(incremental, full);

    let inside = root.join("unsafe-cache");
    let (exit, unsafe_cache) = validate(&root, &inside, &[]);
    assert_eq!(exit, full_exit);
    assert_eq!(unsafe_cache["validation_cache"]["mode"], "fallback");
    assert!(!inside.exists());
}

fn fixture(root: &Path) {
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/README.md"), "---\ndocumentation_schema: 2\n---\n# Index\n<!-- doc-atlas:index -->\n| Topic | When to consult | Document / section |\n| --- | --- | --- |\n| A | First contract | [A](a.md#alpha) |\n| B | Dependency | [B](b.md#beta) |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(
        root.join("docs/a.md"),
        "---\nid: alpha\ndepends_on: [beta]\n---\n# Alpha\n\n[Dependency](b.md#beta)\n",
    )
    .unwrap();
    fs::write(root.join("docs/b.md"), "---\nid: beta\n---\n# Beta\n").unwrap();
}

fn logical(mut report: Value) -> Value {
    report.as_object_mut().unwrap().remove("validation_cache");
    report
}

fn agrees_with_force(root: &Path, cache: &Path, args: &[&str]) -> Value {
    let (cached_exit, cached) = validate(root, cache, args);
    let mut force = args.to_vec();
    force.retain(|arg| *arg != "--changed");
    force.push("--force");
    let (forced_exit, forced) = validate(root, cache, &force);
    assert_eq!(cached_exit, forced_exit, "{cached}");
    assert_eq!(logical(cached.clone()), logical(forced));
    cached
}

#[test]
fn incremental_diagnostics_match_force_for_inventory_ids_exclusions_and_limits() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    agrees_with_force(&root, &cache, &[]);
    fs::write(
        root.join("docs/extra.md"),
        "# Unindexed\n\n[Missing](missing.md)\n",
    )
    .unwrap();
    let added = agrees_with_force(&root, &cache, &["--changed"]);
    assert_eq!(added["error_counts"]["unindexed_document"], 1);
    let summary = agrees_with_force(&root, &cache, &["--max-issues", "1"]);
    assert_eq!(summary["truncated"], true);
    let complete = agrees_with_force(&root, &cache, &[]);
    assert_eq!(complete["truncated"], false);
    assert!(!complete["errors"].as_array().unwrap().is_empty());
    fs::remove_file(root.join("docs/extra.md")).unwrap();
    agrees_with_force(&root, &cache, &["--changed"]);
    fs::rename(root.join("docs/b.md"), root.join("docs/renamed.md")).unwrap();
    agrees_with_force(&root, &cache, &["--changed"]);
    for name in ["docs/README.md", "docs/a.md"] {
        let path = root.join(name);
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("b.md", "renamed.md");
        fs::write(path, text).unwrap();
    }
    agrees_with_force(&root, &cache, &["--changed"]);
    fs::write(
        root.join("docs/renamed.md"),
        "---\nid: gamma\n---\n# Beta\n",
    )
    .unwrap();
    agrees_with_force(&root, &cache, &["--changed"]);
    agrees_with_force(&root, &cache, &["--exclude", "docs/renamed.md"]);
    fs::write(root.join(".gitignore"), "docs/renamed.md\n").unwrap();
    agrees_with_force(&root, &cache, &["--changed"]);
    fs::remove_file(root.join(".gitignore")).unwrap();
    let baseline = base.join("baseline.json");
    let (_, complete) = validate(&root, &cache, &[]);
    fs::write(&baseline, complete.to_string()).unwrap();
    let report = base.join("report.json");
    let (_, summary) = validate(
        &root,
        &cache,
        &[
            "--baseline",
            baseline.to_str().unwrap(),
            "--report-file",
            report.to_str().unwrap(),
        ],
    );
    assert_eq!(summary["validation_cache"]["mode"], "reused");
    let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(report["truncated"], false);
    assert_eq!(report["comparison"]["errors"]["introduced"], 0);
    assert_eq!(report["comparison"]["warnings"]["introduced"], 0);
}

#[test]
fn measured_validation_reuse_exceeds_eighty_percent_with_real_changes() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    let initial = agrees_with_force(&root, &cache, &[]);
    assert_eq!(initial["validation_cache"]["mode"], "full");
    let mut full = 1;
    let mut reused = 0;
    let mut incremental = 0;
    for request in 1..=60 {
        if request % 10 == 0 {
            fs::write(
                root.join("docs/b.md"),
                format!("---\nid: beta\n---\n# Beta\n\nRevision {request}.\n"),
            )
            .unwrap();
        }
        let current = agrees_with_force(&root, &cache, &["--changed"]);
        match current["validation_cache"]["mode"].as_str().unwrap() {
            "full" | "fallback" => full += 1,
            "reused" => reused += 1,
            "incremental" => incremental += 1,
            mode => panic!("unexpected validation mode {mode}"),
        }
    }
    assert_eq!(incremental, 6);
    assert_eq!(reused, 54);
    let reduction = 1.0 - f64::from(full) / 61.0;
    assert!(
        reduction > 0.80,
        "full={full}, reused={reused}, incremental={incremental}"
    );
    eprintln!("validation_acceptance requests=61 full={full} reused={reused} incremental={incremental} full_reduction_percent={:.2} diagnostic_divergences=0", reduction * 100.0);
}

#[test]
fn concurrent_validation_writers_publish_complete_generations() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    let (_, expected) = validate(&root, &cache, &["--force"]);
    let expected = logical(expected);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let workers: Vec<_> = (0..3)
        .map(|_| {
            let root = root.clone();
            let cache = cache.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                (0..5)
                    .map(|_| validate(&root, &cache, &[]))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for worker in workers {
        for (exit, report) in worker.join().unwrap() {
            assert_eq!(exit, 0, "{report}");
            assert_eq!(logical(report), expected);
        }
    }
    assert_eq!(
        validate(&root, &cache, &[]).1["validation_cache"]["mode"],
        "reused"
    );
}

#[test]
fn claude_discovery_is_validated_and_invalidates_cached_results() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    agrees_with_force(&root, &cache, &[]);
    fs::write(root.join("CLAUDE.md"), "# Project instructions\n").unwrap();
    let missing_link = agrees_with_force(&root, &cache, &["--changed"]);
    assert_eq!(missing_link["warning_counts"]["missing_hub_link"], 1);
    fs::write(
        root.join("CLAUDE.md"),
        "# Project instructions\n\n[Hub](docs/README.md)\n",
    )
    .unwrap();
    let valid = agrees_with_force(&root, &cache, &["--scope", "."]);
    assert!(
        valid["error_counts"]["unindexed_document"].is_null(),
        "{valid}"
    );
}

#[cfg(any(unix, windows))]
#[test]
fn lost_cache_privacy_forces_a_fresh_validation() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    assert_eq!(
        validate(&root, &cache, &[]).1["validation_cache"]["mode"],
        "full"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&cache, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        let result = Command::new("icacls")
            .arg(&cache)
            .args(["/grant", "*S-1-1-0:(OI)(CI)RX"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let current = agrees_with_force(&root, &cache, &[]);
    assert_eq!(current["validation_cache"]["mode"], "fallback", "{current}");
    assert!(
        current["validation_cache"]["documents_parsed"]
            .as_u64()
            .unwrap()
            > 0
    );
}

#[test]
fn conventional_skill_link_removal_invalidates_cached_validation() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("validation");
    fixture(&root);
    let skill = root.join(".agents/skills/sample/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(&skill, "# Skill\n\nNot documentation inventory").unwrap();
    fs::write(root.join("docs/a.md"), "---\nid: alpha\ndepends_on: [beta]\n---\n# Alpha\n\n[Skill](../.agents/skills/sample/SKILL.md)\n").unwrap();
    let initial = agrees_with_force(&root, &cache, &[]);
    assert_eq!(initial["error_count"], 0, "{initial}");
    let warm = agrees_with_force(&root, &cache, &[]);
    assert_eq!(warm["validation_cache"]["mode"], "reused");
    fs::remove_file(&skill).unwrap();
    let missing = agrees_with_force(&root, &cache, &[]);
    assert_eq!(missing["error_counts"]["broken_link"], 1, "{missing}");
    assert_ne!(missing["validation_cache"]["mode"], "reused");
    fs::write(&skill, "# Skill").unwrap();
    let restored = agrees_with_force(&root, &cache, &["--changed"]);
    assert_eq!(restored["error_count"], 0, "{restored}");
}
