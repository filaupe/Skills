use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn client_status_is_explicit_and_preserves_default() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/README.md"), "---\ndocumentation_schema: 2\n---\n# Index\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(root.path().join("README.md"), "[docs](docs/README.md)").unwrap();
    let run = |args: &[&str]| -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .env("DOCATLAS_METRICS", "0")
            .arg("setup-status")
            .arg("--root")
            .arg(root.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    assert!(run(&[]).get("client").is_none());
    let missing = run(&["--client", "claude"]);
    assert_eq!(missing["client_guide_status"], "missing_file");
    assert_eq!(missing["client_availability"], "unknown");
    fs::write(root.path().join("CLAUDE.md"), "<!-- doc-atlas:claude -->\n<!-- doc-atlas:guide-version: 6 -->\n## DocAtlas\n\n- **Required:** call `project_context` first for unknown topics or code, multiple files, code and docs, impact or audit.\n- Batch documentation topics in `queries` and code identifiers in `symbols` in the same call. Use `changed` for impact and `audit_index` for audits.\n- **Required fallback:** if MCP fails, use `docatlas context --brief`, then the [hub](docs/README.md).\n- **Exceptions:** general questions, simple known paths and sufficient context.\n<!-- /doc-atlas:claude -->\n").unwrap();
    assert_eq!(
        run(&["--client", "claude"])["client_guide_status"],
        "current"
    );
    assert_eq!(
        run(&["--client", "antigravity"])["client_guide_status"],
        "missing_file"
    );
}

#[test]
fn claude_discovers_its_hub_despite_conflicting_agents_guide() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("manual")).unwrap();
    fs::write(root.path().join("manual/index.md"), "---\ndocumentation_schema: 2\n---\n# Index\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(root.path().join("README.md"), "[docs](manual/index.md)").unwrap();
    fs::write(
        root.path().join("AGENTS.md"),
        "<!-- doc-atlas:agents -->\n<!-- doc-atlas:agents -->\n[docs](manual/index.md)",
    )
    .unwrap();
    fs::write(root.path().join("CLAUDE.md"), "<!-- doc-atlas:claude -->\n<!-- doc-atlas:guide-version: 6 -->\n## DocAtlas\n\n- **Required:** call `project_context` first for unknown topics or code, multiple files, code and docs, impact or audit.\n- Batch documentation topics in `queries` and code identifiers in `symbols` in the same call. Use `changed` for impact and `audit_index` for audits.\n- **Required fallback:** if MCP fails, use `docatlas context --brief`, then the [hub](manual/index.md).\n- **Exceptions:** general questions, simple known paths and sufficient context.\n<!-- /doc-atlas:claude -->\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .args(["setup-status", "--root"])
        .arg(root.path())
        .args(["--client", "claude"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["hub"], "manual/index.md");
    assert_eq!(result["hub_status"], "valid");
    assert_eq!(result["status"], "up_to_date");
}

#[test]
fn bundled_current_guide_is_recognized_for_every_client() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/README.md"), "---\ndocumentation_schema: 2\n---\n# Index\n\n<!-- doc-atlas:index -->\n| Topic | When to consult | Document / section |\n| --- | --- | --- |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(root.path().join("README.md"), "[docs](docs/README.md)").unwrap();
    let source = include_str!("../plugins/doc-atlas/references/adoption.md");
    let body = source
        .split_once("<!-- doc-atlas:agents -->")
        .unwrap()
        .1
        .split_once("<!-- /doc-atlas:agents -->")
        .unwrap()
        .0;
    let guide = format!("<!-- doc-atlas:agents -->{body}<!-- /doc-atlas:agents -->\n");
    for client in ["codex", "claude", "antigravity"] {
        let (name, guide) = if client == "claude" {
            (
                "CLAUDE.md",
                guide.replace("doc-atlas:agents", "doc-atlas:claude"),
            )
        } else {
            ("AGENTS.md", guide.clone())
        };
        fs::write(root.path().join(name), guide).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .env("DOCATLAS_METRICS", "0")
            .args(["setup-status", "--root"])
            .arg(root.path())
            .args(["--client", client])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            result["client_guide_status"], "current",
            "{client}: {result}"
        );
        assert_eq!(result["status"], "up_to_date", "{client}: {result}");
    }
}
