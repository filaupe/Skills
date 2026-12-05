mod benchmark;
mod markdown;
mod retrieve;
mod scope;
mod validate;

use clap::{Args, Parser, Subcommand};
use scope::Project;
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "docatlas",
    version,
    about = "Read-only native documentation navigation and validation"
)]
struct Cli {
    #[arg(
        long,
        global = true,
        help = "Pretty-print JSON (default is compact JSON)"
    )]
    pretty: bool,
    #[arg(long, global = true, hide = true)]
    json: bool,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Args, Debug)]
struct ScopeArgs {
    #[arg(long, default_value = ".")]
    root: PathBuf,
    #[arg(long, value_name = "PATH")]
    scope: Vec<PathBuf>,
    #[arg(long, value_name = "PATH")]
    exclude: Vec<PathBuf>,
}

impl ScopeArgs {
    fn project(&self, default_scope: &Path) -> Result<Project, String> {
        let scopes = if self.scope.is_empty() {
            vec![default_scope.to_owned()]
        } else {
            self.scope.clone()
        };
        Project::new(&self.root, &scopes, &self.exclude)
    }
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Validate a documentation hub, index coverage, links, anchors and metadata.
    Validate {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, default_value = "docs/README.md")]
        index: PathBuf,
        #[arg(long, default_value_t = 4000)]
        index_chars: usize,
        #[arg(long, default_value_t = 40)]
        index_entries: usize,
        #[arg(long, default_value_t = 12000)]
        doc_chars: usize,
        #[arg(long, default_value_t = 100)]
        max_issues: usize,
        #[arg(long)]
        allow_legacy: bool,
    },
    /// List Markdown paths without reading their contents.
    Inventory {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        include_archive_indexes: bool,
    },
    /// Search for a literal term in Markdown; return bounded matching lines.
    Search {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        query: String,
        #[arg(long)]
        case_sensitive: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 400)]
        max_line_chars: usize,
    },
    /// List headings and line ranges of one Markdown file.
    Headings {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Read a heading or a bounded line range of a Markdown file.
    Section {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        anchor: Option<String>,
        #[arg(long)]
        start_line: Option<usize>,
        #[arg(long, default_value_t = 80)]
        max_lines: usize,
        #[arg(long, default_value_t = 4000)]
        max_chars: usize,
    },
    /// Reproducible offline synthetic benchmark; no LLM calls.
    Bench {
        #[arg(long, default_value_t = 12)]
        areas: usize,
        #[arg(long, default_value_t = 20)]
        topics: usize,
        #[arg(long, default_value_t = 24)]
        samples: usize,
        #[arg(long, default_value_t = 1)]
        repetitions: usize,
    },
}

fn bounded(value: usize, max: usize, label: &str) -> Result<(), String> {
    if value == 0 || value > max {
        return Err(format!("{label} must be between 1 and {max}"));
    }
    Ok(())
}

fn emit<T: Serialize>(value: &T, pretty: bool) -> Result<(), String> {
    let value = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    println!("{}", value.map_err(|e| e.to_string())?);
    Ok(())
}

fn execute(cli: Cli) -> Result<u8, String> {
    let pretty = cli.pretty;
    match cli.command {
        Commands::Validate {
            scope,
            index,
            index_chars,
            index_entries,
            doc_chars,
            max_issues,
            allow_legacy,
        } => {
            let hub = scope::relative(&index)?;
            if !scope::markdown(&hub) {
                return Err("index must be a Markdown file".into());
            }
            bounded(index_chars, 10_000_000, "index-chars")?;
            bounded(index_entries, 100_000, "index-entries")?;
            bounded(doc_chars, 10_000_000, "doc-chars")?;
            bounded(max_issues, 10_000, "max-issues")?;
            let project = scope.project(hub.parent().unwrap_or(Path::new("")))?;
            let limits = validate::Limits {
                index_chars,
                index_entries,
                doc_chars,
                max_issues,
            };
            let report = validate::Validator::new(project, hub, limits, allow_legacy).run();
            let code = if report.ok { 0 } else { 1 };
            emit(&report, pretty)?;
            Ok(code)
        }
        Commands::Inventory {
            scope,
            limit,
            offset,
            include_archive_indexes,
        } => {
            bounded(limit, 10_000, "limit")?;
            let inventory = scope
                .project(Path::new("docs"))?
                .inventory(include_archive_indexes);
            let total = inventory.paths.len();
            let paths: Vec<_> = inventory
                .paths
                .iter()
                .skip(offset)
                .take(limit)
                .map(|p| scope::display(p))
                .collect();
            emit(
                &json!({"paths":paths,"total":total,"offset":offset,
                "truncated":offset.saturating_add(limit)<total,
                "problem_count":inventory.problems.len(),"problems":inventory.problems.iter().take(10).collect::<Vec<_>>()}),
                pretty,
            )?;
            Ok(if inventory.problems.is_empty() { 0 } else { 1 })
        }
        Commands::Search {
            scope,
            query,
            case_sensitive,
            limit,
            max_line_chars,
        } => {
            if query.trim().is_empty() || query.chars().count() > 1000 {
                return Err("query must contain 1 to 1000 characters".into());
            }
            bounded(limit, 1000, "limit")?;
            bounded(max_line_chars, 8000, "max-line-chars")?;
            let result = retrieve::search(
                &scope.project(Path::new("docs"))?,
                &query,
                case_sensitive,
                limit,
                max_line_chars,
            );
            let code = if result.problem_count == 0 { 0 } else { 1 };
            emit(&result, pretty)?;
            Ok(code)
        }
        Commands::Headings {
            root,
            file,
            limit,
            offset,
        } => {
            bounded(limit, 10_000, "limit")?;
            let file = scope::relative(&file)?;
            let project = Project::new(&root, &[], &[])?;
            let headings = retrieve::headings(&project, &file)?;
            let total = headings.len();
            emit(
                &json!({"path":scope::display(&file),"headings":headings.into_iter().skip(offset).take(limit).collect::<Vec<_>>(),
                "total":total,"offset":offset,"truncated":offset.saturating_add(limit)<total}),
                pretty,
            )?;
            Ok(0)
        }
        Commands::Section {
            root,
            file,
            anchor,
            start_line,
            max_lines,
            max_chars,
        } => {
            bounded(max_lines, 10_000, "max-lines")?;
            bounded(max_chars, 100_000, "max-chars")?;
            let file = scope::relative(&file)?;
            let project = Project::new(&root, &[], &[])?;
            let result = retrieve::section(
                &project,
                &file,
                anchor.as_deref(),
                start_line,
                max_lines,
                max_chars,
            )?;
            emit(&result, pretty)?;
            Ok(0)
        }
        Commands::Bench {
            areas,
            topics,
            samples,
            repetitions,
        } => {
            let result = benchmark::run(areas, topics, samples, repetitions)?;
            let code = if result["ok"] == true { 0 } else { 1 };
            emit(&result, pretty)?;
            Ok(code)
        }
    }
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{}", json!({"ok":false,"error":error}));
            ExitCode::from(2)
        }
    }
}
