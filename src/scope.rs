use ignore::WalkBuilder;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_DOCUMENT_BYTES: u64 = 8 * 1024 * 1024;

pub fn display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("markdown"))
}

pub fn in_archive(path: &Path) -> bool {
    path.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("_archive")
    })
}

pub fn archive_original(path: &Path) -> bool {
    in_archive(path)
        && !path
            .file_name()
            .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("index.md"))
}

pub fn relative(path: &Path) -> Result<PathBuf, String> {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => (),
            Component::Normal(s) => {
                let s = s.to_str().ok_or("non-UTF-8 path")?;
                if s.contains([':', '\\', '\0']) || s.ends_with(['.', ' ']) {
                    return Err(format!("unsafe path component: {s}"));
                }
                result.push(s);
            }
            _ => return Err(format!("expected project-relative path: {}", display(path))),
        }
    }
    Ok(result)
}

fn blocked(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        name.starts_with('.')
            || name.ends_with(".pem")
            || name.ends_with(".key")
            || name.ends_with(".pfx")
            || name.ends_with(".p12")
            || matches!(
                name.as_str(),
                "node_modules"
                    | "vendor"
                    | "dist"
                    | "build"
                    | "target"
                    | "venv"
                    | "__pycache__"
                    | "coverage"
                    | "secrets"
                    | "credentials"
            )
    })
}

pub(crate) fn unsafe_metadata(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true; // Includes junctions on Windows.
        }
    }
    false
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Project {
    pub root: PathBuf,
    pub scopes: Vec<PathBuf>,
    excludes: Vec<PathBuf>,
    pub(crate) archives: crate::archive::ArchivePolicy,
}

#[derive(Debug, Default, Serialize)]
pub struct Inventory {
    pub paths: BTreeSet<PathBuf>,
    pub problems: Vec<String>,
    /// Explicit historical files retained at their original paths.
    pub archived_paths: BTreeSet<PathBuf>,
}

impl Project {
    pub fn new(root: &Path, scopes: &[PathBuf], excludes: &[PathBuf]) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|e| format!("root: {e}"))?;
        if !root.is_dir() {
            return Err("root must be a directory".into());
        }
        let scopes = scopes
            .iter()
            .map(|p| relative(p))
            .collect::<Result<Vec<_>, _>>()?;
        let excludes = excludes
            .iter()
            .map(|p| relative(p))
            .collect::<Result<Vec<_>, _>>()?;
        let mut project = Self {
            root,
            scopes,
            excludes,
            archives: Default::default(),
        };
        for scope in &project.scopes {
            if !project.metadata(scope)?.is_dir() {
                return Err(format!("scope is not a directory: {}", display(scope)));
            }
        }
        project.archives = crate::archive::ArchivePolicy::discover(&project);
        Ok(project)
    }

    pub fn is_archived(&self, path: &Path) -> bool {
        archive_original(path) || self.archives.paths.contains(path)
    }

    pub fn is_archive_catalog(&self, path: &Path) -> bool {
        in_archive(path) && !archive_original(path)
    }

    pub(crate) fn exclusions(&self) -> &[PathBuf] {
        &self.excludes
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        blocked(path) || self.excludes.iter().any(|p| path.starts_with(p))
    }

    pub fn metadata(&self, path: &Path) -> Result<Metadata, String> {
        let path = relative(path)?;
        if self.is_excluded(&path) {
            return Err(format!("excluded path: {}", display(&path)));
        }
        let mut current = self.root.clone();
        let mut metadata = fs::symlink_metadata(&current).map_err(|e| e.to_string())?;
        for component in path.components() {
            current.push(component);
            metadata =
                fs::symlink_metadata(&current).map_err(|e| format!("{}: {e}", display(&path)))?;
            if unsafe_metadata(&metadata) {
                return Err(format!("unsafe symlink/reparse point: {}", display(&path)));
            }
        }
        Ok(metadata)
    }

    pub fn read(&self, path: &Path) -> Result<String, String> {
        if self.is_archived(path) {
            return Err(format!("not a readable canonical file: {}", display(path)));
        }
        self.read_unclassified(path)
    }

    pub(crate) fn read_unclassified(&self, path: &Path) -> Result<String, String> {
        let metadata = self.metadata(path)?;
        if !metadata.is_file() || archive_original(path) {
            return Err(format!("not a readable canonical file: {}", display(path)));
        }
        if metadata.len() > MAX_DOCUMENT_BYTES {
            return Err(format!(
                "document exceeds {} bytes: {}",
                MAX_DOCUMENT_BYTES,
                display(path)
            ));
        }
        let file = File::open(self.root.join(path)).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(MAX_DOCUMENT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err("document size limit exceeded while reading".into());
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| format!("non-UTF-8 document: {}", display(path)))?;
        Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
    }

    /// Inventory only the explicitly requested paths and their ancestors.
    /// Using the project root as the walk root preserves parent ignore rules.
    pub fn authorized_files(&self, requested: &BTreeSet<PathBuf>) -> Inventory {
        self.authorized_files_inner(requested, false)
    }
    pub(crate) fn visible_archive_catalog(&self, path: &Path) -> bool {
        self.is_archive_catalog(path)
            && self
                .authorized_files_inner(&BTreeSet::from([path.to_owned()]), true)
                .paths
                .contains(path)
    }
    fn authorized_files_inner(
        &self,
        requested: &BTreeSet<PathBuf>,
        include_archive_indexes: bool,
    ) -> Inventory {
        let project = self.clone();
        let targets = requested.clone();
        let mut result = Inventory::default();
        let mut walker = WalkBuilder::new(&self.root);
        walker
            .hidden(true)
            .follow_links(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .require_git(false)
            .filter_entry(move |entry| {
                let Ok(path) = entry.path().strip_prefix(&project.root) else {
                    return false;
                };
                if project.is_excluded(path) || (!include_archive_indexes && in_archive(path)) {
                    return false;
                }
                if !targets.iter().any(|target| target.starts_with(path)) {
                    return false;
                }
                entry.depth() == 0
                    || fs::symlink_metadata(entry.path()).is_ok_and(|m| !unsafe_metadata(&m))
            });
        for item in walker.build() {
            match item {
                Ok(entry) => {
                    if let Ok(path) = entry.path().strip_prefix(&self.root) {
                        if requested.contains(path)
                            && entry.file_type().is_some_and(|t| t.is_file())
                            && self.metadata(path).is_ok()
                        {
                            result.paths.insert(path.to_owned());
                        }
                    }
                    if let Some(error) = entry.error() {
                        result.problems.push(error.to_string());
                    }
                }
                Err(e) => result.problems.push(e.to_string()),
            }
        }
        result
    }

    pub fn inventory(&self, include_archive_indexes: bool) -> Inventory {
        let mut result = Inventory::default();
        result
            .problems
            .extend(self.archives.problems.iter().cloned());
        for scope in &self.scopes {
            let project = self.clone();
            let mut walker = WalkBuilder::new(self.root.join(scope));
            walker
                .hidden(true)
                .follow_links(false)
                .git_ignore(true)
                .git_global(false)
                .git_exclude(true)
                .require_git(false)
                .filter_entry(move |entry| {
                    let Ok(path) = entry.path().strip_prefix(&project.root) else {
                        return false;
                    };
                    if project.is_excluded(path) || (!include_archive_indexes && in_archive(path)) {
                        return false;
                    }
                    if entry.depth() == 0 {
                        return true;
                    }
                    // Never traverse reparse points, even when the walker calls them directories.
                    fs::symlink_metadata(entry.path()).is_ok_and(|m| !unsafe_metadata(&m))
                });
            for item in walker.build() {
                match item {
                    Ok(entry) if entry.file_type().is_some_and(|t| t.is_file()) => {
                        if let Ok(path) = entry.path().strip_prefix(&self.root) {
                            if self.archives.paths.contains(path) && !self.is_excluded(path) {
                                result.archived_paths.insert(path.to_owned());
                            } else if markdown(path)
                                && !archive_original(path)
                                && !self.is_excluded(path)
                            {
                                match self.metadata(path) {
                                    Ok(_) => {
                                        result.paths.insert(path.to_owned());
                                    }
                                    Err(e) => result.problems.push(e),
                                }
                            }
                        }
                    }
                    Ok(entry) => {
                        if let Some(error) = entry.error() {
                            result.problems.push(error.to_string());
                        }
                    }
                    Err(error) => result.problems.push(error.to_string()),
                }
            }
        }
        result
    }
}

pub fn clip(s: &str, max: usize) -> (&str, bool) {
    match s.char_indices().nth(max) {
        Some((offset, _)) => (&s[..offset], true),
        None => (s, false),
    }
}
