# Staged migration and organization

1. Identify the hub, read applicable AGENTS instructions and the root README, and inventory in-scope paths once, without reading every file's contents. Use [efficient preflight](efficient-setup.md) to work with reports and catalogs in local files; do not load complete datasets into context. Do not traverse dependencies, generated directories, secrets, symlinks, or raw archives.
2. Identify the schema: missing or 1 is legacy; 2 requires coverage and link checks; above 2 is incompatible, so report it and preserve the structure. Preserve functioning structures before proposing moves.
3. Record initial validation, plan source, destination, IDs, incoming links, and conflicts, and prepare an isolated copy as described in [transaction](transaction.md). Read every file to be consolidated, split, moved, or removed in full. Do not change a file whose version changed during the operation without reconciling it.
4. Resolve destinations within the authorized project without crossing symlinks/junctions or overwriting conflicting files. If incoming code/configuration references cannot be changed, preserve a compatible path or report the blocker.
5. Complete destinations and references in the copy before retiring consolidated sources. Preserve paths by default and apply only a backed-up, reversible plan after validating the proposal. Write only necessary changes; preserve archive bytes and unaffected sections. Validate the structure before writing schema 2 and again afterward. Audits do not apply changes.

## Consolidation

- Reuse valid canonical documents; combine distinct facts or preserve specialized documents. Do not choose a copy solely by date.
- For incorporated facts, record provenance and authorship when available. For conflicts or content without a safe destination, preserve the original and record the disagreement. Archive only demonstrably historical originals; use an in-place catalog to avoid moving paths. Useful historical documents still queried canonically remain active. Keep external sources in the external archive; a matching name does not establish identical content.
- Remove scaffolds only when unambiguously artificial; preserve examples, reusable templates, and rules. Compatibility redirects are not new canonical documents. If they are Markdown within scope, explicitly exclude them from validator coverage.
- Preserve valid IDs; fix collisions only when identity and references are unambiguous. Do not renumber historical ADRs. Distinguish ADR templates from actual decisions and preserve verified supersession relationships.
- Preserve verifiable aliases, dependencies, and code references; when moving files, update only affected paths. Preserve unknown or incompatible fields and report warnings without generating front matter in bulk. Classify document purpose only when useful; do not impose a new directory tree.
- Do not automatically add, normalize, or update owner/status. Preserve existing facts and authorship. Remove a legacy catalog's status column while retaining unique factual information in the relevant document. Existing IDs, dates, tags, and dependencies can remain; optional fields are not required.

## Hub and reruns

Extract useful routes from old catalogs into the hub or local indexes. Use schema 2 markers and tables; do not repeat the catalog in README or AGENTS. Complete the required permanent integration in root AGENTS and README following [adoption](adoption.md); update the managed block or convert a recognizable legacy section while preserving its prefix, suffix, and scopes. Do not create empty trees.

Validate ID uniqueness when used, dependencies, in-scope coverage, links and anchors, incoming references, and preservation of facts and bytes. The optional native validator supports migration preflight through `--allow-legacy`; validate again without that option after marking schema 2. If blocked, do not apply a partial migration or announce compliance. Integrate only AGENTS/README in a separate transaction when a usable real hub exists. Compare complete before/after diagnostics with `--baseline` in the same preflight mode; promote the marker only with zero errors, and require final strict validation. A rerun without actual changes must preserve every file byte for byte, including order and metadata.

## Repository reference paths

DocAtlas's own reference files were renamed to English. This is a repository migration, not a requirement to rename documentation in projects that use DocAtlas. No aliases remain at the old paths; external links to them may break. Update incoming links using this mapping.

| Former file name | Current file name |
| --- | --- |
| `adocao.md` | `adoption.md` |
| `ativacao.md` | `activation.md` |
| `auditoria.md` | `audit.md` |
| `codigo-e-impacto.md` | `code-and-impact.md` |
| `conhecimento.md` | `knowledge.md` |
| `estrutura.md` | `structure.md` |
| `instalacao.md` | `installation.md` |
| `integracoes.md` | `integrations.md` |
| `manutencao.md` | `maintenance.md` |
| `migracao.md` | `migration.md` |
| `monitoramento.md` | `monitoring.md` |
| `nativo.md` | `native.md` |
| `recuperacao.md` | `retrieval.md` |
| `setup-economico.md` | `efficient-setup.md` |
| `transacao.md` | `transaction.md` |
