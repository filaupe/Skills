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
