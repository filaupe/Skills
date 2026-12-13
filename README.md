# Skills

Plugin and skill marketplace for AI agents, with Codex, Claude Code and Antigravity integrations.

| Plugin | Version | Description |
| --- | --- | --- |
| [DocAtlas](plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md) | 0.8.0-beta.9 (pre-release) | Documentation adoption, migration, and local project intelligence. |

## What's new in 0.8.0-beta.9

DocAtlas now drains pending replies on MCP shutdown, resumes clipped lines, recognizes exact aliases and PT/EN implementation questions, and uses consistent audit scopes for nested hubs. The new `guide-status` command checks client integration independently of migration.

Use `docatlas gain --operation-version 0.8.0-beta.9 --json` to isolate a version. Check comparable coverage, per-call median and concentration alongside aggregate gain. See [monitoring](plugins/doc-atlas/references/monitoring.md) and the [offline comparison](benchmarks/README.md#offline-retrieval-comparison).

## What's new in 0.8.0-beta.8

- Windows index-cache directories use explicit account-bound private permissions. Cache status checks the shared maintenance marker, reports access failures separately from privacy verification failures, and refuses redirected stores before clearing. Existing consent and index formats are unchanged.

## What's new in 0.8.0-beta.7

- Metadata-only validation of ordinary local links into a fixed set of conventional project skill directories, without a private link-policy grant. Reading, indexing, unsafe paths, catalog routes, and external link policies remain restricted.

## What's new in 0.8.0-beta.6

- Assisted per-project index-cache consent during full setup, including already-current projects. No manual commands or repeated grants; diagnostic persistence remains independent.

## What's new in 0.8.0-beta.5

- Unicode lexical retrieval with evidence coverage and exact identifier matching.
- Shared, consent-based per-project document and symbol caches, with integrity checks and bounded cleanup.
- Incremental validation, client-specific setup, and normalized token-usage imports for three agent clients.
- English repository references; multilingual project documents remain supported.

## What's new in 0.8.0-beta.4

- Detailed coverage, evidence compression, and limitation metrics, separate from actual token savings.
- Long-line retrieval, batch deduplication, and adaptive context budgets.
- Export reports and catalogs to private files, with summarized stdout.
- Persistent CLI/MCP indexes require explicit consent per project through `docatlas cache enable`. `DOCATLAS_CACHE_DIR` and `--cache-dir` select the directory; they do not grant authorization.

## What's new in 0.8.0-beta.3

- Private per-project management through `docatlas link-policy status|grant|revoke`, with explicit authorization for changes.
- Opt-in parity with MCP via `--use-link-policy`; `restricted_link` diagnostics do not make targets searchable.
- Safe assisted setup for restricted links. See [link policy](plugins/doc-atlas/references/mcp.md#restricted-links-and-private-project-policy).

## What's new in 0.8.0-beta.1

- Incremental adoption with `setup-status`: stop when the project is already up to date.
- Project-level Claude Code and Antigravity integrations: see [integrations](plugins/doc-atlas/references/integrations.md). Client status does not establish installation or connection.
- `validate --force` runs full validation; `validate --changed` attempts to reuse previous analysis and reports fallback. Persistent validation caching requires a private `DOCATLAS_VALIDATION_CACHE_DIR` outside the project; without it there is no persistent cross-process reuse.
- Guide v6 for code/documentation retrieval and incremental symbol-index persistence.
- Assisted CLI/PATH/MCP installation with explicit consent, without overwriting custom configuration.
- `docatlas gain` and `docatlas stats`: local SQLite metrics, project/time filters, and optional Codex log analysis.

This is a pre-release for practical validation, not a stable version. See the [changelog](plugins/doc-atlas/CHANGELOG.md), [installation documentation](plugins/doc-atlas/references/installation.md), and [benchmark methodology](benchmarks/README.md).

## Pre-release distribution

The package contains six executables. See [build provenance and status](plugins/doc-atlas/bin/BUILD-STATUS.json) and [SHA-256](plugins/doc-atlas/bin/SHA256SUMS). Binaries are not externally signed.

## Installation and updates

```powershell
codex plugin marketplace add filaupe/Skills --ref marketplace
codex plugin add doc-atlas@filaupe-skills
```

To update an installation already using the marketplace branch:

```powershell
codex plugin marketplace upgrade filaupe-skills
codex plugin add doc-atlas@filaupe-skills
```

The marketplace branch distributes verified packages. If the old marketplace points to main, migrate its registration once: Codex refuses adding the same source with a different ref. See [pre-release notes](https://github.com/filaupe/Skills/releases) for platforms actually published. Main contains source and may contain binaries from an earlier version; installers reject binaries whose version differs from the manifest. Builds support Windows, Linux, and macOS on x64/ARM64. On packaged platforms, the CLI requires no Rust, Python, Node, or local AI model at runtime.

For development follow [AGENTS.md](AGENTS.md): run local code tests, commit and push, and confirm remote package publication before testing marketplace installation or updates in Codex. If a separate candidate is required, use a dedicated remote branch without installing a second marketplace simultaneously. Never create local marketplaces. If publication fails, keep the official installation and report the pending work.

Migrate the old source only if filaupe-skills was previously added without the marketplace ref:

```powershell
codex plugin marketplace remove filaupe-skills
codex plugin marketplace add filaupe/Skills --ref marketplace
codex plugin add doc-atlas@filaupe-skills
```

This removes only the filaupe-skills marketplace; do not remove others. The managed CLI, metrics database, and stable-path MCP registration are independent.

### CLI installation and MCP registration

Run the installed package script once, adjusting its version, and repeat after updates. On Windows it copies the executable to %LOCALAPPDATA%/DocAtlas/bin, adds the directory to the user PATH, and registers MCP using the stable path. Use `-NoPath` to preserve PATH or `-SkipCliInstall` to register the package directly. Linux/macOS install to `~/.local/bin`; if absent from PATH the script prints the export instruction. Installing only the plugin does not guarantee a global PATH change; no automatic hooks are used.

```powershell
$homeCodex = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
$plugin = Join-Path $homeCodex 'plugins/cache/filaupe-skills/doc-atlas/0.8.0-beta.9'
& (Join-Path $plugin 'scripts/register-mcp.ps1')
```

Linux/macOS:

```sh
sh "${CODEX_HOME:-$HOME/.codex}/plugins/cache/filaupe-skills/doc-atlas/0.8.0-beta.9/scripts/register-mcp.sh"
```

Registration is independent of skill installation. Do not set cwd to the plugin directory. Open a new session in the project. No hooks or global AGENTS changes are made. Use `codex mcp remove docatlas` to remove the server. See [MCP](plugins/doc-atlas/references/mcp.md) and the [optional compact profile](plugins/doc-atlas/references/activation.md).

## Local monitoring

```powershell
docatlas gain
docatlas stats --global
docatlas stats --project --days 7
docatlas stats --json
docatlas stats --codex-log "C:/path/to/session.jsonl"
```

CLI and MCP calls store only numeric data and salted identifiers in local SQLite. No telemetry is sent and Codex histories are not read automatically. `gain` estimates context as UTF-8 bytes / 4, using full selected evidence files as a baseline; it does not measure causal agent token savings. For observed tokens, explicitly provide a JSONL log. See [monitoring](plugins/doc-atlas/references/monitoring.md).

History starts with the first successful call while collection is enabled. To monitor one project, run `docatlas stats --project --days 7` in its root. Collection requires write access to the local metrics directory; collection failure does not block a query. Synthetic benchmarks must not contaminate operational history. Set `$env:DOCATLAS_METRICS = '0'` in PowerShell to disable collection.

## Assisted installation during initial adoption

To avoid running installers manually, invoke `$doc-atlas-setup` after installing the plugin. The agent checks CLI, PATH, and MCP without writing and requests authorization only for required actions. Open a new Codex session after installing or updating the CLI or MCP. No permission is requested when the environment is ready. Denial does not prevent adoption using compatible tools. See [assisted installation](plugins/doc-atlas/references/installation.md).

## Usage: adopt once, query normally

### Skills

| Skill | Responsibility |
| --- | --- |
| [`$doc-atlas-setup`](plugins/doc-atlas/skills/doc-atlas-setup/SKILL.md) | Initial adoption, organization, migration, and installation of the project guide. |
| [`$doc-atlas-audit`](plugins/doc-atlas/skills/doc-atlas-audit/SKILL.md) | Read-only documentation diagnostics. |
| [`$doc-atlas-maintain`](plugins/doc-atlas/skills/doc-atlas-maintain/SKILL.md) | Incremental updates to affected documentation and indexes. |

There is no search skill: AGENTS.md guides direct MCP/CLI use for relevant tasks. The three skills share `plugins/doc-atlas/references/` and `plugins/doc-atlas/bin/`, without duplicating executables.

In the project to adopt, invoke:

```text
Use $doc-atlas-setup to adopt or update this project.
```

After environment preflight, when applicable, project inspection begins with `docatlas setup-status --root .` or MCP `setup-status`. With `up_to_date`, the skill skips documentation changes; full setup first checks optional persistent index-cache consent and, for a project without consent, offers to configure it. After approval the agent runs and verifies the project-bound grant, so no manual command is required. When changes are needed, adoption organizes or migrates documentation, installs or updates the guide, and integrates the README link. The workflow preserves custom instructions, facts, and authorship and validates before and after migration. Read-only queries and audits never start setup. Use `--client codex|claude|antigravity` to inspect a specific integration; Claude Code uses CLAUDE.md, while Codex and Antigravity use AGENTS.md.

| Operation | Example |
| --- | --- |
| Adoption | Use $doc-atlas-setup to adopt or update this project. |
| Query | What is the session contract? Check code and documentation. |
| Impact | Which documents should be reviewed if I rename this file? |
| Audit | Use $doc-atlas-audit to audit links and orphaned documents without editing. |
| Maintenance | Use $doc-atlas-maintain to update only affected documentation. |

The adoption guide requires DocAtlas as the first retrieval for relevant tasks, with MCP → CLI → index fallback and exceptions for simple reads or sufficient context. Later sessions do not need to invoke the skill again. The documentation schema remains 2; update existing guides through another adoption invocation. See [adoption](plugins/doc-atlas/references/adoption.md) and [structure](plugins/doc-atlas/references/structure.md).

### Safe adoption

The agent performs migration with initial diagnostics, an isolated preparation copy, validation, and a reversible plan. The project protocol can be installed independently of documentation compliance. Optional archive catalogs preserve historical originals at their existing paths. The Rust core remains read-only with respect to project files. See [transaction](plugins/doc-atlas/references/transaction.md) and [structure](plugins/doc-atlas/references/structure.md).

## Native core

- Section-based BM25 search (Tantivy), aliases, code references, explicit relations, and incremental caching.
- Unicode canonical normalization and segmentation, while preserving original evidence, exact identifiers, paths, and meaningful marks. Queries should use the content's language; the existing PT–EN technical vocabulary bridge remains available.
- `project_context` combines document retrieval, symbol discovery, file maps, impact analysis, audits, and section reads. Earlier tools remain available.
- Tree-sitter for C#, TypeScript/TSX, JavaScript, Python, and Rust. This is syntax analysis, not semantic resolution or a call graph.
- A graph of explicit relations, backlinks, dependencies, and impact candidates. Queries never write project files.

The documentation schema remains 2; the guide has its own version. The agent performs adoption and organization under project permissions. Results may be incomplete. See [index and graph](plugins/doc-atlas/references/knowledge.md), [code and impact](plugins/doc-atlas/references/code-and-impact.md), and [CLI](plugins/doc-atlas/references/native.md).

### Persistent index consent

```powershell
docatlas cache --root . status
# Only after the operator authorizes persistence for this project:
docatlas cache --root . enable --yes
docatlas cache --root . stats
docatlas cache --root . disable
# Remove only this project's cached indexes, after confirming deletion:
docatlas cache --root . clear --project --yes
```

Cache directories are private and external to projects. `DOCATLAS_CACHE_DIR` and `--cache-dir` choose the directory and never authorize persistence by themselves. Revocation stops reuse without deleting data. Unavailable, unsafe, corrupt, or unverifiable cache state falls back to memory with an explicit reason. Corrupt or interrupted persistent generations remain untouched; `clear --project --yes` recovers that project's cache without revoking consent. Idle MCP sessions do not hold reader leases between queries. Automatic daily cleanup uses private last-used records, defaults to 30 inactive days and 5 GiB, and preserves active generations; configure it with `DOCATLAS_CACHE_MAX_AGE_DAYS` and `DOCATLAS_CACHE_MAX_BYTES`. CLI/MCP `setup-status` expose read-only `index_cache` status. Validation diagnostics use a separate opt-in through `DOCATLAS_VALIDATION_CACHE_DIR`. See [cache details](plugins/doc-atlas/references/code-and-impact.md#persistent-index-cache).

### Repository language and path migration

Repository-owned content and new file names are English. This rule does not require English in user projects, source documentation, or conversations. Multilingual compatibility fixtures, third-party licenses, and historical benchmark evidence retain their original content.

Reference file names now use English without aliases for the former Portuguese paths. External links to removed paths may break; update them using the [path migration table](plugins/doc-atlas/references/migration.md#repository-reference-paths).

## Development and distribution

Rust >= 1.90 and Cargo are needed only for compilation. Use `cargo test --locked` and `cargo build --release --locked`. The Windows x64 executable uses a static CRT. Cross-platform builds use the native GitHub Actions matrix or the Docker image pinned by the script. To reproduce:

```powershell
.\build-release.ps1 -DockerContext g15 -StageUnixExecutables
```

Omit `-DockerContext` to use the current context. Windows ARM64 and macOS require execution tests on their target systems; Linux ARM64 can be tested through emulation. Binaries have SHA-256 checksums, not external signatures.

- [Examples](examples/doc-atlas/README.md)
- [Benchmarks and methodology](benchmarks/README.md)

Historical results for the initial candidate showed 18/21 tasks meeting the strict criterion (85.71%) and a 92.47% median reduction in index persistence time for one changed file. The final real-agent matrix was interrupted; neither 80% total setup savings nor 95% MCP compliance has been established for the published version. Offline results are not Codex token savings. Evaluate recurring tasks after adoption, neutral prompts, a control without the plugin, factual correctness, latency, cached tokens, and actual calls.

## License

[Unlicense](LICENSE). See the [dependency inventory and third-party notices](plugins/doc-atlas/licenses/README.md).
