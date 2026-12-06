//! Compact, line-oriented agent output. JSON remains the stable machine interface.
use crate::{find, retrieve, validate};

fn safe(s: &str) -> String {
    // Never let terminal control sequences alter the displayed evidence.
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}

pub fn search(results: &[(String, retrieve::SearchResult)]) {
    for (query, result) in results {
        if results.len() > 1 {
            println!("? {}", safe(query));
        }
        for hit in &result.hits {
            println!(
                "{}:{}: {}{}",
                safe(&hit.path),
                hit.line,
                safe(&hit.text),
                if hit.truncated { " [clipped]" } else { "" }
            );
        }
        if result.total_matches == 0 {
            println!("No matches.");
        }
        if result.truncated {
            println!(
                "[{} of {} matching lines shown; output limited]",
                result.hits.len(),
                result.total_matches
            );
        }
        if result.problem_count > 0 {
            println!(
                "[{} read problems; search incomplete]",
                result.problem_count
            );
            for p in &result.problems {
                println!("! {}", safe(p));
            }
        }
    }
}

pub fn find(result: &find::FindResult) {
    for group in &result.groups {
        if result.groups.len() > 1 {
            println!("? {}", safe(&group.query));
        }
        for hit in &group.hits {
            println!("{}:{}-{}", safe(&hit.path), hit.start_line, hit.end_line);
            if let Some(hint) = &hit.metadata_hint {
                println!("[declared metadata match: {}]", safe(hint));
            }
            if let Some(note) = &hit.match_note {
                println!("[{}]", safe(note));
            }
            if let Some(relation) = &hit.relation_hint {
                println!("[related evidence: {}]", safe(relation));
            }
            println!("{}", safe(&hit.text));
            if hit.truncated {
                println!("[excerpt limited]");
            }
        }
        if group.hits.is_empty() {
            println!("No ranked match; try a narrower term or direct search.");
        }
        if group.candidates > group.hits.len() {
            println!(
                "[{} of {} candidate files; verify relevance]",
                group.hits.len(),
                group.candidates
            );
        }
    }
    if result.incomplete {
        println!(
            "[scan incomplete; {} read problems or scan budget reached]",
            result.problem_count
        );
        for p in &result.problems {
            println!("! {}", safe(p));
        }
    }
}

pub fn section(result: &retrieve::Section) {
    println!(
        "{}:{}-{}",
        safe(&result.path),
        result.start_line,
        result.end_line
    );
    println!("{}", safe(&result.text));
    if result.truncated {
        if let Some(next) = result.next_line {
            println!("[excerpt limited; next line {next}]");
        } else {
            println!("[excerpt limited]");
        }
    }
}

pub fn validate(report: &validate::Report) {
    for issue in &report.errors {
        println!(
            "ERROR [{}{}] {}{}: {}",
            safe(&issue.code),
            issue
                .baseline_state
                .as_deref()
                .map(|s| format!("/{s}"))
                .unwrap_or_default(),
            safe(&issue.path),
            issue.line.map(|n| format!(":{n}")).unwrap_or_default(),
            safe(&issue.message)
        );
    }
    for issue in &report.warnings {
        println!(
            "WARN [{}{}] {}{}: {}",
            safe(&issue.code),
            issue
                .baseline_state
                .as_deref()
                .map(|s| format!("/{s}"))
                .unwrap_or_default(),
            safe(&issue.path),
            issue.line.map(|n| format!(":{n}")).unwrap_or_default(),
            safe(&issue.message)
        );
    }
    if let Some(delta) = &report.comparison {
        println!(
            "Errors vs baseline: {} preexisting, {} introduced, {} resolved",
            delta.errors.preexisting, delta.errors.introduced, delta.errors.resolved
        );
        println!(
            "Warnings vs baseline: {} preexisting, {} introduced, {} resolved",
            delta.warnings.preexisting, delta.warnings.introduced, delta.warnings.resolved
        );
    }
    if report.metrics.archived_in_place > 0 {
        println!(
            "{} historical files retained in place",
            report.metrics.archived_in_place
        );
    }
    println!(
        "{}: {} errors, {} warnings; {} documents, {} indexes{}",
        if report.ok { "OK" } else { "FAIL" },
        report.error_count,
        report.warning_count,
        report.metrics.documents_in_scope,
        report.metrics.indexes,
        if report.truncated {
            " [diagnostics limited]"
        } else {
            ""
        }
    );
}
