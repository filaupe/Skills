# DocAtlas 0.8.0-beta.9

- Drain in-flight MCP responses on normal STDIO closure. Align the default audit scope with the hub directory.
- Check the managed guide, README and hub with `guide-status` during independent integration. Preserve separate documentation validation for migration.
- Recognize common PT/EN implementation questions, separate mixed contract questions, and distinguish exact aliases from excerpt matches.
- Resume clipped lines by Unicode scalar position across CLI and MCP.
- Filter operation history by version. Report coverage, signed median, positive gain concentration, operational failures, validation findings and incomplete calls separately. Exclude empty or paginated heading results from strict gain.

# DocAtlas 0.8.0-beta.8

- Create new Windows index-cache and consent directories with an explicit current-user SID, private inheritable ACLs, and explicit user ownership rather than relying on OWNER RIGHTS. No automatic permission changes to existing directories.
- Distinguish directory-open failures from failed privacy verification and identify the affected project-cache layer. Read-only status checks the shared maintenance marker before reporting persistent mode. Clear refuses redirected or unsafe cache stores.
- Add regression tests for private ACL inheritance, inaccessible directories, unsafe maintenance markers, and redirected stores. Existing consent bindings, index formats, and project contents remain unchanged.

# DocAtlas 0.8.0-beta.7

- Automatically verify ordinary links to plain files in a fixed set of conventional project-root skill directories. The check is metadata-only, does not grant content access or create consent, and respects exclusions, sensitive paths, traversal, symlinks/reparse points, and catalog restrictions. Other link roots retain the existing explicit policy.
- Validation-cache revision 3 rechecks skill link targets; old diagnostic snapshots are not reused under the new semantics.
- Assisted setup no longer proposes a policy grant merely because the policy is absent when conventional skill links already pass validation.

# DocAtlas 0.8.0-beta.6

- Full setup resolves optional project index-cache consent before the documentation fast exit, including already-current projects. The agent requests approval only when needed, runs and verifies the CLI grant, and respects declined or revoked consent.
- Read-only and integration-only workflows do not change cache consent; validation diagnostic persistence remains independent of index consent. No change to index formats or the cache engine.

# DocAtlas 0.8.0-beta.5

- Windows agent-usage imports resolve the database and SQLite sidecars through the verified private directory, so conventional paths support reimport and comparison without weakening link or ACL checks.

- Unicode normalization and segmentation for multilingual lexical retrieval while retaining original evidence and exact identifiers. Explicit Portuguese technical spelling variants preserve accentless queries without general accent folding.
- Per-project consent for persistent document/code indexes. Directory flags and environment variables select storage but no longer authorize it. Separate diagnostic-cache opt-in remains unchanged.
- Read-only CLI/MCP `setup-status.index_cache` reports `enabled`, `mode`, `reason`, and `cache_dir` without creating consent configuration or altering authorization.
- Short write locks, consistent generations, and query-scoped reader leases allow concurrent sessions; idle MCP sessions do not block revocation or clearing. Documentation index format is 5; symbol snapshot format is 3 with SHA-256 verification.
- Corrupt document/symbol caches and interrupted generation publication explicitly fall back to memory without overwriting rejected persistent data. `cache clear --project --yes` removes only the selected project's cache and retains its consent.
- Automatic daily cache cleanup uses private last-used records, defaults to 30 inactive days/5 GiB per directory, and preserves active generations. `DOCATLAS_CACHE_MAX_AGE_DAYS` and `DOCATLAS_CACHE_MAX_BYTES` configure automatic limits; `prune` flags apply only to their current invocation.
- Client-specific setup status, project MCP configuration, and managed Claude Code guides alongside Codex and Antigravity integration.
- Shared incremental validation and explicit imports of normalized client-token measurements, separate from context estimates.
- English repository-owned documentation and reference file names. Former Portuguese reference paths have no aliases; external links must be updated using the mapping in references/migration.md.
- This release does not establish compatibility with every installed agent client or measured real-agent savings. Historical results below retain their original scope.

# DocAtlas 0.8.0-beta.4

- `gain` and `stats`: explicit comparable coverage, selected-evidence compression separate from strict savings, limitation reasons, reuse/restoration by surface, duplicate items, and locally exported bytes. Existing SQLite history remains readable.
- `project_context`: identical-item batch deduplication, adaptive budgets for multiple groups, and incomplete-retrieval diagnostics. Long lines are indexed fully through overlapping fragments with source-line references.
- `validate --report-file` and `catalog-inspect --output-file`: write results to explicitly selected new files outside the checkout and return only summaries to the agent.
- In this release, `DOCATLAS_CACHE_DIR` allowed operator-controlled CLI/MCP persistence with project/scope isolation, hash verification, and safe fallback; memory remained the default. The unreleased per-project consent requirement above supersedes that authorization behavior.
- No documentation schema change or publication of real-project data.

# DocAtlas 0.8.0-beta.3

- CLI `link-policy status/grant/revoke` manages private project-specific consent with explicit confirmation for changes.
- `setup-status --use-link-policy` and `validate --use-link-policy` use operator-persisted roots; default validation remains strict.
- `restricted_link` distinguishes targets unverified due to scope restrictions from proven broken or unsafe links.
- Setup guides granular authorization and revalidation without unnecessary migration; MCP remains read-only.

# DocAtlas 0.8.0-beta.2

- Ordinary out-of-scope link validation through `--link-root` and private project policies in MCP; authorized targets are neither indexed nor made readable.

# DocAtlas 0.8.0-beta.1

Pre-release for operational validation.

- Local SQLite monitoring: stats and gain, project/time filters, latency, and index reuse. Optional Codex JSONL reading separates real tokens from context estimates.
- Assisted CLI installation, Windows user PATH setup, and stable-path MCP registration, with read-only preflight and explicit consent. Custom configuration is preserved with authorized fallbacks.
- Read-only CLI/MCP setup-status supports unchanged reruns.
- More direct v6 guide, combined code/document retrieval, and partial-evidence signaling.
- Symbol-index snapshots and incremental records with SHA-256 and bounded compaction.
- Incremental transactional journal without File.Replace; exclusive checked writes and sequence/hash recovery.
- Efficient preflight: validation summaries, paginated report inspection, and read-only Markdown table extraction, without a native migrator.
- Symbol discovery with file#name selectors, compact alternatives, C# namespace qualification, and batch processing.
- Agent benchmarks with checkpoint resumption and separate infrastructure failures. Token/setup targets and MCP compliance remain unproven for the final version; see historical reports.

Documentation adoption remains on schema 2. `gain` does not measure tokens actually saved by an agent. Collection sends no network data. Each binary's platform and testing status must appear in the release package.

# DocAtlas 0.7.0

- Adoption with initial diagnostics, planning, isolated preparation, staged validation, and rollback; independent protocol integration (guide v5).
- Explicit in-place archives without moving or rewriting historical originals.
- Structured diagnostics and complete-report comparison through CLI `validate --baseline`.
- Optional PowerShell applicator for prepared Markdown plans with hashes, backups, journaling, recovery, and idempotence. It is not a migrator; the Rust core remains read-only.
- Symbol discovery through incremental lexical indexes and selective parsing with AST reuse and optional source scopes. Search remains bounded and syntactic, not semantic.

# DocAtlas 0.6.1

- Separates the interface into doc-atlas-setup, doc-atlas-audit, and doc-atlas-maintain. Binaries/references are shared at the plugin root; routine questions follow AGENTS.md without a search skill.
- Project guide v4: required retrieval for relevant tasks, simple-task exceptions, and MCP/CLI/index fallback.
- CLI context, adaptive budgets, and selective evidence retrieval; PT/EN technical vocabulary, conservative routing, and optional expansion.
- Optional integrity-checked CLI installers and shared distribution scripts.
- Three-skill layout validation and synthetic protocol-compliance benchmarks. Results depend on agent, cache, and complexity.
- Organization/migration is still agent-led. Symbol discovery remains budgeted; large-repository coverage is not guaranteed.

# DocAtlas 0.6.0

- Adoption/migration as the main operation; a persistent versioned AGENTS.md guide and README link.
- Schema 2, adaptive indexes, optional metadata, and incremental maintenance.
- Section-based Tantivy/BM25, incremental SHA-256 cache, optional persistence, explicit relations, and selective expansion.
- Tree-sitter, symbol discovery, and documentation impact candidates.
- MCP project_context with output budgets, batch operations, and compatibility with earlier tools.

Semantic dependencies are not resolved and model selection of MCP is not guaranteed. Queries do not write project files. No hooks or automatic global registration. Persistent cache is external, opt-in, and unencrypted.
