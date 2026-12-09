use ignore::WalkBuilder;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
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

// Trusted paths allow leading traversal. Interior `..` could hide an unsafe
// component that the filesystem would traverse before reaching the target.
pub(crate) fn link_relative(path: &Path) -> Result<PathBuf, String> {
    let mut result = PathBuf::new();
    let mut descended = false;
    for component in path.components() {
        match component {
            Component::CurDir => (),
            Component::ParentDir if !descended => result.push(".."),
            Component::Normal(name) => {
                result.push(relative(Path::new(name))?);
                descended = true;
            }
            _ => {
                return Err(format!(
                    "expected relative link path with leading traversal only: {}",
                    display(path)
                ))
            }
        }
    }
    Ok(result)
}

fn sensitive_component(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.trim_start_matches('.').split('.').next().unwrap_or("");
    matches!(
        stem,
        "env" | "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | "con" | "prn" | "aux" | "nul"
    ) || (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.len() == 4
        && stem.as_bytes()[3].is_ascii_digit()
        || matches!(
            name.as_str(),
            ".git"
                | ".svn"
                | ".hg"
                | ".ssh"
                | ".aws"
                | ".azure"
                | ".gnupg"
                | ".kube"
                | ".docker"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | ".htpasswd"
        )
        || [".pem", ".key", ".pfx", ".p12", ".ppk", ".jks", ".keystore"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || name
            .split(['.', '-', '_'])
            .any(|part| matches!(part, "secret" | "secrets" | "credential" | "credentials"))
}

#[cfg(windows)]
fn same_windows_name(left: &std::ffi::OsStr, right: &std::ffi::OsStr) -> bool {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CompareStringOrdinal(
            left: *const u16,
            left_len: i32,
            right: *const u16,
            right_len: i32,
            ignore_case: i32,
        ) -> i32;
    }

    if left == right {
        return true;
    }
    let left: Vec<_> = left.encode_wide().collect();
    let right: Vec<_> = right.encode_wide().collect();
    let (Ok(left_len), Ok(right_len)) = (i32::try_from(left.len()), i32::try_from(right.len()))
    else {
        return false;
    };
    // Both buffers remain valid for their explicit lengths during the call.
    unsafe { CompareStringOrdinal(left.as_ptr(), left_len, right.as_ptr(), right_len, 1) == 2 }
}

#[cfg(windows)]
pub(crate) fn link_strip_prefix<'a>(path: &'a Path, prefix: &Path) -> Option<&'a Path> {
    let mut path = path.components();
    for part in prefix.components() {
        let found = path.next()?;
        if !same_windows_name(found.as_os_str(), part.as_os_str()) {
            return None;
        }
    }
    Some(path.as_path())
}

#[cfg(not(windows))]
pub(crate) fn link_strip_prefix<'a>(path: &'a Path, prefix: &Path) -> Option<&'a Path> {
    path.strip_prefix(prefix).ok()
}

// Exact, project-root-relative conventions only. This list authorizes
// metadata checks for ordinary links, never project discovery or reading.
const CONVENTIONAL_SKILL_ROOTS: &[&str] = &[
    ".agents/skills",
    ".claude/skills",
    ".codex/skills",
    ".github/skills",
    ".cursor/skills",
    ".gemini/skills",
];

fn conventional_skill_suffix(path: &Path) -> Option<&Path> {
    CONVENTIONAL_SKILL_ROOTS
        .iter()
        .find_map(|root| path.strip_prefix(Path::new(root)).ok())
}

fn excluded_link_path(project: &Project, path: &Path) -> bool {
    project
        .exclusions()
        .iter()
        .any(|exclude| link_strip_prefix(path, exclude).is_some())
}

fn plain_link_metadata(path: &Path, allow_missing: bool) -> Result<Option<Metadata>, String> {
    let mut current = PathBuf::new();
    let mut metadata = None;
    let mut missing = false;
    for part in path.components() {
        if let Component::Normal(name) = part {
            relative(Path::new(name))?;
            if sensitive_component(name.to_str().ok_or("non-UTF-8 link path")?) {
                return Err("sensitive link path".into());
            }
        }
        #[cfg(windows)]
        if let Component::Prefix(prefix) = part {
            use std::path::Prefix;
            if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                return Err("trusted link path must use a local drive".into());
            }
        }
        match part {
            Component::ParentDir => {
                if !current.pop() {
                    return Err("link path escapes the filesystem root".into());
                }
            }
            _ => current.push(part),
        }
        if matches!(part, Component::Prefix(_)) || missing {
            continue;
        }
        let info = match fs::symlink_metadata(&current) {
            Ok(info) => info,
            Err(e) if allow_missing && e.kind() == std::io::ErrorKind::NotFound => {
                missing = true;
                continue;
            }
            Err(e) => return Err(format!("link path: {e}")),
        };
        if unsafe_metadata(&info) {
            return Err("unsafe symlink/reparse point in link path".into());
        }
        #[cfg(windows)]
        if let Component::Normal(name) = part {
            let canonical = current
                .canonicalize()
                .map_err(|e| format!("link path: {e}"))?;
            if !canonical
                .file_name()
                .is_some_and(|actual| same_windows_name(actual, name))
            {
                return Err("nonliteral name in link path".into());
            }
        }
        metadata = Some(info);
    }
    Ok(metadata.filter(|_| !missing))
}

#[derive(Default)]
pub(crate) struct LinkRoots(BTreeMap<PathBuf, LinkRoot>);

struct LinkRoot {
    mapped: Option<PathBuf>,
    physical: PathBuf,
}

impl LinkRoots {
    pub(crate) fn new(
        project: &Project,
        root_arg: &Path,
        values: &[String],
    ) -> Result<Self, String> {
        if values.is_empty() {
            return Ok(Self::default());
        }
        let supplied_root = std::path::absolute(root_arg).map_err(|e| e.to_string())?;
        plain_link_metadata(&supplied_root, false)?;
        let mut roots = BTreeMap::new();
        for value in values {
            let (alias, mapped) = value
                .split_once('=')
                .map_or((value.as_str(), None), |(a, p)| (a, Some(PathBuf::from(p))));
            let alias = link_relative(Path::new(alias))?;
            if !matches!(alias.components().next_back(), Some(Component::Normal(_))) {
                return Err("--link-root must name a specific directory".into());
            }
            let logical = project.root.join(&alias);
            if mapped.is_some()
                && plain_link_metadata(&logical, true)?.is_some_and(|metadata| !metadata.is_dir())
            {
                return Err("--link-root alias must name a directory".into());
            }
            let physical = mapped.as_deref().unwrap_or(&logical);
            if !physical.is_absolute()
                || (mapped.is_some()
                    && physical
                        .components()
                        .any(|part| part == Component::ParentDir))
            {
                return Err(
                    "--link-root mapping requires an absolute directory without traversal".into(),
                );
            }
            if !plain_link_metadata(physical, false)?.is_some_and(|metadata| metadata.is_dir()) {
                return Err("--link-root must name an existing directory".into());
            }
            let physical = physical.canonicalize().map_err(|e| e.to_string())?;
            if physical.parent().is_none() || link_strip_prefix(&project.root, &physical).is_some()
            {
                return Err("--link-root cannot authorize the filesystem root or the project and its ancestors".into());
            }
            if excluded_link_path(project, &alias)
                || link_strip_prefix(&physical, &project.root)
                    .is_some_and(|path| excluded_link_path(project, path))
            {
                return Err("--link-root cannot authorize an explicitly excluded directory".into());
            }
            if roots
                .get(&alias)
                .is_some_and(|old: &LinkRoot| old.mapped != mapped || old.physical != physical)
            {
                return Err("conflicting --link-root mappings".into());
            }
            roots.insert(alias, LinkRoot { mapped, physical });
        }
        Ok(Self(roots))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn covers(&self, path: &Path) -> bool {
        self.0.keys().any(|alias| path.starts_with(alias))
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let mut labels: Vec<_> = self
            .0
            .iter()
            .map(|(alias, root)| {
                let alias = display(alias);
                root.mapped
                    .as_ref()
                    .map_or(alias.clone(), |path| format!("{alias}={}", display(path)))
            })
            .collect();
        labels.sort();
        labels
    }

    pub(crate) fn check(&self, project: &Project, path: &Path) -> Option<Result<(), String>> {
        let (_, suffix, root) = self
            .0
            .iter()
            .filter_map(|(alias, root)| {
                path.strip_prefix(alias)
                    .ok()
                    .map(|suffix| (alias, suffix, root))
            })
            .max_by_key(|(alias, _, _)| alias.components().count())?;
        Some((|| {
            if blocked(suffix) || excluded_link_path(project, path) {
                return Err("excluded link path".into());
            }
            let logical = project.root.join(path);
            let physical = if let Some(mapped) = &root.mapped {
                if plain_link_metadata(&logical, true)?.is_some_and(|metadata| !metadata.is_file())
                {
                    return Err("mapped link path is not a plain file".into());
                }
                mapped.join(suffix)
            } else {
                logical
            };
            if !plain_link_metadata(&physical, false)?.is_some_and(|metadata| metadata.is_file()) {
                return Err("trusted link must point to a plain file".into());
            }
            // A final path check detects visible redirects, but does not pin the
            // directories against concurrent replacement between lookups.
            let resolved = physical.canonicalize().map_err(|e| e.to_string())?;
            if !link_strip_prefix(&resolved, &root.physical.join(suffix))
                .is_some_and(|rest| rest.as_os_str().is_empty())
            {
                return Err("trusted link target redirected from its authorized path".into());
            }
            if link_strip_prefix(&resolved, &project.root)
                .is_some_and(|path| excluded_link_path(project, path))
            {
                return Err("excluded link path".into());
            }
            Ok(())
        })())
    }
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

    pub(crate) fn conventional_skill_link(&self, path: &Path) -> bool {
        conventional_skill_suffix(path).is_some()
    }

    // This exception is only for validation of ordinary local links. Do not
    // call Project::read or change blocked(), metadata(), or inventory().
    pub(crate) fn check_conventional_skill_link(&self, path: &Path) -> Result<bool, String> {
        let path = relative(path)?;
        let suffix = conventional_skill_suffix(&path).ok_or("not a conventional skill link")?;
        if blocked(suffix) || in_archive(suffix) || excluded_link_path(self, &path) {
            return Err("excluded skill link path".into());
        }
        let logical = self.root.join(&path);
        if !plain_link_metadata(&logical, false)?.is_some_and(|metadata| metadata.is_file()) {
            return Err("skill link must point to a plain file".into());
        }
        let resolved = logical.canonicalize().map_err(|e| e.to_string())?;
        if !link_strip_prefix(&resolved, &logical).is_some_and(|rest| rest.as_os_str().is_empty())
            || link_strip_prefix(&resolved, &self.root)
                .is_none_or(|relative| excluded_link_path(self, relative))
        {
            return Err("skill link target redirected from its project path".into());
        }
        Ok(true)
    }

    // Report a policy restriction without probing a blocked target. Never
    // suggest granting explicit exclusions, secret paths or catalog routes.
    pub(crate) fn potentially_restricted_link(&self, path: &Path) -> bool {
        blocked(path)
            && !excluded_link_path(self, path)
            && !path
                .components()
                .any(|p| sensitive_component(&p.as_os_str().to_string_lossy()))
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
