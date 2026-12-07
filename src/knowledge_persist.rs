//! Host-opt-in persistent cache. Cache files are derived data, never sources of truth.
use super::{Entry, MAX_CHUNKS};
use crate::scope::{self, Project};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufReader, Write},
    path::{Path, PathBuf},
};
use tantivy::{schema::Schema, Index};

const CACHE_FORMAT: u32 = 3;
const MAX_SNAPSHOT_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
struct Snapshot {
    format: u32,
    key: String,
    opstamp: u64,
    entries: BTreeMap<PathBuf, Entry>,
}

#[derive(Serialize)]
struct SnapshotRef<'a> {
    format: u32,
    key: &'a str,
    opstamp: u64,
    entries: &'a BTreeMap<PathBuf, Entry>,
}

pub(super) struct Persistent {
    path: PathBuf,
    key: String,
    _lock: File,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("persistent cache: {e}")
}

fn plain(path: &Path, directory: bool) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(err)?;
    if scope::unsafe_metadata(&meta)
        || (directory && !meta.is_dir())
        || (!directory && !meta.is_file())
    {
        return Err("unsafe cache entry".into());
    }
    Ok(())
}

fn private_directory(path: &Path) -> Result<(), String> {
    if !path.exists() {
        #[allow(unused_mut)]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(err(e)),
        }
    }
    plain(path, true)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(path).map_err(err)?.permissions().mode() & 0o077 != 0 {
            return Err("cache directory must not be accessible to other users".into());
        }
    }
    Ok(())
}

fn key(project: &Project) -> Result<String, String> {
    let value = serde_json::to_vec(project).map_err(err)?;
    let mut hash = Sha256::new();
    hash.update(b"docatlas-cache-format-3\0");
    hash.update(value);
    Ok(format!("{:x}", hash.finalize()))
}

impl Persistent {
    pub(super) fn open(
        base: &Path,
        project: &Project,
        schema: Schema,
    ) -> Result<(Self, Index, BTreeMap<PathBuf, Entry>, bool), String> {
        if !base.is_absolute()
            || base
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("cache directory must be an absolute host path".into());
        }
        // Reject a cache directory inside the workspace before creating anything.
        // Find the deepest existing ancestor, then resolve its canonical location.
        let mut ancestor = base;
        let mut suffix = Vec::new();
        while !ancestor.exists() {
            suffix.push(
                ancestor
                    .file_name()
                    .ok_or("invalid cache directory")?
                    .to_owned(),
            );
            ancestor = ancestor.parent().ok_or("invalid cache directory")?;
        }
        let mut resolved = ancestor.canonicalize().map_err(err)?;
        for part in suffix.iter().rev() {
            resolved.push(part);
        }
        if resolved.starts_with(&project.root) || base.starts_with(&project.root) {
            return Err("cache directory must be outside the project".into());
        }
        fs::create_dir_all(&resolved).map_err(err)?;
        let base = resolved.canonicalize().map_err(err)?;
        if base.starts_with(&project.root) {
            return Err("cache must be outside the project".into());
        }
        let key = key(project)?;
        let path = base.join(format!("docatlas-v{CACHE_FORMAT}-{key}"));
        private_directory(&path)?;
        let lockpath = path.join("session.lock");
        if fs::symlink_metadata(&lockpath).is_ok() {
            plain(&lockpath, false)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lockpath)
            .map_err(err)?;
        FileExt::try_lock_exclusive(&lock)
            .map_err(|_| "cache is in use by another session".to_owned())?;
        let index_dir = path.join("index");
        private_directory(&index_dir)?;
        // Tantivy opens files listed in its own metadata. Do not accept cache
        // symlinks/reparse points from disk.
        for item in fs::read_dir(&index_dir).map_err(err)? {
            plain(&item.map_err(err)?.path(), false)?;
        }
        let existing = index_dir.join("meta.json").exists();
        let index = if existing {
            Index::open_in_dir(&index_dir).map_err(err)?
        } else {
            Index::create_in_dir(&index_dir, schema.clone()).map_err(err)?
        };
        if index.schema() != schema {
            return Err("cache schema mismatch".into());
        }
        let state = Self {
            path,
            key,
            _lock: lock,
        };
        let mut entries = BTreeMap::new();
        let mut reset = false;
        if existing {
            match state.load(&index, project) {
                Ok(loaded) => entries = loaded,
                Err(_) => reset = true,
            }
        }
        Ok((state, index, entries, reset))
    }

    fn load(&self, index: &Index, project: &Project) -> Result<BTreeMap<PathBuf, Entry>, String> {
        let path = self.path.join("snapshot.json");
        plain(&path, false)?;
        if fs::metadata(&path).map_err(err)?.len() > MAX_SNAPSHOT_BYTES {
            return Err("snapshot too large".into());
        }
        let mut snapshot: Snapshot =
            serde_json::from_reader(BufReader::new(File::open(path).map_err(err)?)).map_err(err)?;
        if snapshot.format != CACHE_FORMAT
            || snapshot.key != self.key
            || snapshot.opstamp != index.load_metas().map_err(err)?.opstamp
        {
            return Err("cache generation mismatch".into());
        }
        let mut count = 0usize;
        if snapshot.entries.len() > 20_000 {
            return Err("too many cached documents".into());
        }
        for (path, entry) in &mut snapshot.entries {
            let normalized = scope::relative(path)?;
            if normalized != *path
                || !scope::markdown(path)
                || scope::in_archive(path)
                || project.is_archived(path)
                || !project.scopes.iter().any(|s| path.starts_with(s))
                || project.is_excluded(path)
            {
                return Err("cache contains out-of-scope entries".into());
            }
            count = count.saturating_add(entry.chunks.len() + entry.routes.len());
            if count > MAX_CHUNKS {
                return Err("cache chunk limit exceeded".into());
            }
            entry.hints = crate::metadata::hints(&entry.doc.metadata);
        }
        Ok(snapshot.entries)
    }

    pub(super) fn save(
        &self,
        index: &Index,
        entries: &BTreeMap<PathBuf, Entry>,
    ) -> Result<(), String> {
        let snapshot = SnapshotRef {
            format: CACHE_FORMAT,
            key: &self.key,
            opstamp: index.load_metas().map_err(err)?.opstamp,
            entries,
        };
        let mut tmp = tempfile::NamedTempFile::new_in(&self.path).map_err(err)?;
        serde_json::to_writer(tmp.as_file_mut(), &snapshot).map_err(err)?;
        tmp.as_file_mut().flush().map_err(err)?;
        if tmp.as_file().metadata().map_err(err)?.len() > MAX_SNAPSHOT_BYTES {
            return Err("snapshot exceeds size budget".into());
        }
        tmp.as_file().sync_all().map_err(err)?;
        // The generation/opstamp check rebuilds safely if a process dies between
        // the index commit and this atomic snapshot replacement.
        tmp.persist(self.path.join("snapshot.json")).map_err(err)?;
        Ok(())
    }
}
