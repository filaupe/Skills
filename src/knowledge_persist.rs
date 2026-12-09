//! Host-opt-in persistent cache. Cache files are derived data, never sources of truth.
use super::{Entry, MAX_CHUNKS};
use crate::scope::{self, Project};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};
use tantivy::{schema::Schema, Index};

const CACHE_FORMAT: u32 = 5;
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

fn key(project: &Project, max_files: usize) -> Result<String, String> {
    let value = serde_json::to_vec(&(project, max_files)).map_err(err)?;
    let mut hash = Sha256::new();
    hash.update(CACHE_FORMAT.to_le_bytes());
    hash.update(value);
    Ok(format!("{:x}", hash.finalize()))
}

impl Persistent {
    pub(super) fn open(
        base: &Path,
        project: &Project,
        schema: Schema,
        write: bool,
        max_files: usize,
    ) -> Result<(Self, Index, BTreeMap<PathBuf, Entry>, bool), String> {
        let key = key(project, max_files)?;
        let path = base.join(format!("docatlas-v{CACHE_FORMAT}-{key}"));
        crate::index_cache::private_directory(&path, write)?;
        let lock = crate::index_cache::lock_file(&path.join("index.lock"), write, write)?;
        let index_dir = path.join("index");
        crate::index_cache::private_directory(&index_dir, write)?;
        // Tantivy opens files listed in its own metadata. Do not accept cache
        // symlinks/reparse points from disk.
        for item in fs::read_dir(&index_dir).map_err(err)? {
            crate::index_cache::check_file(&item.map_err(err)?.path())?;
        }
        let existing = index_dir.join("meta.json").exists();
        let index = if existing {
            Index::open_in_dir(&index_dir).map_err(err)?
        } else if write {
            Index::create_in_dir(&index_dir, schema.clone()).map_err(err)?
        } else {
            return Err("persistent cache has no index".into());
        };
        if index.schema() != schema {
            return Err("cache schema mismatch".into());
        }
        let state = Self {
            path,
            key,
            _lock: lock,
        };
        let entries = if existing {
            state.load(&index, project)?
        } else {
            BTreeMap::new()
        };
        // A mismatched or damaged generation is never rewritten while serving
        // a query. The caller rebuilds in memory and exposes the failure.
        if !existing {
            state.save(&index, &entries)?;
        }
        Ok((state, index, entries, false))
    }

    fn load(&self, index: &Index, project: &Project) -> Result<BTreeMap<PathBuf, Entry>, String> {
        let path = self.path.join("snapshot.json");
        crate::index_cache::check_file(&path)?;
        if fs::metadata(&path).map_err(err)?.len() > MAX_SNAPSHOT_BYTES {
            return Err("snapshot too large".into());
        }
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(err)?
            .take(MAX_SNAPSHOT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() < 32 || bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
            return Err("invalid cache snapshot size".into());
        }
        let (checksum, payload) = bytes.split_at(32);
        if checksum != &Sha256::digest(payload)[..] {
            return Err("invalid cache snapshot checksum".into());
        }
        let mut snapshot: Snapshot = serde_json::from_slice(payload).map_err(err)?;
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
        tmp.as_file_mut().write_all(&[0; 32]).map_err(err)?;
        serde_json::to_writer(tmp.as_file_mut(), &snapshot).map_err(err)?;
        tmp.as_file_mut().flush().map_err(err)?;
        if tmp.as_file().metadata().map_err(err)?.len() > MAX_SNAPSHOT_BYTES {
            return Err("snapshot exceeds size budget".into());
        }
        let file = tmp.as_file_mut();
        file.seek(io::SeekFrom::Start(32)).map_err(err)?;
        let mut checksum = Sha256::new();
        io::copy(file, &mut checksum).map_err(err)?;
        file.rewind().map_err(err)?;
        file.write_all(&checksum.finalize()).map_err(err)?;
        file.sync_all().map_err(err)?;
        // The generation/opstamp check rejects interrupted publication and
        // serves freshly scanned memory evidence instead of a mixed generation.
        tmp.persist(self.path.join("snapshot.json")).map_err(err)?;
        #[cfg(unix)]
        File::open(&self.path)
            .and_then(|directory| directory.sync_all())
            .map_err(err)?;
        Ok(())
    }
}
