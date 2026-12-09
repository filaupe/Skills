use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn hub(root: &Path, body: &str, route: &str) {
    write(
        root,
        "docs/README.md",
        &format!("---\ndocumentation_schema: 2\n---\n\n# Index\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n{route}<!-- /doc-atlas:index -->\n\n{body}\n"),
    );
}

fn run(root: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .arg(command)
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)))
}

#[test]
fn trusted_links_opt_in_without_inventoring_or_reading_targets() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    hub(
        &root,
        "[Report](../.reports/run.md#unchecked)\n\n[Log](../../shared/run.txt)",
        "",
    );
    write(&root, ".reports/run.md", "[Broken](missing.md)");
    write(temp.path(), "shared/run.txt", "synthetic");
    let strict = run(&root, "validate", &[]);
    assert_eq!(strict.status.code(), Some(1));
    assert_eq!(report(&strict)["error_count"], 2);

    let roots = ["--link-root", "../shared", "--link-root", ".reports"];
    let allowed = run(&root, "validate", &roots);
    let validated = report(&allowed);
    assert!(allowed.status.success(), "{validated}");
    assert_eq!(
        validated["context"]["link_roots"],
        json!(["../shared", ".reports"])
    );
    assert_eq!(validated["warning_counts"]["unchecked_anchor"], 1);
    assert_eq!(validated["metrics"]["markdown_read"], 1);
    assert_eq!(validated["metrics"]["documents_in_scope"], 1);
    assert_eq!(
        report(&run(&root, "setup-status", &[]))["hub_status"],
        "invalid"
    );
    let setup = report(&run(&root, "setup-status", &roots));
    assert_eq!(setup["hub_status"], "valid");
    assert_eq!(setup["link_roots"], validated["context"]["link_roots"]);

    let baseline = root.join("baseline.json");
    fs::write(&baseline, allowed.stdout).unwrap();
    let baseline_args = ["--baseline", baseline.to_str().unwrap()];
    assert!(run(
        &root,
        "validate",
        &[&baseline_args[..], &roots[..]].concat()
    )
    .status
    .success());
    let mismatch = run(&root, "validate", &baseline_args);
    assert_eq!(mismatch.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("--link-root"));
}

#[test]
fn trusted_roots_do_not_admit_catalog_routes_or_unsafe_paths() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    hub(
        &root,
        "[Outside](../../other/file.md)\n\n[Credential](../.reports/credentials.json)\n\n[Key](../.reports/client.pem)\n\n[Git](../.reports/.git/config)\n\n[Absolute](/.reports/guide.md)\n\n[File URL](file:///.reports/guide.md)",
        "| Guide | Consult guide | [Guide](../../shared/guide.md#guide) |\n",
    );
    write(temp.path(), "other/file.md", "# Outside");
    write(temp.path(), "shared/guide.md", "# Guide");
    write(&root, ".reports/credentials.json", "synthetic");
    write(&root, ".reports/client.pem", "synthetic");
    write(&root, ".reports/.git/config", "synthetic");
    let roots = ["--link-root", "../shared", "--link-root", ".reports"];
    let tried = run(&root, "validate", &roots);
    let errors = &report(&tried)["errors"];
    assert_eq!(tried.status.code(), Some(1));
    assert!(report(&tried)["warning_counts"]["unchecked_anchor"].is_null());
    for link in [
        "other/file.md",
        "shared/guide.md",
        "credentials.json",
        "client.pem",
        ".git/config",
        "/.reports/guide.md",
        "file:///",
    ] {
        assert!(
            errors
                .as_array()
                .unwrap()
                .iter()
                .any(|error| error["message"].as_str().unwrap().contains(link)),
            "{link}: {errors}"
        );
    }
    let forbidden_root = run(&root, "validate", &["--link-root", ".reports/.git"]);
    assert_eq!(forbidden_root.status.code(), Some(2));
}

#[test]
fn explicit_alias_confirms_staged_links_and_reports_the_full_policy() {
    let temp = TempDir::new().unwrap();
    let stage = temp.path().join("stage");
    let live = temp.path().join("project");
    let generated = live.join(".reports");
    hub(&stage, "[Run](../.reports/run.md#report)", "");
    hub(&live, "[Run](../.reports/run.md#report)", "");
    write(&live, ".reports/run.md", "# Report");
    let mapping = format!(".reports={}", generated.display());
    for root in [&stage, &live] {
        let out = run(root, "validate", &["--link-root", &mapping]);
        let validated = report(&out);
        assert!(out.status.success(), "{validated}");
        assert_eq!(
            validated["context"]["link_roots"],
            json!([mapping.replace('\\', "/")])
        );
        assert_eq!(validated["warning_counts"]["unchecked_anchor"], 1);
    }
    assert!(!stage.join(".reports").exists());
}

#[test]
fn resolved_trusted_paths_respect_project_exclusions() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    write(&root, ".reports/private/note.md", "synthetic");
    write(&root, ".reports/private-copy/note.md", "synthetic");
    let mapped = format!(".alias={}", root.join(".reports").display());
    for (path, trust) in [
        ("../../project/.reports", "../project/.reports"),
        ("../.alias", mapped.as_str()),
    ] {
        hub(
            &root,
            &format!("[Private]({path}/private/note.md)\n\n[Public]({path}/private-copy/note.md)"),
            "",
        );
        let out = run(
            &root,
            "validate",
            &["--exclude", ".reports/private", "--link-root", trust],
        );
        let validated = report(&out);
        assert_eq!(out.status.code(), Some(1), "{trust}: {validated}");
        assert_eq!(validated["error_count"], 1);
        assert!(validated["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("excluded link path"));
    }
}

#[cfg(windows)]
#[test]
fn windows_trusted_exclusions_match_component_case_overrides() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    hub(&root, "[Private](../.reports/PRIVATE/note.md)", "");
    write(&root, ".reports/private/note.md", "synthetic");
    let out = run(
        &root,
        "validate",
        &["--exclude", ".reports/private", "--link-root", ".reports"],
    );
    let denied = report(&out);
    assert_eq!(out.status.code(), Some(1), "{denied}");
    assert!(denied["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("excluded link path"));

    write(temp.path(), "shared/médias/note.md", "synthetic");
    let mapped = format!(".alias={}", temp.path().join("shared").display());
    hub(&root, "[Private](../.alias/MÉDIAS/note.md)", "");
    let out = run(
        &root,
        "validate",
        &["--exclude", ".alias/médias", "--link-root", &mapped],
    );
    let denied = report(&out);
    assert_eq!(out.status.code(), Some(1), "{denied}");
    assert!(denied["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("excluded link path"));
}

#[cfg(unix)]
fn directory_link(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn directory_link(link: &Path, target: &Path) {
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link.to_string_lossy().replace('/', "\\"))
        .arg(target.to_string_lossy().replace('/', "\\"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(any(unix, windows))]
#[test]
fn trusted_roots_reject_directory_links_in_logical_and_physical_paths() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    hub(
        &root,
        "[Alias](../.reports/linked/file.md)\n\n[Canceled](../.reports/linked/../file.md)",
        "",
    );
    write(&root, ".reports/file.md", "synthetic");
    write(&base, "outside/file.md", "synthetic");
    // cmd.exe does not support the Windows extended path prefix when creating junctions.
    let original_root = temp.path().join("project");
    let outside = temp.path().join("outside");
    directory_link(&original_root.join(".reports/linked"), &outside);
    let out = run(&root, "validate", &["--link-root", ".reports"]);
    assert_eq!(out.status.code(), Some(1));
    let rejected = report(&out);
    assert_eq!(rejected["error_count"], 2);
    assert!(rejected.to_string().contains("symlink/reparse"));

    directory_link(&original_root.join("shortcut"), &outside);
    let direct = run(&root, "validate", &["--link-root", "shortcut"]);
    assert_eq!(direct.status.code(), Some(2));
    let mapped = format!("assets={}", original_root.join("shortcut").display());
    let mapped = run(&root, "validate", &["--link-root", &mapped]);
    assert_eq!(mapped.status.code(), Some(2));
    let aliased = run(
        &root,
        "validate",
        &["--link-root", &format!("shortcut={}", outside.display())],
    );
    assert_eq!(aliased.status.code(), Some(2));
}

#[cfg(windows)]
#[test]
fn applicator_requires_operator_link_root_and_validates_both_roots() {
    use sha2::{Digest, Sha256};

    let temp = TempDir::new().unwrap();
    let stage = temp.path().join("stage");
    let live = temp.path().join("project");
    let journal = temp.path().join("journal");
    let plan = temp.path().join("plan.json");
    let generated = live.join(".reports");
    hub(&stage, "[Run](../.reports/run.md)", "");
    hub(&live, "Initial", "");
    write(&live, ".reports/run.md", "# Report");
    let mapping = format!(".reports={}", generated.display());
    let hash = |root: &Path| {
        format!(
            "{:x}",
            Sha256::digest(fs::read(root.join("docs/README.md")).unwrap())
        )
    };
    fs::write(
        &plan,
        json!({
            "plan_schema": 1,
            "mode": "migration",
            "scopes": ["docs"],
            "index": "docs/README.md",
            "link_roots": [&mapping],
            "files": [{"path": "docs/README.md", "before": hash(&live), "after": hash(&stage)}],
        })
        .to_string(),
    )
    .unwrap();

    let apply = |args: &[&str]| {
        Command::new("powershell.exe")
            .env("DOCATLAS_METRICS", "0")
            .env_remove("PSModulePath")
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("plugins/doc-atlas/scripts/apply-doc-plan.ps1"),
            )
            .arg("-ProjectRoot")
            .arg(&live)
            .arg("-StagedRoot")
            .arg(&stage)
            .arg("-JournalDir")
            .arg(&journal)
            .arg("-Plan")
            .arg(&plan)
            .args(["-Binary", env!("CARGO_BIN_EXE_docatlas")])
            .args(args)
            .output()
            .unwrap()
    };
    let denied = apply(&[]);
    assert!(!denied.status.success());
    assert!(
        String::from_utf8_lossy(&denied.stderr).contains("Strict validation failed"),
        "{}",
        String::from_utf8_lossy(&denied.stderr)
    );
    assert!(!journal.exists());
    assert_ne!(hash(&live), hash(&stage));

    let applied = apply(&["-LinkRoot", &mapping]);
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert!(String::from_utf8_lossy(&applied.stdout).contains("APPLIED: 1 Markdown file"));
    assert_eq!(hash(&live), hash(&stage));
    assert!(!stage.join(".reports").exists());
}

#[test]
fn conventional_skill_links_are_metadata_only() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    let roots = [
        ".agents/skills",
        ".claude/skills",
        ".codex/skills",
        ".github/skills",
        ".cursor/skills",
        ".gemini/skills",
    ];
    let mut body = String::new();
    for prefix in roots {
        write(
            &root,
            &format!("{prefix}/sample/SKILL.md"),
            "# Skill\n\nHIDDEN-SKILL-731\n\n[Broken](missing.md)",
        );
        body.push_str(&format!("\n[Skill](../{prefix}/sample/SKILL.md#skill)\n"));
    }
    hub(&root, &body, "");
    let out = run(&root, "validate", &["--force"]);
    let validated = report(&out);
    assert!(out.status.success(), "{validated}");
    assert_eq!(validated["error_count"], 0);
    assert_eq!(validated["warning_counts"]["unchecked_anchor"], roots.len());
    assert_eq!(validated["metrics"]["markdown_read"], 1);
    assert_eq!(validated["metrics"]["documents_in_scope"], 1);
    assert_eq!(validated["context"]["link_roots"], json!([]));
    let setup = report(&run(&root, "setup-status", &[]));
    assert_eq!(setup["hub_status"], "valid");
    assert_eq!(setup["restricted_link_count"], 0);
    assert_eq!(setup["link_roots"], json!([]));
    for prefix in roots {
        let file = format!("{prefix}/sample/SKILL.md");
        let read = run(&root, "section", &["--file", &file]);
        assert!(!read.status.success());
        assert!(!String::from_utf8_lossy(&read.stdout).contains("HIDDEN-SKILL-731"));
        let scope = run(
            &root,
            "find",
            &[
                "--scope",
                prefix,
                "--indexed",
                "--query",
                "HIDDEN-SKILL-731",
            ],
        );
        assert!(!scope.status.success());
    }
    let found = run(&root, "find", &["--indexed", "--query", "HIDDEN-SKILL-731"]);
    assert!(!String::from_utf8_lossy(&found.stdout).contains("HIDDEN-SKILL-731\n\n"));
    assert_eq!(
        report(&found)["groups"][0]["hits"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn conventional_skill_links_do_not_authorize_other_paths() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    for path in [
        ".agents/skills/sample/SKILL.md",
        ".agents/skills/sample/.env",
        ".agents/skills/sample/credentials.json",
        ".agents/skills/sample/keys/client.pem",
        ".agents/skills/sample/.git/config",
        ".agents/skills/sample/target/generated.md",
        ".agents/skills/sample/private/note.md",
        ".agents/skills-other/sample/SKILL.md",
        ".agents/config.md",
        "nested/.agents/skills/sample/SKILL.md",
        ".custom/skills/sample/SKILL.md",
    ] {
        write(&root, path, "synthetic");
    }
    write(temp.path(), "outside/SKILL.md", "synthetic");
    hub(
        &root,
        "[Local](../.agents/skills/sample/SKILL.md)\n\n[Env](../.agents/skills/sample/.env)\n\n[Credential](../.agents/skills/sample/credentials.json)\n\n[Key](../.agents/skills/sample/keys/client.pem)\n\n[Git](../.agents/skills/sample/.git/config)\n\n[Generated](../.agents/skills/sample/target/generated.md)\n\n[Excluded](../.agents/skills/sample/private/note.md)\n\n[Similar](../.agents/skills-other/sample/SKILL.md)\n\n[Config](../.agents/config.md)\n\n[Nested](../nested/.agents/skills/sample/SKILL.md)\n\n[Custom](../.custom/skills/sample/SKILL.md)\n\n[Outside](../../outside/SKILL.md)\n\n[Missing](../.agents/skills/sample/missing.md)\n\n[Directory](../.agents/skills/sample)\n\n[Canceled](../.agents/skills/sample/../sample/SKILL.md)",
        "| Skill | Canonical | [Skill](../.agents/skills/sample/SKILL.md) |\n",
    );
    let out = run(
        &root,
        "validate",
        &["--force", "--exclude", ".agents/skills/sample/private"],
    );
    let r = report(&out);
    assert_eq!(out.status.code(), Some(1), "{r}");
    let errors = r["errors"].as_array().unwrap();
    for needle in [
        "sample/.env",
        "credentials.json",
        "client.pem",
        ".git/config",
        "target/generated.md",
        "private/note.md",
        "skills-other",
        ".agents/config.md",
        "nested/.agents",
        ".custom/skills",
        "outside/SKILL.md",
        "missing.md",
        "sample/../sample",
    ] {
        assert!(
            errors
                .iter()
                .any(|e| e["message"].as_str().unwrap().contains(needle)),
            "{needle}: {r}"
        );
    }
    assert!(
        errors
            .iter()
            .any(|e| e["message"].as_str().unwrap().contains("plain file")),
        "{r}"
    );
    // The same target is allowed as an ordinary link, never as a catalog route.
    assert!(
        errors.iter().any(|e| e["message"]
            .as_str()
            .unwrap()
            .contains("excluded path: .agents/skills/sample/SKILL.md")),
        "{r}"
    );
    assert!(r["error_counts"]["restricted_link"].as_u64().unwrap_or(0) >= 4);
}

#[cfg(any(unix, windows))]
#[test]
fn conventional_skill_links_reject_directory_redirects() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    let outside = temp.path().join("outside");
    write(&outside, "SKILL.md", "# Outside");
    write(&root, ".agents/skills/local/SKILL.md", "# Local");
    fs::create_dir_all(root.join(".claude")).unwrap();
    directory_link(&root.join(".agents/skills/redirect"), &outside);
    directory_link(&root.join(".claude/skills"), &outside);
    hub(&root, "[Local](../.agents/skills/local/SKILL.md)\n\n[Redirect](../.agents/skills/redirect/SKILL.md)\n\n[Root redirect](../.claude/skills/SKILL.md)", "");
    let out = run(&root, "validate", &["--force"]);
    let r = report(&out);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(r["error_count"], 2, "{r}");
    assert_eq!(r["error_counts"]["broken_link"], 2);
    assert_eq!(r["error_counts"]["restricted_link"], Value::Null);
    assert!(r["errors"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["message"].as_str().unwrap().contains("symlink/reparse")));
}
