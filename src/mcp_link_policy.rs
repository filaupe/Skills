use crate::scope;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, Metadata, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
};

#[cfg(windows)]
pub(crate) mod windows;

const MAX_BYTES: u64 = 32 * 1024;
const MAX_ROOTS: usize = 32;
pub(crate) const INVALID_ROOTS: &str = "invalid MCP link policy roots";

#[derive(Clone)]
pub(crate) struct LinkPolicy {
    directory: Option<PathBuf>,
    root: PathBuf,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Consent {
    schema: u32,
    root_sha256: String,
    link_roots: Vec<String>,
}

impl LinkPolicy {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            directory: config_home().map(|p| p.join("DocAtlas").join("mcp-link-roots")),
            root: root.to_owned(),
        }
    }

    fn binding(&self) -> Result<String, String> {
        let root = self
            .root
            .to_str()
            .ok_or("invalid MCP link policy workspace binding")?;
        Ok(format!("{:x}", Sha256::digest(root.as_bytes())))
    }

    pub(crate) fn for_workspace(root: &Path) -> Result<Self, String> {
        Ok(Self::new(&crate::mcp::workspace(root)?))
    }

    fn validated(&self, values: &[String]) -> Result<(), String> {
        let project = scope::Project::new(&self.root, &[], &[])?;
        scope::LinkRoots::new(&project, &self.root, values).map_err(|_| INVALID_ROOTS)?;
        Ok(())
    }

    pub(crate) fn status(&self) -> Result<serde_json::Value, String> {
        let values = self.load()?;
        self.validated(&values)?;
        Ok(serde_json::json!({
            "status": if values.is_empty() { "absent" } else { "active" },
            "link_roots": values
        }))
    }

    // Only the explicitly invoked operator CLI writes consent. The MCP never
    // calls this function. Serialize competing CLI updates and replace the
    // policy atomically so readers see either the old or the complete new file.
    pub(crate) fn update(
        &self,
        grant: bool,
        requested: &[String],
        all: bool,
    ) -> Result<serde_json::Value, String> {
        let dir = self
            .directory
            .as_ref()
            .ok_or("MCP link policy configuration directory unavailable")?;
        let binding = self.binding()?;
        if !all && requested.is_empty() {
            return Err("specify at least one --link-root".into());
        }
        if grant {
            validate_values(requested)?;
            self.validated(requested)?;
        }
        // Revoking a nonexistent policy is a no-op, without creating anything.
        if !grant && self.load()?.is_empty() {
            return Ok(serde_json::json!({"status":"absent","link_roots":[],"changed":false}));
        }
        ensure_directory(dir, &self.root)?;
        let info = plain_directory(dir)?.ok_or("unavailable MCP link policy directory")?;
        #[cfg(windows)]
        let (_directory, canonical_dir) = windows::open_directory(dir)?;
        #[cfg(unix)]
        let canonical_dir = {
            if !private_unix(&info, true) {
                return Err(
                    "MCP link policy requires a private directory outside the checkout".into(),
                );
            }
            dir.canonicalize()
                .map_err(|_| "unavailable MCP link policy directory")?
        };
        #[cfg(not(any(windows, unix)))]
        return Err("MCP link policy cannot safely write on this platform".into());
        let _ = info;
        if inside_checkout(&canonical_dir, &self.root) {
            return Err("MCP link policy requires a private directory outside the checkout".into());
        }
        let lock_path = canonical_dir.join(format!("{binding}.lock"));
        let lock = operator_lock(&lock_path)?;
        fs2::FileExt::try_lock_exclusive(&lock)
            .map_err(|_| "MCP link policy update already in progress")?;
        let old = self.load()?;
        let mut values = old.clone();
        if grant {
            for value in requested {
                if !values.contains(value) {
                    values.push(value.clone());
                }
            }
            values.sort();
            validate_values(&values)?;
            self.validated(&values)?;
        } else if all {
            values.clear();
        } else {
            values.retain(|v| !requested.contains(v));
        }
        let changed = old != values;
        if changed {
            let path = canonical_dir.join(format!("{binding}.json"));
            if values.is_empty() {
                fs::remove_file(&path).map_err(|_| "unable to revoke MCP link policy")?;
            } else {
                let consent = Consent {
                    schema: 1,
                    root_sha256: binding,
                    link_roots: values.clone(),
                };
                let bytes = serde_json::to_vec_pretty(&consent)
                    .map_err(|_| "unable to serialize MCP link policy")?;
                if bytes.len() as u64 > MAX_BYTES {
                    return Err("MCP link policy file exceeds 32 KiB".into());
                }
                let mut tmp = tempfile::NamedTempFile::new_in(&canonical_dir)
                    .map_err(|_| "unable to create private MCP link policy file")?;
                check_file(
                    &tmp.as_file()
                        .metadata()
                        .map_err(|_| "unavailable MCP link policy file")?,
                )?;
                #[cfg(windows)]
                windows::check_file(tmp.as_file(), tmp.path())?;
                tmp.write_all(&bytes)
                    .and_then(|_| tmp.as_file().sync_all())
                    .map_err(|_| "unable to write MCP link policy file")?;
                tmp.persist(&path)
                    .map_err(|_| "unable to replace MCP link policy file")?;
            }
        }
        Ok(
            serde_json::json!({"status":if values.is_empty() {"absent"} else {"active"}, "link_roots":values,"changed":changed}),
        )
    }

    pub(crate) fn load(&self) -> Result<Vec<String>, String> {
        let Some(dir) = &self.directory else {
            return Ok(Vec::new());
        };
        let Some(_directory_metadata) = plain_directory(dir)? else {
            return Ok(Vec::new());
        };
        let binding = self.binding()?;
        let path = dir.join(format!("{binding}.json"));
        let Some(before) = metadata(&path)? else {
            return Ok(Vec::new());
        };
        #[cfg(windows)]
        let (_directory, canonical_dir) = windows::open_directory(dir)?;
        #[cfg(not(windows))]
        let canonical_dir = dir
            .canonicalize()
            .map_err(|_| "unavailable MCP link policy directory")?;
        if inside_checkout(&canonical_dir, &self.root) {
            return Err("MCP link policy requires a private directory outside the checkout".into());
        }
        #[cfg(unix)]
        if !private_unix(&_directory_metadata, true) {
            return Err("MCP link policy requires a private directory outside the checkout".into());
        }
        check_file(&before)?;
        let expected = canonical_dir.join(format!("{binding}.json"));
        let file = open_policy_file(&expected, &before)?;

        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "unreadable MCP link policy file")?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("MCP link policy file exceeds 32 KiB".into());
        }
        let consent: Consent =
            serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
                .map_err(|_| "malformed MCP link policy JSON")?;
        if consent.schema != 1 {
            return Err("unsupported MCP link policy schema".into());
        }
        if consent.root_sha256 != binding {
            return Err("MCP link policy workspace binding does not match".into());
        }
        validate_values(&consent.link_roots)?;
        Ok(consent.link_roots)
    }
}

fn validate_values(values: &[String]) -> Result<(), String> {
    if !(1..=MAX_ROOTS).contains(&values.len())
        || values
            .iter()
            .any(|root| root.is_empty() || root.len() > 4096 || root.chars().any(char::is_control))
    {
        return Err(INVALID_ROOTS.into());
    }
    Ok(())
}

// Create missing components only, never change existing ownership or permissions.
fn ensure_directory(path: &Path, root: &Path) -> Result<(), String> {
    if plain_directory(path)?.is_some() {
        let canonical = path
            .canonicalize()
            .map_err(|_| "unavailable MCP link policy directory")?;
        if inside_checkout(&canonical, root) {
            return Err("MCP link policy requires a private directory outside the checkout".into());
        }
        return Ok(());
    }
    let parent = path.parent().ok_or("invalid MCP link policy directory")?;
    ensure_directory(parent, root)?;
    #[cfg(windows)]
    windows::create_private_directory(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        match fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(_) => return Err("unable to create private MCP link policy directory".into()),
        }
    }
    if plain_directory(path)?.is_none() {
        return Err("unavailable MCP link policy directory".into());
    }
    Ok(())
}

fn operator_lock(path: &Path) -> Result<File, String> {
    if let Some(before) = metadata(path)? {
        check_file(&before)?;
        return open_policy_file(path, &before);
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(windows)]
    windows::restrict_policy_file_open(&mut options);
    let file = options
        .open(path)
        .map_err(|_| "unable to acquire private MCP link policy lock")?;
    check_file(
        &file
            .metadata()
            .map_err(|_| "unavailable MCP link policy lock")?,
    )?;
    #[cfg(windows)]
    windows::check_file(&file, path)?;
    Ok(file)
}

fn config_home() -> Option<PathBuf> {
    #[cfg(windows)]
    return env::var_os("LOCALAPPDATA").map(PathBuf::from);

    #[cfg(not(windows))]
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            let home = PathBuf::from(env::var_os("HOME")?);
            #[cfg(target_os = "macos")]
            return Some(home.join("Library/Application Support"));
            #[cfg(not(target_os = "macos"))]
            Some(home.join(".config"))
        })
}

fn inside_checkout(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let root = scope::display(root).to_lowercase();
        path.ancestors()
            .any(|ancestor| scope::display(ancestor).to_lowercase() == root)
    }
    #[cfg(not(windows))]
    path.starts_with(root)
}

fn plain_directory(path: &Path) -> Result<Option<Metadata>, String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("invalid MCP link policy directory".into());
    }
    let mut current = PathBuf::new();
    let mut last = None;
    for part in path.components() {
        current.push(part);
        if matches!(part, Component::Prefix(_)) {
            #[cfg(windows)]
            if let Component::Prefix(prefix) = part {
                use std::path::Prefix;
                if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                    return Err("MCP link policy requires a local directory".into());
                }
            }
            continue;
        }
        let Some(directory) = metadata(&current)? else {
            return Ok(None);
        };
        if !directory.is_dir() {
            return Err("invalid MCP link policy directory".into());
        }
        last = Some(directory);
    }
    Ok(last)
}

fn metadata(path: &Path) -> Result<Option<Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !scope::unsafe_metadata(&metadata) => Ok(Some(metadata)),
        Ok(_) => Err("MCP link policy rejects symlinks and reparse points".into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err("unavailable MCP link policy path".into()),
    }
}

fn check_file(file: &Metadata) -> Result<(), String> {
    if scope::unsafe_metadata(file) || !file.is_file() {
        return Err("MCP link policy requires a private plain file".into());
    }
    #[cfg(unix)]
    if !private_unix(file, false) {
        return Err("MCP link policy requires a private plain file".into());
    }
    if file.len() > MAX_BYTES {
        return Err("MCP link policy file exceeds 32 KiB".into());
    }
    Ok(())
}

fn open_policy_file(path: &Path, _before: &Metadata) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    windows::restrict_policy_file_open(&mut options);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK | O_NOFOLLOW from the platform fcntl ABI.
        let flags = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            0x800 | 0x2_0000
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            0x800 | 0x8000
        } else if cfg!(target_os = "macos") {
            0x4 | 0x100
        } else {
            return Err("MCP link policy cannot safely open files on this platform".into());
        };
        options.custom_flags(flags);
    }
    if !cfg!(any(windows, unix)) {
        return Err("MCP link policy cannot safely open files on this platform".into());
    }
    let file = options
        .open(path)
        .map_err(|_| "unavailable MCP link policy file")?;
    let after = file
        .metadata()
        .map_err(|_| "unavailable MCP link policy file")?;
    check_file(&after)?;
    #[cfg(windows)]
    windows::check_file(&file, path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (_before.dev(), _before.ino()) != (after.dev(), after.ino()) {
            return Err("MCP link policy file changed during inspection".into());
        }
    }
    Ok(file)
}

#[cfg(unix)]
pub(crate) fn private_unix(metadata: &Metadata, directory: bool) -> bool {
    use std::os::unix::fs::MetadataExt;

    unsafe extern "C" {
        fn geteuid() -> u32;
    }

    // geteuid returns the current process's effective account identity.
    metadata.uid() == unsafe { geteuid() }
        && metadata.mode() & 0o077 == 0
        && (directory || metadata.nlink() == 1)
}

#[cfg(all(
    test,
    any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        )
    )
))]
mod tests {
    use super::*;
    use std::{
        ffi::CString,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
        sync::mpsc,
        time::Duration,
    };

    #[test]
    fn fifo_substituted_after_metadata_is_rejected_without_blocking() {
        #[cfg(target_os = "linux")]
        type Mode = u32;
        #[cfg(target_os = "macos")]
        type Mode = u16;

        unsafe extern "C" {
            fn mkfifo(path: *const std::ffi::c_char, mode: Mode) -> i32;
        }

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("policy.json");
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let before = metadata(&path).unwrap().unwrap();
        fs::remove_file(&path).unwrap();
        let name = CString::new(path.as_os_str().as_bytes()).unwrap();
        // The synthetic FIFO replaces the inspected plain file before open().
        assert_eq!(unsafe { mkfifo(name.as_ptr(), 0o600) }, 0);
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let _temp = temp;
            send.send(open_policy_file(&path, &before).unwrap_err())
                .unwrap();
        });
        let error = receive
            .recv_timeout(Duration::from_secs(2))
            .expect("opening replaced consent blocked on a FIFO");
        assert!(error.contains("private plain file"), "{error}");
    }

    #[test]
    fn symlink_to_same_inode_substituted_after_metadata_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("policy.json");
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let before = metadata(&path).unwrap().unwrap();
        let moved = temp.path().join("moved.json");
        fs::rename(&path, &moved).unwrap();
        std::os::unix::fs::symlink(moved, &path).unwrap();
        assert!(open_policy_file(&path, &before).is_err());
    }
}
