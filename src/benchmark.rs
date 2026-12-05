//! Synthetic, deterministic local benchmark. Not a model-token or agent benchmark.
use crate::{retrieve, scope::Project};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn write(root: &Path, path: &str, content: &str) -> Result<(), String> {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(p, content).map_err(|e| e.to_string())
}

fn table(rows: &[(String, String, String)], schema: Option<u8>) -> String {
    let mut text = schema.map_or(String::new(), |s| {
        format!("---\ndocumentation_schema: {s}\n---\n\n")
    });
    text.push_str("# Documentation\n\n<!-- doc-atlas:index -->\n| Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- |\n");
    for (title, hint, path) in rows {
        text.push_str(&format!("| {title} | {hint} | [{title}]({path}) |\n"));
    }
    text.push_str("<!-- /doc-atlas:index -->\n");
    text
}

#[derive(Clone)]
struct Question {
    area: usize,
    topic: usize,
    key: String,
    answer: String,
}

fn median(mut v: Vec<usize>) -> f64 {
    v.sort_unstable();
    if v.len() % 2 == 1 {
        v[v.len() / 2] as f64
    } else {
        (v[v.len() / 2 - 1] as f64 + v[v.len() / 2] as f64) / 2.0
    }
}
fn median_float(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.len() % 2 == 1 {
        v[v.len() / 2]
    } else {
        (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0
    }
}

#[derive(Default)]
struct Results {
    correct: usize,
    context: Vec<usize>,
    files: Vec<usize>,
    calls: Vec<usize>,
    ms: Vec<f64>,
}
impl Results {
    fn record(&mut self, correct: bool, text: usize, files: usize, calls: usize, start: Instant) {
        self.correct += usize::from(correct);
        self.context.push(text);
        self.files.push(files);
        self.calls.push(calls);
        self.ms.push(start.elapsed().as_secs_f64() * 1000.);
    }
    fn summary(self) -> Value {
        json!({"trials":self.context.len(),"correct":self.correct,
            "median_context_chars":median(self.context),"median_files_read":median(self.files),
            "median_simulated_calls":median(self.calls),"median_elapsed_ms":median_float(self.ms)})
    }
}

pub fn run(
    areas: usize,
    topics: usize,
    samples: usize,
    repetitions: usize,
) -> Result<Value, String> {
    if !(1..=32).contains(&areas)
        || !(1..=100).contains(&topics)
        || samples == 0
        || samples > 1000
        || repetitions == 0
        || repetitions > 20
        || samples.saturating_mul(repetitions) > 2000
    {
        return Err(
            "areas 1..32, topics 1..100, samples 1..1000, repetitions 1..20; at most 2000 queries"
                .into(),
        );
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = tmp.path();
    let mut rows = Vec::new();
    let mut questions = Vec::new();
    for a in 1..=areas {
        let mut area_rows = Vec::new();
        for t in 1..=topics {
            let key = format!("contract-area-{a:02}-topic-{t:03}");
            let answer = format!("VALUE-{a:02}-{t:03}");
            let path = format!("area-{a:02}/topic-{t:03}.md");
            let title = format!("Area {a:02} topic {t:03}");
            let text = format!(
                "# {title}\n\n## Contract\n\n{key}: {answer}\n\n## Background\n\n{}",
                "Synthetic context for benchmark only. ".repeat(24)
            );
            write(root, &format!("native/docs/{path}"), &text)?;
            write(root, &format!("flat/docs/{path}"), &text)?;
            write(root, &format!("adaptive/docs/{path}"), &text)?;
            let hint = format!("Find {key} and documented operation");
            rows.push((title.clone(), hint.clone(), format!("{path}#contract")));
            area_rows.push((title, hint, format!("topic-{t:03}.md#contract")));
            questions.push(Question {
                area: a,
                topic: t,
                key,
                answer,
            });
        }
        write(
            root,
            &format!("adaptive/docs/area-{a:02}/README.md"),
            &table(&area_rows, None),
        )?;
    }
    let flat = table(&rows, Some(2));
    write(root, "flat/docs/README.md", &flat)?;
    let hierarchical = flat.chars().count() > 4000 || rows.len() > 40;
    if hierarchical {
        let area_rows = (1..=areas)
            .map(|a| {
                (
                    format!("Area {a:02}"),
                    format!("Find topics for area {a:02}"),
                    format!("area-{a:02}/README.md"),
                )
            })
            .collect::<Vec<_>>();
        write(root, "adaptive/docs/README.md", &table(&area_rows, Some(2)))?;
    } else {
        write(root, "adaptive/docs/README.md", &flat)?;
        for a in 1..=areas {
            fs::remove_file(root.join(format!("adaptive/docs/area-{a:02}/README.md")))
                .map_err(|e| e.to_string())?;
        }
    }
    let project = |variant: &str| Project::new(&root.join(variant), &[PathBuf::from("docs")], &[]);
    let projects = [project("native")?, project("flat")?, project("adaptive")?];
    let mut results = [Results::default(), Results::default(), Results::default()];
    let n = samples.min(questions.len());
    for r in 0..repetitions {
        for i in 0..n {
            let q = &questions[i * questions.len() / n];
            for k in 0..3 {
                let v = (i + r + k) % 3;
                let p = &projects[v];
                let started = Instant::now();
                if v == 0 {
                    let hits = retrieve::search(p, &q.key, true, 5, 400);
                    let context = serde_json::to_string(&hits)
                        .map_err(|e| e.to_string())?
                        .chars()
                        .count();
                    let correct = hits.hits.len() == 1 && hits.hits[0].text.contains(&q.answer);
                    results[v].record(correct, context, hits.files_read, 1, started);
                } else {
                    // Model-free routing proxy: locate exact key in a chosen index and then read the section.
                    let hub = p.read(Path::new("docs/README.md"))?;
                    let mut chars = hub.chars().count();
                    let mut files = 1;
                    let mut calls = 1;
                    let mut route = hub.lines().any(|l| l.contains(&q.key));
                    if v == 2 && hierarchical {
                        let area = format!("area-{:02}/README.md", q.area);
                        route = hub.contains(&area);
                        let index = p.read(&PathBuf::from(format!("docs/{area}")))?;
                        chars += index.chars().count();
                        files += 1;
                        calls += 1;
                        route &= index.lines().any(|l| l.contains(&q.key));
                    }
                    let path =
                        PathBuf::from(format!("docs/area-{:02}/topic-{:03}.md", q.area, q.topic));
                    let section = retrieve::section(p, &path, Some("contract"), None, 80, 4000)?;
                    chars += section.text.chars().count();
                    files += 1;
                    calls += 1;
                    results[v].record(
                        route && section.text.contains(&q.answer),
                        chars,
                        files,
                        calls,
                        started,
                    );
                }
            }
        }
    }
    let ok = results.iter().all(|r| r.correct == n * repetitions);
    let [native, flat, adaptive] = results;
    Ok(
        json!({"ok":ok,"mode":"rust_offline_proxy","documents":areas*topics,
        "notes":"Synthetic exact-key queries; characters presented, not LLM tokens. Direct search measures native JSON output; index routing measures index text plus section. Local timing only; no agent execution.",
        "results":{"native":native.summary(),"flat":flat.summary(),"adaptive":adaptive.summary()}}),
    )
}
