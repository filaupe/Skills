//! Synthetic cache authorization, integrity, concurrency, and lifecycle checks.
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Output, Stdio},
    sync::mpsc,
    time::Duration,
};

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    cache: PathBuf,
    policy: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("project");
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("docs/a.md"),
            "# Contract\n\nSession marker CACHE-731.\n",
        )
        .unwrap();
        fs::write(root.join("src/a.py"), "def CacheSymbol(): return 731\n").unwrap();
        Self {
            root,
            cache: base.join("cache"),
            policy: base.join("policy"),
            _temp: temp,
        }
    }
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_docatlas"));
        command
            .env("DOCATLAS_METRICS", "0")
            .env("DOCATLAS_CACHE_CONFIG_DIR", &self.policy)
            .env("DOCATLAS_CACHE_DIR", &self.cache)
            .env_remove("DOCATLAS_VALIDATION_CACHE_DIR");
        command
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .args(args)
            .arg("--root")
            .arg(&self.root)
            .output()
            .unwrap()
    }
    fn enable(&self) {
        let out = self.run(&["cache", "enable", "--yes"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn find(&self) -> Value {
        data(self.run(&["find", "--indexed", "--query", "session marker"]))
    }
}
fn data(out: Output) -> Value {
    assert!(
        out.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn files(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut result = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                result.extend(files(&path, name));
            } else if path.file_name().is_some_and(|n| n == name) {
                result.push(path);
            }
        }
    }
    result
}

#[test]
fn absent_consent_is_explained_without_creating_storage() {
    let f = Fixture::new();
    let output = f
        .command()
        .env_remove("DOCATLAS_CACHE_DIR")
        .args(["find", "--indexed", "--query", "session marker", "--root"])
        .arg(&f.root)
        .output()
        .unwrap();
    let report = data(output);
    assert_eq!(report["index"]["persistent"], false);
    assert!(
        report["index"]["cache_note"]
            .as_str()
            .is_some_and(|s| s.contains("consent")),
        "{report}"
    );
    assert!(!f.cache.exists() && !f.policy.exists());
    let report = data(f.run(&["setup-status"]));
    assert_eq!(report["index_cache"]["enabled"], false, "{report}");
    assert!(!f.cache.exists() && !f.policy.exists());
}

#[test]
fn consent_is_bound_to_project_and_does_not_enable_validation_storage() {
    let f = Fixture::new();
    f.enable();
    assert_eq!(f.find()["index"]["persistent"], true);
    assert!(files(&f.cache, "snapshot.json").len() == 1);
    assert!(files(&f.cache, "validation.json").is_empty());
    let other = f._temp.path().join("other");
    fs::create_dir_all(other.join("docs")).unwrap();
    fs::write(
        other.join("docs/a.md"),
        "# Other\n\nSession marker OTHER-852.\n",
    )
    .unwrap();
    let other_report = data(
        f.command()
            .args(["find", "--indexed", "--query", "session marker", "--root"])
            .arg(&other)
            .output()
            .unwrap(),
    );
    assert_eq!(other_report["index"]["persistent"], false, "{other_report}");
    assert!(other_report["groups"][0]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("OTHER-852"));
    let status = data(
        f.command()
            .args(["cache", "enable", "--yes", "--root"])
            .arg(&other)
            .output()
            .unwrap(),
    );
    assert_eq!(status["enabled"], true);
    let policies: Vec<_> = fs::read_dir(&f.policy)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "json"))
        .collect();
    assert_eq!(policies.len(), 2);
    let saved = fs::read(&policies[0]).unwrap();
    fs::write(&policies[1], saved).unwrap();
    let original = f.find();
    let foreign = data(
        f.command()
            .args(["find", "--indexed", "--query", "session marker", "--root"])
            .arg(&other)
            .output()
            .unwrap(),
    );
    assert!(
        original["index"]["persistent"] == false || foreign["index"]["persistent"] == false,
        "copying a consent file must not authorize a different project"
    );
}

#[test]
fn corrupted_document_snapshot_falls_back_to_current_memory_evidence() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let snapshot = files(&f.cache, "snapshot.json").pop().unwrap();
    let mut bytes = fs::read(&snapshot).unwrap();
    bytes[0] ^= 1;
    fs::write(&snapshot, &bytes).unwrap();
    fs::write(
        f.root.join("docs/a.md"),
        "# Contract\n\nSession marker FRESH-852.\n",
    )
    .unwrap();
    let report = f.find();
    assert_eq!(report["index"]["persistent"], false, "{report}");
    assert!(
        report["index"]["cache_note"]
            .as_str()
            .unwrap()
            .contains("memory"),
        "{report}"
    );
    assert!(report["groups"][0]["hits"][0]["text"]
        .as_str()
        .unwrap()
        .contains("FRESH-852"));
    assert_eq!(
        fs::read(snapshot).unwrap(),
        bytes,
        "a rejected generation is never silently rewritten"
    );
}

struct Session {
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<Value>,
    id: u64,
}
impl Session {
    fn start(f: &Fixture) -> Self {
        let mut child = f
            .command()
            .args(["mcp", "--root"])
            .arg(&f.root)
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
                let value = serde_json::from_str(&line).unwrap();
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut session = Self {
            child,
            input,
            output,
            id: 0,
        };
        session.request(
            "initialize",
            json!({"protocolVersion":"2025-11-25","capabilities":{},
            "clientInfo":{"name":"synthetic-cache-test","version":"1"}}),
        );
        writeln!(
            session.input,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        session.input.flush().unwrap();
        session
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params})
        )
        .unwrap();
        self.input.flush().unwrap();
        let result = self
            .output
            .recv_timeout(Duration::from_secs(20))
            .expect("MCP response timed out");
        assert_eq!(result["id"], self.id);
        result
    }
    fn tool(&mut self, name: &str, arguments: Value) -> String {
        let result = self.request("tools/call", json!({"name":name,"arguments":arguments}));
        assert_eq!(result["result"]["isError"], false, "{result}");
        result["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn two_mcp_sessions_and_cli_share_then_observe_revocation() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let mut a = Session::start(&f);
    let mut b = Session::start(&f);
    let mut persistent = 0;
    let mut restored = 0;
    let mut changed = 0;
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            for _ in 0..35 {
                let text = a.tool("retrieve_docs", json!({"queries":["session marker"]}));
                assert!(text.contains("CACHE-731"), "{text}");
                assert!(!text.contains("using memory"), "{text}");
            }
        });
        let second = scope.spawn(|| {
            for _ in 0..35 {
                let text = b.tool(
                    "project_context",
                    json!({"symbols":["CacheSymbol"],"source_scopes":["src"]}),
                );
                assert!(text.contains("731"), "{text}");
                assert!(!text.contains("using memory"), "{text}");
            }
        });
        for _ in 0..100 {
            let report = f.find();
            persistent += usize::from(report["index"]["persistent"] == true);
            restored += report["index"]["restored"].as_u64().unwrap();
            changed += report["index"]["changed"].as_u64().unwrap();
        }
        first.join().unwrap();
        second.join().unwrap();
    });
    assert!(
        persistent > 95,
        "only {persistent}/100 CLI queries reused a shared generation"
    );
    assert!(restored > 95);
    assert_eq!(changed, 0);
    println!("Shared-cache acceptance: {persistent}/100 persistent CLI restores, {restored} files restored, {changed} files reindexed; two live MCP sessions queried concurrently");
    let status: Value = serde_json::from_str(&a.tool("setup-status", json!({}))).unwrap();
    assert_eq!(status["index_cache"]["enabled"], true, "{status}");
    assert!(
        f.run(&["cache", "disable"]).status.success(),
        "idle MCP sessions must not block revocation"
    );
    fs::write(
        f.root.join("docs/a.md"),
        "# Contract\n\nSession marker REVOKED-963.\n",
    )
    .unwrap();
    let text = a.tool("retrieve_docs", json!({"queries":["session marker"]}));
    assert!(
        text.contains("REVOKED-963") && text.contains("consent"),
        "{text}"
    );
    assert_eq!(f.find()["index"]["persistent"], false);
    assert!(data(f.run(&["cache", "clear", "--project", "--yes"]))["cleared"] == true);
    assert_eq!(data(f.run(&["cache", "stats"]))["bytes"], 0);
}

#[test]
fn corrupted_symbol_snapshot_is_rejected_even_when_source_hash_is_unchanged() {
    let f = Fixture::new();
    f.enable();
    let args = [
        "locate-symbols",
        "--symbol",
        "CacheSymbol",
        "--scope",
        "src",
    ];
    let first = data(f.run(&args));
    assert_eq!(first["index"]["persistent"], true);
    let snapshot = files(&f.cache, "symbols.json").pop().unwrap();
    let mut payload: Value = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    payload["entries"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap()["ast"]["symbols"][0]["qualified_name"] = json!("CORRUPTED-SYMBOL");
    fs::write(&snapshot, serde_json::to_vec(&payload).unwrap()).unwrap();
    let report = data(f.run(&args));
    assert_eq!(report["index"]["persistent"], false, "{report}");
    assert!(
        report["index"]["cache_note"]
            .as_str()
            .unwrap()
            .contains("checksum"),
        "{report}"
    );
    assert!(report["groups"][0]["hits"][0]["excerpt"]
        .as_str()
        .unwrap()
        .contains("731"));
    assert!(!report.to_string().contains("CORRUPTED-SYMBOL"));
}

#[test]
fn empty_index_and_different_scopes_reuse_independent_generations() {
    let f = Fixture::new();
    f.enable();
    fs::create_dir_all(f.root.join("other")).unwrap();
    let empty = [
        "find",
        "--indexed",
        "--scope",
        "other",
        "--query",
        "session marker",
    ];
    let first = data(f.run(&empty));
    let second = data(f.run(&empty));
    assert_eq!(first["index"]["persistent"], true, "{first}");
    assert_eq!(second["index"]["persistent"], true, "{second}");
    assert!(second["groups"][0]["hits"].as_array().unwrap().is_empty());
    assert_eq!(f.find()["index"]["changed"], 1);
    assert_eq!(data(f.run(&empty))["index"]["restored"], 0);
    assert_eq!(files(&f.cache, "snapshot.json").len(), 2);
}

#[test]
fn interrupted_generation_and_changed_ignore_rules_never_return_old_evidence() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let snapshot = files(&f.cache, "snapshot.json").pop().unwrap();
    let original = fs::read(&snapshot).unwrap();
    fs::write(
        f.root.join("docs/a.md"),
        "# Contract\n\nSession marker UPDATED-842.\n",
    )
    .unwrap();
    assert!(f.find().to_string().contains("UPDATED-842"));
    // Simulate dying after an index commit but before publishing its snapshot.
    fs::write(&snapshot, original).unwrap();
    let recovered = f.find();
    assert_eq!(recovered["index"]["persistent"], false, "{recovered}");
    assert!(recovered.to_string().contains("UPDATED-842"));
    assert!(!recovered.to_string().contains("CACHE-731"));
    data(f.run(&["cache", "clear", "--project", "--yes"]));
    f.find();
    fs::write(f.root.join("docs/.ignore"), "a.md\n").unwrap();
    let ignored = f.find();
    assert!(
        ignored["groups"][0]["hits"].as_array().unwrap().is_empty(),
        "{ignored}"
    );
    assert_eq!(ignored["index"]["removed"], 1);
}

#[cfg(unix)]
#[test]
fn cache_refuses_symlinks_and_world_writable_files() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let f = Fixture::new();
    f.enable();
    f.find();
    let snapshot = files(&f.cache, "snapshot.json").pop().unwrap();
    fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(f.find()["index"]["persistent"], false);
    fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o600)).unwrap();
    let target = f._temp.path().join("outside-cache-snapshot");
    fs::rename(&snapshot, &target).unwrap();
    symlink(&target, &snapshot).unwrap();
    let result = f.find();
    assert_eq!(result["index"]["persistent"], false, "{result}");
    assert!(result["index"]["cache_note"]
        .as_str()
        .unwrap()
        .contains("unsafe"));
    assert!(target.is_file());
}

#[cfg(windows)]
#[test]
fn windows_cache_grants_the_user_direct_access_to_directories_and_files() {
    let f = Fixture::new();
    f.enable();
    assert_eq!(f.find()["index"]["persistent"], true);
    let result = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(r#"
            $ErrorActionPreference = 'Stop'
            $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
            foreach ($path in @($env:TEST_STORE, $env:TEST_POLICY)) {
                $items = @(Get-Item -LiteralPath $path) + @(Get-ChildItem -LiteralPath $path -Force -Recurse)
                foreach ($item in $items) {
                    # Index segment paths may exceed Windows PowerShell's MAX_PATH.
                    $longPath = '\\?\' + $item.FullName
                    $acl = if ($item.PSIsContainer) {
                        [IO.Directory]::GetAccessControl($longPath)
                    } else {
                        [IO.File]::GetAccessControl($longPath)
                    }
                    $rules = $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
                    $user = @($rules | Where-Object {
                        $_.IdentityReference -eq $sid -and $_.AccessControlType -eq 'Allow' -and
                        $_.FileSystemRights -eq 'FullControl'
                    })
                    if ($user.Count -ne 1) { throw 'Missing explicit account SID in private cache ACL' }
                    if ($item.PSIsContainer -and (!$acl.AreAccessRulesProtected -or
                        $acl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $sid)) {
                        throw 'Invalid private cache owner or inheritance'
                    }
                }
            }
        "#)
        .env("TEST_STORE", f.cache.to_string_lossy().trim_start_matches(r"\\?\"))
        .env("TEST_POLICY", f.policy.to_string_lossy().trim_start_matches(r"\\?\"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(f.find()["index"]["restored"], 1);
}

#[test]
fn status_and_queries_reject_an_unsafe_maintenance_marker() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let marker = f.cache.join("docatlas-index-v1/maintenance.lock");
    fs::remove_file(&marker).unwrap();
    fs::create_dir(&marker).unwrap();
    assert_eq!(f.find()["index"]["persistent"], false);
    let status = data(f.run(&["setup-status"]));
    assert_eq!(status["index_cache"]["mode"], "memory", "{status}");
    assert!(status["index_cache"]["reason"]
        .as_str()
        .unwrap()
        .contains("maintenance"));
    assert!(marker.is_dir());
}

#[cfg(windows)]
#[test]
fn windows_project_cache_access_failure_is_distinct_from_an_unsafe_acl() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    f.enable();
    f.find();
    let marker = files(&f.cache, "last-used").pop().unwrap();
    let project_dir = marker.parent().unwrap();
    // Refuse concurrent opens without changing ACLs or requiring elevation.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .custom_flags(0x0200_0000) // FILE_FLAG_BACKUP_SEMANTICS
        .open(project_dir)
        .unwrap();
    let report = f.find();
    assert_eq!(report["index"]["persistent"], false);
    let reason = report["index"]["cache_note"].as_str().unwrap();
    assert!(
        reason.contains("project cache: cannot open cache directory:"),
        "{reason}"
    );
    assert!(!reason.contains("private permissions"));
    drop(held);
    assert_eq!(f.find()["index"]["restored"], 1);
    let exposed = Command::new("icacls")
        .arg(project_dir)
        .args(["/grant", "*S-1-1-0:(R)"])
        .output()
        .unwrap();
    assert!(exposed.status.success());
    let report = f.find();
    assert_eq!(report["index"]["persistent"], false);
    let reason = report["index"]["cache_note"].as_str().unwrap();
    assert!(reason.contains("private permissions"), "{reason}");
}

#[cfg(any(windows, unix))]
#[test]
fn redirected_store_is_not_inspected_or_cleared() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let store = f.cache.join("docatlas-index-v1");
    let outside = f._temp.path().join("moved-store");
    fs::rename(&store, &outside).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &store).unwrap();
    #[cfg(windows)]
    assert!(Command::new("cmd.exe")
        .args(["/C", "mklink", "/J"])
        .arg(store.to_string_lossy().trim_start_matches(r"\\?\"))
        .arg(outside.to_string_lossy().trim_start_matches(r"\\?\"))
        .output()
        .unwrap()
        .status
        .success());
    assert!(!f.run(&["cache", "status"]).status.success());
    assert!(!f
        .run(&["cache", "clear", "--project", "--yes"])
        .status
        .success());
    assert_eq!(files(&outside, "snapshot.json").len(), 1);
}

#[cfg(windows)]
#[test]
fn cache_refuses_junctions_and_acl_exposure() {
    let f = Fixture::new();
    let outside = f._temp.path().join("junction-target");
    fs::create_dir(&outside).unwrap();
    let link = f._temp.path().join("junction-cache");
    let output = Command::new("cmd.exe")
        .args(["/C", "mklink", "/J"])
        .arg(link.to_string_lossy().trim_start_matches(r"\\?\"))
        .arg(outside.to_string_lossy().trim_start_matches(r"\\?\"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let denied = f
        .command()
        .env("DOCATLAS_CACHE_DIR", &link)
        .args(["cache", "enable", "--yes", "--root"])
        .arg(&f.root)
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(fs::read_dir(&outside).unwrap().next().is_none());
    f.enable();
    f.find();
    let snapshot = files(&f.cache, "snapshot.json").pop().unwrap();
    let result = Command::new("icacls")
        .arg(&snapshot)
        .args(["/grant", "*S-1-1-0:(R)"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report = f.find();
    assert_eq!(report["index"]["persistent"], false, "{report}");
    assert!(report["index"]["cache_note"]
        .as_str()
        .unwrap()
        .contains("permissions"));
}

#[test]
fn pruning_skips_live_leases_and_unrecognized_directories() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let store = f.cache.join("docatlas-index-v1");
    let unrelated = store.join("0".repeat(64));
    fs::create_dir(&unrelated).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&unrelated, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::write(
        unrelated.join("keep.txt"),
        "not an authorized DocAtlas generation",
    )
    .unwrap();
    let lock_path = fs::read_dir(&f.policy)
        .unwrap()
        .map(|p| p.unwrap().path())
        .find(|p| p.extension().is_some_and(|ext| ext == "lock"))
        .unwrap();
    let active = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path)
        .unwrap();
    fs2::FileExt::lock_shared(&active).unwrap();
    let busy = data(f.run(&["cache", "prune", "--max-bytes", "1"]));
    assert_eq!(busy["removed_projects"], 0, "{busy}");
    assert!(!files(&f.cache, "snapshot.json").is_empty());
    drop(active);
    let pruned = data(f.run(&["cache", "prune", "--max-bytes", "1"]));
    assert_eq!(pruned["removed_projects"], 1, "{pruned}");
    assert!(files(&f.cache, "snapshot.json").is_empty());
    assert!(unrelated.join("keep.txt").is_file());
    assert_eq!(data(f.run(&["cache", "status"]))["enabled"], true);
}

#[test]
fn automatic_maintenance_removes_inactive_projects_but_preserves_the_current_lease() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let other = f._temp.path().join("other");
    fs::create_dir_all(other.join("docs")).unwrap();
    fs::write(
        other.join("docs/a.md"),
        "# Contract\n\nSession marker OTHER-842.\n",
    )
    .unwrap();
    data(
        f.command()
            .args(["cache", "enable", "--yes", "--root"])
            .arg(&other)
            .output()
            .unwrap(),
    );
    data(
        f.command()
            .args(["find", "--indexed", "--query", "session marker", "--root"])
            .arg(&other)
            .output()
            .unwrap(),
    );
    assert_eq!(files(&f.cache, "snapshot.json").len(), 2);
    let marker = f.cache.join("docatlas-index-v1/maintenance.lock");
    let file = fs::OpenOptions::new().write(true).open(marker).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(172_800))
        .unwrap();
    drop(file);
    let current = data(
        f.command()
            .env("DOCATLAS_CACHE_MAX_BYTES", "1")
            .args(["find", "--indexed", "--query", "session marker", "--root"])
            .arg(&f.root)
            .output()
            .unwrap(),
    );
    assert_eq!(current["index"]["persistent"], true, "{current}");
    assert_eq!(current["index"]["restored"], 1, "{current}");
    assert_eq!(files(&f.cache, "snapshot.json").len(), 1);
}

#[test]
fn activity_is_renewed_and_reenable_uses_the_saved_directory() {
    let f = Fixture::new();
    f.enable();
    f.find();
    let marker = files(&f.cache, "last-used").pop().unwrap();
    let file = fs::OpenOptions::new().write(true).open(&marker).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(31 * 86_400))
        .unwrap();
    drop(file);
    assert_eq!(f.find()["index"]["persistent"], true);
    assert!(
        fs::metadata(&marker)
            .unwrap()
            .modified()
            .unwrap()
            .elapsed()
            .unwrap()
            < Duration::from_secs(86_400)
    );
    assert_eq!(
        data(f.run(&["cache", "prune", "--max-age-days", "30"]))["removed_projects"],
        0
    );
    data(f.run(&["cache", "disable"]));
    let enabled = data(
        f.command()
            .env_remove("DOCATLAS_CACHE_DIR")
            .args(["cache", "enable", "--yes", "--root"])
            .arg(&f.root)
            .output()
            .unwrap(),
    );
    assert_eq!(enabled["enabled"], true);
    let reused = data(
        f.command()
            .env_remove("DOCATLAS_CACHE_DIR")
            .args(["find", "--indexed", "--query", "session marker", "--root"])
            .arg(&f.root)
            .output()
            .unwrap(),
    );
    assert_eq!(reused["index"]["persistent"], true, "{reused}");
    assert_eq!(reused["index"]["changed"], 0);
}

#[test]
fn current_project_setup_can_grant_cache_without_document_changes() {
    let f = Fixture::new();
    let hub = "---\ndocumentation_schema: 2\n---\n# Index\n\n<!-- doc-atlas:index -->\n| Topic | When to consult | Document / section |\n| --- | --- | --- |\n| Contract | Session marker | [Contract](a.md#contract) |\n<!-- /doc-atlas:index -->\n";
    let source = include_str!("../plugins/doc-atlas/references/adoption.md");
    let body = source
        .split_once("<!-- doc-atlas:agents -->")
        .unwrap()
        .1
        .split_once("<!-- /doc-atlas:agents -->")
        .unwrap()
        .0;
    let guide = format!("<!-- doc-atlas:agents -->{body}<!-- /doc-atlas:agents -->\n");
    fs::write(f.root.join("docs/README.md"), hub).unwrap();
    fs::write(
        f.root.join("README.md"),
        "[Documentation](docs/README.md)\n",
    )
    .unwrap();
    fs::write(f.root.join("AGENTS.md"), &guide).unwrap();
    fs::write(
        f.root.join("CLAUDE.md"),
        guide.replace("doc-atlas:agents", "doc-atlas:claude"),
    )
    .unwrap();

    let paths = [
        "README.md",
        "AGENTS.md",
        "CLAUDE.md",
        "docs/README.md",
        "docs/a.md",
        "src/a.py",
    ];
    let contents: Vec<_> = paths
        .iter()
        .map(|p| fs::read(f.root.join(p)).unwrap())
        .collect();

    let mut mcp = Session::start(&f);
    for client in ["codex", "claude", "antigravity"] {
        let result = data(f.run(&["setup-status", "--client", client]));
        assert_eq!(result["status"], "up_to_date", "{client}: {result}");
        assert_eq!(result["index_cache"]["reason"], "project consent is absent");
        let remote: Value =
            serde_json::from_str(&mcp.tool("setup-status", json!({"client": client}))).unwrap();
        assert_eq!(remote["status"], result["status"]);
        assert_eq!(remote["index_cache"], result["index_cache"]);
    }
    // A read-only inspection (including a declined offer) must leave no policy
    // or cache behind. The real grant requires explicit confirmation.
    assert!(!f.policy.exists() && !f.cache.exists());
    assert!(!f.run(&["cache", "enable"]).status.success());
    assert!(!f.policy.exists() && !f.cache.exists());

    // Simulate the action after explicit user consent; no document migration.
    f.enable();
    let status = data(f.run(&["cache", "status"]));
    assert_eq!(status["enabled"], true);
    assert_eq!(status["mode"], "persistent");
    assert_eq!(status["bytes"], 0, "setup need not prewarm indexes");
    for client in ["codex", "claude", "antigravity"] {
        let result = data(f.run(&["setup-status", "--client", client]));
        let remote: Value =
            serde_json::from_str(&mcp.tool("setup-status", json!({"client": client}))).unwrap();
        assert_eq!(result["status"], "up_to_date");
        assert_eq!(result["index_cache"]["enabled"], true);
        assert_eq!(remote["index_cache"], result["index_cache"]);
    }
    assert!(f.find()["index"]["persistent"] == true);
    assert!(data(f.run(&["cache", "disable"]))["enabled"] == false);
    let disabled = data(f.run(&["cache", "status"]));
    assert_eq!(disabled["reason"], "project consent is revoked");
    assert_eq!(disabled["mode"], "memory");
    let result = data(f.run(&["setup-status"]));
    assert_eq!(result["status"], "up_to_date");
    assert_eq!(result["index_cache"]["reason"], disabled["reason"]);

    for (path, original) in paths.iter().zip(contents) {
        assert_eq!(
            fs::read(f.root.join(path)).unwrap(),
            original,
            "{path} changed"
        );
    }
}

#[test]
fn setup_instructions_handle_consent_before_documentation_fast_exit() {
    let skill = include_str!("../plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md");
    let consent = skill
        .find("## Project cache consent (before the fast exit)")
        .unwrap();
    let exit = skill
        .find("If documentation is `up_to_date` after the consent decision")
        .unwrap();
    assert!(consent < exit);
    let step = &skill[consent..exit];
    for required in [
        "setup-status.index_cache",
        "project consent is absent",
        "Only after that approval",
        "cache --root ABSOLUTE_PROJECT enable --yes",
        "cache --root ABSOLUTE_PROJECT status",
        "Do not ask the user to run commands",
        "A revoked grant stays revoked",
        "Index consent does not authorize",
    ] {
        assert!(
            step.contains(required),
            "missing assisted setup rule: {required}"
        );
    }
}
