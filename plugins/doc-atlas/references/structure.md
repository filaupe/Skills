# Documentation structure — schema 2

- [Organization procedure](#organization-procedure)
- [Single entry point and adaptive indexes](#single-entry-point-and-adaptive-indexes)
- [Scale and budget](#scale-and-budget)
- [Client guides and README](#agents-claude-and-readme)
- [Suggested destinations](#suggested-destinations-not-requirements)
- [Metadata and content](#metadata-and-content)
- [Archives and historical documents](#archives-and-historical-documents)

## Organization procedure

1. Identify the existing hub and applicable instructions; inventory in-scope paths once. Do not modify a schema above 2. For legacy structure, duplicates, moves, or conflicts, also consult migration.
2. Identify real documents, each route, the index budget, and affected links. Fully read only documents that will be transformed; to index an unchanged document, use its title, headings, and enough content for a factual description.
3. Adapt the catalog to the volume and existing structure without duplicating entries. Add the route to AGENTS/README when needed. Preserve bytes of unaffected files and sections.
4. Compare before writing; validate paths, coverage, optional IDs, and links. For migration/adoption, validate the catalog before writing the schema 2 marker and again afterward. Use the optional native validator or equivalent checks. Do not claim compliance without actual validation.

## Single entry point and adaptive indexes

The default entry point is `docs/README.md`. If a functioning hub already exists (documentation site, versioned wiki, or monorepo), preserve its path and structure and use it as the single entry point with routes to areas/packages. Do not duplicate catalogs or move files just to match naming conventions.

The hub has minimal YAML front matter with `documentation_schema: 2`, only in the hub. Preserve useful existing metadata. A higher schema is incompatible: never downgrade it. The root README remains reader-oriented with a relative hub link.

Use one managed Markdown block per index, delimited by explicit markers:

```markdown
<!-- doc-atlas:index -->
| Topic | When to consult | Document / section |
| --- | --- | --- |
| Authentication | Login, sessions, and token expiration | [Authentication](auth.md#session) |
<!-- /doc-atlas:index -->
```

Table headings may use the project's language. Catalog recognition validates table structure and destination links; English documentation is not required. Existing Portuguese and English catalog formats remain compatible.

Each canonical document appears once in the catalog's main route; contextual links outside the block are unrestricted. Targets may include stable anchors. Include real domain terms, component names, acronyms, and useful synonyms in brief descriptions; do not repeat business rules or invent keywords. Use relative paths, encoding spaces and reserved characters as needed. Archive indexes list their originals without indexing them in the main catalog.

## Scale and budget

Start with a flat index. The experimental reference budget for the hub and each index is 4,000 characters (approximately 500–1,000 tokens, depending on language/model) or 40 entries. When exceeded, group by area, package, or topic with local indexes. The hub points to these indexes without repeating their child entries. Prefer at most two index levels before a document; subdivide further only when necessary. Do not create empty levels or folders for small projects. Preserve better existing structures and justify adjusted limits.

When a document exceeds 12,000 characters, consider separating independent topics without fragmenting coherent context or breaking references. Do not split solely by size. Use descriptive headings and explicit entries for extensive topics. Retrieval should find the heading and read its range, not assume that an anchor automatically reduces reading.

## AGENTS, CLAUDE, and README

The root client guide and README hub link are required parts of authorized adoption/update; see [adoption](adoption.md). Codex and Antigravity use AGENTS.md; Claude Code uses CLAUDE.md. Use the versioned block with the actual hub. Preserve unaffected bytes, sections, and scopes; do not duplicate catalogs/guides or create subdirectory guides merely to install the policy. Queries and audits neither create nor modify files. Preserve monorepo hierarchies and local indexes.

## Suggested destinations, not requirements

| Area | Suggested path |
| --- | --- |
| Overview and vocabulary | docs/00-overview/ |
| Requirements, use cases, and stories | docs/01-requirements/ |
| Architecture, data, and integrations | docs/02-architecture/ |
| Architectural decisions (ADRs) | docs/03-decisions/ |
| Operations and observability | docs/04-operations/ |
| Changes | docs/05-changelog/ |
| Internal and external archives | docs/_archive/legacy/ and docs/_archive/external/ |

Create only destinations with real content. Preserve functioning Docusaurus, MkDocs, and monorepo structures. Keep specialized files in the most appropriate domain. Create ADRs only for documented material decisions or when requested; preserve existing decision, use-case, and story IDs. Do not introduce templates, placeholders, or empty archives.

## Metadata and content

Ordinary documents do not require front matter: a clear Markdown title and useful headings suffice. Schema 2 remains valid without individual document metadata. Use optional fields only when useful and supported by project evidence; do not fill empty lists or automatically generate `owner`/`status`. Preserve data, authorship, IDs, and existing tool properties.

| Optional field | Use |
| --- | --- |
| `id` | Unique stable identity, needed only when other documents must reference it. |
| `aliases` | YAML list of alternate names, acronyms, and established domain terms. Global uniqueness is unnecessary. |
| `depends_on` | List of document IDs with verified documentation dependencies; not a mandatory reading order. |
| `code_refs` | YAML list of literal file paths relative to the project root using `/`: code, tests, or configuration supporting the document. |
| `doc_type` | Optional primary purpose: `tutorial`, `how-to`, `reference`, or `explanation`. |
| `updated`, `tags` | Actual change date and real terms when useful; preserve existing fields. |

Illustrative multilingual example; do not copy the values automatically:

```yaml
---
id: auth-session
aliases:
  - autenticação
  - authentication
  - sessão do usuário
depends_on:
  - user-identity
code_refs:
  - src/Services/AuthService.cs
doc_type: reference
---
```

Use `aliases` only for terms actually used in the project; avoid generic terms and duplicates. A phrase shared by several documents needs disambiguation, not automatic renaming. `depends_on` references an existing ID rather than a filename. `code_refs` contains concrete paths, not globs, URLs, absolute paths, `..`, or symbol selectors. Check files and relationships before recording a link. A declared relation proves neither runtime dependency nor test coverage. Do not automatically read referenced code for a documentation query.

The Rust core uses IDs, aliases, dependencies, and declared references as retrieval cues; it returns body excerpts and identifies cues when relevant. Audits retain ID/dependency checks, validate field formats, and warn about missing/unsafe code references, duplicates, or unknown types. They never modify documents. Ordinary Markdown links remain the standard navigation format; no Obsidian-specific syntax is required.

### Document purpose (Diátaxis)

| Purpose | `doc_type` | What to write |
| --- | --- | --- |
| Tutorial | `tutorial` | Guided learning with a starting point, steps, and a verifiable outcome. |
| How-to guide | `how-to` | A real task's procedure, prerequisites, and sufficient steps. |
| Reference | `reference` | Contracts, parameters, interfaces, rules, configuration, and factual behavior. |
| Explanation | `explanation` | Context, reasons, alternatives, decisions, and consequences. |

Classify by reader needs, not folder names. The field is an optional refinement rather than a mandatory taxonomy. Keep existing ADRs, requirements, runbooks, and structures. For mixed purposes, preserve coherent content or split only when useful. Do not create four folders, empty documents, mandatory templates, or duplicates to satisfy the classification.

Document only verifiable facts. Preserve decisions, alternatives, consequences, credits, and provenance; commands need project evidence and must not be executed merely because they are documented. Do not invent workflows, criteria, or metrics. Use relative Markdown links and validate paths and anchors; the validator does not fetch external URLs.

## Archives and historical documents

Distinguish three states through content, authorship, dates, purpose, and references, rather than folder names:

- **Active:** current contracts, instructions, or knowledge; maintain a canonical route and full validation.
- **Useful history:** decisions, changelogs, or historical explanations still used as references. Keep a canonical route, unique IDs, and valid links/dependencies. Age alone does not make a document a raw archive.
- **Archive original:** snapshots, handoffs, external sources, or historical records retained for provenance, without asserting current behavior. Preserve bytes, IDs, paths, and authorship. Do not archive active documentation to conceal errors.

The `_archive` convention remains available. To preserve existing paths, explicitly declare historical originals in a managed `<scope>/_archive/index.md` catalog with `archive_in_place: true` front matter. It must be reachable from the hub and route to existing files. The validator recognizes originals declared there, including reachable `index.md` subcatalogs inside the `_archive` tree, without moving them. Table descriptions should explain provenance and historical purpose.

~~~markdown
---
archive_in_place: true
---

# Historical archive

<!-- doc-atlas:index -->
| Topic | When to consult | Document / section |
| --- | --- | --- |
| Earlier record | History; snapshot of a superseded decision | [Original](../history/record.md) |
<!-- /doc-atlas:index -->
~~~

Paths are relative to the catalog. In-place original routes must target whole in-scope Markdown files without fragments, globs, directories, symlinks, or reserved README.md, AGENTS.md, and index.md names. Do not use archive tables for reference links to active documents; place those links outside the managed block. Ignored catalogs do not classify files. Invalid catalogs never authorize omission; diagnostics identify the failure. An active route to an archive original is an error.

Archive originals are excluded from canonical search, the active graph, mandatory coverage, and internal ID/link uniqueness checks. The catalog and its paths are validated, and reports count originals preserved in place. This does not establish that historical internal links remain current; do not automatically rewrite or follow absolute snapshot links. Active document dependencies still require valid active IDs. Read originals explicitly only for authorized historical tasks using bounded file tools. Do not archive decisions or contracts still in use merely because they contain errors.
