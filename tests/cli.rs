use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn put(root: &Path, path: &str, text: impl AsRef<[u8]>) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, text).unwrap();
}

fn index(rows: &[(&str, &str)], schema: Option<usize>) -> String {
    let mut text = schema.map_or(String::new(), |s| {
        format!("---\ndocumentation_schema: {s}\n---\n\n")
    });
    text.push_str("# Index\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n");
    for (topic, target) in rows {
        text.push_str(&format!(
            "| {topic} | Consult {topic} | [{topic}]({target}) |\n"
        ));
    }
    text.push_str("<!-- /doc-atlas:index -->\n");
    text
}

fn run(root: &Path, subcommand: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .arg(subcommand)
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn data(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "stdout: {}; stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn has(report: &Value, term: &str) -> bool {
    report["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["message"].as_str().unwrap_or("").contains(term))
}

#[test]
fn flat_minimal_metadata_and_unicode_anchor() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("Auth", "auth.md#sessão")], Some(2)),
    );
    put(r, "docs/auth.md", "# Auth\n\n## Sessão\n\nContract\n");
    put(r, "AGENTS.md", "[Docs](docs/README.md)");
    let out = run(r, "validate", &[]);
    assert!(out.status.success(), "{:?}", data(&out));
    assert_eq!(data(&out)["error_count"], 0);
}

#[test]
fn hierarchical_monorepo() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("API", "../packages/api/docs/README.md")], Some(2)),
    );
    put(
        r,
        "packages/api/docs/README.md",
        index(&[("API", "auth.md")], None),
    );
    put(r, "packages/api/docs/auth.md", "# Auth");
    let out = run(
        r,
        "validate",
        &["--scope", "docs", "--scope", "packages/api/docs"],
    );
    assert!(out.status.success(), "{:?}", data(&out));
    assert_eq!(data(&out)["metrics"]["indexes"], 2);
}

#[test]
fn email_autolink_is_external() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/README.md", index(&[("A", "a.md")], Some(2)));
    put(r, "docs/a.md", "# A\n\n<user@example.org>\n");
    let out = run(r, "validate", &[]);
    assert!(out.status.success(), "{:?}", data(&out));
}

#[test]
fn broken_links_orphan_and_anchor() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md#missing"), ("B", "b.md")], Some(2)),
    );
    put(r, "docs/a.md", "# A\n");
    put(r, "docs/orphan.md", "# Orphan");
    let out = run(r, "validate", &[]);
    let report = data(&out);
    assert_eq!(out.status.code(), Some(1));
    assert!(has(&report, "anchor not found"));
    assert!(has(&report, "broken or unsafe link"));
    assert!(has(&report, "not indexed"));
}

#[test]
fn duplicate_ids_and_dependencies() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md"), ("B", "b.md")], Some(2)),
    );
    put(r, "docs/a.md", "---\nid: A\ndepends_on: [B]\n---\n# A");
    put(r, "docs/b.md", "---\nid: A\n---\n# B");
    let report = data(&run(r, "validate", &[]));
    assert!(has(&report, "duplicate id"));
    assert!(has(&report, "missing dependency"));
    put(
        r,
        "docs/b.md",
        "---\nid: B\nowner: existing\nstatus: draft\n---\n# B",
    );
    assert!(run(r, "validate", &[]).status.success());
}

#[test]
fn duplicate_route_and_cycle() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(
            &[("A", "area/README.md"), ("Duplicate", "area/README.md")],
            Some(2),
        ),
    );
    put(
        r,
        "docs/area/README.md",
        index(&[("Hub", "../README.md")], None),
    );
    let report = data(&run(r, "validate", &[]));
    assert!(has(&report, "duplicate route"));
    assert!(has(&report, "index cycle"));
}

#[test]
fn archive_ignored_and_unchanged() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("Archive", "_archive/legacy/index.md")], Some(2)),
    );
    put(
        r,
        "docs/_archive/legacy/index.md",
        index(&[("Old", "old.md")], None),
    );
    let bytes = [255, 0, 231];
    put(r, "docs/_archive/legacy/old.md", bytes);
    let out = run(r, "validate", &[]);
    assert!(out.status.success(), "{:?}", data(&out));
    assert_eq!(data(&out)["metrics"]["markdown_read"], 2);
    assert_eq!(
        fs::read(r.join("docs/_archive/legacy/old.md")).unwrap(),
        bytes
    );
    let inv = data(&run(r, "inventory", &[]));
    assert_eq!(inv["total"], 1);
}

#[test]
fn traversal_and_ignored_paths() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md"), ("Escape", "../../outside.md")], Some(2)),
    );
    put(r, "docs/a.md", "# A");
    put(r, "docs/node_modules/ignored.md", "term");
    put(r, "docs/redirect.md", "term");
    put(r, "docs/.env.md", "term");
    put(r, "docs/.gitignore", "private.md\n");
    put(r, "docs/private.md", "term");
    let report = data(&run(r, "validate", &["--exclude", "docs/redirect.md"]));
    assert!(has(&report, "escapes project root"));
    assert!(!has(&report, "not indexed"));
    let result = data(&run(
        r,
        "search",
        &["--query", "term", "--exclude", "docs/redirect.md"],
    ));
    assert_eq!(result["total_matches"], 0);
}

#[test]
fn code_fences_links_references_and_encoded_paths() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "some%20file.md#same-1")], Some(2)),
    );
    put(r,"docs/some file.md", "# Same\n\n## Same\n\n[ref][other]\n\n[other]: next.md#next\n\n~~~md\n[missing](x.md)\n~~~\n\n\x60[missing](x.md)\x60\n");
    put(r, "docs/next.md", "# Next");
    put(
        r,
        "docs/README.md",
        index(
            &[("A", "some%20file.md#same-1"), ("Next", "next.md")],
            Some(2),
        ),
    );
    let out = run(r, "validate", &[]);
    assert!(out.status.success(), "{:?}", data(&out));
}

#[test]
fn budgets_read_only_and_diagnostic_limit() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/README.md", index(&[("A", "a.md")], Some(2)));
    put(r, "docs/a.md", format!("# A\n\n{}", "text ".repeat(300)));
    let bytes = fs::read(r.join("docs/a.md")).unwrap();
    let a = data(&run(
        r,
        "validate",
        &[
            "--index-chars",
            "20",
            "--doc-chars",
            "20",
            "--max-issues",
            "1",
        ],
    ));
    let b = data(&run(
        r,
        "validate",
        &[
            "--index-chars",
            "20",
            "--doc-chars",
            "20",
            "--max-issues",
            "1",
        ],
    ));
    assert_eq!(a, b);
    assert_eq!(a["ok"], true);
    assert_eq!(a["truncated"], true);
    assert_eq!(a["warning_count"], 2);
    assert_eq!(fs::read(r.join("docs/a.md")).unwrap(), bytes);
}

#[test]
fn schema_preflight_and_future_schema() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/README.md", index(&[], Some(1)));
    assert!(!run(r, "validate", &[]).status.success());
    assert!(run(r, "validate", &["--allow-legacy"]).status.success());
    put(r, "docs/README.md", index(&[], Some(3)));
    assert!(!run(r, "validate", &["--allow-legacy"]).status.success());
}

#[test]
fn search_and_section_limits() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r,"docs/a.md","# Heading\n\n## Contract\n\nNEEDLE first\n\n### Details\nneedle second\n\n## Other\nneedle third\n");
    let out = run(r, "search", &["--query", "needle", "--limit", "1"]);
    let s = data(&out);
    assert_eq!(s["total_matches"], 3);
    assert_eq!(s["hits"].as_array().unwrap().len(), 1);
    assert_eq!(s["truncated"], true);
    let h = data(&run(
        r,
        "headings",
        &["--file", "docs/a.md", "--limit", "2"],
    ));
    assert_eq!(h["total"], 4);
    let section = data(&run(
        r,
        "section",
        &["--file", "docs/a.md", "--anchor", "contract"],
    ));
    assert!(section["text"].as_str().unwrap().contains("needle second"));
    assert!(!section["text"].as_str().unwrap().contains("needle third"));
    let short = data(&run(
        r,
        "section",
        &[
            "--file",
            "docs/a.md",
            "--anchor",
            "contract",
            "--max-lines",
            "2",
        ],
    ));
    assert_eq!(short["truncated"], true);
    assert_eq!(short["next_line"], 5);
}

#[test]
fn index_rejects_email_autolink_even_when_local_file_exists() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md")], Some(2)).replace("[A](a.md)", "<user@example.org.md>"),
    );
    put(r, "docs/user@example.org.md", "# A\n");
    let report = data(&run(r, "validate", &[]));
    assert!(
        report["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["code"] == "external_route"),
        "{report:?}"
    );
}

#[test]
fn index_row_malformed_and_reference_links() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md")], Some(2)).replace("| A | Consult A |", "| A | extra | Consult A |"),
    );
    put(r, "docs/a.md", "# A\n\n[other][ref]\n\n[ref]: missing.md");
    let report = data(&run(r, "validate", &[]));
    assert!(has(&report, "three non-empty cells"));
    assert!(has(&report, "broken or unsafe link"));
}

#[cfg(unix)]
#[test]
fn symlink_is_never_followed() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    let other = TempDir::new().unwrap();
    put(
        r,
        "docs/README.md",
        index(&[("Alias", "alias.md")], Some(2)),
    );
    put(other.path(), "private.md", "# Private\nSENSITIVE");
    std::os::unix::fs::symlink(other.path().join("private.md"), r.join("docs/alias.md")).unwrap();
    let report = data(&run(r, "validate", &[]));
    assert!(has(&report, "symlink"));
    assert_eq!(
        data(&run(r, "search", &["--query", "SENSITIVE"]))["total_matches"],
        0
    );
}

#[test]
fn benchmark_small_and_large() {
    for (a, t) in [("2", "2"), ("3", "15")] {
        let out = Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .env("DOCATLAS_METRICS", "0")
            .args(["bench", "--areas", a, "--topics", t, "--samples", "4"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", data(&out));
        let report = data(&out);
        assert_eq!(report["ok"], true);
        for mode in ["native", "flat", "adaptive"] {
            assert_eq!(report["results"][mode]["correct"], 4);
        }
        if a == "3" {
            assert!(
                report["results"]["adaptive"]["median_context_chars"]
                    .as_f64()
                    .unwrap()
                    < report["results"]["flat"]["median_context_chars"]
                        .as_f64()
                        .unwrap()
            );
        }
    }
}

#[test]
fn batch_literal_search_and_brief() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/auth.md", "# Auth\n\nSession alpha-42.\n");
    put(r, "docs/payments.md", "# Payment\n\nRetry beta-19.\n");
    let out = run(r, "search", &["--query", "alpha-42", "--query", "beta-19"]);
    assert!(out.status.success());
    let value = data(&out);
    assert_eq!(value["groups"].as_array().unwrap().len(), 2);
    assert_eq!(
        value["groups"][0]["result"]["hits"][0]["path"],
        "docs/auth.md"
    );
    assert_eq!(
        value["groups"][1]["result"]["hits"][0]["path"],
        "docs/payments.md"
    );
    let brief = run(r, "search", &["--brief", "--query", "alpha-42"]);
    let body = String::from_utf8(brief.stdout).unwrap();
    assert!(brief.status.success());
    assert!(body.contains("docs/auth.md:3: Session alpha-42."));
    assert!(!body.contains("files_read"));
}

#[test]
fn ranked_retrieval_uses_index_hint_and_document_evidence() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(
            &[
                (
                    "Revogação emergencial de credenciais",
                    "sessions.md#procedimento",
                ),
                ("Cobrança", "billing.md"),
            ],
            Some(2),
        ),
    );
    put(r, "docs/sessions.md", "# Sessions\n\n## Procedimento\n\nCódigo vigente: SEC-913.\n\n## Histórico\n\nCódigo antigo: SEC-000.\n");
    put(
        r,
        "docs/billing.md",
        "# Billing\n\nUnrelated code BILL-1.\n",
    );
    let out = run(
        r,
        "find",
        &[
            "--query",
            "revogacao emergencial de credenciais",
            "--limit",
            "1",
            "--max-chars",
            "300",
        ],
    );
    assert!(out.status.success(), "{:?}", data(&out));
    let value = data(&out);
    let hit = &value["groups"][0]["hits"][0];
    assert_eq!(hit["path"], "docs/sessions.md");
    assert!(hit["text"].as_str().unwrap().contains("SEC-913"));
    assert!(!hit["text"].as_str().unwrap().contains("SEC-000"));
    assert_eq!(hit["index_hint"], true);
}

#[test]
fn ranked_batch_without_index_and_bounded_output() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/a.md",
        "# Alpha\n\n## Limites\n\nLimite de autenticação: 71.\n",
    );
    put(
        r,
        "docs/b.md",
        "# Beta\n\n## Pagamentos\n\nConciliação de pagamentos: 82.\n",
    );
    put(
        r,
        "docs/_archive/old.md",
        "# Conciliação de pagamentos\n\nDo not read ARCHIVE-SECRET.\n",
    );
    let out = run(
        r,
        "find",
        &[
            "--query",
            "limite de autenticacao",
            "--query",
            "conciliacao de pagamentos",
            "--limit",
            "1",
            "--max-chars",
            "200",
        ],
    );
    assert!(out.status.success(), "{:?}", data(&out));
    let value = data(&out);
    assert_eq!(value["groups"][0]["hits"][0]["path"], "docs/a.md");
    assert!(value["groups"][0]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("71"));
    assert_eq!(value["groups"][1]["hits"][0]["path"], "docs/b.md");
    assert!(value["groups"][1]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("82"));
    assert_eq!(value["files_read"], 2);
    let out = run(r, "find", &["--query", "pagamentos", "--max-files", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(data(&out)["incomplete"], true);
}

#[test]
fn heading_title_is_accent_insensitive_and_rejects_ambiguity() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/a.md",
        "# Ops\n\n## Escalonamento noturno\n\nAT-42.\n\n## Escalonamento diurno\n\nAT-43.\n",
    );
    let out = run(
        r,
        "section",
        &[
            "--file",
            "docs/a.md",
            "--heading",
            "ESCALONAMENTO NOTURNO",
            "--brief",
        ],
    );
    assert!(out.status.success());
    let body = String::from_utf8(out.stdout).unwrap();
    assert!(body.contains("AT-42"));
    assert!(!body.contains("AT-43"));
    let out = run(
        r,
        "section",
        &["--file", "docs/a.md", "--heading", "escalonamento"],
    );
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn brief_validation_keeps_diagnostics() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/README.md", index(&[("A", "missing.md")], Some(2)));
    let out = run(r, "validate", &["--brief"]);
    assert_eq!(out.status.code(), Some(1));
    let body = String::from_utf8(out.stdout).unwrap();
    assert!(body.contains("ERROR"));
    assert!(body.contains("missing.md"));
    assert!(body.contains("FAIL"));
}

#[test]
fn find_does_not_return_child_index_as_document_evidence() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("Rotinas", "area/README.md")], Some(2)),
    );
    put(
        r,
        "docs/area/README.md",
        index(&[("Rotinas", "a.md#rotinas")], None),
    );
    put(
        r,
        "docs/area/a.md",
        "# Runbook\n\n## Rotinas\n\nID: OP-7.\n",
    );
    let out = run(r, "find", &["--query", "rotinas", "--limit", "2"]);
    assert!(out.status.success(), "{:?}", data(&out));
    let result = data(&out);
    let hits = result["groups"][0]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["path"], "docs/area/a.md");
    assert!(hits[0]["text"].as_str().unwrap().contains("OP-7"));
}

#[test]
fn optional_metadata_valid_and_legacy_unchanged() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(
            &[
                ("Session", "session.md"),
                ("Identity", "identity.md"),
                ("Legacy", "legacy.md"),
            ],
            Some(2),
        ),
    );
    put(r, "src/Services/AuthService.cs", "class AuthService {}");
    let session = "---\nid: auth-session\naliases:\n  - sessão do usuário\n  - authentication\ncode_refs:\n  - src/Services/AuthService.cs\ndepends_on:\n  - user-identity\ndoc_type: reference\nowner: existing-author\nstatus: existing-state\n---\n\n# Session\n\nThe canonical contract is AUTH-731.\n";
    put(r, "docs/session.md", session);
    put(r, "docs/identity.md", "---\nid: user-identity\ndoc_type: explanation\n---\n# Identity\n\nIdentity contract: ID-511.\n");
    put(
        r,
        "docs/legacy.md",
        "# Legacy document\n\nNo YAML required.\n",
    );
    let out = run(r, "validate", &[]);
    let report = data(&out);
    assert!(out.status.success(), "{report}");
    assert_eq!(report["warning_count"], 0, "{report}");
    assert_eq!(
        fs::read_to_string(r.join("docs/session.md")).unwrap(),
        session
    );
    assert_eq!(
        fs::read_to_string(r.join("docs/legacy.md")).unwrap(),
        "# Legacy document\n\nNo YAML required.\n"
    );
}

#[test]
fn metadata_search_returns_body_evidence_and_dependency_hints() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/session.md", "---\nid: auth-session\naliases:\n  - sessão do usuário\n  - authentication\n  - alias-only test\ncode_refs:\n  - src/Services/AuthService.cs\ndepends_on:\n  - user-identity\n---\n\n# Session\n\nCanonical contract AUTH-731.\n");
    put(
        r,
        "docs/identity.md",
        "---\nid: user-identity\n---\n# Identity\n\nCanonical identity ID-511.\n",
    );
    put(r, "src/Services/AuthService.cs", "// SOURCE-PRIVATE-TEXT");
    let out = run(
        r,
        "find",
        &[
            "--query",
            "sessao do usuario",
            "--query",
            "src/Services/AuthService.cs",
            "--query",
            "user-identity",
            "--limit",
            "2",
        ],
    );
    let result = data(&out);
    assert!(out.status.success(), "{result}");
    for (i, hint) in [(0, "aliases:"), (1, "code_refs:")] {
        let hit = &result["groups"][i]["hits"][0];
        assert_eq!(hit["path"], "docs/session.md");
        assert!(
            hit["metadata_hint"].as_str().unwrap().starts_with(hint),
            "{hit}"
        );
        let body = hit["text"].as_str().unwrap();
        assert!(body.contains("AUTH-731"), "{body}");
        assert!(!body.contains("alias-only test"));
        assert!(!body.contains("SOURCE-PRIVATE-TEXT"));
        assert!(hit["start_line"].as_u64().unwrap() >= 12);
    }
    let hits = result["groups"][2]["hits"].as_array().unwrap();
    assert_eq!(hits[0]["path"], "docs/identity.md");
    assert!(hits[0]["text"].as_str().unwrap().contains("ID-511"));
    assert_eq!(hits[1]["path"], "docs/session.md");
    assert!(hits[1]["metadata_hint"]
        .as_str()
        .unwrap()
        .starts_with("depends_on:"));
    let brief = run(r, "find", &["--query", "sessao do usuario", "--brief"]);
    let body = String::from_utf8(brief.stdout).unwrap();
    assert!(body.contains("[declared metadata match: aliases:"));
    assert!(body.contains("AUTH-731"));
}

#[test]
fn optional_metadata_warnings_and_shared_aliases() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(&[("A", "a.md"), ("B", "b.md"), ("C", "c.md")], Some(2)),
    );
    put(r, "docs/a.md", "---\naliases: [autenticação, AUTENTICACAO]\ncode_refs: [src/missing.cs, ../outside.cs, 'C:/outside.cs', 'src/*.cs', src]\ndoc_type: unknown\n---\n# A\n\nEvidence.\n");
    put(
        r,
        "docs/b.md",
        "---\naliases: [autenticação]\ndoc_type: tutorial\n---\n# B\n",
    );
    put(
        r,
        "docs/c.md",
        "---\naliases: 123\ncode_refs: [false]\ndoc_type: how-to\n---\n# C\n",
    );
    fs::create_dir_all(r.join("src")).unwrap();
    let out = run(r, "validate", &[]);
    assert!(out.status.success(), "{:?}", data(&out));
    let report = data(&out);
    assert_eq!(report["error_count"], 0);
    let warnings = report["warnings"].as_array().unwrap();
    let messages = warnings
        .iter()
        .map(|v| v["message"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "duplicate aliases entry",
        "src/missing.cs",
        "../outside.cs",
        "C:/outside.cs",
        "src/*.cs",
        "target is not a file",
        "doc_type must be",
        "aliases: must be a YAML sequence",
        "code_refs: entries must be nonempty strings",
    ] {
        assert!(
            messages.contains(expected),
            "{expected} missing in {messages}"
        );
    }
    assert!(!warnings.iter().any(|w| w["path"] == "docs/b.md"));
}

#[test]
fn persistent_cache_restores_and_updates_across_processes() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let cache = base.join("cache");
    let config = base.join("policy");
    let r = root.as_path();
    let cache_path = cache.to_str().unwrap();
    let run = |project: &Path, subcommand: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .env("DOCATLAS_METRICS", "0")
            .env("DOCATLAS_CACHE_CONFIG_DIR", &config)
            .env_remove("DOCATLAS_CACHE_DIR")
            .arg(subcommand)
            .arg("--root")
            .arg(project)
            .args(args)
            .output()
            .unwrap()
    };
    put(r, "docs/a.md", "# Auth\n\nSession token: OLD-731.\n");
    put(r, "docs/b.md", "# Other\n\nOther evidence.\n");
    let args = [
        "--indexed",
        "--cache-dir",
        cache_path,
        "--query",
        "session token",
        "--limit",
        "1",
    ];
    let denied = data(&run(r, "find", &args));
    assert_eq!(denied["index"]["persistent"], false, "{denied}");
    assert!(!cache.exists() && !config.exists());
    let enabled = run(r, "cache", &["enable", "--cache-dir", cache_path, "--yes"]);
    assert!(
        enabled.status.success(),
        "{}",
        String::from_utf8_lossy(&enabled.stderr)
    );
    let first = run(r, "find", &args);
    let a = data(&first);
    assert!(first.status.success(), "{a}");
    assert_eq!(a["index"]["persistent"], true, "{a}");
    assert_eq!(a["index"]["changed"], 2);
    let second = run(r, "find", &args);
    let b = data(&second);
    assert!(second.status.success(), "{b}");
    assert_eq!(b["index"]["restored"], 2, "{b}");
    assert_eq!(b["index"]["reused"], 2, "{b}");
    assert_eq!(b["index"]["changed"], 0);
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    (0..25)
                        .filter(|_| {
                            let r = data(&run(r, "find", &args));
                            r["index"]["persistent"] == true
                                && r["index"]["restored"] == 2
                                && r["index"]["changed"] == 0
                        })
                        .count()
                })
            })
            .collect();
        let reused: usize = readers
            .into_iter()
            .map(|reader| reader.join().unwrap())
            .sum();
        assert!(
            reused > 95,
            "only {reused} of 100 warm queries reused the index"
        );
    });
    put(r, "docs/a.md", "# Auth\n\nSession token: NEW-731.\n");
    fs::remove_file(r.join("docs/b.md")).unwrap();
    let third = run(r, "find", &args);
    let c = data(&third);
    assert!(third.status.success(), "{c}");
    assert_eq!(c["index"]["changed"], 1);
    assert_eq!(c["index"]["removed"], 1);
    assert!(c["groups"][0]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("NEW-731"));
    let another = TempDir::new().unwrap();
    put(
        another.path(),
        "docs/a.md",
        "# Auth\n\nSession token: ISOLATED.\n",
    );
    let isolated = run(another.path(), "find", &args);
    let report = data(&isolated);
    assert_eq!(report["index"]["restored"], 0, "{report}");
    assert!(report["groups"][0]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("ISOLATED"));
    // A cache inside a project is refused without writing to the project.
    let inside = r.join("cache");
    let fallback = run(
        r,
        "find",
        &[
            "--indexed",
            "--cache-dir",
            inside.to_str().unwrap(),
            "--query",
            "session token",
        ],
    );
    let report = data(&fallback);
    assert!(fallback.status.success(), "{report}");
    assert_eq!(report["index"]["persistent"], false);
    assert!(!inside.exists());
    assert!(run(r, "cache", &["disable"]).status.success());
    let after_disable = data(&run(r, "find", &args));
    assert_eq!(after_disable["index"]["persistent"], false);
    let retained = data(&run(r, "cache", &["stats"]));
    assert!(retained["bytes"].as_u64().unwrap() > 0);
    assert_eq!(
        data(&run(r, "cache", &["clear", "--project", "--yes"]))["cleared"],
        true
    );
    assert_eq!(data(&run(r, "cache", &["stats"]))["bytes"], 0);
}

#[test]
fn impact_uses_declared_links_mentions_and_document_dependencies() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "src/Auth.cs",
        "using System; public class AuthService { public bool Validate() { return true; } }",
    );
    put(
        r,
        "docs/contract.md",
        "---\nid: contract\ncode_refs: [src/Auth.cs]\n---\n# Contract\n\nUse the service.\n",
    );
    put(
        r,
        "docs/howto.md",
        "---\ndepends_on: [contract]\n---\n# Guide\n\nSee the contract.\n",
    );
    put(
        r,
        "docs/source.md",
        "# Source\n\n[implementation](../src/Auth.cs)\n",
    );
    put(
        r,
        "docs/mention.md",
        "# Explanation\n\nThe `AuthService` is the implementation.\n",
    );
    put(
        r,
        "docs/unrelated.md",
        "# Example\n\n```cs\nAuthService service;\n```\n",
    );
    let result = run(r, "impact", &["--changed", "src/Auth.cs"]);
    let report = data(&result);
    assert!(result.status.success(), "{report}");
    let findings = report["findings"].as_array().unwrap();
    for (file, reason) in [
        ("docs/contract.md", "declared_code_ref"),
        ("docs/howto.md", "dependent_document"),
        ("docs/source.md", "explicit_source_link"),
        ("docs/mention.md", "possible_symbol_mention"),
    ] {
        assert!(
            findings.iter().any(|f| f["path"] == file
                && f["reasons"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["relation"] == reason)),
            "{file}: {report}"
        );
    }
    assert!(!findings.iter().any(|f| f["path"] == "docs/unrelated.md"));
    fs::remove_file(r.join("src/Auth.cs")).unwrap();
    let deleted = run(r, "impact", &["--changed", "src/Auth.cs"]);
    let report = data(&deleted);
    assert!(report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"] == "docs/contract.md"));
    assert_eq!(report["incomplete"], true);
}

#[test]
fn context_cli_batches_and_limits_evidence() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    put(&root, "docs/a.md", "# Alpha\n\nAlpha limit ALPHA-731.\n");
    put(&root, "docs/b.md", "# Beta\n\nBeta limit BETA-852.\n");
    put(&root, "docs/c.md", "# Gamma\n\nGamma limit GAMMA-963.\n");
    put(
        &root,
        "src/policy.py",
        "def check_policy(flag):\n    return flag\n",
    );
    let args = [
        "--query",
        "alpha limit",
        "--query",
        "beta limit",
        "--query",
        "gamma limit",
        "--symbol",
        "check_policy",
        "--max-chars",
        "1800",
    ];
    let result = run(&root, "context", &args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = data(&result);
    let output = report["text"].as_str().unwrap();
    for marker in [
        "ALPHA-731",
        "BETA-852",
        "GAMMA-963",
        "src/policy.py",
        "check_policy",
    ] {
        assert!(output.contains(marker), "{marker}: {output}");
    }
    assert!(output.chars().count() <= 1800);
    let bad = run(&root, "context", &["--symbol", "../outside.py"]);
    assert!(!bad.status.success());
}

#[test]
fn compact_context_finds_evidence_after_boilerplate_and_keeps_later_queries() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    let mut long = String::from("# Service\n\n## Contract\n\n");
    for _ in 0..18 {
        long.push_str("Generic operational background. Unrelated historic note.\n");
    }
    long.push_str("\nEmergency revocation marker: REVOKE-817.\n");
    put(&root, "docs/revocation.md", long);
    put(
        &root,
        "docs/retry.md",
        "# Retry\n\nRetry count: RETRY-213.\n",
    );
    put(
        &root,
        "docs/ttl.md",
        "# TTL\n\nSession expiration: TTL-953.\n",
    );
    let r = run(
        &root,
        "context",
        &[
            "--query",
            "emergency revocation",
            "--query",
            "retry count",
            "--query",
            "session expiration",
            "--max-chars",
            "1000",
        ],
    );
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let j = data(&r);
    let body = j["text"].as_str().unwrap();
    for expected in ["REVOKE-817", "RETRY-213", "TTL-953"] {
        assert!(body.contains(expected), "{expected}: {body}");
    }
    assert!(body.chars().count() <= 1000);
    assert!(body.contains("docs/revocation.md:"));
}

#[test]
fn context_bilingual_routing_and_expansion() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("project");
    put(
        &root,
        "docs/inventory/storage.md",
        "# Inventory storage\n\nStorage contract: STORE-781.\n",
    );
    put(
        &root,
        "docs/inventory/audit.md",
        "# Inventory audit\n\nCurrent inventory audit: AUDIT-421.\n",
    );
    put(
        &root,
        "docs/shipping/migration.md",
        "# Shipping migration\n\nMigration contract: SHIP-829.\n",
    );
    put(
        &root,
        "docs/shipping/audit.md",
        "# Shipping audit\n\nShipping audit: OTHER-111.\n",
    );
    put(
        &root,
        "docs/auth.md",
        "---\nid: auth-contract\ncode_refs: [src/Auth.cs]\n---\n# Auth\n\nAuth contract.\n",
    );
    put(
        &root,
        "docs/guide.md",
        "---\ndepends_on: [auth-contract]\n---\n# Guide\n\nAuth guide.\n",
    );
    put(
        &root,
        "src/Auth.cs",
        "public class AuthService { public bool Validate() { return true; } }",
    );
    let r = run(
        &root,
        "context",
        &[
            "--query",
            "identificador do contrato de armazenamento de estoque",
            "--query",
            "identificador da politica de migracao de shipping",
        ],
    );
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    for marker in ["STORE-781", "SHIP-829"] {
        assert!(body.contains(marker), "{marker}: {body}");
    }
    assert!(!body.contains("OTHER-111"));
    let r = run(
        &root,
        "context",
        &[
            "--request",
            "Quais documentos sao afetados se eu renomear src/Auth.cs?",
        ],
    );
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    assert!(
        body.contains("DOCUMENTATION IMPACT")
            && body.contains("docs/guide.md")
            && body.contains("depends_on"),
        "{body}"
    );
    let r = run(
        &root,
        "context",
        &["--query", "documents referencing src/Auth.cs explicitly"],
    );
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    assert!(body.contains("docs/guide.md"), "{body}");
    let r = run(
        &root,
        "context",
        &["--request", "Onde esta definida a classe AuthService?"],
    );
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    assert!(
        body.contains("SOURCE SYMBOLS") && body.contains("src/Auth.cs"),
        "{body}"
    );
    let r = run(
        &root,
        "context",
        &[
            "--request",
            "Quais documentos sao afetados por ../outside.cs?",
        ],
    );
    assert!(!r.status.success());
    let r = run(&root, "context", &["--query", "shipping", "--expand"]);
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    assert!(
        body.contains("docs/shipping/audit.md") && body.contains("docs/shipping/migration.md"),
        "{body}"
    );
    let r = run(&root, "context", &["--query", "inventory impossibleterm"]);
    let body = data(&r)["text"].as_str().unwrap().to_owned();
    assert!(body.contains("No matching evidence"), "{body}");
}

#[test]
fn explicit_archive_catalog_preserves_originals_without_active_id_collisions() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(
        r,
        "docs/README.md",
        index(
            &[("Current", "active.md"), ("Archive", "_archive/index.md")],
            Some(2),
        ),
    );
    put(
        r,
        "docs/active.md",
        "---\nid: current-contract\n---\n# Current\n\nACTIVE-731.\n",
    );
    put(r, "docs/history/handoff.md", "---\nid: current-contract\n---\n# Old handoff\n\nHISTORICAL-492.\n[Old machine](C:/obsolete/notes.md)\n");
    let original = fs::read(r.join("docs/history/handoff.md")).unwrap();
    put(
        r,
        "docs/_archive/index.md",
        format!(
            "---\narchive_in_place: true\n---\n\n{}",
            index(&[("Historical handoff", "../history/handoff.md")], None)
        ),
    );
    let result = run(r, "validate", &[]);
    assert!(result.status.success(), "{:?}", data(&result));
    assert_eq!(data(&result)["metrics"]["archived_in_place"], 1);
    let inventory = data(&run(r, "inventory", &[]));
    assert_eq!(inventory["archived_in_place"], 1);
    assert!(!inventory["paths"].to_string().contains("handoff.md"));
    for args in [
        vec!["--query", "HISTORICAL-492"],
        vec!["--query", "HISTORICAL-492", "--indexed"],
    ] {
        let result = run(r, "find", &args);
        assert!(result.status.success(), "{:?}", result);
        assert!(!String::from_utf8_lossy(&result.stdout).contains("HISTORICAL-492."));
    }
    let result = run(r, "context", &["--query", "HISTORICAL-492", "--brief"]);
    assert!(!String::from_utf8_lossy(&result.stdout).contains("HISTORICAL-492."));
    let result = run(
        r,
        "context",
        &["--section", "docs/history/handoff.md", "--brief"],
    );
    assert!(!String::from_utf8_lossy(&result.stdout).contains("HISTORICAL-492."));
    assert_eq!(
        fs::read(r.join("docs/history/handoff.md")).unwrap(),
        original
    );
    // An active route and an archival classification cannot coexist.
    put(
        r,
        "docs/README.md",
        index(
            &[
                ("Current", "active.md"),
                ("Old", "history/handoff.md"),
                ("Archive", "_archive/index.md"),
            ],
            Some(2),
        ),
    );
    assert!(has(&data(&run(r, "validate", &[])), "raw archive material"));
    // Invalid catalog fails closed, keeping documents in the active inventory.
    put(
        r,
        "docs/_archive/index.md",
        format!(
            "---\narchive_in_place: true\n---\n\n{}",
            index(
                &[("Old", "../history/handoff.md"), ("Hub", "../README.md")],
                None
            )
        ),
    );
    let report = data(&run(r, "validate", &[]));
    assert!(has(&report, "in-place route must name"));
    assert_eq!(report["metrics"]["archived_in_place"], 0);
    assert!(has(&report, "duplicate id"));
}

#[test]
fn in_place_archive_registry_is_honored_in_narrow_scopes_and_removal() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/area/current.md", "# Current\n\nSCOPE-ALPHA.\n");
    put(r, "docs/area/old.md", "# Old\n\nSCOPE-HISTORICAL-781.\n");
    put(
        r,
        "docs/_archive/index.md",
        format!(
            "---\narchive_in_place: true\n---\n\n{}",
            index(&[("Old", "../area/old.md")], None)
        ),
    );
    let inventory = data(&run(r, "inventory", &["--scope", "docs/area"]));
    assert_eq!(inventory["archived_in_place"], 1);
    assert_eq!(inventory["total"], 1);
    let cache = d.path().join("cache-outside");
    // A separate CLI call must observe changes in the registry.
    let result = run(
        r,
        "find",
        &[
            "--scope",
            "docs/area",
            "--query",
            "SCOPE-HISTORICAL-781",
            "--indexed",
        ],
    );
    assert!(!String::from_utf8_lossy(&result.stdout).contains("SCOPE-HISTORICAL-781."));
    fs::remove_file(r.join("docs/_archive/index.md")).unwrap();
    let result = run(
        r,
        "find",
        &[
            "--scope",
            "docs/area",
            "--query",
            "SCOPE-HISTORICAL-781",
            "--indexed",
        ],
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("SCOPE-HISTORICAL-781."));
    assert!(!cache.exists());
}

#[test]
fn validation_baseline_identifies_new_resolved_and_persisting_errors() {
    let d = TempDir::new().unwrap();
    let root = d.path().join("project");
    put(
        &root,
        "docs/README.md",
        index(&[("Current", "current.md")], Some(1)),
    );
    put(
        &root,
        "docs/current.md",
        "# Current\n\n[Broken](missing.md)\n[Resolved](now.md)\n",
    );
    let before = run(
        &root,
        "validate",
        &["--allow-legacy", "--max-issues", "10000"],
    );
    assert_eq!(before.status.code(), Some(1));
    assert_eq!(data(&before)["error_counts"]["broken_link"], 2);
    let report = d.path().join("baseline.json");
    fs::write(&report, &before.stdout).unwrap();
    put(
        &root,
        "docs/current.md",
        "# Current\n\nNew intro.\n\n[Broken](missing.md)\n[New](another.md)\n",
    );
    let out = run(
        &root,
        "validate",
        &[
            "--allow-legacy",
            "--max-issues",
            "10000",
            "--baseline",
            report.to_str().unwrap(),
        ],
    );
    let after = data(&out);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(after["comparison"]["errors"]["preexisting"], 1);
    assert_eq!(after["comparison"]["errors"]["introduced"], 1);
    assert_eq!(after["comparison"]["errors"]["resolved"], 1);
    assert_eq!(after["error_count"], 2);
    assert!(after["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["baseline_state"] == "introduced"
            && i["message"].as_str().unwrap().contains("another.md")));
    assert_eq!(
        run(
            &root,
            "validate",
            &[
                "--max-issues",
                "10000",
                "--baseline",
                report.to_str().unwrap()
            ]
        )
        .status
        .code(),
        Some(2)
    );
    assert_eq!(
        run(
            &root,
            "validate",
            &[
                "--allow-legacy",
                "--max-issues",
                "1",
                "--baseline",
                report.to_str().unwrap()
            ]
        )
        .status
        .code(),
        Some(2)
    );
}

#[test]
fn ignored_archive_registry_does_not_hide_documents() {
    let d = TempDir::new().unwrap();
    let root = d.path();
    put(root, "docs/current.md", "# Current\n\nVISIBLE-821.\n");
    put(
        root,
        "docs/_archive/index.md",
        format!(
            "---\narchive_in_place: true\n---\n\n{}",
            index(&[("Wrongly hidden", "../current.md")], None)
        ),
    );
    put(root, ".gitignore", "docs/_archive/\n");
    let inv = data(&run(root, "inventory", &[]));
    assert_eq!(inv["archived_in_place"], 0);
    assert!(inv["paths"].to_string().contains("current.md"));
}

fn run_diagnostics(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .arg("diagnostics")
        .args(args)
        .output()
        .unwrap()
}

fn setup_guide(hub: &str) -> String {
    let adoption = include_str!("../plugins/doc-atlas/references/adoption.md");
    let start = "<!-- doc-atlas:agents -->";
    let end = "<!-- /doc-atlas:agents -->";
    let body = adoption
        .split_once(start)
        .unwrap()
        .1
        .split_once(end)
        .unwrap()
        .0;
    format!("{start}{body}{end}\n").replace("(docs/README.md)", &format!("({hub})"))
}

#[test]
fn setup_status_is_read_only_and_requires_each_check() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let hub = index(&[("Auth", "auth.md")], Some(2));
    let guide = setup_guide("docs/README.md");
    let readme = "# Project\n\n[Docs](./docs/README.md)\n";
    let check = || data(&run(root, "setup-status", &[]));

    assert_eq!(check()["status"], "needs_setup");
    put(root, "docs/README.md", &hub);
    put(root, "docs/auth.md", "# Auth");
    put(root, "AGENTS.md", &guide);
    put(root, "README.md", readme);

    let out = run(root, "setup-status", &[]);
    let complete = data(&out);
    assert!(out.status.success());
    assert_eq!(complete["status"], "up_to_date");
    assert_eq!(complete["changes_required"], false);
    assert_eq!(complete["schema"], "valid");
    assert_eq!(complete["agents"], "current");
    assert_eq!(complete["readme"], "integrated");
    assert_eq!(complete["hub_status"], "valid");
    assert!(out.stdout.len() < 500);
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
    assert_eq!(
        fs::read(root.join("docs/README.md")).unwrap(),
        hub.as_bytes()
    );
    assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), guide.as_bytes());
    assert_eq!(fs::read(root.join("README.md")).unwrap(), readme.as_bytes());
    assert_eq!(fs::read(root.join("docs/auth.md")).unwrap(), b"# Auth");

    put(root, "README.md", "![Not navigation](docs/README.md)");
    assert_eq!(check()["readme"], "missing_link");
    assert_eq!(check()["status"], "needs_setup");
    put(
        root,
        "README.md",
        "[Invalid anchor](docs/README.md#missing)",
    );
    assert_eq!(check()["readme"], "missing_link");
    put(root, "README.md", readme);

    put(
        root,
        "AGENTS.md",
        guide.replace("guide-version: 6", "guide-version: 5"),
    );
    assert_eq!(check()["agents"], "outdated");
    assert_eq!(check()["status"], "needs_setup");
    put(root, "AGENTS.md", format!("~~~markdown\n{guide}~~~\n"));
    assert_eq!(check()["agents"], "missing_guide");
    put(root, "AGENTS.md", format!("{guide}{guide}"));
    assert_eq!(check()["status"], "blocked");
    put(
        root,
        "AGENTS.md",
        guide.replace("guide-version: 6", "guide-version: 99"),
    );
    assert_eq!(check()["status"], "blocked");
    put(root, "AGENTS.md", guide.replace("`symbols`", "`other`"));
    assert_eq!(check()["agents"], "incomplete_guide");
    let bare_guide = "<!-- doc-atlas:agents -->\n<!-- doc-atlas:guide-version: 6 -->\n\n`project_context`, `queries`, `symbols`, `changed`, `audit_index`, `docatlas context --brief` and [docs](docs/README.md).\n\n<!-- /doc-atlas:agents -->";
    put(root, "AGENTS.md", bare_guide);
    assert_eq!(check()["agents"], "incomplete_guide");

    let english_guide = "<!-- doc-atlas:agents -->\n<!-- doc-atlas:guide-version: 6 -->\n## DocAtlas\n\n- **Required:** call `project_context` first for unknown topics or code, multiple files, code and docs, impact or audit.\n- Batch documentation topics in `queries` and code identifiers in `symbols` in the same call. Use `changed` for impact and `audit_index` for audits.\n- **Required fallback:** if MCP fails, use `docatlas context --brief`, then the [hub](docs/README.md).\n- **Exceptions:** general questions, simple known paths and sufficient context.\n<!-- /doc-atlas:agents -->";
    put(root, "AGENTS.md", english_guide.replace(" first", " later"));
    assert_eq!(check()["agents"], "incomplete_guide");
    put(
        root,
        "AGENTS.md",
        english_guide.replace("call `project_context`", "never call `project_context`"),
    );
    assert_eq!(check()["agents"], "incomplete_guide");
    put(
        root,
        "AGENTS.md",
        english_guide.replace(", code and docs, impact or audit", ""),
    );
    assert_eq!(check()["agents"], "incomplete_guide");
    put(
        root,
        "AGENTS.md",
        english_guide.replace("in the same call", "in different calls"),
    );
    assert_eq!(check()["agents"], "incomplete_guide");
    let portuguese_guide = "<!-- doc-atlas:agents -->\n<!-- doc-atlas:guide-version: 6 -->\n## DocAtlas\n\n- **Obrigatório:** chame `project_context` primeiro para assuntos ou código desconhecidos, vários arquivos, código e documentação, impacto ou auditoria.\n- Na mesma chamada, agrupe fatos documentais em `queries` e identificadores de código em `symbols`. Use `changed` para impacto e `audit_index` para auditoria.\n- **Fallback obrigatório:** se o MCP falhar, use `docatlas context --brief` e o [índice](docs/README.md).\n- **Exceções:** perguntas gerais, caminhos conhecidos simples e contexto suficiente.\n<!-- /doc-atlas:agents -->";
    put(root, "AGENTS.md", portuguese_guide);
    assert_eq!(check()["status"], "up_to_date");
    for (original, altered) in [
        (
            english_guide,
            english_guide.replace("- Batch", "- Never batch"),
        ),
        (
            english_guide,
            english_guide.replace("use `docatlas context", "never use `docatlas context"),
        ),
        (
            guide.as_str(),
            guide.replace(
                "batch documentation facts",
                "never batch documentation facts",
            ),
        ),
        (
            guide.as_str(),
            guide.replace("use `docatlas context", "do not use `docatlas context"),
        ),
        (
            portuguese_guide,
            portuguese_guide.replace("agrupe fatos documentais", "não agrupe fatos documentais"),
        ),
        (
            portuguese_guide,
            portuguese_guide.replace("use `docatlas context", "não use `docatlas context"),
        ),
    ] {
        assert_ne!(
            altered, original,
            "negative guide mutation must change its fixture"
        );
        put(root, "AGENTS.md", altered);
        assert_eq!(check()["agents"], "incomplete_guide");
    }
    put(root, "AGENTS.md", english_guide);
    assert_eq!(check()["status"], "up_to_date");

    let legacy = "## Documentação\n\n- Use [docs](docs/README.md) como índice documental único.\n- Escolha o assunto no índice.\n- Consulte relacionados e acervos somente quando necessários.\n- Atualize esta seção somente quando mudar a política documental.\n\n";
    put(root, "AGENTS.md", format!("{legacy}{guide}"));
    assert_eq!(check()["agents"], "duplicate_legacy_guide");
    put(
        root,
        "AGENTS.md",
        format!("~~~markdown\n{legacy}~~~\n\n{guide}"),
    );
    assert_eq!(check()["status"], "up_to_date");
    put(root, "AGENTS.md", &guide);

    put(
        root,
        "docs/README.md",
        index(&[("Auth", "auth.md")], Some(99)),
    );
    assert_eq!(check()["status"], "blocked");
    assert_eq!(check()["schema"], "future");
    put(root, "docs/README.md", &hub);
    put(root, "docs/auth.md", "# Auth\n\n[Broken](missing.md)");
    let invalid = check();
    assert_eq!(invalid["status"], "needs_setup");
    assert_eq!(invalid["hub_status"], "invalid");
    assert_eq!(invalid["error_counts"]["broken_link"], 1);
}

#[test]
fn setup_status_resolves_the_managed_hub_and_accepts_explicit_scopes() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    put(root, "AGENTS.md", setup_guide("handbook/start.md"));
    put(root, "README.md", "[Handbook](handbook/start.md)");
    put(
        root,
        "handbook/start.md",
        index(&[("API", "../api/docs/auth.md")], Some(2)),
    );
    put(root, "api/docs/auth.md", "# Auth");

    let implicit = data(&run(root, "setup-status", &[]));
    assert_eq!(implicit["hub"], "handbook/start.md");
    assert_eq!(implicit["status"], "needs_setup");
    let scoped = data(&run(
        root,
        "setup-status",
        &["--scope", "handbook", "--scope", "api/docs"],
    ));
    assert_eq!(scoped["status"], "up_to_date");

    put(root, "handbook/start.md", index(&[], Some(2)));
    fs::create_dir(root.join("empty")).unwrap();
    let wrong_scope = data(&run(root, "setup-status", &["--scope", "empty"]));
    assert_eq!(wrong_scope["hub_status"], "outside_scope");
    assert_eq!(wrong_scope["status"], "needs_setup");

    put(root, ".gitignore", "handbook/start.md\n");
    assert_eq!(
        data(&run(root, "setup-status", &[]))["hub_status"],
        "ignored_or_unsafe"
    );
}

#[test]
fn setup_status_supports_the_readme_as_the_hub() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    put(root, "AGENTS.md", setup_guide("README.md"));
    put(
        root,
        "README.md",
        index(&[("Contract", "contract.md")], Some(2)),
    );
    put(root, "contract.md", "# Contract");
    let complete = data(&run(root, "setup-status", &[]));
    assert_eq!(complete["status"], "up_to_date", "{complete}");

    let guide = setup_guide("README.md");
    put(root, "AGENTS.md", format!("{guide}\n[Broken](missing.md)"));
    let report = data(&run(root, "setup-status", &[]));
    assert_eq!(report["error_counts"]["broken_link"], 1);
}

#[test]
fn setup_diagnostics_are_bounded_and_keep_global_counts() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    put(r, "docs/README.md", index(&[], Some(2)));
    for i in 0..200 {
        put(
            r,
            &format!("docs/note-{i}.md"),
            "# Note\n\n[Missing](missing.md)\n",
        );
    }
    let full = run(r, "validate", &["--max-issues", "10000"]);
    assert_eq!(full.status.code(), Some(1));
    let report_path = r.join("report.json");
    fs::write(&report_path, &full.stdout).unwrap();
    let out = run_diagnostics(&["--report", report_path.to_str().unwrap()]);
    let j = data(&out);
    assert_eq!(j["error_count"], 400);
    assert_eq!(j["error_counts"]["unindexed_document"], 200);
    assert_eq!(j["issues"].as_array().unwrap().len(), 0);
    assert!(out.stdout.len() < 2000);
    let out = run_diagnostics(&[
        "--report",
        report_path.to_str().unwrap(),
        "--code",
        "broken_link",
        "--offset",
        "20",
        "--limit",
        "3",
    ]);
    let j = data(&out);
    assert_eq!(j["matched_available"], 200);
    assert_eq!(j["next_offset"], 23);
    assert_eq!(j["issues"].as_array().unwrap().len(), 3);
    assert_eq!(j["error_count"], 400);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn catalog_inspection_preserves_exact_rows_and_ignores_code_fences() {
    let d = TempDir::new().unwrap();
    let r = d.path();
    let body="---\ndocumentation_schema: 1\n---\n\n# Records\n\n| ID | Topic | Destination |\n| --- | --- | --- |\n| A | A \\| B | [Guide](guide.md#part) |\n| B | Other | [Data](data.yml) |\n\n~~~markdown\n| Fake | Fake |\n| --- | --- |\n| 1 | 2 |\n~~~\n\n## More\n\n| Subject | Link |\n| --- | --- |\n| Last | [Other](other.md) |\n";
    put(r, "docs/README.md", body);
    let v = data(&run(r, "catalog-inspect", &["--file", "docs/README.md"]));
    assert_eq!(v["table_count"], 2);
    assert_eq!(v["total_rows"], 3);
    assert_eq!(v["rows_shown"], 0);
    let v = data(&run(
        r,
        "catalog-inspect",
        &[
            "--file",
            "docs/README.md",
            "--table",
            "1",
            "--rows",
            "--limit",
            "1",
        ],
    ));
    assert_eq!(v["tables"][0]["rows"][0]["line"], 9);
    assert_eq!(
        v["tables"][0]["rows"][0]["raw"],
        "| A | A \\| B | [Guide](guide.md#part) |"
    );
    assert_eq!(
        v["tables"][0]["rows"][0]["raw_cells"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        v["tables"][0]["rows"][0]["links"][0]["local_path"],
        "docs/guide.md"
    );
    assert_eq!(v["rows_omitted"], 1);
    assert_eq!(fs::read_to_string(r.join("docs/README.md")).unwrap(), body);
}

#[test]
fn review_routing_aliases_and_nested_audit() {
    let d = TempDir::new().unwrap();
    let root = d.path();
    put(
        root,
        "src/Service.cs",
        "public class Service { public bool IsValid() => true; }",
    );
    put(
        root,
        "docs/module/README.md",
        index(&[("Contract", "contract.md")], Some(2)),
    );
    put(
        root,
        "docs/module/contract.md",
        "---\naliases: [autenticação, authentication]\n---\n# Contract\n\nSession validity.\n",
    );
    put(root, "docs/unrelated.md", "# Outside the requested hub");
    for q in [
        "Onde está implementado IsValid?",
        "Where is IsValid implemented?",
        "Onde foi implementada Service.IsValid?",
    ] {
        let text = data(&run(root, "context", &["--request", q]));
        assert!(
            text["text"].as_str().unwrap().contains("src/Service.cs:1"),
            "{q}: {text}"
        );
    }
    for mode in [
        vec!["--query", "autenticação"],
        vec!["--indexed", "--query", "authentication"],
    ] {
        let result = data(&run(root, "find", &mode));
        assert_eq!(
            result["groups"][0]["match_status"], "exact_alias",
            "{result}"
        );
        assert!(result["groups"][0]["hits"][0]["match_note"]
            .as_str()
            .unwrap()
            .contains("excerpt"));
    }
    let report = data(&run(
        root,
        "context",
        &["--audit-index", "docs/module/README.md"],
    ));
    assert!(
        report["text"].as_str().unwrap().contains("0 errors,")
            && report["text"].as_str().unwrap().contains("2 documents"),
        "{report}"
    );
    let all = data(&run(
        root,
        "context",
        &["--audit-index", "docs/module/README.md", "--scope", "docs"],
    ));
    assert!(
        all["text"].as_str().unwrap().contains("docs/unrelated.md"),
        "{all}"
    );
}

#[test]
fn review_unicode_pagination_resumes_within_last_line() {
    let d = TempDir::new().unwrap();
    let line = "a🐱íλ".repeat(50);
    put(d.path(), "docs/sample.md", format!("First\n{line}"));
    let mut column = 1;
    let mut assembled = String::new();
    loop {
        let page = data(&run(
            d.path(),
            "section",
            &[
                "--file",
                "docs/sample.md",
                "--start-line",
                "2",
                "--start-column",
                &column.to_string(),
                "--max-chars",
                "17",
            ],
        ));
        assembled.push_str(page["text"].as_str().unwrap());
        if page["truncated"] == false {
            assert!(page.get("next_line").is_none());
            break;
        }
        assert_eq!(page["next_line"], 2);
        let next = page["next_column"].as_u64().unwrap();
        assert!(next > column && next <= 200);
        column = next;
    }
    assert_eq!(assembled, line);
    for bad in ["0", "202"] {
        assert_eq!(
            run(
                d.path(),
                "section",
                &[
                    "--file",
                    "docs/sample.md",
                    "--start-line",
                    "2",
                    "--start-column",
                    bad
                ]
            )
            .status
            .code(),
            Some(2)
        );
    }
}

#[test]
fn mixed_contract_questions_preserve_both_clauses() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/doc-atlas/metadata-project");
    for question in [
        "Qual o contrato da sessão e onde está implementado IsValid?",
        "Em quais arquivos está implementado IsValid e qual é o contrato da sessão?",
        "What is the session contract and where is IsValid implemented?",
    ] {
        let out = data(&run(&root, "context", &["--request", question]));
        let text = out["text"].as_str().unwrap();
        assert!(
            text.contains("docs/session.md:14") && text.contains("src/Services/AuthService.cs:4"),
            "{question}: {text}"
        );
    }
}

#[test]
fn context_resumes_single_section_without_skipping_content() {
    let d = TempDir::new().unwrap();
    put(
        d.path(),
        "docs/data.md",
        format!("# Topic\n{}TAIL\nbody", "🎈".repeat(200)),
    );
    let out = data(&run(
        d.path(),
        "context",
        &[
            "--section",
            "docs/data.md#topic",
            "--start-line",
            "2",
            "--start-column",
            "201",
        ],
    ));
    let text = out["text"].as_str().unwrap();
    assert!(
        text.contains("TAIL\nbody") && !text.contains('🎈'),
        "{text}"
    );
    let invalid = run(
        d.path(),
        "context",
        &[
            "--section",
            "docs/data.md",
            "--section",
            "docs/data.md",
            "--start-line",
            "2",
        ],
    );
    assert_eq!(invalid.status.code(), Some(2));
}
