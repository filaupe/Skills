//! Bounded, read-only inspection for agent-led setup. No migration logic,
//! implicit discovery of external files, or automatic classification. Explicit
//! operator-selected artifact export is separate from read-only inspection.
use crate::{markdown, scope, validate::Report};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path},
};

const MAX_REPORT_BYTES: u64 = 32 * 1024 * 1024;

/// Write a caller-authorized report to a new file outside the checkout.
/// Never overwrite an existing artifact or follow reparse points. The host
/// must select a private directory; no directories or grants are inferred.
pub fn export_json(root: &Path, path: &Path, value: &impl Serialize) -> Result<usize, String> {
    if !path.is_absolute()
        || path.file_name().is_none()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("artifact requires an absolute, explicit file path".into());
    }
    let filename = scope::relative(Path::new(
        path.file_name().ok_or("artifact filename required")?,
    ))?;
    if filename.components().count() != 1 {
        return Err("artifact filename required".into());
    }
    let parent = path.parent().ok_or("artifact directory required")?;
    for ancestor in parent.ancestors() {
        let meta = fs::symlink_metadata(ancestor).map_err(|_| "artifact directory unavailable")?;
        if !meta.is_dir() || scope::unsafe_metadata(&meta) {
            return Err("artifact directory must be a plain directory without symlinks".into());
        }
        if fs::symlink_metadata(ancestor.join(".git")).is_ok() {
            return Err("artifact must be outside Git worktrees".into());
        }
    }
    let root = root
        .canonicalize()
        .map_err(|_| "project root unavailable")?;
    let parent = parent
        .canonicalize()
        .map_err(|_| "artifact directory unavailable")?;
    if scope::link_strip_prefix(&parent, &root).is_some() {
        return Err("artifact must be outside the project".into());
    }
    let dest = parent.join(filename);
    if fs::symlink_metadata(&dest).is_ok() {
        return Err("artifact already exists; choose a new filename".into());
    }
    let bytes = serde_json::to_vec(value).map_err(|_| "unable to serialize artifact")?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err("artifact exceeds 32 MiB".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&parent)
        .map_err(|_| "unable to create artifact in the authorized directory")?;
    tmp.write_all(&bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| "unable to write artifact")?;
    tmp.persist_noclobber(&dest)
        .map_err(|_| "unable to publish new artifact")?;
    crate::metrics::artifact_bytes(bytes.len());
    Ok(bytes.len())
}

pub fn read_report(path: &Path) -> Result<Report, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("report: {e}"))?;
    if !meta.is_file() || scope::unsafe_metadata(&meta) || meta.len() > MAX_REPORT_BYTES {
        return Err("report must be a plain JSON file of at most 32 MiB".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err("report size limit exceeded".into());
    }
    let report: Report =
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
            .map_err(|e| format!("invalid validation report: {e}"))?;
    if report.diagnostic_schema != 1
        || report
            .error_counts
            .values()
            .try_fold(0usize, |a, b| a.checked_add(*b))
            != Some(report.error_count)
        || report
            .warning_counts
            .values()
            .try_fold(0usize, |a, b| a.checked_add(*b))
            != Some(report.warning_count)
        || report.errors.len() > report.error_count
        || report.warnings.len() > report.warning_count
        || report.truncated
            != (report.errors.len() < report.error_count
                || report.warnings.len() < report.warning_count)
        || report.ok != (report.error_count == 0)
    {
        return Err("inconsistent validation report".into());
    }
    Ok(report)
}

pub fn diagnostics(
    report: &Report,
    code: Option<&str>,
    severity: &str,
    state: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if !matches!(severity, "all" | "error" | "warning")
        || state.is_some_and(|s| !matches!(s, "introduced" | "preexisting"))
        || limit > 100
    {
        return Err(
            "severity must be all/error/warning, state introduced/preexisting, limit 0..100".into(),
        );
    }
    let filtered = report
        .errors
        .iter()
        .map(|i| ("error", i))
        .chain(report.warnings.iter().map(|i| ("warning", i)))
        .filter(|(kind, i)| {
            (severity == "all" || severity == *kind)
                && code.is_none_or(|c| c == i.code)
                && state.is_none_or(|s| i.baseline_state.as_deref() == Some(s))
        })
        .collect::<Vec<_>>();
    let matched = filtered.len();
    let issues=filtered.iter().skip(offset).take(limit).map(|(kind,i)|{
        let (message,clipped)=scope::clip(&i.message,320);
        let (path,path_clipped)=scope::clip(&i.path,500);
        json!({"severity":kind,"code":i.code,"path":path,"line":i.line,"message":message,"clipped":clipped||path_clipped,"baseline_state":i.baseline_state})
    }).collect::<Vec<_>>();
    Ok(json!({
        "ok":report.ok,"error_count":report.error_count,"warning_count":report.warning_count,
        "error_counts":report.error_counts,"warning_counts":report.warning_counts,"metrics":report.metrics,
        "comparison":report.comparison,"source_truncated":report.truncated,"matched_available":matched,
        "offset":offset,"shown":issues.len(),"next_offset":if limit>0&&offset.saturating_add(issues.len())<matched{Some(offset+issues.len())}else{None},
        "issues":issues
    }))
}

#[derive(Serialize)]
struct Target {
    raw: String,
    local_path: Option<String>,
    anchor: Option<String>,
    problem: Option<String>,
}
#[derive(Serialize)]
struct Row {
    line: usize,
    raw: String,
    raw_cells: Option<Vec<String>>,
    links: Vec<Target>,
}
#[derive(Serialize)]
struct Table {
    number: usize,
    start_line: usize,
    end_line: usize,
    header: String,
    header_cells: Option<Vec<String>>,
    row_count: usize,
    heading: Option<String>,
    rows: Vec<Row>,
}
fn line_at(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|i| *i <= offset)
}

// This is an inventory of real Markdown tables, not a recognizer of legacy schemas.
// Preserve exact source lines; only raw_cells with the expected column count should
// be used by a caller preparing a transformation.
pub fn catalog(
    project: &scope::Project,
    file: &Path,
    table: Option<usize>,
    rows: bool,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if limit == 0 || limit > 10_000 || table == Some(0) {
        return Err("table is 1-based; limit must be 1..10000".into());
    }
    let path = scope::relative(file)?;
    if !scope::markdown(&path) {
        return Err("catalog file must be Markdown".into());
    }
    if !project
        .authorized_files(&std::collections::BTreeSet::from([path.clone()]))
        .paths
        .contains(&path)
    {
        return Err("catalog missing, ignored, or unsafe".into());
    }
    let text = project.read(&path)?;
    let (start, meta, problems) = markdown::frontmatter(&text);
    let doc = markdown::parse(&text);
    let starts = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect::<Vec<_>>();
    let lines = text.lines().collect::<Vec<_>>();
    let mut tables = Vec::new();
    let mut active: Option<Table> = None;
    let mut current_row: Option<Row> = None;
    let mut number = 0;
    let mut total_rows = 0usize;
    let mut shown = 0usize;
    for (event, range) in Parser::new_ext(&text[start..], markdown::options()).into_offset_iter() {
        let line = line_at(&starts, start + range.start);
        match event {
            Event::Start(Tag::Table(_)) => {
                number += 1;
                let header = lines
                    .get(line.saturating_sub(1))
                    .copied()
                    .unwrap_or("")
                    .to_owned();
                let heading = doc
                    .headings
                    .iter()
                    .rev()
                    .find(|h| h.line < line)
                    .map(|h| h.title.clone());
                active = Some(Table {
                    number,
                    start_line: line,
                    end_line: line_at(&starts, start + range.end.saturating_sub(1)),
                    header_cells: markdown::cells(&header),
                    header,
                    row_count: 0,
                    heading,
                    rows: Vec::new(),
                });
            }
            Event::Start(Tag::TableRow) => {
                if let Some(t) = &mut active {
                    t.row_count += 1;
                    total_rows += 1;
                    // Store only the requested page; never build a full copy of the table by default.
                    if rows
                        && table.is_none_or(|n| n == t.number)
                        && t.row_count > offset
                        && shown < limit
                    {
                        let raw = lines
                            .get(line.saturating_sub(1))
                            .copied()
                            .unwrap_or("")
                            .to_owned();
                        current_row = Some(Row {
                            line,
                            raw_cells: markdown::cells(&raw),
                            raw,
                            links: Vec::new(),
                        });
                        shown += 1;
                    }
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                if let Some(r) = &mut current_row {
                    let raw = dest_url.into_string();
                    let (local_path, anchor, problem) = match markdown::resolve(&path, &raw) {
                        Ok(markdown::Target::Local { path, anchor }) => {
                            (Some(scope::display(&path)), Some(anchor), None)
                        }
                        Ok(markdown::Target::External) => (None, None, None),
                        Err(e) => (None, None, Some(e)),
                    };
                    r.links.push(Target {
                        raw,
                        local_path,
                        anchor,
                        problem,
                    });
                }
            }
            Event::End(TagEnd::TableRow) => {
                if let Some(r) = current_row.take() {
                    if let Some(t) = &mut active {
                        t.rows.push(r);
                    }
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(t) = active.take() {
                    if table.is_none_or(|n| n == t.number) {
                        tables.push(t);
                    }
                }
            }
            _ => {}
        }
    }
    if table.is_some() && tables.is_empty() {
        return Err("table number not found".into());
    }
    let selected_rows = tables.iter().map(|t| t.row_count).sum::<usize>();
    Ok(
        json!({"path":scope::display(&path),"characters":doc.chars,"schema":meta.get("documentation_schema"),
        "metadata_problems":problems,"managed_index":match doc.index{None=>"absent",Some(Ok(_))=>"valid",Some(Err(_))=>"invalid"},
        "table_count":number,"total_rows":total_rows,"selected_rows":selected_rows,
        "row_offset_per_table":offset,"rows_shown":shown,"tables":tables,
        "rows_omitted":selected_rows.saturating_sub(shown)}),
    )
}
