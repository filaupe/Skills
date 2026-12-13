macro_rules! metric_println {
    ($($arg:tt)*) => {{
        let line = format!($($arg)*);
        crate::metrics::output(&line);
        crate::metrics::output("\n");
        println!("{}", line);
    }};
}
mod archive;
mod benchmark;
mod brief;
mod code;
mod codex_usage;
mod find;
mod index_cache;
mod intent;
mod knowledge;
mod knowledge_bench;
mod lexicon;
mod markdown;
mod mcp;
mod mcp_link_policy;
mod metadata;
mod metrics;
mod retrieve;
mod scope;
mod setup_review;
mod setup_status;
mod usage;
mod validate;
mod validation_cache;
mod validation_delta;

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
    #[arg(long, global = true, help = "JSON output (also for stats/gain)")]
    json: bool,
    #[arg(long, global = true, conflicts_with_all = ["pretty", "json"], help = "Concise line-oriented output for agents")]
    brief: bool,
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
enum LinkPolicyCommand {
    /// Inspect the private project-bound policy.
    Status {
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Explicitly authorize ordinary link validation, never content retrieval.
    Grant {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, required = true)]
        link_root: Vec<String>,
        #[arg(long, required = true)]
        yes: bool,
    },
    /// Revoke individual exact entries or the entire project policy.
    Revoke {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, required_unless_present = "all", conflicts_with = "all")]
        link_root: Vec<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, required = true)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Manage private document and symbol index persistence.
    Cache {
        #[command(flatten)]
        selection: index_cache::Selection,
        #[command(subcommand)]
        action: index_cache::Command,
    },
    /// Show historical local usage, latency, cache and estimated context reduction.
    Stats(metrics::StatsArgs),
    /// Estimate context reduction against full evidence-file reads.
    Gain(metrics::StatsArgs),
    /// Import and compare explicitly selected agent usage records.
    Usage {
        #[command(subcommand)]
        action: usage::Command,
    },
    /// Manage private, project-bound MCP link-validation consent.
    LinkPolicy {
        #[command(subcommand)]
        action: LinkPolicyCommand,
    },
    /// Check the managed guide, README and hub only, without a documentation audit.
    GuideStatus {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, default_value = "docs/README.md")]
        index: PathBuf,
        #[arg(long, default_value = "codex", value_parser = ["codex", "claude", "antigravity"])]
        client: String,
    },
    /// Check DocAtlas adoption status without changing the project.
    SetupStatus {
        #[arg(long, value_parser = ["codex", "claude", "antigravity"])]
        client: Option<String>,
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Hub path; defaults to the managed AGENTS.md link or docs/README.md.
        #[arg(long)]
        index: Option<PathBuf>,
        /// Documentation scope; defaults to the hub directory and can be repeated.
        #[arg(long, value_name = "PATH")]
        scope: Vec<PathBuf>,
        /// Allow ordinary links to a relative directory or ALIAS=ABSOLUTE_DIR. Repeatable.
        #[arg(long, value_name = "PATH", conflicts_with = "use_link_policy")]
        link_root: Vec<String>,
        /// Use the same saved private link policy as the MCP (strict by default).
        #[arg(long)]
        use_link_policy: bool,
    },
    /// Validate a documentation hub, index coverage, links, anchors and metadata.
    Validate {
        #[arg(long, conflicts_with = "changed")]
        force: bool,
        #[arg(long)]
        changed: bool,
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, default_value = "docs/README.md")]
        index: PathBuf,
        /// Allow ordinary links to a relative directory or ALIAS=ABSOLUTE_DIR. Repeatable.
        #[arg(long, value_name = "PATH", conflicts_with = "use_link_policy")]
        link_root: Vec<String>,
        /// Use the same saved private link policy as the MCP (strict by default).
        #[arg(long)]
        use_link_policy: bool,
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
        /// Compare with a complete report from the same validation context.
        #[arg(long)]
        baseline: Option<PathBuf>,
        /// Print global counts only, without individual diagnostic messages.
        #[arg(long)]
        summary: bool,
        /// Write JSON diagnostics to a new absolute file in a private directory
        /// outside the project. Only counts are printed to stdout.
        #[arg(long)]
        report_file: Option<PathBuf>,
    },
    /// Inspect a saved validation report without flooding context or rerunning validation.
    Diagnostics {
        #[arg(long)]
        report: PathBuf,
        #[arg(long)]
        code: Option<String>,
        #[arg(long, default_value = "all")]
        severity: String,
        #[arg(long)]
        state: Option<String>,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Zero returns counts only; at most 100 details.
        #[arg(long, default_value_t = 0)]
        limit: usize,
    },
    /// Inventory real Markdown tables; optionally extract exact source rows. No migration.
    CatalogInspect {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        table: Option<usize>,
        #[arg(long)]
        rows: bool,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Export selected catalog data to a new private file outside the
        /// project and return only counts on stdout.
        #[arg(long)]
        output_file: Option<PathBuf>,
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
    /// Search literal terms in one pass; repeat --query for independent queries.
    Search {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, required = true)]
        query: Vec<String>,
        #[arg(long)]
        case_sensitive: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 400)]
        max_line_chars: usize,
    },
    /// Retrieve ranked evidence by topic or phrase, using catalog hints and local text.
    Find {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, required = true)]
        query: Vec<String>,
        #[arg(long, default_value_t = 2, help = "Candidate files per query")]
        limit: usize,
        #[arg(long, default_value_t = 1000)]
        max_chars: usize,
        #[arg(long, default_value_t = 2000)]
        max_files: usize,
        /// Use section-level BM25 instead of the one-shot lexical scan.
        #[arg(long)]
        indexed: bool,
        /// Select a private cache directory; project consent is still required.
        #[arg(long, requires = "indexed")]
        cache_dir: Option<PathBuf>,
        /// Maximum related documents per query (one-hop; requires --indexed).
        #[arg(long, default_value_t = 0)]
        related: usize,
    },
    /// Parse declarations and import syntax in explicitly named source files.
    CodeSymbols {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, required = true)]
        file: Vec<PathBuf>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Find documents potentially affected by changed files.
    Impact {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, required_unless_present = "git")]
        changed: Vec<PathBuf>,
        #[arg(long, conflicts_with = "changed")]
        git: bool,
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[arg(long, default_value_t = 2)]
        depth: usize,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
    },
    /// Inspect explicit document/section links, dependencies and backlinks.
    Relations {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        anchor: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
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
    /// Read a heading or bounded line range of one Markdown file.
    Section {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, conflicts_with = "heading")]
        anchor: Option<String>,
        #[arg(
            long,
            conflicts_with = "anchor",
            help = "Heading title, canonical Unicode and case insensitive; ambiguous titles are rejected"
        )]
        heading: Option<String>,
        #[arg(long)]
        start_line: Option<usize>,
        /// One-based Unicode scalar position on the first requested line.
        #[arg(long)]
        start_column: Option<usize>,
        #[arg(long, default_value_t = 80)]
        max_lines: usize,
        #[arg(long, default_value_t = 4000)]
        max_chars: usize,
    },
    /// Locate declarations using the incremental source index (JSON includes statistics).
    LocateSymbols {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long, required = true)]
        symbol: Vec<String>,
        #[arg(long)]
        scope: Vec<PathBuf>,
        #[arg(long, default_value_t = 1)]
        limit: usize,
        /// Repeat the same lookup in one process to observe warm-index reuse.
        #[arg(long, default_value_t = 1)]
        repeat: usize,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
    },
    /// Batch project evidence in one read-only call (same engine as project_context).
    Context {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Route one natural request instead of structured inputs.
        #[arg(long)]
        request: Option<String>,
        /// Expand ranked candidates after insufficient compact evidence.
        #[arg(long)]
        expand: bool,
        #[arg(long)]
        query: Vec<String>,
        #[arg(long)]
        symbol: Vec<String>,
        #[arg(long)]
        source_scope: Vec<String>,
        #[arg(long)]
        file: Vec<String>,
        #[arg(long)]
        changed: Vec<String>,
        /// Markdown file or file#anchor. Repeat for independent sections.
        #[arg(long)]
        section: Vec<String>,
        /// Resume a single section at this one-based line.
        #[arg(long, requires = "section")]
        start_line: Option<usize>,
        /// Resume a single section at this one-based Unicode scalar position.
        #[arg(long, requires = "start_line")]
        start_column: Option<usize>,
        #[arg(long)]
        audit_index: Option<String>,
        #[arg(long)]
        scope: Vec<String>,
        #[arg(long)]
        max_chars: Option<usize>,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
    },
    /// Serve documentation tools over MCP STDIO; root is fixed at startup.
    Mcp {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Use the legacy scan for retrieval; intended for comparisons and fallback.
        #[arg(long)]
        scan: bool,
        /// Select an external private cache directory; this does not grant consent.
        #[arg(long)]
        cache_dir: Option<PathBuf>,
    },
    /// Compare lexical scan and indexed BM25, including refresh and correctness.
    BenchKnowledge {
        #[arg(long, default_value_t = 12)]
        areas: usize,
        #[arg(long, default_value_t = 20)]
        topics: usize,
        #[arg(long, default_value_t = 3)]
        repetitions: usize,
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

fn validate_queries(queries: &[String]) -> Result<(), String> {
    bounded(queries.len(), 16, "queries")?;
    if queries
        .iter()
        .any(|q| q.trim().is_empty() || q.chars().count() > 1000)
    {
        return Err("each query must contain 1 to 1000 characters".into());
    }
    Ok(())
}

fn emit<T: Serialize>(value: &T, pretty: bool) -> Result<(), String> {
    let value = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    metric_println!("{}", value.map_err(|e| e.to_string())?);
    Ok(())
}

fn execute(cli: Cli) -> Result<u8, String> {
    let pretty = cli.pretty;
    let brief = cli.brief;
    let json = cli.json;
    let gain = matches!(&cli.command, Commands::Gain(_));
    match cli.command {
        Commands::Cache { selection, action } => {
            emit(&index_cache::run(selection, action)?, pretty)?;
            Ok(0)
        }
        Commands::Usage { action } => {
            let report = usage::run(action)?;
            emit(&report, pretty)?;
            Ok(0)
        }
        Commands::Stats(args) | Commands::Gain(args) => {
            let report = metrics::report(&args)?;
            if json || pretty {
                emit(&report, pretty)?;
            } else {
                metrics::print(&report, gain);
            }
            Ok(0)
        }
        Commands::LinkPolicy { action } => {
            let report = match action {
                LinkPolicyCommand::Status { root } => {
                    mcp_link_policy::LinkPolicy::for_workspace(&root)?.status()?
                }
                LinkPolicyCommand::Grant {
                    root,
                    link_root,
                    yes,
                } => {
                    if !yes {
                        return Err("explicit --yes required".into());
                    }
                    mcp_link_policy::LinkPolicy::for_workspace(&root)?
                        .update(true, &link_root, false)?
                }
                LinkPolicyCommand::Revoke {
                    root,
                    link_root,
                    all,
                    yes,
                } => {
                    if !yes {
                        return Err("explicit --yes required".into());
                    }
                    mcp_link_policy::LinkPolicy::for_workspace(&root)?
                        .update(false, &link_root, all)?
                }
            };
            emit(&report, pretty)?;
            Ok(0)
        }
        Commands::GuideStatus {
            root,
            index,
            client,
        } => {
            emit(&setup_status::guide_status(&root, &index, &client)?, pretty)?;
            Ok(0)
        }
        Commands::SetupStatus {
            client,
            root,
            index,
            scope,
            link_root,
            use_link_policy,
        } => {
            let report = if use_link_policy {
                setup_status::check_with_policy(
                    &root,
                    index.as_deref(),
                    &scope,
                    &mcp_link_policy::LinkPolicy::for_workspace(&root)?,
                    None,
                    client.as_deref(),
                )?
            } else {
                setup_status::check_with_link_roots(
                    &root,
                    index.as_deref(),
                    &scope,
                    &link_root,
                    client.as_deref(),
                )?
            };
            let report = if let Some(client) = client {
                setup_status::client_status(&root, report, &client)?
            } else {
                report
            };
            let mut report = report;
            report["index_cache"] = index_cache::status(&root, index_cache::override_path(None));
            metrics::setup_status(&report);
            emit(&report, pretty)?;
            Ok(0)
        }
        Commands::Validate {
            force,
            changed,
            scope,
            index,
            link_root,
            use_link_policy,
            index_chars,
            index_entries,
            doc_chars,
            max_issues,
            allow_legacy,
            baseline,
            summary,
            report_file,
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
            let link_root = if use_link_policy {
                mcp_link_policy::LinkPolicy::for_workspace(&scope.root)?.load()?
            } else {
                link_root
            };
            let link_roots = scope::LinkRoots::new(&project, &scope.root, &link_root)?;
            let limits = validate::Limits {
                index_chars,
                index_entries,
                doc_chars,
                max_issues,
            };
            let mut report = validate::Validator::new(project, hub, limits, allow_legacy)
                .with_link_roots(link_roots)
                .with_mode(if force {
                    validate::Mode::Force
                } else if changed {
                    validate::Mode::Changed
                } else {
                    validate::Mode::Auto
                })
                .run();
            if let Some(path) = baseline {
                validation_delta::compare(&path, &mut report)?;
            }
            metrics::validation_findings(report.error_count > 0);
            metrics::output_limited(report.truncated);
            let code = if report.ok { 0 } else { 1 };
            if summary || report_file.is_some() {
                let mut result = setup_review::diagnostics(&report, None, "all", None, 0, 0)?;
                result["link_roots"] = json!(report.context.link_roots);
                if let Some(cache) = &report.validation_cache {
                    result["validation_cache"] = json!(cache);
                }
                if let Some(path) = report_file {
                    let bytes = setup_review::export_json(&scope.root, &path, &report)?;
                    result["artifact_saved"] = json!(true);
                    result["artifact_bytes"] = json!(bytes);
                }
                emit(&result, pretty)?;
            } else if brief {
                if !report.context.link_roots.is_empty() {
                    metric_println!(
                        "Trusted link roots: {}",
                        serde_json::to_string(&report.context.link_roots)
                            .map_err(|e| e.to_string())?
                    );
                }
                brief::validate(&report);
            } else {
                emit(&report, pretty)?;
            }
            Ok(code)
        }
        Commands::Diagnostics {
            report,
            code,
            severity,
            state,
            offset,
            limit,
        } => {
            let report = setup_review::read_report(&report)?;
            let view = setup_review::diagnostics(
                &report,
                code.as_deref(),
                &severity,
                state.as_deref(),
                offset,
                limit,
            )?;
            emit(&view, pretty)?;
            Ok(0)
        }
        Commands::CatalogInspect {
            root,
            file,
            table,
            rows,
            offset,
            limit,
            output_file,
        } => {
            let path = scope::relative(&file)?;
            let parent = path.parent().unwrap_or(Path::new(""));
            let project = Project::new(&root, &[parent.to_owned()], &[])?;
            let view = setup_review::catalog(&project, &path, table, rows, offset, limit)?;
            if let Some(path) = output_file {
                let bytes = setup_review::export_json(&root, &path, &view)?;
                emit(
                    &json!({
                        "artifact_saved":true,"artifact_bytes":bytes,
                        "table_count":view["table_count"],"total_rows":view["total_rows"],
                        "selected_rows":view["selected_rows"],"rows_shown":view["rows_shown"],
                        "rows_omitted":view["rows_omitted"],"row_offset_per_table":view["row_offset_per_table"]
                    }),
                    pretty,
                )?;
            } else {
                emit(&view, pretty)?;
            }
            Ok(0)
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
            let archived_total = inventory.archived_paths.len();
            let paths: Vec<_> = inventory
                .paths
                .iter()
                .skip(offset)
                .take(limit)
                .map(|p| scope::display(p))
                .collect();
            let truncated = offset.saturating_add(limit) < total;
            if brief {
                for path in &paths {
                    metric_println!("{path}");
                }
                if truncated {
                    metric_println!("[{} of {total} files shown; offset {offset}]", paths.len());
                }
                if archived_total > 0 {
                    metric_println!(
                        "[{archived_total} explicitly archived files retained in place]"
                    );
                }
                for error in inventory.problems.iter().take(10) {
                    metric_println!("! {error}");
                }
            } else {
                emit(
                    &json!({"paths":paths,"total":total,"offset":offset,"truncated":truncated,"archived_in_place":archived_total,
                    "problem_count":inventory.problems.len(),"problems":inventory.problems.iter().take(10).collect::<Vec<_>>()}),
                    pretty,
                )?;
            }
            Ok(if inventory.problems.is_empty() { 0 } else { 1 })
        }
        Commands::Search {
            scope,
            query,
            case_sensitive,
            limit,
            max_line_chars,
        } => {
            validate_queries(&query)?;
            bounded(limit, 1000, "limit")?;
            bounded(max_line_chars, 8000, "max-line-chars")?;
            if query.len() > 1
                && query
                    .len()
                    .saturating_mul(limit)
                    .saturating_mul(max_line_chars)
                    > 1_000_000
            {
                return Err(
                    "batch output budget too high; lower --limit or --max-line-chars".into(),
                );
            }
            let project = scope.project(Path::new("docs"))?;
            let results =
                retrieve::search_many(&project, &query, case_sensitive, limit, max_line_chars);
            for (_, result) in &results {
                metrics::group(result.hits.is_empty());
                metrics::limited(result.truncated || result.problem_count > 0);
                for h in &result.hits {
                    metrics::evidence(&h.path);
                }
            }
            let code = if results.iter().all(|(_, r)| r.problem_count == 0) {
                0
            } else {
                1
            };
            if brief {
                brief::search(&results);
            } else if results.len() == 1 {
                emit(&results[0].1, pretty)?;
            } else {
                let groups: Vec<_> = results
                    .iter()
                    .map(|(query, result)| json!({"query":query,"result":result}))
                    .collect();
                emit(&json!({"groups":groups}), pretty)?;
            }
            Ok(code)
        }
        Commands::Find {
            scope,
            query,
            limit,
            max_chars,
            max_files,
            indexed,
            cache_dir,
            related,
        } => {
            validate_queries(&query)?;
            bounded(limit, 10, "limit")?;
            bounded(max_chars, 8000, "max-chars")?;
            bounded(max_files, 20_000, "max-files")?;
            if related > 2 || (related > 0 && !indexed) {
                return Err("related must be 0 to 2 and requires --indexed".into());
            }
            if query
                .len()
                .saturating_mul(limit + related)
                .saturating_mul(max_chars)
                > 100_000
            {
                return Err("find output budget too high; lower --limit or --max-chars".into());
            }
            let project = scope.project(Path::new("docs"))?;
            if indexed {
                let cache_dir = knowledge::host_cache_dir(cache_dir);
                let mut engine = knowledge::Engine::with_cache(project, cache_dir.as_deref())?;
                let stats = engine.refresh(max_files)?;
                metrics::docs_index(&stats);
                let result = engine.search(&query, limit, max_chars, related)?;
                metrics::find_result(&result.result);
                let code = if result.result.incomplete { 1 } else { 0 };
                if brief {
                    if let Some(note) = &result.index.cache_note {
                        metric_println!("[{note}]");
                    }
                    brief::find(&result.result);
                } else {
                    emit(&result, pretty)?;
                }
                return Ok(code);
            }
            let result = find::find(&project, &query, limit, max_chars, max_files);
            metrics::find_result(&result);
            let code = if result.incomplete { 1 } else { 0 };
            if brief {
                brief::find(&result);
            } else {
                emit(&result, pretty)?;
            }
            Ok(code)
        }
        Commands::CodeSymbols { root, file, limit } => {
            let project = Project::new(&root, &[], &[])?;
            let report = code::inspect(&project, &file, limit)?;
            metrics::group(report.files.is_empty());
            metrics::limited(report.incomplete);
            for f in &report.files {
                metrics::evidence(&f.path);
            }
            if brief {
                for f in &report.files {
                    metric_println!("{} ({})", f.path, f.language);
                    for s in &f.symbols {
                        metric_println!(
                            "{}:{}-{} {}",
                            s.kind,
                            s.start_line,
                            s.end_line,
                            s.qualified_name
                        );
                    }
                    for i in &f.imports {
                        metric_println!("import:{} {}", i.line, i.syntax);
                    }
                }
                for f in &report.unavailable {
                    metric_println!("[unavailable: {f}]");
                }
                if report.incomplete {
                    metric_println!("[incomplete syntax analysis]");
                }
            } else {
                emit(&report, pretty)?;
            }
            Ok(if report.incomplete { 1 } else { 0 })
        }
        Commands::Impact {
            scope,
            changed,
            git,
            limit,
            depth,
            cache_dir,
        } => {
            let project = scope.project(Path::new("docs"))?;
            let changed = if git {
                code::git_changes(&project.root)?
                    .into_iter()
                    .filter(|p| !project.is_excluded(p) && !scope::in_archive(p))
                    .collect()
            } else {
                changed
            };
            let cache_dir = knowledge::host_cache_dir(cache_dir);
            let mut engine = knowledge::Engine::with_cache(project, cache_dir.as_deref())?;
            metrics::docs_index(&engine.refresh(2000)?);
            let report = engine.impact(&changed, limit, depth)?;
            metrics::output_limited(report.truncated);
            if brief {
                metric_println!(
                    "{} potential documentation impacts (review required)",
                    report.total
                );
                for finding in &report.findings {
                    metric_println!("{}", finding.path);
                    for reason in &finding.reasons {
                        metric_println!(
                            "  {}: {} via {}",
                            reason.relation,
                            reason.changed,
                            reason.via
                        );
                    }
                }
                if report.incomplete || report.truncated {
                    metric_println!("[incomplete or limited report]");
                }
            } else {
                emit(&report, pretty)?;
            }
            Ok(if report.incomplete { 1 } else { 0 })
        }
        Commands::Relations {
            scope,
            file,
            anchor,
            limit,
        } => {
            bounded(limit, 100, "limit")?;
            let mut engine = knowledge::Engine::new(scope.project(Path::new("docs"))?)?;
            metrics::docs_index(&engine.refresh(2000)?);
            let result = engine.relations(&file, anchor.as_deref(), limit)?;
            metrics::output_limited(result.truncated);
            if brief {
                for edge in &result.relations {
                    metric_println!(
                        "{} --{}--> {}",
                        edge.from.label(),
                        edge.kind.name(),
                        edge.to.label()
                    );
                }
                if result.truncated || result.incomplete {
                    metric_println!("[limited or incomplete graph]");
                }
            } else {
                emit(&result, pretty)?;
            }
            Ok(if result.incomplete { 1 } else { 0 })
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
            let truncated = offset.saturating_add(limit) < total;
            let shown: Vec<_> = headings.into_iter().skip(offset).take(limit).collect();
            metrics::group(shown.is_empty());
            metrics::output_limited(offset != 0 || truncated);
            if !shown.is_empty() {
                metrics::evidence(&scope::display(&file));
            }
            if brief {
                for h in &shown {
                    metric_println!(
                        "{}:{}-{} #{} {}",
                        scope::display(&file),
                        h.line,
                        h.end_line,
                        h.anchor,
                        h.title
                    );
                }
                if truncated {
                    metric_println!(
                        "[{} of {total} headings shown; offset {offset}]",
                        shown.len()
                    );
                }
            } else {
                emit(
                    &json!({"path":scope::display(&file),"headings":shown,"total":total,"offset":offset,"truncated":truncated}),
                    pretty,
                )?;
            }
            Ok(0)
        }
        Commands::Section {
            root,
            file,
            anchor,
            heading,
            start_line,
            start_column,
            max_lines,
            max_chars,
        } => {
            bounded(max_lines, 10_000, "max-lines")?;
            bounded(max_chars, 100_000, "max-chars")?;
            let file = scope::relative(&file)?;
            let project = Project::new(&root, &[], &[])?;
            let result = retrieve::section_selected(
                &project,
                &file,
                anchor.as_deref(),
                heading.as_deref(),
                (start_line, start_column),
                max_lines,
                max_chars,
            )?;
            metrics::group(result.text.is_empty());
            metrics::output_limited(result.truncated);
            metrics::evidence(&result.path);
            if brief {
                brief::section(&result);
            } else {
                emit(&result, pretty)?;
            }
            Ok(0)
        }
        Commands::LocateSymbols {
            root,
            symbol,
            scope,
            limit,
            repeat,
            cache_dir,
        } => {
            if !(1..=10).contains(&repeat) || scope.len() > 8 {
                return Err("repeat must be 1..10; at most 8 source scopes".into());
            }
            let cache_dir = knowledge::host_cache_dir(cache_dir);
            let mut index =
                code::SymbolIndex::new(Project::new(&root, &scope, &[])?, cache_dir.as_deref())?;
            let mut runs = Vec::new();
            for _ in 0..repeat {
                let run = index.locate(&symbol, limit)?;
                metrics::locate_result(&run);
                runs.push(run);
            }
            let incomplete = runs.iter().any(|r| r.incomplete);
            if repeat == 1 {
                emit(&runs[0], pretty)?;
            } else {
                emit(&json!({"runs":runs}), pretty)?;
            }
            Ok(u8::from(incomplete))
        }
        Commands::Context {
            root,
            request,
            expand,
            query,
            symbol,
            source_scope,
            file,
            changed,
            section,
            start_line,
            start_column,
            audit_index,
            scope,
            max_chars,
            cache_dir,
        } => {
            if start_line.is_some() && section.len() != 1 {
                return Err("a continuation requires exactly one section".into());
            }
            let mut sections: Vec<_> = section
                .iter()
                .map(|s| match s.split_once('#') {
                    Some((file, anchor)) => json!({"file":file,"anchor":anchor}),
                    None => json!({"file":s}),
                })
                .collect();
            if let Some(line) = start_line {
                sections[0]["start_line"] = json!(line);
                sections[0]["start_column"] = json!(start_column);
            }
            let request = json!({
                "request":request,"expand":expand,"queries":query,"symbols":symbol,"source_scopes":source_scope,"files":file,"changed":changed,
                "sections":sections,"audit_index":audit_index,"scopes":scope,"max_chars":max_chars
            });
            let text = mcp::run_context(&root, request, cache_dir)?;
            if brief {
                metrics::output(&text);
                print!("{text}");
            } else {
                emit(&json!({"text":text}), pretty)?;
            }
            Ok(0)
        }
        Commands::Mcp {
            root,
            scan,
            cache_dir,
        } => {
            mcp::run(&root, scan, cache_dir)?;
            Ok(0)
        }
        Commands::BenchKnowledge {
            areas,
            topics,
            repetitions,
        } => {
            let result = knowledge_bench::run(areas, topics, repetitions)?;
            let code = if result["ok"] == true { 0 } else { 1 };
            emit(&result, pretty)?;
            Ok(code)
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

#[cfg(all(windows, debug_assertions))]
fn main() -> ExitCode {
    // Unoptimized Clap builders exceed the default Windows executable stack.
    match std::thread::Builder::new()
        .stack_size(4 * 1024 * 1024)
        .spawn(run_cli)
    {
        Ok(cli) => cli.join().unwrap_or(ExitCode::FAILURE),
        Err(e) => {
            eprintln!("unable to start CLI: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(windows, debug_assertions)))]
fn main() -> ExitCode {
    run_cli()
}

fn run_cli() -> ExitCode {
    let cli = Cli::parse();
    let tracked = match &cli.command {
        Commands::SetupStatus { root, .. } => Some((root, "setup-status")),
        Commands::Validate { scope, .. } => Some((&scope.root, "validate")),
        Commands::CatalogInspect { root, .. } => Some((root, "catalog-inspect")),
        Commands::Inventory { scope, .. } => Some((&scope.root, "inventory")),
        Commands::Search { scope, .. } => Some((&scope.root, "search")),
        Commands::Find { scope, .. } => Some((&scope.root, "find")),
        Commands::CodeSymbols { root, .. } => Some((root, "code-symbols")),
        Commands::Impact { scope, .. } => Some((&scope.root, "impact")),
        Commands::Relations { scope, .. } => Some((&scope.root, "relations")),
        Commands::Headings { root, .. } => Some((root, "headings")),
        Commands::Section { root, .. } => Some((root, "section")),
        Commands::LocateSymbols { root, .. } => Some((root, "locate-symbols")),
        Commands::Context { root, .. } => Some((root, "project_context")),
        _ => None,
    }
    .map(|(root, op)| (root.clone(), op));
    let result = if let Some((root, op)) = tracked {
        let mut request = Vec::new();
        for arg in std::env::args_os().skip(1) {
            let bytes = arg.as_encoded_bytes();
            request.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            request.extend_from_slice(bytes);
        }
        metrics::measure(
            &root,
            "cli",
            op,
            &request,
            || {
                let result = execute(cli);
                if op != "validate" && matches!(result, Ok(1)) {
                    metrics::limited(true);
                }
                result
            },
            Result::is_ok,
        )
    } else {
        execute(cli)
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{}", json!({"ok":false,"error":error}));
            ExitCode::from(2)
        }
    }
}
