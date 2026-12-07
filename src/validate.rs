use crate::markdown::{self, Document, Link, Target};
use crate::scope::{self, Project};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Limits {
    pub index_chars: usize,
    pub index_entries: usize,
    pub doc_chars: usize,
    pub max_issues: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            index_chars: 4000,
            index_entries: 40,
            doc_chars: 12000,
            max_issues: 100,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Issue {
    pub code: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_state: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Metrics {
    pub documents_in_scope: usize,
    pub indexes: usize,
    pub routes: usize,
    pub markdown_read: usize,
    pub archived_in_place: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ValidationContext {
    pub hub: String,
    pub scopes: Vec<String>,
    pub excludes: Vec<String>,
    #[serde(default)]
    pub link_roots: Vec<String>,
    pub allow_legacy: bool,
    pub index_chars: usize,
    pub index_entries: usize,
    pub doc_chars: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub diagnostic_schema: u32,
    pub context: ValidationContext,
    pub error_counts: BTreeMap<String, usize>,
    pub warning_counts: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::validation_delta::Comparison>,
    pub ok: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
    pub truncated: bool,
    pub metrics: Metrics,
}

pub struct Validator {
    project: Project,
    link_roots: scope::LinkRoots,
    hub: PathBuf,
    limits: Limits,
    allow_legacy: bool,
    coverage: BTreeSet<PathBuf>,
    archived_in_place: usize,
    documents: BTreeMap<PathBuf, Arc<Document>>,
    failed: BTreeSet<PathBuf>,
    indexes: BTreeSet<PathBuf>,
    active: BTreeSet<PathBuf>,
    routes: BTreeMap<PathBuf, PathBuf>,
    errors: BTreeSet<Issue>,
    warnings: BTreeSet<Issue>,
}

impl Validator {
    pub fn new(project: Project, hub: PathBuf, limits: Limits, allow_legacy: bool) -> Self {
        Self {
            project,
            link_roots: Default::default(),
            hub,
            limits,
            allow_legacy,
            coverage: BTreeSet::new(),
            archived_in_place: 0,
            documents: BTreeMap::new(),
            failed: BTreeSet::new(),
            indexes: BTreeSet::new(),
            active: BTreeSet::new(),
            routes: BTreeMap::new(),
            errors: BTreeSet::new(),
            warnings: BTreeSet::new(),
        }
    }

    pub(crate) fn with_link_roots(mut self, roots: scope::LinkRoots) -> Self {
        self.link_roots = roots;
        self
    }

    fn issue(
        &mut self,
        error: bool,
        code: &'static str,
        path: &Path,
        line: Option<usize>,
        message: impl Into<String>,
    ) {
        let issue = Issue {
            code: code.to_owned(),
            baseline_state: None,
            path: scope::display(path),
            line,
            message: message.into(),
        };
        if error {
            self.errors.insert(issue);
        } else {
            self.warnings.insert(issue);
        }
    }

    fn load(&mut self, path: &Path) -> Option<Arc<Document>> {
        if let Some(doc) = self.documents.get(path) {
            return Some(Arc::clone(doc));
        }
        if self.failed.contains(path) {
            return None;
        }
        match self.project.read(path) {
            Ok(text) => {
                let doc = Arc::new(markdown::parse(&text));
                for problem in &doc.problems {
                    self.issue(true, "invalid_metadata", path, None, problem);
                }
                if doc.index.is_none() && doc.chars > self.limits.doc_chars {
                    self.issue(
                        false,
                        "long_document",
                        path,
                        None,
                        format!(
                            "long document: {} characters (consider topical sections)",
                            doc.chars
                        ),
                    );
                }
                self.documents.insert(path.to_owned(), Arc::clone(&doc));
                Some(doc)
            }
            Err(error) => {
                self.failed.insert(path.to_owned());
                self.issue(true, "read_failure", path, None, error);
                None
            }
        }
    }

    fn check_link(&mut self, source: &Path, link: &Link, route: bool) -> Option<PathBuf> {
        let resolved = markdown::resolve(source, &link.target);
        if !route && !self.link_roots.is_empty() && !self.is_catalog_link(source, link) {
            let trusted = match markdown::resolve_trusted_link(source, &link.target) {
                Ok(Target::Local { path, anchor }) => self
                    .link_roots
                    .check(&self.project, &path)
                    .map(|result| result.map(|()| (path, anchor))),
                Err(e) if matches!(&resolved, Ok(Target::Local { path, .. }) if self.link_roots.covers(path)) => {
                    Some(Err(e))
                }
                _ => None,
            };
            match trusted {
                Some(Ok((path, anchor))) => {
                    let strict = matches!(&resolved, Ok(Target::Local { path, .. }) if self.project.metadata(path).is_ok());
                    if (!strict || self.project.is_archived(&path) || link.image)
                        && !anchor.is_empty()
                        && scope::markdown(&path)
                    {
                        self.issue(
                            false,
                            "unchecked_anchor",
                            source,
                            Some(link.line),
                            format!("anchor in trusted link target not checked: {}", link.target),
                        );
                    }
                    if !strict {
                        return None;
                    }
                }
                Some(Err(e)) => {
                    self.issue(
                        true,
                        "broken_link",
                        source,
                        Some(link.line),
                        format!("broken or unsafe link {}: {e}", link.target),
                    );
                    return None;
                }
                None => (),
            }
        }
        let (target, anchor) = match resolved {
            Ok(Target::External) => {
                if route {
                    self.issue(
                        true,
                        "external_route",
                        source,
                        Some(link.line),
                        "index route must be local",
                    );
                }
                return None;
            }
            Ok(Target::Local { path, anchor }) => (path, anchor),
            Err(e) => {
                self.issue(
                    true,
                    "invalid_link",
                    source,
                    Some(link.line),
                    format!("invalid local link {}: {e}", link.target),
                );
                return None;
            }
        };
        let metadata = match self.project.metadata(&target) {
            Ok(m) => m,
            Err(e) => {
                let restricted = !route
                    && !self.is_catalog_link(source, link)
                    && self.project.potentially_restricted_link(&target);
                let (code, message) = if restricted {
                    ("restricted_link", format!("link target not verified under the current policy: {}; operator authorization may be needed", link.target))
                } else {
                    (
                        "broken_link",
                        format!("broken or unsafe link {}: {e}", link.target),
                    )
                };
                self.issue(true, code, source, Some(link.line), message);
                return None;
            }
        };
        if route && !metadata.is_file() {
            self.issue(
                true,
                "invalid_route",
                source,
                Some(link.line),
                "index route must point to a file",
            );
            return None;
        }
        if route && !self.project.is_archive_catalog(source) && self.project.is_archived(&target) {
            self.issue(
                true,
                "archive_in_active_catalog",
                source,
                Some(link.line),
                "raw archive material must not be in the main catalog",
            );
            return None;
        }
        if route && !scope::markdown(&target) && !self.project.is_archive_catalog(source) {
            self.issue(
                true,
                "non_markdown_route",
                source,
                Some(link.line),
                "canonical routes must point to Markdown",
            );
            return None;
        }
        if route
            && scope::markdown(&target)
            && !self.project.is_archived(&target)
            && !self.coverage.contains(&target)
            && target != self.hub
        {
            self.issue(
                true,
                "route_outside_scope",
                source,
                Some(link.line),
                format!(
                    "route outside inventoried documentation scope: {}",
                    scope::display(&target)
                ),
            );
            return None;
        }
        if !anchor.is_empty()
            && scope::markdown(&target)
            && !self.project.is_archived(&target)
            && !link.image
        {
            if self.coverage.contains(&target) || target == self.hub || target == source {
                if let Some(doc) = self.load(&target) {
                    if !doc.anchors.contains(&anchor) {
                        self.issue(
                            true,
                            "missing_anchor",
                            source,
                            Some(link.line),
                            format!("anchor not found: {}", link.target),
                        );
                    }
                }
            } else {
                self.issue(
                    false,
                    "unchecked_anchor",
                    source,
                    Some(link.line),
                    format!(
                        "anchor outside documentation scope not checked: {}",
                        link.target
                    ),
                );
            }
        }
        Some(target)
    }

    fn is_catalog_link(&self, source: &Path, link: &Link) -> bool {
        !link.image
            && self
                .documents
                .get(source)
                .and_then(|doc| doc.index.as_ref())
                .and_then(|index| index.as_ref().ok())
                .is_some_and(|rows| {
                    rows.binary_search_by_key(&link.line, |row| row.line)
                        .is_ok_and(|row| rows[row].target == link.target)
                })
    }

    fn visit(&mut self, path: &Path, depth: usize) {
        if self.active.contains(path) {
            self.issue(true, "index_cycle", path, None, "index cycle");
            return;
        }
        if self.indexes.contains(path) {
            return;
        }
        if depth > 64 {
            self.issue(
                true,
                "index_nesting_limit",
                path,
                None,
                "index nesting limit exceeded",
            );
            return;
        }
        let Some(doc) = self.load(path) else { return };
        self.indexes.insert(path.to_owned());
        self.active.insert(path.to_owned());
        let schema = doc
            .metadata
            .get("documentation_schema")
            .and_then(markdown::scalar);
        if path == self.hub {
            if schema.as_deref() != Some("2")
                && !(self.allow_legacy
                    && (!doc.metadata.contains_key("documentation_schema")
                        || schema.as_deref() == Some("1")))
            {
                self.issue(
                    true,
                    "invalid_schema",
                    path,
                    None,
                    "hub requires documentation_schema: 2 (future schemas are not downgraded)",
                );
            }
        } else if doc.metadata.contains_key("documentation_schema") {
            self.issue(
                true,
                "misplaced_schema",
                path,
                None,
                "documentation_schema is allowed only in the hub",
            );
        }
        if doc.chars > self.limits.index_chars {
            self.issue(
                false,
                "long_index",
                path,
                None,
                format!(
                    "long index: {} characters (recommended {})",
                    doc.chars, self.limits.index_chars
                ),
            );
        }
        match &doc.index {
            Some(Ok(rows)) => {
                if rows.len() > self.limits.index_entries {
                    self.issue(
                        false,
                        "large_index",
                        path,
                        None,
                        format!(
                            "index has {} entries (recommended {})",
                            rows.len(),
                            self.limits.index_entries
                        ),
                    );
                }
                for link in rows {
                    let Some(target) = self.check_link(path, link, true) else {
                        continue;
                    };
                    if self.project.is_archived(&target) || !scope::markdown(&target) {
                        continue;
                    }
                    if self.routes.contains_key(&target) {
                        self.issue(
                            true,
                            "duplicate_route",
                            path,
                            Some(link.line),
                            format!("duplicate route: {}", scope::display(&target)),
                        );
                    } else {
                        self.routes.insert(target.clone(), path.to_owned());
                    }
                    if let Some(child) = self.load(&target) {
                        if child.index.is_some() || target == self.hub {
                            self.visit(&target, depth + 1);
                        }
                    }
                }
            }
            Some(Err(e)) => self.issue(true, "invalid_index", path, None, e),
            None => self.issue(
                true,
                "missing_index",
                path,
                None,
                "missing doc-atlas:index block",
            ),
        }
        self.active.remove(path);
    }

    pub fn run(mut self) -> Report {
        let inventory = self.project.inventory(true);
        self.archived_in_place = inventory.archived_paths.len();
        self.coverage = inventory.paths;
        for problem in inventory.problems {
            let code = if problem.starts_with("archive catalog")
                || problem.starts_with("in-place archive")
            {
                "invalid_archive_catalog"
            } else {
                "inventory_failure"
            };
            self.issue(true, code, Path::new(""), None, problem);
        }
        let hub = self.hub.clone();
        self.visit(&hub, 0);
        let paths: Vec<_> = self.coverage.iter().cloned().collect();
        for path in paths {
            if let Some(doc) = self.load(&path) {
                // Root discovery files have their own links to the hub and need no route back.
                let entrypoint = path == Path::new("AGENTS.md") || path == Path::new("README.md");
                if !entrypoint && !self.indexes.contains(&path) && !self.routes.contains_key(&path)
                {
                    self.issue(
                        true,
                        "unindexed_document",
                        &path,
                        None,
                        "document is not indexed",
                    );
                }
                if !self.indexes.contains(&path)
                    && doc.metadata.contains_key("documentation_schema")
                {
                    self.issue(
                        true,
                        "misplaced_schema",
                        &path,
                        None,
                        "documentation_schema is allowed only in the hub",
                    );
                }
                if !self.indexes.contains(&path) && doc.index.is_some() {
                    self.issue(
                        true,
                        "unreachable_index",
                        &path,
                        None,
                        "index is not reachable from the hub",
                    );
                }
                for link in &doc.links {
                    self.check_link(&path, link, false);
                }
            }
        }
        let mut ids = BTreeMap::<String, PathBuf>::new();
        let mut deps = Vec::<(PathBuf, String)>::new();
        let docs: Vec<_> = self
            .documents
            .iter()
            .map(|(p, d)| (p.clone(), Arc::clone(d)))
            .collect();
        for (path, doc) in docs {
            for warning in crate::metadata::warnings(&self.project, &doc.metadata) {
                self.issue(false, "optional_metadata", &path, None, warning);
            }
            if let Some(value) = doc.metadata.get("id") {
                if let Some(id) = markdown::scalar(value) {
                    if let Some(first) = ids.get(&id) {
                        self.issue(
                            true,
                            "duplicate_id",
                            &path,
                            None,
                            format!("duplicate id {id}: {}", scope::display(first)),
                        );
                    } else {
                        ids.insert(id, path.clone());
                    }
                } else {
                    self.issue(true, "invalid_id", &path, None, "invalid id");
                }
            }
            if let Some(value) = doc.metadata.get("depends_on") {
                if let Value::Sequence(sequence) = value {
                    for value in sequence {
                        if let Some(id) = markdown::scalar(value) {
                            deps.push((path.clone(), id));
                        } else {
                            self.issue(
                                true,
                                "invalid_dependency",
                                &path,
                                None,
                                "invalid depends_on entry",
                            );
                        }
                    }
                } else if !value.is_null() {
                    self.issue(
                        true,
                        "invalid_dependency",
                        &path,
                        None,
                        "depends_on must be a YAML sequence",
                    );
                }
            }
        }
        for (path, id) in deps {
            if !ids.contains_key(&id) {
                self.issue(
                    true,
                    "missing_dependency",
                    &path,
                    None,
                    format!("missing dependency: {id}"),
                );
            }
        }
        // Check discovery without requiring either root README or AGENTS to exist.
        for name in ["AGENTS.md", "README.md"] {
            let path = Path::new(name);
            if path == hub || !self.project.root.join(path).exists() {
                continue;
            }
            match self.project.read(path) {
                Ok(text) => {
                    let doc = markdown::parse(&text);
                    let points_to_hub = doc.links.iter().any(|link| {
                        matches!(markdown::resolve(path, &link.target), Ok(Target::Local { path, .. }) if path == hub)
                    });
                    if !points_to_hub {
                        self.issue(
                            false,
                            "missing_hub_link",
                            path,
                            None,
                            "no direct link to the documentation hub",
                        );
                    }
                }
                Err(e) => self.issue(false, "discovery_read_failure", path, None, e),
            }
        }
        fn counts(issues: &BTreeSet<Issue>) -> BTreeMap<String, usize> {
            let mut m = BTreeMap::new();
            for i in issues {
                *m.entry(i.code.clone()).or_default() += 1;
            }
            m
        }
        let error_counts = counts(&self.errors);
        let warning_counts = counts(&self.warnings);
        let mut scopes: Vec<_> = self
            .project
            .scopes
            .iter()
            .map(|p| scope::display(p))
            .collect();
        scopes.sort();
        scopes.dedup();
        let mut excludes: Vec<_> = self
            .project
            .exclusions()
            .iter()
            .map(|p| scope::display(p))
            .collect();
        excludes.sort();
        excludes.dedup();
        let context = ValidationContext {
            hub: scope::display(&self.hub),
            scopes,
            excludes,
            link_roots: self.link_roots.labels(),
            allow_legacy: self.allow_legacy,
            index_chars: self.limits.index_chars,
            index_entries: self.limits.index_entries,
            doc_chars: self.limits.doc_chars,
        };
        let error_count = self.errors.len();
        let warning_count = self.warnings.len();
        let max = self.limits.max_issues;
        let errors: Vec<_> = self.errors.into_iter().take(max).collect();
        let warnings: Vec<_> = self
            .warnings
            .into_iter()
            .take(max.saturating_sub(errors.len()))
            .collect();
        Report {
            diagnostic_schema: 1,
            context,
            error_counts,
            warning_counts,
            comparison: None,
            ok: error_count == 0,
            error_count,
            warning_count,
            truncated: errors.len() + warnings.len() < error_count + warning_count,
            errors,
            warnings,
            metrics: Metrics {
                documents_in_scope: self.coverage.len(),
                indexes: self.indexes.len(),
                routes: self.routes.len(),
                markdown_read: self.documents.len(),
                archived_in_place: self.archived_in_place,
            },
        }
    }
}
