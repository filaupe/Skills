use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use tempfile::TempDir;

struct Session {
    child: Child,
    input: ChildStdin,
    output: Receiver<Value>,
    next_id: u64,
}

impl Session {
    fn start(config: &Path, root: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_docatlas"))
            .env("DOCATLAS_METRICS", "0")
            .env("LOCALAPPDATA", config)
            .env("XDG_CONFIG_HOME", config)
            .current_dir(root)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let response = serde_json::from_str(&line).expect("stdout must be MCP JSON only");
                if send.send(response).is_err() {
                    break;
                }
            }
        });
        let mut session = Self {
            child,
            input,
            output,
            next_id: 1,
        };
        let init = session.request("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"policy-test","version":"1"}}));
        assert!(init.get("error").is_none(), "{init}");
        writeln!(
            session.input,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        session
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        self.input.flush().unwrap();
        let response = self
            .output
            .recv_timeout(Duration::from_secs(15))
            .expect("MCP response timed out");
        assert_eq!(response["id"], id, "{response}");
        response
    }

    fn call(&mut self, tool: &str, args: Value) -> (bool, String) {
        let response = self.request("tools/call", json!({"name":tool,"arguments":args}));
        if let Some(error) = response.get("error") {
            return (true, error.to_string());
        }
        (
            response["result"]["isError"] == true,
            response["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .into(),
        )
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn fixture(root: &Path) {
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(root.join("docs/README.md"), "---\ndocumentation_schema: 2\n---\n\n# Index\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n<!-- /doc-atlas:index -->\n\n[Report](../.reports/run.md#generated)\n").unwrap();
}

fn digest(root: &Path) -> String {
    let canonical = root.canonicalize().unwrap();
    format!(
        "{:x}",
        Sha256::digest(canonical.to_str().unwrap().as_bytes())
    )
}

fn policy(config: &Path, root: &Path) -> PathBuf {
    let dir = config.join("DocAtlas/mcp-link-roots");
    fs::create_dir_all(&dir).unwrap();
    make_private(&dir, 0o700);
    dir.join(format!("{}.json", digest(root)))
}

fn write_policy(path: &Path, content: impl AsRef<[u8]>) {
    fs::write(path, content).unwrap();
    make_private(path, 0o600);
}

fn make_private(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(windows)]
    {
        let _ = mode;
        set_windows_dacl(path, "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (path, mode);
}

#[cfg(windows)]
fn set_windows_dacl(path: &Path, sddl: &str) {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr::null_mut};
    type Ptr = *mut c_void;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl: *const u16,
            revision: u32,
            descriptor: *mut Ptr,
            size: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorDacl(
            descriptor: Ptr,
            present: *mut i32,
            acl: *mut Ptr,
            defaulted: *mut i32,
        ) -> i32;
        fn SetNamedSecurityInfoW(
            name: *const u16,
            kind: u32,
            flags: u32,
            owner: Ptr,
            group: Ptr,
            dacl: Ptr,
            sacl: Ptr,
        ) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: Ptr) -> Ptr;
    }

    let sddl: Vec<_> = sddl.encode_utf16().chain([0]).collect();
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // All input strings are terminated. The ACL remains valid until the SDK
    // frees the descriptor returned by the conversion.
    unsafe {
        let mut descriptor = null_mut();
        assert_ne!(
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor,
                null_mut()
            ),
            0
        );
        let (mut present, mut defaulted, mut acl) = (0, 0, null_mut());
        assert_ne!(
            GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted),
            0
        );
        assert_ne!(present, 0);
        let result = SetNamedSecurityInfoW(
            name.as_ptr(),
            1,
            0x8000_0004,
            null_mut(),
            null_mut(),
            acl,
            null_mut(),
        );
        LocalFree(descriptor);
        assert_eq!(result, 0, "failed to set synthetic DACL");
    }
}

#[cfg(windows)]
#[test]
fn windows_rejects_hardlinked_policy() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let config = base.join("profile");
    let generated = base.join("generated");
    fixture(&root);
    fs::create_dir_all(&generated).unwrap();
    fs::write(generated.join("run.md"), "# Generated").unwrap();
    let grant = policy(&config, &root);
    let consent = json!({"schema":1,"root_sha256":digest(&root),"link_roots":[format!(".reports={}", generated.display())]});
    write_policy(&grant, consent.to_string());
    fs::hard_link(&grant, root.join("linked-policy.json")).unwrap();

    let (err, denied) = Session::start(&config, &root).call("audit_docs", json!({}));
    assert!(err && denied.contains("private Windows"), "{denied}");
}

#[cfg(windows)]
#[test]
fn windows_rejects_policy_with_permissions_for_other_accounts() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let config = base.join("profile");
    let generated = base.join("generated-files");
    fixture(&root);
    fs::create_dir_all(&generated).unwrap();
    fs::write(generated.join("run.md"), "# Generated").unwrap();
    let grant = policy(&config, &root);
    let consent = json!({"schema":1,"root_sha256":digest(&root),"link_roots":[format!(".reports={}", generated.display())]});
    write_policy(&grant, consent.to_string());
    let mut session = Session::start(&config, &root);
    let (err, allowed) = session.call("audit_docs", json!({}));
    assert!(!err && allowed.contains("0 errors"), "{allowed}");

    set_windows_dacl(&grant, "D:P(A;;FA;;;WD)");
    let (err, denied) = session.call("audit_docs", json!({}));
    assert!(err && denied.contains("private Windows"), "{denied}");

    make_private(&grant, 0o600);
    set_windows_dacl(grant.parent().unwrap(), "D:P(A;;FA;;;WD)");
    let (err, denied) = session.call("audit_docs", json!({}));
    assert!(err && denied.contains("private Windows"), "{denied}");
}

#[test]
fn private_policy_is_project_bound_and_reloaded_only_for_validation() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let other = base.join("unrelated");
    let config = base.join("profile");
    let generated = base.join("local-generated-only");
    fixture(&root);
    fixture(&other);
    fs::create_dir_all(&generated).unwrap();
    fs::write(generated.join("run.md"), "# Generated\n\nPRIVATE-CONTENT").unwrap();
    let mut session = Session::start(&config, &root);
    let (err, initial) = session.call("audit_docs", json!({}));
    assert!(!err && initial.contains("1 errors"), "{initial}");

    let grant = policy(&config, &root);
    let mapped = format!(".reports={}", generated.display());
    let consent = json!({"schema":1,"root_sha256":digest(&root),"link_roots":[mapped]});
    write_policy(&grant, consent.to_string());

    for (tool, args, evidence) in [
        ("audit_docs", json!({}), "0 errors"),
        (
            "project_context",
            json!({"audit_index":"docs/README.md"}),
            "0 errors",
        ),
        ("setup-status", json!({}), "\"hub_status\":\"valid\""),
    ] {
        let (err, result) = session.call(tool, args);
        assert!(!err && result.contains(evidence), "{tool}: {result}");
        assert!(
            !result.contains("local-generated-only") && !result.contains("PRIVATE-CONTENT"),
            "{result}"
        );
        let (err, _) = session.call(tool, json!({"link_roots":[".reports"]}));
        assert!(err, "{tool} accepted a model-selected link root");
    }
    let (err, result) = session.call(
        "read_sections",
        json!({"sections":[{"file":".reports/run.md"}]}),
    );
    assert!(err && !result.contains("PRIVATE-CONTENT"), "{result}");

    let strict = Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .env("LOCALAPPDATA", &config)
        .env("XDG_CONFIG_HOME", &config)
        .current_dir(&root)
        .args(["context", "--audit-index", "docs/README.md"])
        .output()
        .unwrap();
    assert!(
        strict.status.success(),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
    assert!(String::from_utf8_lossy(&strict.stdout).contains("1 errors"));

    let mut unrelated = Session::start(&config, &other);
    let (err, strict) = unrelated.call("audit_docs", json!({}));
    assert!(!err && strict.contains("1 errors"), "{strict}");
    write_policy(&policy(&config, &other), consent.to_string());
    let (err, denied) = unrelated.call("audit_docs", json!({}));
    assert!(
        err && denied.contains("binding") && !denied.contains("local-generated-only"),
        "{denied}"
    );

    fs::remove_file(grant).unwrap();
    let (err, strict) = session.call("audit_docs", json!({}));
    assert!(!err && strict.contains("1 errors"), "{strict}");
}

#[test]
fn malformed_policy_fails_explicitly_without_exposing_the_config() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let config = base.join("private-config");
    fixture(&root);
    fs::create_dir(root.join(".git")).unwrap();
    let grant = policy(&config, &root);
    let binding = digest(&root);
    let mut session = Session::start(&config, &root);
    for policy in [
        "invalid JSON".to_owned(),
        json!({"schema":1,"root_sha256":binding,"link_roots":[".git"]}).to_string(),
        json!({"schema":1,"root_sha256":binding,"link_roots":vec![".reports"; 65]}).to_string(),
        "z".repeat(128 * 1024),
    ] {
        write_policy(&grant, policy);
        let (err, denied) = session.call("setup-status", json!({}));
        assert!(
            err && denied.contains("link policy") && !denied.contains("private-config"),
            "{denied}"
        );
    }
}

#[cfg(unix)]
fn directory_link(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn directory_link(link: &Path, target: &Path) {
    let result = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link.to_string_lossy().replace('/', "\\"))
        .arg(target.to_string_lossy().replace('/', "\\"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(any(unix, windows))]
#[test]
fn policy_rejects_checkout_location_and_reparse_points() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let shared = base.join("shared");
    fixture(&root);
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("run.md"), "# Generated").unwrap();
    let consent = json!({"schema":1,"root_sha256":digest(&root),"link_roots":[format!(".reports={}", shared.display())]});
    let inside = root.join("config");
    write_policy(&policy(&inside, &root), consent.to_string());
    let (err, denied) = Session::start(&inside, &root).call("audit_docs", json!({}));
    assert!(err && denied.contains("outside the checkout"), "{denied}");

    let real = temp.path().join("real-config");
    write_policy(&policy(&real, &root), consent.to_string());
    let alias = temp.path().join("config-link");
    directory_link(&alias, &real);
    let (err, denied) =
        Session::start(&base.join("config-link"), &root).call("audit_docs", json!({}));
    assert!(err && denied.contains("reparse points"), "{denied}");

    #[cfg(unix)]
    {
        let config = base.join("symlink-file-config");
        let real_file = policy(&real, &root);
        let linked_file = policy(&config, &root);
        std::os::unix::fs::symlink(&real_file, linked_file).unwrap();
        let (err, denied) = Session::start(&config, &root).call("audit_docs", json!({}));
        assert!(err && denied.contains("symlinks"), "{denied}");
        make_private(&real_file, 0o644);
        let (err, denied) =
            Session::start(&base.join("real-config"), &root).call("audit_docs", json!({}));
        assert!(err && denied.contains("private plain file"), "{denied}");
    }
}

fn operator(config: &Path, root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_docatlas"))
        .env("DOCATLAS_METRICS", "0")
        .env("LOCALAPPDATA", config)
        .env("XDG_CONFIG_HOME", config)
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: std::process::Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn operator_cli_manages_private_policy_and_mcp_reloads_it() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let other = base.join("other");
    let config = base.join("new-profile");
    fixture(&root);
    fixture(&other);
    fs::create_dir_all(root.join(".reports")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(
        root.join(".reports/run.md"),
        "# Generated\n\nPRIVATE-CONTENT",
    )
    .unwrap();
    let mut session = Session::start(&config, &root);
    let (err, body) = session.call("setup-status", json!({}));
    assert!(!err, "{body}");
    let initial: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(initial["restricted_link_count"], 1);
    assert_eq!(initial["link_policy"], "absent");
    assert_eq!(
        successful(operator(&config, &root, &["link-policy", "status"]))["status"],
        "absent"
    );
    assert!(!config.exists());
    let missing_confirmation = operator(
        &config,
        &root,
        &["link-policy", "grant", "--link-root", ".reports"],
    );
    assert!(!missing_confirmation.status.success());
    let forbidden = operator(
        &config,
        &root,
        &["link-policy", "grant", "--link-root", ".git", "--yes"],
    );
    assert!(!forbidden.status.success());
    assert!(!config.exists());

    let grant = ["link-policy", "grant", "--link-root", ".reports", "--yes"];
    let granted = successful(operator(&config, &root, &grant));
    assert_eq!(granted["status"], "active");
    assert_eq!(granted["changed"], true);
    assert_eq!(
        successful(operator(&config, &root, &grant))["changed"],
        false
    );
    let cli = successful(operator(
        &config,
        &root,
        &["setup-status", "--use-link-policy"],
    ));
    let (err, body) = session.call("setup-status", json!({}));
    assert!(!err, "{body}");
    let mcp: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(mcp, cli);
    assert_eq!(mcp["hub_status"], "valid");
    assert_eq!(mcp["link_policy"], "active");
    assert_eq!(mcp["restricted_link_count"], 0);
    assert_eq!(
        successful(operator(&config, &root, &["validate", "--use-link-policy"]))["error_count"],
        0
    );
    let strict = operator(&config, &root, &["validate"]);
    assert_eq!(strict.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&strict.stdout).unwrap()["error_counts"]["restricted_link"],
        1
    );
    assert!(!operator(
        &config,
        &root,
        &["validate", "--use-link-policy", "--link-root", ".reports"]
    )
    .status
    .success());
    assert_eq!(
        successful(operator(&config, &other, &["link-policy", "status"]))["status"],
        "absent"
    );
    let (err, body) = session.call(
        "read_sections",
        json!({"sections":[{"file":".reports/run.md"}]}),
    );
    assert!(err && !body.contains("PRIVATE-CONTENT"), "{body}");

    // Missing targets inside a granted root remain errors, not "restricted".
    fs::remove_file(root.join(".reports/run.md")).unwrap();
    let (err, body) = session.call("audit_docs", json!({}));
    assert!(!err && body.contains("broken_link=1"), "{body}");
    let revoked = successful(operator(
        &config,
        &root,
        &["link-policy", "revoke", "--link-root", ".reports", "--yes"],
    ));
    assert_eq!(revoked["status"], "absent");
    assert_eq!(revoked["changed"], true);
    assert_eq!(
        successful(operator(
            &config,
            &root,
            &["link-policy", "revoke", "--all", "--yes"]
        ))["changed"],
        false
    );
    let (err, body) = session.call("setup-status", json!({}));
    assert!(!err, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["link_policy"],
        "absent"
    );
}

#[test]
fn operator_preserves_malformed_policy_and_checkout() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let config = base.join("profile");
    fixture(&root);
    fs::create_dir_all(root.join(".reports")).unwrap();
    let grant = policy(&config, &root);
    write_policy(&grant, "invalid JSON");
    for args in [
        vec!["link-policy", "grant", "--link-root", ".reports", "--yes"],
        vec!["link-policy", "revoke", "--all", "--yes"],
    ] {
        assert!(!operator(&config, &root, &args).status.success());
        assert_eq!(fs::read_to_string(&grant).unwrap(), "invalid JSON");
    }
    let checkout = root.join("local-config");
    assert!(!operator(
        &checkout,
        &root,
        &["link-policy", "grant", "--link-root", ".reports", "--yes"]
    )
    .status
    .success());
    assert!(!checkout.exists());
}

#[test]
fn conventional_skill_links_require_no_private_policy_and_remain_unreadable() {
    let temp = TempDir::new().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("project");
    let config = base.join("profile");
    fixture(&root);
    let hub = fs::read_to_string(root.join("docs/README.md"))
        .unwrap()
        .replace(
            "../.reports/run.md#generated",
            "../.agents/skills/sample/SKILL.md#skill",
        );
    fs::write(root.join("docs/README.md"), hub).unwrap();
    let skill = root.join(".agents/skills/sample/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(
        &skill,
        "# Skill\n\nHIDDEN-SKILL-731\n\n[Broken](missing.md)",
    )
    .unwrap();
    let mut session = Session::start(&config, &root);
    for (tool, args, expected) in [
        ("audit_docs", json!({}), "0 errors"),
        (
            "project_context",
            json!({"audit_index":"docs/README.md"}),
            "0 errors",
        ),
        ("setup-status", json!({}), "\"hub_status\":\"valid\""),
    ] {
        let (err, result) = session.call(tool, args);
        assert!(!err && result.contains(expected), "{tool}: {result}");
        assert!(!result.contains("HIDDEN-SKILL-731"));
    }
    let (_, result) = session.call("setup-status", json!({}));
    let status: Value = serde_json::from_str(&result).unwrap();
    assert_eq!(status["link_policy"], "absent");
    assert_eq!(status["restricted_link_count"], 0);
    assert!(!config.join("DocAtlas/mcp-link-roots").exists());
    let (err, result) = session.call(
        "read_sections",
        json!({"sections":[{"file":".agents/skills/sample/SKILL.md"}]}),
    );
    assert!(err && !result.contains("HIDDEN-SKILL-731"));
    fs::remove_file(skill).unwrap();
    let (err, result) = session.call("audit_docs", json!({}));
    assert!(!err && result.contains("1 errors"), "{result}");
}
