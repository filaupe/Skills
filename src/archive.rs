//! Explicit in-place archives, declared by a managed archive catalog.
//! Read-only; no heuristic classification of documents, no file moves.
use crate::{
    markdown,
    scope::{self, Project},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const MAX_CATALOGS: usize = 256;
const MAX_ARCHIVES: usize = 20_000;

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize)]
pub(crate) struct ArchivePolicy {
    pub(crate) paths: BTreeSet<PathBuf>,
    pub(crate) catalogs: BTreeSet<PathBuf>,
    pub(crate) problems: Vec<String>,
}

impl ArchivePolicy {
    /// Each selected documentation scope (or its ancestor) may contain
    /// _archive/index.md with archive_in_place: true. Only its valid managed
    /// routes, including reachable archive child indexes, declare originals.
    /// Ordinary links outside the managed table never classify anything.
    pub(crate) fn discover(project: &Project) -> Self {
        let mut result = Self::default();
        let mut roots = BTreeSet::new();
        for selected in &project.scopes {
            for ancestor in selected.ancestors() {
                // Do not inspect a registry outside the selected project.
                let p = ancestor.join("_archive/index.md");
                if !project.is_excluded(&p) && project.root.join(&p).exists() {
                    roots.insert((ancestor.to_owned(), p));
                }
            }
        }
        for (base, catalog) in roots {
            if !project.visible_archive_catalog(&catalog) {
                continue;
            }
            let text = match project.read_unclassified(&catalog) {
                Ok(text) => text,
                Err(e) => {
                    result
                        .problems
                        .push(format!("archive catalog {}: {e}", scope::display(&catalog)));
                    continue;
                }
            };
            let (_, fields, _) = markdown::frontmatter(&text);
            let Some(flag) = fields.get("archive_in_place") else {
                continue;
            };
            if flag.as_bool() != Some(true) {
                if flag.as_bool() != Some(false) {
                    result.problems.push(format!(
                        "archive catalog {}: archive_in_place must be true or false",
                        scope::display(&catalog)
                    ));
                }
                continue;
            }
            let mut local = Self::default();
            let mut visiting = BTreeSet::new();
            local.visit(project, &base, &catalog, Some(text), &mut visiting, 0);
            if local.problems.is_empty() {
                // A registry may be found from a broader ancestor. Apply only
                // exact paths in the requested inventory; never widen scopes.
                result.paths.extend(
                    local
                        .paths
                        .into_iter()
                        .filter(|path| project.scopes.iter().any(|s| path.starts_with(s))),
                );
                result.catalogs.extend(local.catalogs);
            } else {
                // A malformed registry is not permission to omit documents.
                // Keep that whole registry inactive and report its failure.
                result.problems.extend(local.problems);
            }
        }
        result
    }

    fn visit(
        &mut self,
        project: &Project,
        base: &Path,
        catalog: &Path,
        text: Option<String>,
        visiting: &mut BTreeSet<PathBuf>,
        depth: usize,
    ) {
        let name = scope::display(catalog);
        if visiting.contains(catalog) {
            self.problems.push(format!("archive catalog {name}: cycle"));
            return;
        }
        if self.catalogs.contains(catalog) {
            self.problems
                .push(format!("archive catalog {name}: duplicate catalog route"));
            return;
        }
        if depth > 64 || self.catalogs.len() >= MAX_CATALOGS {
            self.problems.push("archive catalog limit exceeded".into());
            return;
        }
        self.catalogs.insert(catalog.to_owned());
        visiting.insert(catalog.to_owned());
        let text = match text
            .map(Ok)
            .unwrap_or_else(|| project.read_unclassified(catalog))
        {
            Ok(text) => text,
            Err(e) => {
                self.problems.push(format!("archive catalog {name}: {e}"));
                return;
            }
        };
        let doc = markdown::parse(&text);
        if !doc.problems.is_empty() {
            self.problems
                .push(format!("archive catalog {name}: invalid front matter"));
            return;
        }
        let Some(Ok(rows)) = doc.index else {
            self.problems.push(format!(
                "archive catalog {name}: valid managed index required"
            ));
            return;
        };
        for row in rows {
            let Ok(markdown::Target::Local { path, anchor }) =
                markdown::resolve(catalog, &row.target)
            else {
                self.problems.push(format!(
                    "archive catalog {name}: invalid local route on line {}",
                    row.line
                ));
                continue;
            };
            let valid = path.starts_with(base)
                && !project.is_excluded(&path)
                && project.metadata(&path).is_ok_and(|m| m.is_file());
            if !valid {
                self.problems.push(format!(
                    "archive catalog {name}: missing, unsafe or out-of-scope route on line {}",
                    row.line
                ));
                continue;
            }
            if scope::in_archive(&path) {
                // Original bytes remain unread; only index.md files inside
                // the designated archive tree are followed.
                if !scope::archive_original(&path) {
                    if !path.starts_with(base.join("_archive")) || !anchor.is_empty() {
                        self.problems.push(format!(
                            "archive catalog {name}: invalid child catalog on line {}",
                            row.line
                        ));
                    } else if !project.visible_archive_catalog(&path) {
                        self.problems.push(format!(
                            "archive catalog {name}: child catalog is ignored or unsafe on line {}",
                            row.line
                        ));
                    } else {
                        self.visit(project, base, &path, None, visiting, depth + 1);
                    }
                }
                continue;
            }
            // In-place archives are whole Markdown files. Never allow the
            // registry to hide a standard hub, instructions, or an entire
            // directory through a route, glob, or fragment.
            let reserved = path.file_name().is_some_and(|s| {
                matches!(
                    s.to_string_lossy().to_ascii_lowercase().as_str(),
                    "readme.md" | "index.md" | "agents.md"
                )
            });
            if reserved || !scope::markdown(&path) || !anchor.is_empty() {
                self.problems.push(format!("archive catalog {name}: in-place route must name a non-hub Markdown file on line {}", row.line));
                continue;
            }
            if self.paths.len() >= MAX_ARCHIVES {
                self.problems.push("in-place archive limit exceeded".into());
                break;
            }
            if !self.paths.insert(path.clone()) {
                self.problems.push(format!(
                    "archive catalog {name}: duplicate historical route {}",
                    scope::display(&path)
                ));
            }
        }
        visiting.remove(catalog);
    }
}
