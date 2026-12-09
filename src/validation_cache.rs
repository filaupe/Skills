//! Optional cache of derived validation data. Every hit rechecks current inputs.
use crate::{markdown::Document, metadata, scope, validate::Report};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};

const FORMAT: &str = "docatlas-validation-v1";
// Bump when parser or validation semantics change without a storage format change.
const VALIDATOR_REVISION: u32 = 3;
const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Cache(Arc<Mutex<Option<Arc<Snapshot>>>>);

impl Cache {
    pub(crate) fn get(&self, key: &str) -> Option<Arc<Snapshot>> {
        self.0
            .lock()
            .ok()?
            .as_ref()
            .filter(|s| s.key == key)
            .cloned()
    }

    pub(crate) fn put(&self, snapshot: Arc<Snapshot>) {
        if let Ok(mut value) = self.0.lock() {
            *value = Some(snapshot);
        }
    }
}

pub(crate) fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) fn key(project: &scope::Project, context: &impl Serialize) -> Option<String> {
    let data = serde_json::to_vec(&(
        FORMAT,
        VALIDATOR_REVISION,
        env!("CARGO_PKG_VERSION"),
        &project.root,
        context,
    ))
    .ok()?;
    Some(format!("{:x}", Sha256::digest(data)))
}

pub(crate) fn inventory(
    project: &scope::Project,
    inventory: &scope::Inventory,
) -> Option<[u8; 32]> {
    serde_json::to_vec(&(inventory, &project.archives))
        .ok()
        .map(|data| digest(&data))
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub(crate) enum Probe {
    Metadata(PathBuf),
    Trusted(PathBuf),
    SkillLink(PathBuf),
    Exists(PathBuf),
}

impl Probe {
    pub(crate) fn observe(
        &self,
        project: &scope::Project,
        roots: &scope::LinkRoots,
    ) -> Result<bool, String> {
        match self {
            Self::Metadata(path) => project.metadata(path).map(|m| m.is_file()),
            Self::Trusted(path) => roots.check(project, path).transpose().map(|v| v.is_some()),
            Self::SkillLink(path) => project.check_conventional_skill_link(path),
            Self::Exists(path) => Ok(project.root.join(path).exists()),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Parsed {
    pub(crate) hash: [u8; 32],
    pub(crate) doc: Document,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub(crate) key: String,
    pub(crate) inventory: [u8; 32],
    pub(crate) docs: BTreeMap<PathBuf, Parsed>,
    pub(crate) probes: Vec<(Probe, Result<bool, String>)>,
    pub(crate) optional_warnings: BTreeMap<PathBuf, Vec<String>>,
    pub(crate) report: Report,
}

impl Snapshot {
    pub(crate) fn matches(
        &self,
        project: &scope::Project,
        roots: &scope::LinkRoots,
        inventory: [u8; 32],
    ) -> bool {
        self.inventory == inventory
            && self.docs.iter().all(|(path, parsed)| {
                project
                    .read(path)
                    .is_ok_and(|text| digest(text.as_bytes()) == parsed.hash)
            })
            && self
                .probes
                .iter()
                .all(|(probe, result)| probe.observe(project, roots) == *result)
            && self.optional_warnings.iter().all(|(path, expected)| {
                self.docs
                    .get(path)
                    .is_some_and(|d| metadata::warnings(project, &d.doc.metadata) == *expected)
            })
    }
}

pub(crate) struct Disk {
    directory: PathBuf,
    #[cfg(windows)]
    _directory_handle: File,
}

impl Disk {
    pub(crate) fn open(project: &scope::Project) -> std::io::Result<Option<Self>> {
        let Some(base) = env::var_os("DOCATLAS_VALIDATION_CACHE_DIR").map(PathBuf::from) else {
            return Ok(None);
        };
        if !base.is_absolute()
            || base.parent().is_none()
            || base
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err(invalid());
        }
        #[cfg(windows)]
        if !matches!(
            base.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))
        ) {
            return Err(invalid());
        }
        // Only the final base directory may be absent. Inspect its parent before any write.
        let parent = base.parent().ok_or_else(invalid)?;
        for path in parent.ancestors() {
            if path.as_os_str().is_empty()
                || path.components().all(|c| matches!(c, Component::Prefix(_)))
            {
                continue;
            }
            let meta = path.symlink_metadata()?;
            if !meta.is_dir()
                || scope::unsafe_metadata(&meta)
                || path.join(".git").symlink_metadata().is_ok()
            {
                return Err(invalid());
            }
        }
        let canonical_base = parent
            .canonicalize()?
            .join(base.file_name().ok_or_else(invalid)?);
        if scope::link_strip_prefix(&canonical_base, &project.root).is_some()
            || canonical_base.join(".git").symlink_metadata().is_ok()
        {
            return Err(invalid());
        }
        create_directory(&canonical_base)?;
        let directory = canonical_base.join(FORMAT);
        create_directory(&directory)?;
        #[cfg(windows)]
        let (_directory_handle, directory) =
            crate::mcp_link_policy::windows::open_directory(&directory).map_err(|_| invalid())?;
        Ok(Some(Self {
            directory,
            #[cfg(windows)]
            _directory_handle,
        }))
    }

    pub(crate) fn load(&self, key: &str) -> std::io::Result<Option<Snapshot>> {
        let path = self.directory.join(key);
        let mut bytes = Vec::new();
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
            Ok(_) => (),
        }
        open_private_file(&path, false)?
            .take(MAX_BYTES + 33)
            .read_to_end(&mut bytes)?;
        if bytes.len() < 32 || bytes.len() as u64 > MAX_BYTES + 32 {
            return Err(invalid());
        }
        let (hash, payload) = bytes.split_at(32);
        if hash != digest(payload) {
            return Err(invalid());
        }
        let snapshot: Snapshot = serde_json::from_slice(payload).map_err(|_| invalid())?;
        if snapshot.key != key || snapshot.report.truncated {
            return Err(invalid());
        }
        Ok(Some(snapshot))
    }

    pub(crate) fn save(&self, snapshot: &Snapshot) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(snapshot).map_err(|_| invalid())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid());
        }
        let lock = open_private_file(&self.directory.join("write.lock"), true)?;
        FileExt::try_lock_exclusive(&lock)?;
        let path = self.directory.join(&snapshot.key);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
            Ok(_) => {
                open_private_file(&path, false)?;
            }
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.directory)?;
        check_file(tmp.as_file(), tmp.path())?;
        tmp.write_all(&digest(&bytes))?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|error| error.error)?;
        Ok(())
    }
}

fn invalid() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "invalid or unsafe validation cache",
    )
}

fn create_directory(path: &Path) -> std::io::Result<()> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                match fs::DirBuilder::new().mode(0o700).create(path) {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                    other => other?,
                }
            }
            #[cfg(windows)]
            crate::mcp_link_policy::windows::create_private_directory(path)
                .map_err(|_| invalid())?;
        }
        Err(e) => return Err(e),
        Ok(_) => (),
    }
    let info = path.symlink_metadata()?;
    if !info.is_dir() || scope::unsafe_metadata(&info) {
        return Err(invalid());
    }
    #[cfg(unix)]
    if !crate::mcp_link_policy::private_unix(&info, true) {
        return Err(invalid());
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::open_directory(path).map_err(|_| invalid())?;
    Ok(())
}

fn check_file(file: &File, _path: &Path) -> std::io::Result<()> {
    let meta = file.metadata()?;
    if !meta.is_file() || scope::unsafe_metadata(&meta) {
        return Err(invalid());
    }
    #[cfg(unix)]
    if !crate::mcp_link_policy::private_unix(&meta, false) {
        return Err(invalid());
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::check_file(file, _path).map_err(|_| invalid())?;
    Ok(())
}

fn open_private_file(path: &Path, lock: bool) -> std::io::Result<File> {
    let before = match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && !scope::unsafe_metadata(&meta) => Some(meta),
        Err(e) if lock && e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
        Ok(_) => return Err(invalid()),
    };
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(lock)
        .create_new(lock && before.is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        let flags = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            0x800 | 0x2_0000
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            0x800 | 0x8000
        } else if cfg!(target_os = "macos") {
            0x4 | 0x100
        } else {
            return Err(invalid());
        };
        options.custom_flags(flags);
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::restrict_policy_file_open(&mut options);
    let file = options.open(path)?;
    check_file(&file, path)?;
    Ok(file)
}
