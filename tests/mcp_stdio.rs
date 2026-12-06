use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

struct Session {
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<Value>,
}
impl Session {
    fn start(root: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .arg("mcp")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let value = serde_json::from_str(&line).expect("stdout must be MCP JSON only");
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            input,
            output,
        }
    }
    fn send(&mut self, value: Value) {
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
    }
    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let result = self
            .output
            .recv_timeout(Duration::from_secs(15))
            .expect("MCP response timed out");
        assert_eq!(result["id"], id, "{result}");
        result
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_handshake_batch_audit_and_scope() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let docs = root.join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::write(
        docs.join("a.md"),
        "# Alpha\n\n## Contract\n\nalpha-code: AT-001.\n",
    )
    .unwrap();
    fs::write(
        docs.join("b.md"),
        "# Beta\n\n## Contract\n\nbeta-code: AT-002.\n",
    )
    .unwrap();
    fs::write(docs.join("README.md"), "---\ndocumentation_schema: 2\n---\n\n# Docs\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n| Alpha | alpha | [a](a.md#contract) |\n| Missing | missing | [missing](missing.md) |\n<!-- /doc-atlas:index -->\n").unwrap();
    fs::write(root.join("secret.md"), "OUTSIDE-SCOPE").unwrap();
    fs::write(temp.path().join("outside.md"), "OUTSIDE-ROOT").unwrap();
    let mut session = Session::start(&root);
    let init = session.request(1, "initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION"),
        "{init}"
    );
    session.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let tools = session.request(2, "tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 7);
    let result = session.request(3, "tools/call", json!({"name":"retrieve_docs","arguments":{"queries":["alpha-code","beta-code"],"max_chars":1500}}));
    let evidence = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        evidence.contains("AT-001") && evidence.contains("AT-002"),
        "{result}"
    );
    assert!(evidence.chars().count() <= 1500);
    assert!(!evidence.contains("OUTSIDE"));
    let result = session.request(4, "tools/call", json!({"name":"read_sections","arguments":{"sections":[{"file":"docs/a.md","heading":"Contract"},{"file":"docs/b.md","anchor":"contract"}]}}));
    let evidence = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(evidence.contains("AT-001") && evidence.contains("AT-002"));
    let result = session.request(5, "tools/call", json!({"name":"audit_docs","arguments":{}}));
    let report = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        report.contains("missing.md") && report.contains("docs/b.md"),
        "{result}"
    );
    assert_eq!(result["result"]["isError"], false);
    for (id, file) in [(6, "../outside.md"), (7, "secret.md"), (8, "/etc/passwd")] {
        let result = session.request(
            id,
            "tools/call",
            json!({"name":"read_sections","arguments":{"sections":[{"file":file}]}}),
        );
        assert!(
            result.get("error").is_some() || result["result"]["isError"] == true,
            "{result}"
        );
        assert!(!result.to_string().contains("OUTSIDE"));
    }
    assert_eq!(
        fs::read_to_string(root.join("secret.md")).unwrap(),
        "OUTSIDE-SCOPE"
    );
}

#[cfg(unix)]
#[test]
fn mcp_rejects_symlink_outside_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir_all(root.join("docs")).unwrap();
    let outside = temp.path().join("outside.md");
    fs::write(&outside, "EXTERNAL-EVIDENCE").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("docs/link.md")).unwrap();
    let mut s = Session::start(&root);
    s.request(1, "initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let result = s.request(
        2,
        "tools/call",
        json!({"name":"read_sections","arguments":{"sections":[{"file":"docs/link.md"}]}}),
    );
    assert!(
        result.get("error").is_some() || result["result"]["isError"] == true,
        "{result}"
    );
    assert!(!result.to_string().contains("EXTERNAL-EVIDENCE"));
}

#[test]
fn mcp_metadata_lookup_and_stale_reference_warning() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let docs = root.join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/auth.cs"), "UNREAD_SOURCE_CODE").unwrap();
    let session = "---\nid: session\naliases: [sessão do usuário]\ncode_refs: [src/auth.cs]\ndoc_type: reference\n---\n\n# Session\n\nSession evidence is FACT-731.\n";
    fs::write(docs.join("session.md"), session).unwrap();
    fs::write(docs.join("README.md"), "---\ndocumentation_schema: 2\n---\n\n# Docs\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n| Contract | Rules | [session](session.md) |\n<!-- /doc-atlas:index -->\n").unwrap();
    let mut s = Session::start(&root);
    s.request(1, "initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let result = s.request(2, "tools/call", json!({"name":"retrieve_docs","arguments":{"queries":["sessao do usuario","src/auth.cs"],"max_chars":2000}}));
    let evidence = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        evidence.contains("FACT-731")
            && evidence.contains("aliases:")
            && evidence.contains("code_refs:"),
        "{result}"
    );
    assert!(!evidence.contains("UNREAD_SOURCE_CODE"));
    assert_eq!(
        evidence.matches("FACT-731").count(),
        1,
        "deduplicate evidence"
    );
    fs::remove_file(root.join("src/auth.cs")).unwrap();
    let result = s.request(3, "tools/call", json!({"name":"audit_docs","arguments":{}}));
    let report = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        report.contains("0 errors, 1 warnings") && report.contains("src/auth.cs"),
        "{result}"
    );
    assert_eq!(result["result"]["isError"], false);
    assert_eq!(
        fs::read_to_string(docs.join("session.md")).unwrap(),
        session
    );
}

#[test]
fn mcp_code_symbols_and_impact_docs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/Auth.cs"),
        "using System; public class AuthService { public bool Validate() { return true; } }",
    )
    .unwrap();
    fs::write(
        root.join("docs/contract.md"),
        "---\nid: contract\ncode_refs: [src/Auth.cs]\n---\n# Contract\n\nAuthentication rules.\n",
    )
    .unwrap();
    fs::write(
        root.join("docs/guide.md"),
        "---\ndepends_on: [contract]\n---\n# Guide\n\nUse the contract.\n",
    )
    .unwrap();
    let mut s = Session::start(&root);
    s.request(1,"initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let r = s.request(
        2,
        "tools/call",
        json!({"name":"code_symbols","arguments":{"files":["src/Auth.cs"],"max_chars":2000}}),
    );
    let result = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        result.contains("AuthService.Validate") && result.contains("src/Auth.cs"),
        "{r}"
    );
    assert_eq!(r["result"]["isError"], false);
    let r = s.request(
        3,
        "tools/call",
        json!({"name":"impact_docs","arguments":{"changed":["src/Auth.cs"],"max_chars":2000}}),
    );
    let result = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        result.contains("docs/contract.md")
            && result.contains("declared_code_ref")
            && result.contains("docs/guide.md")
            && result.contains("dependent_document"),
        "{r}"
    );
    let r = s.request(
        4,
        "tools/call",
        json!({"name":"code_symbols","arguments":{"files":["../outside.cs"]}}),
    );
    assert!(
        r.get("error").is_some() || r["result"]["isError"] == true,
        "{r}"
    );
}

#[test]
fn project_context_locates_unknown_source_and_documentation_together() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("docs/policy.md"),
        "# Session policy\n\nSession TTL is 30 minutes.\n",
    )
    .unwrap();
    fs::write(root.join("src/implementation.py"),"class SessionPolicy:\n    def valid(self, token):\n        return bool(token)\n\nDEFAULT_TTL = 30\n").unwrap();
    fs::write(root.join(".ignore"), "src/ignored.py\n").unwrap();
    fs::write(
        root.join("src/ignored.py"),
        "class SessionPolicy:\n    pass\n",
    )
    .unwrap();
    let mut s = Session::start(&root);
    s.request(1,"initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let result=s.request(2,"tools/call",json!({"name":"project_context","arguments":{"queries":["session TTL"],"symbols":["SessionPolicy.valid","DEFAULT_TTL"],"max_chars":4000}}));
    let body = result["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(result["result"]["isError"], false, "{result}");
    for expected in [
        "docs/policy.md",
        "30 minutes",
        "src/implementation.py",
        "SessionPolicy.valid",
        "DEFAULT_TTL = 30",
    ] {
        assert!(body.contains(expected), "{expected}: {body}");
    }
    assert!(!body.contains("src/ignored.py"));
    assert!(body.chars().count() <= 4000);
    let result = s.request(
        3,
        "tools/call",
        json!({"name":"project_context","arguments":{"symbols":["../other.py"]}}),
    );
    assert!(
        result.get("error").is_some() || result["result"]["isError"] == true,
        "{result}"
    );
}

#[test]
fn context_handles_audit_and_impact_without_internal_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/Service.cs"), "public class Service {}").unwrap();
    fs::write(root.join("docs/contract.md"),"---\nid: service-contract\ncode_refs: [src/Service.cs]\n---\n# Contract\n\nService contract.\n").unwrap();
    fs::write(
        root.join("docs/tutorial.md"),
        "---\ndepends_on: [service-contract]\n---\n# Tutorial\n\nUse the contract.\n",
    )
    .unwrap();
    fs::write(root.join("docs/orphan.md"), "# Orphan\n").unwrap();
    fs::write(root.join("docs/README.md"),"---\ndocumentation_schema: 2\n---\n\n# Docs\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n| Contract | Rules | [contract](contract.md) |\n| Tutorial | Learn | [tutorial](tutorial.md) |\n| Missing | Old | [missing](missing.md) |\n<!-- /doc-atlas:index -->\n").unwrap();
    let mut s = Session::start(&root);
    s.request(1,"initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}));
    s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let r=s.request(2,"tools/call",json!({"name":"project_context","arguments":{"changed":["src/Service.cs"],"audit_index":"docs/README.md","max_chars":100000}}));
    let body = r["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(r["result"]["isError"], false, "{r}");
    for value in [
        "DOCUMENTATION IMPACT",
        "docs/contract.md",
        "code_refs",
        "docs/tutorial.md",
        "depends_on",
        "service-contract",
        "DOCUMENTATION AUDIT",
        "docs/orphan.md",
        "missing.md",
        "adjusted to 12000",
    ] {
        assert!(body.contains(value), "{value} missing: {body}");
    }
    assert!(body.chars().count() <= 12000);
    let r = s.request(
        3,
        "tools/call",
        json!({"name":"audit_docs","arguments":{"max_issues":200}}),
    );
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("max_issues adjusted to 100"));
}
