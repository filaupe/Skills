//! Reproducible retrieval comparison on an identical synthetic corpus.
//! Includes cold build, refresh-before-query, search-only and incremental edit.
use crate::{find, knowledge, scope};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone)]
struct Case {
    kind: &'static str,
    query: String,
    path: String,
    fact: String,
}

fn write(root: &Path, path: &str, text: &str) -> Result<(), String> {
    let path = root.join(path);
    fs::create_dir_all(path.parent().ok_or("missing parent")?).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    if v.len().is_multiple_of(2) {
        (v[m - 1] + v[m]) / 2.0
    } else {
        v[m]
    }
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn result_score(result: &find::FindResult, case: &Case) -> (bool, bool, usize) {
    let hits = &result.groups[0].hits;
    let path = hits.first().is_some_and(|h| h.path == case.path);
    let fact = hits
        .first()
        .is_some_and(|h| h.path == case.path && h.text.contains(&case.fact));
    let chars = hits.iter().map(|h| h.text.chars().count()).sum();
    (path, fact, chars)
}

#[derive(Debug, Serialize)]
struct Measurement {
    kind: &'static str,
    query: String,
    scan_correct: bool,
    indexed_correct: bool,
    scan_path_correct: bool,
    indexed_path_correct: bool,
    scan_ms: f64,
    indexed_refresh_ms: f64,
    indexed_search_ms: f64,
    indexed_total_ms: f64,
    scan_chars: usize,
    indexed_chars: usize,
}

pub fn run(areas: usize, topics: usize, repetitions: usize) -> Result<serde_json::Value, String> {
    if !(4..=40).contains(&areas) || !(6..=40).contains(&topics) || !(1..=10).contains(&repetitions)
    {
        return Err("areas 4..40, topics 6..40, repetitions 1..10 required".into());
    }
    let d = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = d.path();
    let mut cases = Vec::new();
    let mut hub=String::from("---\ndocumentation_schema: 2\n---\n\n# Documentation\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n");
    let area_names = [
        "auth",
        "payments",
        "inventory",
        "shipping",
        "analytics",
        "support",
        "billing",
        "catalog",
        "search",
        "notifications",
        "security",
        "operations",
    ];
    let topic_names = [
        "limits",
        "retries",
        "errors",
        "timeouts",
        "configuration",
        "permissions",
        "events",
        "storage",
        "monitoring",
        "migration",
        "backups",
        "routing",
        "validation",
        "queues",
        "caching",
        "audit",
        "sessions",
        "logging",
        "deployment",
        "integrations",
    ];
    let unique_terms = [
        "revogacao",
        "conciliacao",
        "rastreabilidade",
        "escalonamento",
        "isolamento",
        "idempotencia",
        "retencao",
        "telemetria",
        "resiliencia",
        "consistencia",
        "expiracao",
        "reconciliacao",
    ];
    let mut chosen = Vec::new();
    for a in 0..areas {
        let area = if a < area_names.len() {
            area_names[a].to_owned()
        } else {
            format!("module-{a:02}")
        };
        let mut index=String::from("# Area\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n");
        hub.push_str(&format!(
            "| {area} | {area} contracts and operations | [{area}]({area}/README.md) |\n"
        ));
        for t in 0..topics {
            let topic = if t < topic_names.len() {
                topic_names[t].to_owned()
            } else {
                format!("feature-{t:02}")
            };
            let path = format!("docs/{area}/{topic}.md");
            let fact = format!("VALUE-{:02}-{:02}", a + 1, t + 1);
            let id = format!("{area}-{topic}");
            let unique = unique_terms[a % unique_terms.len()];
            // Shared boilerplate and independently worded contracts. The split
            // phrase cases require joining several lines, not just one line.
            let alias = format!("regra {unique} operacao {a:02} {t:02}");
            let src = format!("src/{area}/{topic}.rs");
            let mut text=format!("---\nid: {id}\naliases:\n  - {alias}\ncode_refs:\n  - {src}\n---\n\n# {area} {topic}\n\n## Contract\n\nThe identifier for {id} is {fact}.\nPolicy: {unique}.\nOperation marker: stage-{a:02}-{t:02}.\nDurability constraint: monotonic.\n\n## Background\n\n");
            // A separate section includes many common terms but not the fact.
            for k in 0..7 {
                text.push_str(&format!("Record {k}: {area} {topic} may use limits, retries, errors, policy, monitoring and operations. Historical context; no current contract identifiers.\n"));
            }
            text.push_str("\n## Operations\n\nObserve metrics, verify the service, and use the current contract above.\n");
            if t == topics - 1 && a % 3 == 0 {
                text.push_str("\n## Historical records\n\n");
                for k in 0..120 {
                    text.push_str(&format!("Historical observation {k}; common policy and operations, not the current decision.\n"));
                }
                text.push_str(&format!(
                    "\n## Emergency procedure\n\nEscalation marker {area} emergency is {fact}.\n"
                ));
            }
            write(root, &path, &text)?;
            // Files referenced in metadata are never opened by either search engine.
            write(root, &src, "// synthetic source file\n")?;
            index.push_str(&format!(
                "| {topic} | {area} {topic} contract | [{topic}]({topic}.md#contract) |\n"
            ));
            if a < 12 && t == (a * 3 + 1) % topics {
                chosen.push((
                    a,
                    t,
                    path.clone(),
                    fact.clone(),
                    id,
                    alias,
                    src,
                    unique.to_owned(),
                ));
            }
        }
        index.push_str("<!-- /doc-atlas:index -->\n");
        write(root, &format!("docs/{area}/README.md"), &index)?;
    }
    hub.push_str("<!-- /doc-atlas:index -->\n");
    write(root, "docs/README.md", &hub)?;
    for (n, (a, t, path, fact, id, alias, src, unique)) in chosen.iter().enumerate() {
        let first = if n % 2 == 0 {
            ("literal", id.clone())
        } else {
            ("alias", alias.clone())
        };
        cases.push(Case {
            kind: first.0,
            query: first.1,
            path: path.clone(),
            fact: fact.clone(),
        });
        let second = match n % 3 {
            0 => (
                "multi_line",
                format!("{unique} stage-{a:02}-{t:02} monotonic"),
            ),
            1 => ("code_ref", src.clone()),
            _ => (
                "topic",
                format!("{} contract identifier", id.replace('-', " ")),
            ),
        };
        cases.push(Case {
            kind: second.0,
            query: second.1,
            path: path.clone(),
            fact: fact.clone(),
        });
    }
    let project = scope::Project::new(root, &[PathBuf::from("docs")], &[])?;
    let started = Instant::now();
    let mut engine = knowledge::Engine::new(project.clone())?;
    let cold = engine.refresh(2000)?;
    let cold_total = ms(started);
    let mut rows = Vec::new();
    for rep in 0..repetitions {
        for case in &cases {
            let query = [case.query.clone()];
            let scan_started = Instant::now();
            let scan = find::find(&project, &query, 1, 1000, 2000);
            let scan_ms = ms(scan_started);
            let indexed_started = Instant::now();
            let refresh = engine.refresh(2000)?;
            let search_started = Instant::now();
            let indexed = engine.search(&query, 1, 1000, 0)?;
            let search_ms = ms(search_started);
            let indexed_total = ms(indexed_started);
            let a = result_score(&scan, case);
            let b = result_score(&indexed.result, case);
            rows.push(Measurement {
                kind: case.kind,
                query: case.query.clone(),
                scan_correct: a.1,
                indexed_correct: b.1,
                scan_path_correct: a.0,
                indexed_path_correct: b.0,
                scan_ms,
                indexed_refresh_ms: refresh.refresh_ms,
                indexed_search_ms: search_ms,
                indexed_total_ms: indexed_total,
                scan_chars: a.2,
                indexed_chars: b.2,
            });
        }
        // A second pass measures actual warm refresh for every call, not just
        // a prebuilt-index search. All repetitions use the same fixed cases.
        let _ = rep;
    }
    let (path, fact, id) = (&chosen[0].2, &chosen[0].3, &chosen[0].4);
    let target = root.join(path);
    let text = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let replacement = "UPDATED-99-99";
    write(root, path, &text.replace(fact, replacement))?;
    let edit = engine.refresh(2000)?;
    let q = [id.clone()];
    let result = engine.search(&q, 1, 1000, 0)?;
    let edit_ok = result.result.groups[0]
        .hits
        .first()
        .is_some_and(|h| h.path == *path && h.text.contains(replacement) && !h.text.contains(fact));
    fs::remove_file(target).map_err(|e| e.to_string())?;
    let deletion = engine.refresh(2000)?;
    let deletion_result = engine.search(&q, 3, 1000, 0)?;
    let deletion_ok = !deletion_result.result.groups[0]
        .hits
        .iter()
        .any(|h| h.path == *path);
    let n = rows.len();
    let scan_ok = rows.iter().filter(|r| r.scan_correct).count();
    let indexed_ok = rows.iter().filter(|r| r.indexed_correct).count();
    Ok(serde_json::json!({
        "benchmark":"knowledge-index-v1",
        "documents":areas*topics,"catalogs":areas+1,"queries":cases.len(),"repetitions":repetitions,"evaluations":n,
        "cold_build_total_ms":cold_total,"cold":cold,
        "scan":{"correct":scan_ok,"path_correct":rows.iter().filter(|r|r.scan_path_correct).count(),"median_ms":median(rows.iter().map(|r|r.scan_ms).collect()),"total_ms":rows.iter().map(|r|r.scan_ms).sum::<f64>(),"mean_evidence_chars":rows.iter().map(|r|r.scan_chars).sum::<usize>() as f64/n as f64},
        "indexed":{"correct":indexed_ok,"path_correct":rows.iter().filter(|r|r.indexed_path_correct).count(),"median_refresh_ms":median(rows.iter().map(|r|r.indexed_refresh_ms).collect()),"median_search_only_ms":median(rows.iter().map(|r|r.indexed_search_ms).collect()),"median_total_ms":median(rows.iter().map(|r|r.indexed_total_ms).collect()),"total_ms":rows.iter().map(|r|r.indexed_total_ms).sum::<f64>(),"mean_evidence_chars":rows.iter().map(|r|r.indexed_chars).sum::<usize>() as f64/n as f64},
        "incremental":{"edit":edit,"edit_visible":edit_ok,"deletion":deletion,"deleted_absent":deletion_ok},
        "measurements":rows,
        "ok":edit_ok&&deletion_ok&&edit.changed==1&&deletion.removed==1
    }))
}
