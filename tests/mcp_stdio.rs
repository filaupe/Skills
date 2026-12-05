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
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 3);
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
