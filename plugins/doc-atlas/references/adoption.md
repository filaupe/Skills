# DocAtlas adoption and updates

Configure a project once so later sessions find and maintain context through the project guide without repeating the skill invocation. This workflow requires an adoption, organization, or migration request, or an explicit $doc-atlas-setup invocation without a narrower task. Read-only questions and audits never write.

## 1. Preflight

Resolve the authorized root, read applicable AGENTS instructions, check the root README, and identify the hub using [efficient preflight](efficient-setup.md). For integration-only work, skip inventory and full validation. If schema and guide are current, validate through the summary and stop without writing when correct. For migration, inventory paths once; do not open an entire large hub. Exclude dependencies, generated files, secrets, symlinks/junctions, and raw archives. Classify the project as new (no hub), legacy (missing schema or 1), current (schema 2), or future/invalid (above 2 or uninterpretable). For future/invalid schemas, report a blocker without changing the hub or guide. Read [migration](migration.md) for legacy structure, consolidation, or conflicts, and [transaction](transaction.md) before writing. Save complete initial validation, hashes, and a minimal plan in private local files; read only counts and samples. Identify the guide version. Initial errors are a baseline, not a reason to abandon preparing fixes.

## 2. Build or migrate in an isolated copy

- New project: create only real documentation and a minimal hub in the copy. Existing project: preserve its functioning hub, paths, documents, and metadata. Classify active documents, useful historical material, and archive originals following [structure](structure.md); preserve originals in place when possible. Do not reclassify documents to hide errors.
- Prepare changes and backups following [transaction](transaction.md). Compare initial and proposed validation with `--allow-legacy` and `--baseline`, without weakening scope. Require zero errors before promoting the schema in the copy; validate again in strict mode, then apply only through a reversible transaction. Validate the real root afterward. On failure, restore the migration's changes.
- When blocked, do not apply partial documentation changes. If a hub exists but the guide is not integrated, independent integration may precede an extensive migration. With a usable existing hub, continue only with independent protocol integration. Integration-only requests never change schemas, catalogs, or document bodies.

## 3. Permanent integration — required during setup

Install exactly one managed block in root AGENTS.md for Codex and Antigravity, or root CLAUDE.md for Claude Code, creating the file if missing. Integration may use an independent transaction (`integration` mode) even when migration is blocked, provided a real hub exists and there is no instruction conflict. Do not change documentation or schema in that mode. Copy the complete policy below, adapting only language, the actual relative hub path, and real scope without weakening requirements, exceptions, or fallback. For Claude Code replace the opening/closing `doc-atlas:agents` markers with `doc-atlas:claude`. Do not copy the catalog or entire skill.

~~~markdown
<!-- doc-atlas:agents -->
<!-- doc-atlas:guide-version: 6 -->
## DocAtlas — project context protocol

- **Required:** for unfamiliar topics or code, multiple files, code/docs cross-checks, impact, or audits, call `project_context` on the `docatlas` MCP server first, before catalogs or broad search; do not reinvoke the skill.
- In the same call, batch documentation facts in `queries` and code identifiers in `symbols`. Do not search documentation for a symbol when only code is needed. Use `files` for known files, `changed` for impact, and `audit_index` for audits. Check every piece of evidence; if something is missing, refine only that gap with `expand`, `sections`, `symbols`, or a targeted read.
- **Required fallback:** discover MCP once if it is not exposed. If absent or failing, use `docatlas context --brief` with relevant arguments; without the CLI, consult the [documentation hub](docs/README.md). Do not install tools or block the task because they are unavailable.
- **Exceptions:** general questions, simple reads of known paths, and sufficient context do not require retrieval. The protocol also applies while migration is pending; warnings and archives do not establish current contracts. After changes, check impact and maintain affected documents, facts, IDs, authorship, and material ADRs.
<!-- /doc-atlas:agents -->
~~~

- Exact opening/closing markers delimit the policy; `guide-version: 6` is independent of the documentation schema. Replace only a complete outdated block; if already correct, do not rewrite it. Duplicate/malformed markers or a future guide version are conflicts: report them without overwriting.
- Convert an unmarked older DocAtlas section only when unambiguously identifiable. Preserve project-specific instructions mixed into that section; do not duplicate or remove unknown policies. If ambiguous, report the blocker. Preserve bytes, BOM, line endings, and unaffected prefix/suffix. Do not create subdirectory AGENTS files merely to install the policy.
- Use the hub's actual relative link. For hubs outside docs, state the scope; if MCP cannot support it, use the index or CLI with `--scope`/`--index`. Add one hub link to the root README if missing, preserving its content. Create a minimal README only when absent and supported by real content.

### Recognize and replace earlier guides

The `## Documentação` section published in the first version, with the following five instructions, is a known legacy DocAtlas policy. It is not a custom section that must remain duplicated. The original Portuguese text below is retained for migration recognition:

~~~markdown
## Documentação

- Use [docs/README.md](docs/README.md) como índice documental único.
- Escolha o assunto no índice e abra diretamente o documento ou seção pertinente.
- Consulte relacionados e acervos somente quando necessários; não percorra dependências automaticamente.
- Preserve fatos, autoria, IDs e links; registre decisões arquiteturais materiais em ADR.
- Atualize esta seção somente quando mudar a política documental.
~~~

When these instructions are recognizable, including small differences in language, hub path, or formatting, replace them with the current guide. If the managed block already exists alongside the legacy block, remove only the recognized legacy duplicate and retain one current managed guide. Preserve additional custom instructions, including those in the same section. The requirement to record material architectural decisions in ADRs remains in the current guide. Do not delete generic documentation sections without identifying DocAtlas's instructions.

A valid managed block alone does not establish a complete migration: also check that the five legacy instructions are not duplicated before declaring adoption complete.

## 4. Acceptance and reruns

Validate again without `--allow-legacy`. Do not declare adoption complete with errors, a missing guide, or unresolved conflicts. Report protocol integration, documentation compliance, and client availability separately. Approved integration with blocked migration is legitimate but does not establish documentation compliance. Confirm schema 2, coverage, unique routes, valid IDs/links, one current managed client guide, a real hub, mandatory first retrieval, fallback, exceptions, impact/maintenance instructions, the README link, and preservation of originals. Report relevant warnings.

On another explicit invocation, check schema and guide version and update only what is necessary. When structure and guide are correct, with no legacy duplication or actual changes, preserve every file byte for byte. Later queries do not perform setup or full audits by default. Maintenance is incremental.

The agent performs setup with project write permissions, isolated preparation, a plan, and rollback; MCP and the Rust core remain read-only for project content. The optional PowerShell applicator does not decide migration. Documentation adoption changes no global configuration, global AGENTS, hooks, marketplaces, or code. Optional environment preflight is separate and requires authorization for its changes; see [installation](installation.md). If permission is unavailable, explain the blocker. After adoption, test new sessions with normal tasks and the installed guide. Measure protocol compliance (first retrieval, legitimate fallback, and exceptions), correctness, rounds, and tokens; spontaneous skill discovery is not the acceptance criterion. The project policy is mandatory, but compliance still depends on the agent and tool availability. Separate one-time setup cost from recurring cost.
