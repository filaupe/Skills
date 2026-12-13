//! Read-only preflight for a DocAtlas adoption or update.
use crate::{find, markdown, scope, validate};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const GUIDE_VERSION: u32 = 6;
const START: &str = "<!-- doc-atlas:agents -->";
const END: &str = "<!-- /doc-atlas:agents -->";
const VERSION: &str = "<!-- doc-atlas:guide-version: ";
const DEFAULT_HUB: &str = "docs/README.md";

pub(crate) fn client_status(root: &Path, mut result: Value, client: &str) -> Result<Value, String> {
    if !matches!(client, "codex" | "claude" | "antigravity") {
        return Err("invalid client".into());
    }
    let _ = root;
    let guide_status = result["agents"].as_str().unwrap_or("unchecked").to_owned();
    let docs_ok = result["schema"] == "valid"
        && result["hub_status"] == "valid"
        && result["readme"] == "integrated";
    result["documentation_status"] = json!(if docs_ok {
        "current"
    } else {
        "needs_attention"
    });
    result["client"] = json!(client);
    result["client_guide_status"] = json!(guide_status);
    result["client_availability"] = json!("unknown");
    if client == "claude" {
        let blocked = result["status"] == "blocked"
            || matches!(
                guide_status.as_str(),
                "unreadable" | "conflicting_markers" | "future_version"
            )
            || matches!(
                result["schema"].as_str(),
                Some("unchecked" | "invalid" | "future")
            );
        let status = if blocked {
            "blocked"
        } else if docs_ok && guide_status == "current" {
            "up_to_date"
        } else {
            "needs_setup"
        };
        result["status"] = json!(status);
        result["changes_required"] = json!(status != "up_to_date");
    }
    Ok(result)
}

struct Guide<'a> {
    version: Option<u32>,
    body: &'a str,
    legacy_duplicate: bool,
}

fn managed_guide(text: &str) -> Result<Option<Guide<'_>>, ()> {
    let (body_offset, _, _) = markdown::frontmatter(text);
    let mut start = None;
    let mut end = None;
    let mut version = None;
    for (event, range) in
        Parser::new_ext(&text[body_offset..], markdown::options()).into_offset_iter()
    {
        let (Event::Html(html) | Event::InlineHtml(html)) = event else {
            continue;
        };
        let marker = html.trim();
        let Some(comment) = marker.strip_prefix("<!--").map(str::trim_start) else {
            continue;
        };
        if comment.starts_with("doc-atlas:agents") {
            if marker != START || start.is_some() || end.is_some() {
                return Err(());
            }
            start = Some(body_offset + range.end);
        } else if comment.starts_with("/doc-atlas:agents") {
            if marker != END || start.is_none() || end.is_some() {
                return Err(());
            }
            end = Some(body_offset + range.start);
        } else if comment.starts_with("doc-atlas:guide-version") {
            if start.is_none() || end.is_some() || version.is_some() {
                return Err(());
            }
            version = Some(
                marker
                    .strip_prefix(VERSION)
                    .and_then(|v| v.strip_suffix(" -->"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or(())?,
            );
        }
    }
    match (start, end) {
        (None, None) => Ok(None),
        (Some(start), Some(end)) if start <= end => Ok(Some(Guide {
            version,
            body: &text[start..end],
            legacy_duplicate: legacy_guide(&text[body_offset..start]) || legacy_guide(&text[end..]),
        })),
        _ => Err(()),
    }
}

fn legacy_guide(text: &str) -> bool {
    let mut code_block = false;
    let words = Parser::new_ext(text, markdown::options())
        .filter_map(|event| {
            match event {
                Event::Start(Tag::CodeBlock(_)) => code_block = true,
                Event::End(TagEnd::CodeBlock) => code_block = false,
                Event::Text(text) if !code_block => return Some(find::normalize(&text)),
                _ => (),
            }
            None
        })
        .collect::<Vec<_>>()
        .join(" ");
    // These are distinctive phrases from the known pre-marker guide.
    [
        "como indice documental unico",
        "escolha o assunto no indice",
        "consulte relacionados e acervos somente quando necessarios",
        "atualize esta secao somente quando mudar a politica documental",
    ]
    .iter()
    .all(|phrase| words.contains(phrase))
}

fn links_from(text: &str, source: &Path) -> Vec<(PathBuf, String)> {
    markdown::parse(text)
        .links
        .into_iter()
        .filter(|link| !link.image)
        .filter_map(|link| match markdown::resolve(source, &link.target) {
            Ok(markdown::Target::Local { path, anchor }) if scope::markdown(&path) => {
                Some((path, anchor))
            }
            _ => None,
        })
        .collect()
}

fn negates_action(words: &str, verbs: &[&str]) -> bool {
    ["nao ", "nunca ", "never ", "do not ", "don t ", "avoid "]
        .iter()
        .any(|prefix| {
            words.match_indices(prefix).any(|(start, _)| {
                (start == 0 || words[..start].ends_with(' '))
                    && words[start + prefix.len()..]
                        .split_whitespace()
                        .next()
                        .is_some_and(|verb| verbs.contains(&verb))
            })
        })
}

fn current_guide(
    text: &str,
    source: &Path,
    points_to_hub: impl Fn(&(PathBuf, String)) -> bool,
) -> bool {
    let mut required = false;
    let mut routing = false;
    let mut fallback = false;
    let mut exceptions = false;
    for (event, range) in Parser::new_ext(text, markdown::options()).into_offset_iter() {
        if !matches!(event, Event::Start(Tag::Item)) {
            continue;
        }
        let item = &text[range];
        let words = find::normalize(item);
        let any = |terms: &[&str]| words.split_whitespace().any(|word| terms.contains(&word));
        if ["mesma chamada", "same call", "one call", "single call"]
            .iter()
            .any(|phrase| words.contains(phrase))
        {
            let mentions = markdown::parse(item).code_mentions;
            if ["queries", "symbols", "changed", "audit_index"]
                .into_iter()
                .all(|name| mentions.iter().any(|(_, mention)| mention == name))
            {
                if negates_action(
                    &words,
                    &[
                        "agrupe",
                        "agrupar",
                        "batch",
                        "batching",
                        "group",
                        "grouping",
                        "combine",
                        "combining",
                    ],
                ) {
                    return false;
                }
                routing = true;
            }
        }
        let Some((label, body)) = item.split_once(':') else {
            continue;
        };
        let label = find::normalize(label);
        match label.as_str() {
            "obrigatorio" | "obrigatoria" | "obrigatoriedade" | "mandatory" | "required" => {
                let first_call = [
                    "chame primeiro project context",
                    "chame project context primeiro",
                    "use primeiro project context",
                    "use project context primeiro",
                    "call project context first",
                    "call project context on the docatlas mcp server first",
                    "use project context first",
                    "first call project context",
                    "first use project context",
                    "use project context as the first",
                    "use project context como primeira",
                ]
                .iter()
                .any(|phrase| words.contains(phrase));
                let negated = negates_action(&words, &["chame", "use", "call", "calling", "using"]);
                let mixed = [
                    "codigo docs",
                    "codigo e documentacao",
                    "code and docs",
                    "code docs",
                    "code and documentation",
                ]
                .iter()
                .any(|phrase| words.contains(phrase));
                let several_files = [
                    "varios arquivos",
                    "multiplos arquivos",
                    "multiple files",
                    "several files",
                ]
                .iter()
                .any(|phrase| words.contains(phrase));
                required |= first_call
                    && !negated
                    && mixed
                    && several_files
                    && any(&[
                        "desconhecido",
                        "desconhecidos",
                        "desconhecida",
                        "desconhecidas",
                        "unknown",
                        "unfamiliar",
                    ])
                    && any(&["impacto", "impact"])
                    && any(&["auditoria", "audit", "audits"])
                    && markdown::parse(body)
                        .code_mentions
                        .iter()
                        .any(|(_, item)| item == "project_context");
            }
            "fallback" | "fallback obrigatorio" | "mandatory fallback" | "required fallback" => {
                if any(&["mcp"])
                    && markdown::parse(body).code_mentions.iter().any(|(_, item)| {
                        item == "docatlas context" || item.starts_with("docatlas context ")
                    })
                {
                    if negates_action(
                        &words,
                        &[
                            "use", "usar", "using", "execute", "executar", "run", "running",
                        ],
                    ) {
                        return false;
                    }
                    fallback |= links_from(body, source).iter().any(&points_to_hub);
                }
            }
            "excecoes" | "exceptions" => {
                exceptions |= any(&["geral", "gerais", "general"])
                    && any(&[
                        "conhecido",
                        "conhecidos",
                        "conhecida",
                        "conhecidas",
                        "known",
                    ])
                    && any(&["suficiente", "sufficient", "enough"]);
            }
            _ => (),
        }
    }
    required && routing && fallback && exceptions
}

fn optional_read(project: &scope::Project, path: &Path) -> Result<Option<String>, String> {
    if project.is_excluded(path) || scope::in_archive(path) {
        return Err("path excluded from setup inspection".into());
    }
    let mut current = project.root.clone();
    for part in path.components() {
        current.push(part);
        match current.symlink_metadata() {
            Ok(meta) if !scope::unsafe_metadata(&meta) => (),
            Ok(_) => return Err("unsafe path in setup inspection".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
    }
    project.read(path).map(Some)
}

pub(crate) fn check_with_policy(
    root: &Path,
    index: Option<&Path>,
    scopes: &[PathBuf],
    policy: &crate::mcp_link_policy::LinkPolicy,
    cache: Option<&validate::Cache>,
    client: Option<&str>,
) -> Result<Value, String> {
    let roots = policy.load()?;
    let mut result = check(root, index, scopes, &roots, cache, client, false).map_err(|e| {
        if roots.is_empty() {
            e
        } else {
            "MCP setup validation failed under the configured link policy".into()
        }
    })?;
    result["link_policy"] = json!(if roots.is_empty() { "absent" } else { "active" });
    // Physical mappings are private and must not appear in MCP responses.
    if !roots.is_empty() {
        result
            .as_object_mut()
            .expect("setup status object")
            .remove("link_roots");
    }
    Ok(result)
}

pub(crate) fn check_with_link_roots(
    root: &Path,
    index: Option<&Path>,
    scopes: &[PathBuf],
    trusted_roots: &[String],
    client: Option<&str>,
) -> Result<Value, String> {
    check(root, index, scopes, trusted_roots, None, client, false)
}

/// Check just the protocol and its entry points, including before schema migration.
pub(crate) fn guide_status(root: &Path, index: &Path, client: &str) -> Result<Value, String> {
    check(root, Some(index), &[], &[], None, Some(client), true)
}

fn check(
    root: &Path,
    index: Option<&Path>,
    scopes: &[PathBuf],
    trusted_roots: &[String],
    cache: Option<&validate::Cache>,
    client: Option<&str>,
    integration_only: bool,
) -> Result<Value, String> {
    let project = scope::Project::new(root, &[], &[])?;
    let link_roots = scope::LinkRoots::new(&project, root, trusted_roots)?;
    let link_root_labels = link_roots.labels();
    let agents_path = Path::new(if client == Some("claude") {
        "CLAUDE.md"
    } else {
        "AGENTS.md"
    });
    let agents = optional_read(&project, agents_path).map(|text| {
        text.map(|text| {
            if client == Some("claude") {
                text.replace("doc-atlas:claude", "doc-atlas:agents")
            } else {
                text
            }
        })
    });
    let guide = match &agents {
        Ok(Some(agents)) => managed_guide(agents),
        _ => Ok(None),
    };
    let guide_links = match &guide {
        Ok(Some(guide)) => links_from(guide.body, agents_path),
        _ => Vec::new(),
    };
    let hub_candidates = guide_links
        .iter()
        .map(|(path, _)| path)
        .collect::<BTreeSet<_>>();
    let hub = if let Some(path) = index {
        scope::relative(path)?
    } else {
        match hub_candidates.len() {
            0 => PathBuf::from(DEFAULT_HUB),
            1 => hub_candidates.first().expect("one candidate").to_path_buf(),
            _ => {
                return Ok(json!({
                    "status":"blocked", "changes_required":true, "schema":"unchecked",
                    "hub":null, "hub_status":"unchecked", "agents":"ambiguous_hub", "readme":"unchecked",
                    "link_roots":link_root_labels,
                }));
            }
        }
    };
    if !scope::markdown(&hub) {
        return Err("index must be a project-relative Markdown file".into());
    }
    let hub_content = optional_read(&project, &hub);
    let hub_doc = hub_content
        .as_ref()
        .ok()
        .and_then(Option::as_deref)
        .map(markdown::parse);
    let schema = match (&hub_content, &hub_doc) {
        (Ok(None), _) => "missing",
        (Err(_), _) => "unchecked",
        (_, Some(doc)) if doc.problems.is_empty() => {
            let field = doc.metadata.get("documentation_schema");
            match field.and_then(markdown::scalar).as_deref() {
                Some("2") => "valid",
                Some("1") => "legacy",
                None if field.is_none() => "legacy",
                Some(value) if value.parse::<u64>().is_ok_and(|v| v > 2) => "future",
                _ => "invalid",
            }
        }
        _ => "invalid",
    };
    let points_to_hub = |(path, anchor): &(PathBuf, String)| {
        path == &hub
            && (anchor.is_empty()
                || hub_doc
                    .as_ref()
                    .is_some_and(|doc| doc.anchors.contains(anchor)))
    };
    let agents_status = match (&agents, &guide) {
        (Err(_), _) => "unreadable",
        (Ok(None), _) => "missing_file",
        (_, Err(_)) => "conflicting_markers",
        (_, Ok(None)) => "missing_guide",
        (_, Ok(Some(guide))) => match guide.version {
            Some(v) if v > GUIDE_VERSION => "future_version",
            Some(GUIDE_VERSION) if guide.legacy_duplicate => "duplicate_legacy_guide",
            Some(GUIDE_VERSION) if current_guide(guide.body, agents_path, points_to_hub) => {
                "current"
            }
            Some(GUIDE_VERSION) => "incomplete_guide",
            _ => "outdated",
        },
    };
    let readme_path = Path::new("README.md");
    // A README that is itself the hub already serves as the entry point.
    let readme_status = match optional_read(&project, readme_path) {
        Ok(Some(text))
            if hub == readme_path || links_from(&text, readme_path).iter().any(points_to_hub) =>
        {
            "integrated"
        }
        Ok(Some(_)) => "missing_link",
        Ok(None) => "missing_file",
        Err(_) => "unreadable",
    };
    let blocked = matches!(
        agents_status,
        "unreadable" | "conflicting_markers" | "future_version"
    ) || readme_status == "unreadable"
        || matches!(schema, "unchecked" | "invalid" | "future");
    if integration_only {
        let usable = hub_content
            .as_ref()
            .ok()
            .and_then(Option::as_deref)
            .is_some_and(|text| !text.trim().is_empty());
        let status = if blocked || !usable {
            "blocked"
        } else if agents_status == "current" && readme_status == "integrated" {
            "current"
        } else {
            "needs_setup"
        };
        return Ok(json!({"integration_status": status, "client": client,
            "client_guide_status": agents_status, "readme": readme_status,
            "hub": scope::display(&hub), "documentation_status": "unchecked"}));
    }
    let mut report = None;
    let hub_status = match &hub_doc {
        None if hub_content.is_err() => "unreadable",
        None => "missing",
        Some(doc) if !matches!(doc.index, Some(Ok(_))) => "invalid",
        Some(_) if blocked || schema != "valid" => "unchecked",
        Some(_) => {
            let fallback = [hub.parent().unwrap_or(Path::new("")).to_owned()];
            let scopes = if scopes.is_empty() { &fallback } else { scopes };
            let project = scope::Project::new(&project.root, scopes, &[])?;
            if !project.scopes.iter().any(|scope| hub.starts_with(scope)) {
                "outside_scope"
            } else if !project
                .authorized_files(&BTreeSet::from([hub.clone()]))
                .paths
                .contains(&hub)
            {
                "ignored_or_unsafe"
            } else {
                let result = validate::Validator::new(
                    project,
                    hub.clone(),
                    validate::Limits {
                        max_issues: 0,
                        ..Default::default()
                    },
                    false,
                )
                .with_link_roots(link_roots)
                .with_cache(cache)
                .run();
                let status = if result.ok { "valid" } else { "invalid" };
                report = Some(result);
                status
            }
        }
    };
    let current = !blocked
        && hub_status == "valid"
        && agents_status == "current"
        && readme_status == "integrated";
    let status = if blocked {
        "blocked"
    } else if current {
        "up_to_date"
    } else {
        "needs_setup"
    };
    let mut result = json!({
        "status": status,
        "changes_required": !current,
        "schema": schema,
        "hub": scope::display(&hub),
        "hub_status": hub_status,
        "agents": agents_status,
        "readme": readme_status,
        "link_roots": link_root_labels,
    });
    if let Some(report) = report {
        if let Some(status) = &report.validation_cache {
            if cache.is_none()
                || status.mode != "full"
                || std::env::var_os("DOCATLAS_VALIDATION_CACHE_DIR").is_some()
            {
                result["validation_cache"] = json!(status);
            }
        }
        result["error_count"] = json!(report.error_count);
        result["warning_count"] = json!(report.warning_count);
        result["warning_counts"] = json!(report.warning_counts);
        result["restricted_link_count"] = json!(report
            .error_counts
            .get("restricted_link")
            .copied()
            .unwrap_or(0));
        if !report.ok {
            result["error_counts"] = json!(report.error_counts);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_specific_projection_preserves_blocked_inspection() {
        let result = client_status(
            Path::new("."),
            json!({
                "status": "blocked", "schema": "valid", "hub_status": "valid",
                "readme": "unreadable", "agents": "current"
            }),
            "claude",
        )
        .unwrap();
        assert_eq!(result["status"], "blocked");
        assert_eq!(result["documentation_status"], "needs_attention");
        assert_eq!(result["changes_required"], true);
    }
}
