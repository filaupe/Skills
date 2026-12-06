//! Bounded syntax-only inspection. No compilation, code execution, language
//! servers, dependency resolution or implicit filesystem traversal.
use crate::scope::{self, Project};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};
use tree_sitter::{Language, Node, Parser};
const MAX_FILES: usize = 32;
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_NODES: usize = 150_000;
const MAX_ITEMS: usize = 300;

fn grammar(path: &Path) -> Option<(&'static str, Language)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "cs" => ("csharp", tree_sitter_c_sharp::LANGUAGE.into()),
        "ts" | "mts" | "cts" => (
            "typescript",
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        ),
        "tsx" => ("tsx", tree_sitter_typescript::LANGUAGE_TSX.into()),
        "js" | "jsx" | "mjs" | "cjs" => ("javascript", tree_sitter_javascript::LANGUAGE.into()),
        "py" | "pyi" => ("python", tree_sitter_python::LANGUAGE.into()),
        "rs" => ("rust", tree_sitter_rust::LANGUAGE.into()),
        _ => return None,
    })
}
pub fn supported(path: &Path) -> bool {
    grammar(path).is_some()
}

#[derive(Debug, Serialize, Clone)]
pub struct Symbol {
    pub name: String,
    pub qualified_name: String,
    pub kind: String,
    pub start_line: usize,
    pub end_line: usize,
}
#[derive(Debug, Serialize)]
pub struct Import {
    pub syntax: String,
    pub line: usize,
}
#[derive(Debug, Serialize)]
pub struct CodeFile {
    pub path: String,
    pub language: String,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<Import>,
    pub parse_errors: bool,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
pub struct CodeReport {
    pub files: Vec<CodeFile>,
    pub unavailable: Vec<String>,
    pub incomplete: bool,
}

fn label(n: Node<'_>, text: &str) -> Option<String> {
    let n = n.child_by_field_name("name").or_else(|| {
        if n.kind() == "impl_item" {
            n.child_by_field_name("type")
        } else {
            None
        }
    })?;
    let raw = n.utf8_text(text.as_bytes()).ok()?.trim();
    if raw.is_empty() || raw.chars().any(char::is_control) || raw.chars().count() > 160 {
        return None;
    }
    Some(raw.to_owned())
}
fn declaration(n: Node<'_>) -> Option<&'static str> {
    Some(match n.kind() {
        "class_declaration" | "class_definition" => "class",
        "interface_declaration" => "interface",
        "struct_declaration" | "struct_item" | "record_declaration" => "struct",
        "enum_declaration" | "enum_item" => "enum",
        "trait_item" => "trait",
        "type_alias_declaration" | "type_item" => "type",
        "namespace_declaration" | "file_scoped_namespace_declaration" | "mod_item" => "namespace",
        "impl_item" => "impl",
        "function_declaration"
        | "generator_function_declaration"
        | "function_definition"
        | "function_item" => "function",
        "method_declaration"
        | "method_definition"
        | "constructor_declaration"
        | "local_function_statement" => "method",
        "property_declaration" => "property",
        "variable_declarator"
            if n.child_by_field_name("value").is_some_and(|v| {
                matches!(
                    v.kind(),
                    "arrow_function" | "function_expression" | "generator_function"
                )
            }) =>
        {
            "function"
        }
        _ => return None,
    })
}
fn import_node(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "using_directive"
            | "import_statement"
            | "import_from_statement"
            | "use_declaration"
            | "extern_crate_declaration"
    ) || (n.kind() == "export_statement" && n.child_by_field_name("source").is_some())
}
fn qualified(n: Node<'_>, name: &str, text: &str) -> String {
    let mut parts = vec![name.to_owned()];
    let mut p = n.parent();
    for _ in 0..32 {
        let Some(parent) = p else { break };
        if declaration(parent).is_some() {
            if let Some(s) = label(parent, text) {
                parts.push(s);
            }
        }
        p = parent.parent();
    }
    parts.reverse();
    parts.join(".")
}
fn parse(path: &Path, text: &str, limit: usize) -> Result<CodeFile, String> {
    let (lang, grammar) = grammar(path).ok_or("unsupported source language")?;
    let mut parser = Parser::new();
    parser.set_language(&grammar).map_err(|e| e.to_string())?;
    let tree = parser.parse(text, None).ok_or("source parse failed")?;
    let root = tree.root_node();
    let mut symbols = Vec::new();
    let mut imports = Vec::new();
    let mut stack = vec![root];
    let mut count = 0usize;
    let mut truncated = false;
    while let Some(node) = stack.pop() {
        count += 1;
        if count > MAX_NODES {
            truncated = true;
            break;
        }
        if let Some(kind) = declaration(node) {
            if let Some(name) = label(node, text) {
                if symbols.len() < limit.min(MAX_ITEMS) {
                    symbols.push(Symbol {
                        name: name.clone(),
                        qualified_name: qualified(node, &name, text),
                        kind: kind.into(),
                        start_line: node.start_position().row + 1,
                        end_line: node.end_position().row + 1,
                    });
                } else {
                    truncated = true
                }
            }
        }
        if import_node(node) {
            if imports.len() < limit.min(MAX_ITEMS) {
                let target = node.child_by_field_name("source").unwrap_or(node);
                if let Ok(s) = target.utf8_text(text.as_bytes()) {
                    let compact = s.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !compact.is_empty() {
                        imports.push(Import {
                            syntax: scope::clip(&compact, 240).0.to_owned(),
                            line: node.start_position().row + 1,
                        });
                    }
                }
            } else {
                truncated = true
            }
        }
        // Descend only through actual syntax nodes. Comments and literal strings
        // never produce declarations merely because they contain code-looking text.
        let mut cursor = node.walk();
        let children: Vec<_> = node.named_children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    Ok(CodeFile {
        path: scope::display(path),
        language: lang.into(),
        symbols,
        imports,
        parse_errors: root.has_error(),
        truncated,
    })
}

/// Exact requested files only; traverse ancestors to honor gitignore/.ignore
/// rules, reject symlinks and reparse points, and avoid reading unrelated code.
pub fn inspect(project: &Project, files: &[PathBuf], limit: usize) -> Result<CodeReport, String> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err("provide 1 to 32 source files".into());
    }
    if !(1..=MAX_ITEMS).contains(&limit) {
        return Err("limit must be 1 to 300".into());
    }
    let requested: BTreeSet<_> = files
        .iter()
        .map(|p| {
            let path = scope::relative(p)?;
            if !supported(&path) || project.is_excluded(&path) || scope::in_archive(&path) {
                return Err(format!(
                    "unsupported or excluded source path: {}",
                    scope::display(&path)
                ));
            }
            Ok(path)
        })
        .collect::<Result<_, String>>()?;
    let paths = project.authorized_files(&requested);
    let mut result = CodeReport {
        files: Vec::new(),
        unavailable: Vec::new(),
        incomplete: !paths.problems.is_empty(),
    };
    let mut bytes = 0u64;
    for path in requested {
        if !paths.paths.contains(&path) {
            result.unavailable.push(format!(
                "{} (missing, ignored, or unsafe)",
                scope::display(&path)
            ));
            result.incomplete = true;
            continue;
        }
        let meta = match project.metadata(&path) {
            Ok(m) => m,
            Err(_) => {
                result.unavailable.push(scope::display(&path));
                result.incomplete = true;
                continue;
            }
        };
        if !meta.is_file()
            || meta.len() > MAX_BYTES
            || bytes.saturating_add(meta.len()) > 8 * MAX_BYTES
        {
            result
                .unavailable
                .push(format!("{} (source size limit)", scope::display(&path)));
            result.incomplete = true;
            continue;
        }
        let text = match project.read(&path) {
            Ok(s) => s,
            Err(_) => {
                result.unavailable.push(scope::display(&path));
                result.incomplete = true;
                continue;
            }
        };
        bytes = bytes.saturating_add(text.len() as u64);
        if text.len() as u64 > MAX_BYTES || bytes > 8 * MAX_BYTES {
            result
                .unavailable
                .push(format!("{} (source size limit)", scope::display(&path)));
            result.incomplete = true;
            continue;
        }
        let file = parse(&path, &text, limit)?;
        result.incomplete |= file.truncated || file.parse_errors;
        result.files.push(file);
    }
    Ok(result)
}

/// Host-invoked Git change enumeration. No shell, no external diff, no hooks
/// or fsmonitor, and only when the given root is the repository root.
pub fn git_changes(root: &Path) -> Result<Vec<PathBuf>, String> {
    let git = |args: &[&str]| -> Result<Vec<u8>, String> {
        let out = Command::new("git")
            .args([
                "--no-pager",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.untrackedCache=false",
                "-C",
            ])
            .arg(root)
            .args(args)
            .output()
            .map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            return Err("git command failed; pass changed files explicitly".into());
        }
        if out.stdout.len() > 4 * 1024 * 1024 {
            return Err("git change output limit exceeded".into());
        }
        Ok(out.stdout)
    };
    let top = String::from_utf8(git(&["rev-parse", "--show-toplevel"])?)
        .map_err(|_| "invalid git root")?;
    if Path::new(top.trim())
        .canonicalize()
        .map_err(|e| e.to_string())?
        != root.canonicalize().map_err(|e| e.to_string())?
    {
        return Err("use the Git repository root or provide explicit --changed paths".into());
    }
    let mut paths = BTreeSet::new();
    for args in [
        &[
            "diff",
            "--name-only",
            "--no-ext-diff",
            "--no-renames",
            "-z",
            "HEAD",
            "--",
        ][..],
        &["ls-files", "--others", "--exclude-standard", "-z", "--"][..],
    ] {
        for raw in git(args)?.split(|b| *b == 0).filter(|p| !p.is_empty()) {
            let path = std::str::from_utf8(raw).map_err(|_| "non-UTF-8 git path")?;
            paths.insert(scope::relative(Path::new(path))?);
        }
    }
    Ok(paths.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn declarations_and_imports_in_five_languages() {
        let samples=[
            ("a.cs","using System; namespace Example { class AuthService { public bool Check(int id) { return true; } } }","AuthService","Check"),
            ("a.ts","import {foo} from './foo'; export interface Config { name: string } export class AuthService { check() {} }","AuthService","check"),
            ("a.tsx","import React from 'react'; const Card = () => <div/>; function Layout(){return <Card/>}","Card","Layout"),
            ("a.js","import {x} from './x.js'; class AuthService { check() {} }","AuthService","check"),
            ("a.py","from pathlib import Path\nclass Client:\n    def get(self):\n        return 1\n","Client","get"),
            ("a.rs","use std::path::Path; struct Client; impl Client { fn get(&self) {} }","Client","get"),
        ];
        for (file, src, a, b) in samples {
            let r = parse(Path::new(file), src, 30).unwrap();
            assert!(!r.parse_errors, "{file}");
            assert!(
                r.symbols.iter().any(|s| s.name == a),
                "{file}: {:?}",
                r.symbols
            );
            assert!(
                r.symbols.iter().any(|s| s.name == b),
                "{file}: {:?}",
                r.symbols
            );
            assert!(!r.imports.is_empty(), "{file}");
        }
    }
    #[test]
    fn ignores_are_applied_and_comments_not_declarations() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("src")).unwrap();
        fs::write(d.path().join(".gitignore"), "src/hidden.py\n").unwrap();
        fs::write(d.path().join("src/hidden.py"), "def hidden(): pass\n").unwrap();
        fs::write(
            d.path().join("src/ok.py"),
            "# def fake(): pass\ndef real(): pass\n",
        )
        .unwrap();
        let p = Project::new(d.path(), &[PathBuf::from("src")], &[]).unwrap();
        let r = inspect(&p, &["src/ok.py".into(), "src/hidden.py".into()], 30).unwrap();
        assert_eq!(r.files.len(), 1);
        assert_eq!(r.files[0].symbols.len(), 1);
        assert_eq!(r.files[0].symbols[0].name, "real");
        assert!(r.incomplete);
        assert!(inspect(&p, &["../outside.py".into()], 30).is_err());
    }
}

/// Search exact symbol names across supported source files, without requiring
/// their paths. Prefer syntax-confirmed declarations to lexical occurrences.
#[derive(Debug, Serialize)]
pub struct Located {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub start_line: usize,
    pub end_line: usize,
    pub excerpt: String,
}
#[derive(Debug, Serialize)]
pub struct LocatedGroup {
    pub query: String,
    pub hits: Vec<Located>,
}
#[derive(Debug, Serialize)]
pub struct LocateReport {
    pub groups: Vec<LocatedGroup>,
    pub files_scanned: usize,
    pub incomplete: bool,
}
fn identifier(query: &str) -> Option<&str> {
    let q = query.trim();
    if q.chars().count() > 160
        || !q
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
    {
        return None;
    }
    q.rsplit(['.', ':'])
        .find(|s| !s.is_empty())
        .filter(|s| s.chars().count() >= 2)
}
pub fn locate(project: &Project, names: &[String], limit: usize) -> Result<LocateReport, String> {
    if names.is_empty() || names.len() > 8 || !(1..=5).contains(&limit) {
        return Err("provide 1 to 8 symbol names and limit 1..5".into());
    }
    let keys = names
        .iter()
        .map(|q| {
            identifier(q).map(str::to_owned).ok_or(
                "symbol names must be identifiers or qualified identifiers (at least 2 characters)",
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let project_filter = project.clone();
    let mut walk = ignore::WalkBuilder::new(&project.root);
    walk.hidden(true)
        .follow_links(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .sort_by_file_path(|a, b| a.cmp(b))
        .filter_entry(move |e| {
            let Ok(p) = e.path().strip_prefix(&project_filter.root) else {
                return false;
            };
            !project_filter.is_excluded(p)
                && !scope::in_archive(p)
                && (e.depth() == 0
                    || std::fs::symlink_metadata(e.path())
                        .is_ok_and(|m| !scope::unsafe_metadata(&m)))
        });
    let mut report = LocateReport {
        groups: names
            .iter()
            .map(|q| LocatedGroup {
                query: q.clone(),
                hits: vec![],
            })
            .collect(),
        files_scanned: 0,
        incomplete: false,
    };
    let mut declarations: Vec<Vec<(u8, Located)>> = (0..names.len()).map(|_| Vec::new()).collect();
    let mut refs: Vec<Vec<(u8, Located)>> = (0..names.len()).map(|_| Vec::new()).collect();
    let mut bytes = 0usize;
    let mut parsed = 0usize;
    let mut visited = 0usize;
    for entry in walk.build() {
        visited += 1;
        if visited > 30_000 {
            report.incomplete = true;
            break;
        }
        let e = match entry {
            Ok(e) => e,
            Err(_) => {
                report.incomplete = true;
                continue;
            }
        };
        if !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(path) = e.path().strip_prefix(&project.root) else {
            continue;
        };
        if !supported(path) {
            continue;
        }
        if report.files_scanned >= 1500 || bytes >= 24 * 1024 * 1024 {
            report.incomplete = true;
            break;
        }
        let Ok(meta) = project.metadata(path) else {
            report.incomplete = true;
            continue;
        };
        if meta.len() > MAX_BYTES || bytes.saturating_add(meta.len() as usize) > 24 * 1024 * 1024 {
            report.incomplete = true;
            continue;
        }
        let Ok(text) = project.read(path) else {
            report.incomplete = true;
            continue;
        };
        bytes = bytes.saturating_add(text.len());
        report.files_scanned += 1;
        if bytes > 24 * 1024 * 1024 {
            report.incomplete = true;
            break;
        }
        let active: Vec<_> = keys
            .iter()
            .enumerate()
            .filter(|(_, q)| text.contains(q.as_str()))
            .map(|(i, _)| i)
            .collect();
        if active.is_empty() {
            continue;
        }
        let lines: Vec<_> = text.lines().collect();
        let excerpt = |start: usize, end: usize, cap: usize| -> (String, usize) {
            let mut out = String::new();
            let mut actual = start;
            for (idx, line) in lines
                .iter()
                .enumerate()
                .skip(start.saturating_sub(1))
                .take(end.saturating_sub(start) + 1)
            {
                let remaining = cap.saturating_sub(out.chars().count());
                if remaining < 12 {
                    break;
                }
                if !out.is_empty() {
                    out.push('\n')
                }
                out.push_str(scope::clip(line, remaining.saturating_sub(1)).0);
                actual = idx + 1;
            }
            (out, actual)
        };
        if parsed < 128 {
            parsed += 1;
            if let Ok(file) = parse(path, &text, 300) {
                report.incomplete |= file.parse_errors || file.truncated;
                for i in &active {
                    for sym in &file.symbols {
                        if sym.name != keys[*i] {
                            continue;
                        }
                        let q = names[*i].replace("::", ".");
                        let rank = if sym.qualified_name == q {
                            0
                        } else if sym.qualified_name.ends_with(&format!(".{q}")) {
                            1
                        } else {
                            2
                        };
                        let (body, end) =
                            excerpt(sym.start_line, sym.end_line.min(sym.start_line + 11), 650);
                        declarations[*i].push((
                            rank,
                            Located {
                                path: scope::display(path),
                                name: sym.qualified_name.clone(),
                                kind: sym.kind.clone(),
                                start_line: sym.start_line,
                                end_line: end,
                                excerpt: body,
                            },
                        ));
                        if declarations[*i].len() > 100 {
                            declarations[*i].truncate(100);
                            report.incomplete = true
                        }
                    }
                }
            } else {
                report.incomplete = true
            }
        } else {
            report.incomplete = true
        }
        for i in active {
            // Exact lexical references may include assignments and call sites.
            // Do not claim that they are resolved definitions.
            for (n, line) in lines.iter().enumerate() {
                let key = &keys[i];
                if !line
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|w| w == key)
                {
                    continue;
                }
                let trimmed = line.trim_start();
                let rank = if trimmed.starts_with(key.as_str())
                    && trimmed[key.len()..].trim_start().starts_with('=')
                {
                    0
                } else if trimmed.starts_with("const ") || trimmed.starts_with("static ") {
                    1
                } else {
                    2
                };
                let (body, end) = excerpt(n + 1, (n + 3).min(lines.len()), 480);
                let candidate = (
                    rank,
                    Located {
                        path: scope::display(path),
                        name: names[i].clone(),
                        kind: "literal_reference".into(),
                        start_line: n + 1,
                        end_line: end,
                        excerpt: body,
                    },
                );
                refs[i].push(candidate);
                if refs[i].len() > 30 {
                    refs[i].sort_by_key(|(r, h)| (*r, h.path.clone(), h.start_line));
                    refs[i].truncate(15);
                }
            }
        }
    }
    for (i, group) in report.groups.iter_mut().enumerate() {
        let hits = if declarations[i].is_empty() {
            &mut refs[i]
        } else {
            &mut declarations[i]
        };
        hits.sort_by_key(|(rank, h)| (*rank, h.path.clone(), h.start_line));
        group.hits = hits.drain(..).take(limit).map(|(_, h)| h).collect();
    }
    Ok(report)
}
