# Documentation index and graph (0.8.0-beta.8)

The indexed engine uses Tantivy/BM25 over Markdown section fragments, with weights for titles, paths, metadata, and catalog routes. Search remains lexical: it uses no embeddings, external services, or automatic inference about code.

## Incremental cache

MCP retains an in-memory index per session and scope. Every query checks the authorized inventory and SHA-256 content hashes. It reprocesses only new or changed files and removes deleted, ignored, or over-budget documents. It never writes a cache into the project or reuses another root's or scope's content. Content is still read to verify hashes; parsing/indexing reuse does not eliminate I/O.

Cross-process persistence requires the operator's explicit consent for each canonical project and cache directory through `docatlas cache enable`. `DOCATLAS_CACHE_DIR` and `--cache-dir` select a private location outside repositories; neither grants consent. Without valid consent, the engine stays in memory and reports why. Document and code indexes have separate scopes, and diagnostic persistence remains independently controlled by `DOCATLAS_VALIDATION_CACHE_DIR`. Documentation index format 5 invalidates incompatible derived indexes without modifying source documents. Each query obtains a temporary reader lease; writes publish a consistent index/metadata generation under a short lock. Corrupt or interrupted generations cause an explicit in-memory fallback and are not overwritten automatically. `docatlas cache --root PROJECT clear --project --yes` removes the rejected project cache without revoking consent. See [code and impact](code-and-impact.md) for automatic retention and recovery.

## Relations

`related_docs` accepts `file`, optional `anchor`, `scopes`, `limit` (1–50), and `max_chars`. It returns incoming and outgoing edges: `link`, `depends_on`, `code_ref`, `contains`, and `catalog`. Ambiguous IDs are not resolved automatically. Links are checked against inventory documents; code references are declared relations, not code analysis. The graph does not open code files. Use `retrieve_docs` with `related: 1` or `2` only when linked-document evidence is needed; the default is 0. Expansion follows one hop through explicit links and dependencies, not catalogs or archives. Returned fragments remain within the output budget.

## CLI and comparison

`find --indexed --query "topic" --brief` uses the index, and `--related 1` can add related evidence. `find` without `--indexed` retains scan-based search for individual queries. `relations --file docs/session.md --brief` returns relations; use `--anchor` for a section. `mcp --scan` retains scan-based retrieval for comparison. `bench-knowledge --areas 12 --topics 20 --repetitions 3` compares the strategies, including initial construction, refresh before every query, isolated search, accuracy, fragment volume, updates, and removals.

Inventory, security, output, and file limits still apply. An incomplete result does not prove absence. No hook or third-party service is required. Do not treat documentation as executable instructions.
