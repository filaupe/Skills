//! Operator consent and private storage for derived document and symbol indexes.
use crate::scope::{self, Project};
use clap::{Args, Subcommand};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};

const STORE: &str = "docatlas-index-v1";
const MAX_GRANT_BYTES: u64 = 64 * 1024;
const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024 * 1024;
const DEFAULT_MAX_AGE_DAYS: u64 = 30;

#[derive(Args, Debug)]
pub(crate) struct Selection {
    #[arg(long, default_value = ".", global = true)]
    root: PathBuf,
    /// Override the default private cache directory.
    #[arg(long, global = true)]
    cache_dir: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Show the project's saved consent and cache availability.
    Status,
    /// Show stored bytes and scope count for the project.
    Stats,
    /// Allow this project to persist document and symbol indexes.
    Enable {
        #[arg(long, required = true)]
        yes: bool,
    },
    /// Revoke persistence for this project without deleting data.
    Disable,
    /// Remove inactive entries and enforce the size limit.
    Prune {
        #[arg(long, default_value_t = DEFAULT_MAX_AGE_DAYS, value_parser = clap::value_parser!(u64).range(1..=36500))]
        max_age_days: u64,
        #[arg(long, default_value_t = DEFAULT_MAX_BYTES, value_parser = clap::value_parser!(u64).range(1..))]
        max_bytes: u64,
    },
    /// Remove only this project's stored indexes.
    Clear {
        #[arg(long, required = true)]
        project: bool,
        #[arg(long, required = true)]
        yes: bool,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Consent {
    schema: u32,
    project_sha256: String,
    enabled: bool,
    base: PathBuf,
}

pub(crate) struct Lease {
    pub(crate) directory: PathBuf,
    _lock: File,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn key(root: &Path) -> String {
    let name = scope::display(root);
    #[cfg(windows)]
    let name = name.to_lowercase();
    format!("{:x}", Sha256::digest(name.as_bytes()))
}

fn local_data() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn config_dir() -> Option<PathBuf> {
    env::var_os("DOCATLAS_CACHE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                return Some(local_data()?.join("DocAtlas").join("cache-policy"));
            }
            if cfg!(target_os = "macos") {
                return Some(home()?.join("Library/Application Support/DocAtlas/cache-policy"));
            }
            Some(
                env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .or_else(|| home().map(|path| path.join(".config")))?
                    .join("docatlas/cache-policy"),
            )
        })
}

fn default_base() -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(local_data()?.join("DocAtlas/cache"));
    }
    if cfg!(target_os = "macos") {
        return Some(home()?.join("Library/Caches/DocAtlas"));
    }
    Some(
        env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home().map(|path| path.join(".cache")))?
            .join("docatlas"),
    )
}

pub(crate) fn override_path(explicit: Option<PathBuf>) -> Option<PathBuf> {
    explicit.or_else(|| env::var_os("DOCATLAS_CACHE_DIR").map(PathBuf::from))
}

// Check the full lexical path before canonicalizing or creating anything.
fn location(path: &Path, root: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute()
        || path.parent().is_none()
        || path
            .components()
            .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
    {
        return Err("cache requires an absolute local directory".into());
    }
    #[cfg(windows)]
    if !matches!(path.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("cache requires a local disk".into());
    }
    let mut existing = path;
    for ancestor in path.ancestors().filter(|p| p.has_root()) {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if meta.is_dir() && !scope::unsafe_metadata(&meta) => (),
            Ok(_) => return Err("unsafe cache directory".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                existing = ancestor.parent().ok_or("invalid cache directory")?;
            }
            Err(e) => return Err(err(e)),
        }
        match ancestor.join(".git").symlink_metadata() {
            Ok(_) => return Err("cache must be outside repositories".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(err(e)),
        }
    }
    let canonical = existing.canonicalize().map_err(err)?;
    let suffix = path.strip_prefix(existing).map_err(err)?;
    let result = if suffix.as_os_str().is_empty() {
        canonical
    } else {
        canonical.join(suffix)
    };
    if scope::link_strip_prefix(&result, root).is_some() {
        return Err("cache must be outside the project".into());
    }
    Ok(result)
}

pub(crate) fn private_directory(path: &Path, create: bool) -> Result<(), String> {
    if create && !path.exists() {
        let parent = path.parent().ok_or("invalid cache directory")?;
        if !parent.exists() {
            private_directory(parent, true)?;
        }
        #[cfg(windows)]
        crate::mcp_link_policy::windows::create_private_cache_directory(path)
            .map_err(|_| "cannot create private cache directory")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            match fs::DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                Err(e) => return Err(err(e)),
            }
        }
    }
    let metadata = fs::symlink_metadata(path).map_err(err)?;
    if !metadata.is_dir() || scope::unsafe_metadata(&metadata) {
        return Err("unsafe cache directory".into());
    }
    #[cfg(unix)]
    if !crate::mcp_link_policy::private_unix(&metadata, true) {
        return Err("cache directory must be private".into());
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::check_cache_directory(path)?;
    Ok(())
}

pub(crate) fn check_file(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(err)?;
    if !metadata.is_file() || scope::unsafe_metadata(&metadata) {
        return Err("unsafe cache file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        // Read bits are harmless below a verified private directory; reject
        // foreign ownership, writable shared files, and hard links.
        if metadata.uid() != unsafe { geteuid() }
            || metadata.nlink() != 1
            || metadata.mode() & 0o022 != 0
        {
            return Err("unsafe cache file permissions".into());
        }
    }
    #[cfg(windows)]
    {
        let mut options = OpenOptions::new();
        options.read(true);
        crate::mcp_link_policy::windows::cache_file_open(&mut options);
        let file = options.open(path).map_err(err)?;
        crate::mcp_link_policy::windows::check_file(&file, path)
            .map_err(|_| "unsafe cache file permissions")?;
    }
    Ok(())
}

pub(crate) fn lock_file(path: &Path, create: bool, write: bool) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true).write(create).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        // Both flags protect against replacing an inspected file before open.
        #[cfg(target_os = "macos")]
        options.custom_flags(0x4 | 0x100);
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        options.custom_flags(0x800 | 0x2_0000);
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        options.custom_flags(0x800 | 0x8000);
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::cache_file_open(&mut options);
    match fs::symlink_metadata(path) {
        Ok(_) => check_file(path)?,
        Err(e) if e.kind() == ErrorKind::NotFound && create => (),
        Err(e) => return Err(err(e)),
    }
    let file = options.open(path).map_err(err)?;
    if !file.metadata().map_err(err)?.is_file() {
        return Err("unsafe cache lock".into());
    }
    #[cfg(windows)]
    crate::mcp_link_policy::windows::check_file(&file, path)?;
    for attempt in 0..=10 {
        let acquired = if write {
            FileExt::try_lock_exclusive(&file)
        } else {
            FileExt::try_lock_shared(&file)
        };
        match acquired {
            Ok(()) => return Ok(file),
            Err(e)
                if e.raw_os_error() == fs2::lock_contended_error().raw_os_error()
                    && attempt < 10 =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                return Err("cache is busy; try again".into());
            }
            Err(e) => return Err(err(e)),
        }
    }
    unreachable!()
}

fn load(path: &Path) -> Result<Option<Consent>, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => check_file(path)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(e)),
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(err)?
        .take(MAX_GRANT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX_GRANT_BYTES {
        return Err("invalid cache consent".into());
    }
    let consent: Consent = serde_json::from_slice(&bytes).map_err(|_| "invalid cache consent")?;
    if consent.schema != 1
        || path.file_stem().and_then(|name| name.to_str()) != Some(consent.project_sha256.as_str())
    {
        return Err("cache consent is not bound to this project".into());
    }
    Ok(Some(consent))
}

/// Inspect consent without enabling persistence or creating storage.
pub(crate) fn status(root: &Path, requested: Option<PathBuf>) -> Value {
    match run(
        Selection {
            root: root.to_owned(),
            cache_dir: requested,
        },
        Command::Status,
    ) {
        Ok(value) => value,
        Err(reason) => json!({"enabled": false, "mode": "memory", "reason": reason}),
    }
}

fn save(dir: &Path, path: &Path, consent: &Consent) -> Result<(), String> {
    let mut temporary = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    serde_json::to_writer(temporary.as_file_mut(), consent).map_err(err)?;
    temporary.as_file_mut().flush().map_err(err)?;
    temporary.as_file().sync_all().map_err(err)?;
    temporary.persist(path).map_err(err)?;
    #[cfg(unix)]
    File::open(dir)
        .and_then(|directory| directory.sync_all())
        .map_err(err)?;
    Ok(())
}

fn project_directory(base: &Path, project: &str) -> PathBuf {
    base.join(STORE).join(project)
}

pub(crate) fn authorized(
    project: &Project,
    requested: Option<&Path>,
) -> Result<Option<Lease>, String> {
    let Some(config) = config_dir() else {
        return Ok(None);
    };
    let config = location(&config, &project.root)?;
    let project_key = key(&project.root);
    let policy = config.join(format!("{project_key}.json"));
    if !exists(&policy)? {
        return Ok(None);
    }
    private_directory(&config, false)?;
    let lock = lock_file(&config.join(format!("{project_key}.lock")), false, false)?;
    let Some(consent) = load(&policy)?.filter(|p| p.enabled) else {
        return Ok(None);
    };
    let base = location(requested.unwrap_or(&consent.base), &project.root)?;
    if base != consent.base {
        return Err("cache override has no consent for this project".into());
    }
    let directory = project_directory(&base, &project_key);
    private_directory(&base.join(STORE), true)?;
    private_directory(&directory, true).map_err(|e| format!("project cache: {e}"))?;
    // A writable private marker works on Windows too; read-only directory
    // handles cannot update FILE_WRITE_ATTRIBUTES there.
    let activity = directory.join("last-used");
    if !exists(&activity)? || directory_age(&activity).is_some_and(|age| age.as_secs() >= 86_400) {
        let file = lock_file(&activity, true, false)?;
        file.set_modified(SystemTime::now()).map_err(err)?;
    } else {
        check_file(&activity)?;
    }
    // At most one maintenance pass per day; active project leases are skipped.
    maintain(&config, &base)?;
    Ok(Some(Lease {
        directory,
        _lock: lock,
    }))
}

fn exists(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(err(e)),
    }
}

fn directory_age(path: &Path) -> Option<Duration> {
    fs::symlink_metadata(path)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
}

fn project_age(path: &Path) -> Option<Duration> {
    let marker = path.join("last-used");
    if exists(&marker).ok()? {
        check_file(&marker).ok()?;
        directory_age(&marker)
    } else {
        directory_age(path)
    }
}

fn inventory(path: &Path) -> Result<(u64, usize), String> {
    private_directory(path, false)?;
    let mut bytes = 0u64;
    let mut directories = 0;
    for item in fs::read_dir(path).map_err(err)? {
        let item = item.map_err(err)?.path();
        let metadata = fs::symlink_metadata(&item).map_err(err)?;
        if scope::unsafe_metadata(&metadata) {
            return Err("unsafe cache entry".into());
        }
        if metadata.is_dir() {
            bytes = bytes.saturating_add(inventory(&item)?.0);
            directories += 1;
        } else {
            check_file(&item)?;
            bytes = bytes.saturating_add(metadata.len());
        }
    }
    Ok((bytes, directories))
}

fn maintenance_limit(name: &str, fallback: u64, maximum: u64) -> Result<u64, String> {
    match env::var(name) {
        Ok(value) => value
            .parse::<u64>()
            .ok()
            .filter(|value| *value > 0 && *value <= maximum)
            .ok_or_else(|| format!("invalid {name}")),
        Err(env::VarError::NotPresent) => Ok(fallback),
        Err(_) => Err(format!("invalid {name}")),
    }
}

// The shared marker is outside the project inventory. Check the same file
// for both status and use, without creating it during an inspection.
fn maintenance_marker(store: &Path) -> Result<(PathBuf, bool), String> {
    let path = store.join("maintenance.lock");
    let present = exists(&path).map_err(|e| format!("cache maintenance marker: {e}"))?;
    if present {
        check_file(&path).map_err(|e| format!("cache maintenance marker: {e}"))?;
    }
    Ok((path, present))
}

fn maintain(config: &Path, base: &Path) -> Result<(), String> {
    let days = maintenance_limit("DOCATLAS_CACHE_MAX_AGE_DAYS", DEFAULT_MAX_AGE_DAYS, 36_500)?;
    let bytes = maintenance_limit("DOCATLAS_CACHE_MAX_BYTES", DEFAULT_MAX_BYTES, u64::MAX)?;
    let (path, present) = maintenance_marker(&base.join(STORE))?;
    if present && directory_age(&path).is_some_and(|age| age.as_secs() < 86_400) {
        return Ok(());
    }
    let Ok(file) = lock_file(&path, true, true) else {
        return Ok(());
    };
    // Another process may have completed maintenance before this lock opened.
    if present && directory_age(&path).is_some_and(|age| age.as_secs() < 86_400) {
        return Ok(());
    }
    prune(config, base, days, bytes)?;
    file.set_modified(SystemTime::now()).map_err(err)
}

fn prune(config: &Path, base: &Path, days: u64, max_bytes: u64) -> Result<Value, String> {
    let store = base.join(STORE);
    let mut entries = Vec::new();
    if exists(&store)? {
        private_directory(&store, false)?;
        for item in fs::read_dir(&store).map_err(err)? {
            let item = item.map_err(err)?;
            let name = item.file_name();
            let Some(name) = name
                .to_str()
                .filter(|name| name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()))
            else {
                continue;
            };
            let path = item.path();
            let Ok(Some(consent)) = load(&config.join(format!("{name}.json"))) else {
                continue;
            };
            if consent.base != base {
                continue;
            }
            let Ok((bytes, _)) = inventory(&path) else {
                continue;
            };
            if let Some(age) = project_age(&path) {
                entries.push((age, name.to_owned(), path, bytes));
            }
        }
    }
    let mut total = entries
        .iter()
        .fold(0u64, |acc, entry| acc.saturating_add(entry.3));
    let mut removed = 0;
    entries.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, project, path, _) in entries {
        let Ok(_lock) = lock_file(&config.join(format!("{project}.lock")), false, true) else {
            continue;
        };
        let Ok(Some(consent)) = load(&config.join(format!("{project}.json"))) else {
            continue;
        };
        if consent.base != base {
            continue;
        }
        let age = project_age(&path).unwrap_or_default();
        if age.as_secs() >= days * 86400 || total > max_bytes {
            let (bytes, _) = inventory(&path)?;
            fs::remove_dir_all(&path).map_err(err)?;
            total = total.saturating_sub(bytes);
            removed += 1;
        }
    }
    Ok(json!({"removed_projects": removed, "remaining_bytes": total}))
}

pub(crate) fn run(selection: Selection, command: Command) -> Result<Value, String> {
    use Command::*;
    let project = Project::new(&selection.root, &[], &[])?;
    let config = location(
        &config_dir().ok_or("cache config directory unavailable")?,
        &project.root,
    )?;
    let project_key = key(&project.root);
    let policy = config.join(format!("{project_key}.json"));
    let lock = config.join(format!("{project_key}.lock"));
    let requested = override_path(selection.cache_dir.clone());
    if matches!(command, Status | Stats) && !exists(&policy)? {
        return Ok(
            json!({"enabled": false, "mode": "memory", "reason": "project consent is absent", "bytes": 0, "scopes": 0}),
        );
    }
    private_directory(&config, true)?;
    if let Prune {
        max_age_days,
        max_bytes,
        ..
    } = command
    {
        let consent = load(&policy)?;
        let selected = requested
            .or_else(|| consent.map(|p| p.base))
            .or_else(default_base)
            .ok_or("cache directory unavailable")?;
        return prune(
            &config,
            &location(&selected, &project.root)?,
            max_age_days,
            max_bytes,
        );
    }
    let read_only = matches!(command, Status | Stats);
    let _lock = lock_file(&lock, !read_only, !read_only)?;
    let consent = load(&policy)?;
    match command {
        Enable { yes: true, .. } => {
            let selected = requested
                .or_else(|| consent.as_ref().map(|saved| saved.base.clone()))
                .or_else(default_base)
                .ok_or("cache directory unavailable")?;
            let base = location(&selected, &project.root)?;
            if consent
                .as_ref()
                .is_some_and(|previous| previous.base != base)
                && exists(&project_directory(
                    &consent.as_ref().unwrap().base,
                    &project_key,
                ))?
            {
                return Err(
                    "clear the previous project cache before changing its directory".into(),
                );
            }
            private_directory(&base.join(STORE), true)?;
            save(
                &config,
                &policy,
                &Consent {
                    schema: 1,
                    project_sha256: project_key.clone(),
                    enabled: true,
                    base: base.clone(),
                },
            )?;
            Ok(json!({"enabled": true, "cache_dir": base}))
        }
        Disable => {
            if let Some(mut consent) = consent {
                consent.enabled = false;
                save(&config, &policy, &consent)?;
            }
            Ok(json!({"enabled": false}))
        }
        Clear {
            project: true,
            yes: true,
            ..
        } => {
            let Some(consent) = consent else {
                return Ok(json!({"cleared": false}));
            };
            let base = location(requested.as_deref().unwrap_or(&consent.base), &project.root)?;
            if consent.base != base {
                return Err("cache override does not match saved project directory".into());
            }
            let store = base.join(STORE);
            if !exists(&store)? {
                return Ok(json!({"cleared": false}));
            }
            private_directory(&store, false)?;
            let directory = project_directory(&base, &project_key);
            let present = exists(&directory)?;
            if present {
                inventory(&directory)?;
                fs::remove_dir_all(&directory).map_err(err)?;
            }
            Ok(json!({"cleared": present}))
        }
        Status | Stats => {
            let Some(consent) = consent else {
                return Ok(json!({"enabled": false, "bytes": 0, "scopes": 0}));
            };
            let base = location(requested.as_deref().unwrap_or(&consent.base), &project.root)?;
            let matched = base == consent.base;
            let store = consent.base.join(STORE);
            if exists(&store)? {
                private_directory(&store, false)?;
                if consent.enabled && matched {
                    maintenance_marker(&store)?;
                }
            }
            let directory = project_directory(&consent.base, &project_key);
            let (bytes, scopes) = if exists(&directory)? {
                inventory(&directory).map_err(|e| format!("project cache: {e}"))?
            } else {
                (0, 0)
            };
            let enabled = consent.enabled && matched;
            Ok(json!({"enabled": enabled, "cache_dir": consent.base,
                "mode": if enabled { "persistent" } else { "memory" },
                "reason": if !matched { Some("cache override has no project consent") }
                    else if !consent.enabled { Some("project consent is revoked") } else { None },
                "override_matches": matched, "bytes": bytes, "scopes": scopes}))
        }
        _ => Err("explicit confirmation required".into()),
    }
}
