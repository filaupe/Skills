# Contextual DocAtlas activation

## Compact profile (Codex)

The server preserves its specialized tools for compatibility. For daily use, expose only `project_context`, which combines documentation search, symbols, syntax maps, impact, audit, and section reads. In Codex CLI 0.172.0, the following fields can be configured in an already registered `docatlas` MCP entry:

```toml
[mcp_servers.docatlas]
enabled_tools = ["project_context"]
omit_tools_from = ["deferred", "code_mode"]
startup_readiness = "connection"
```

Add these fields to the existing table without replacing `command`, `args`, or other options. Do not duplicate the table. Direct exposure removes one discovery step and helps follow the AGENTS.md protocol; do not change other MCP configurations. To use specialized tools too, add their names to `enabled_tools` or remove the list. Check compatibility with the Codex version in use.

## Project integration

Explicit adoption with $doc-atlas-setup creates, organizes, or migrates documentation and installs or updates the persistent client project guide, as described in [adoption](adoption.md). This is required during setup or migration, not an optional later adjustment. Limit writes to the requested project; questions, audits, and automatic discovery do not write instructions. The guide requires DocAtlas as the first retrieval for relevant tasks, with bounded MCP → CLI → index fallback and exceptions for trivial reads or sufficient context. The initial invocation installs the policy; later sessions do not depend on discovering the skill.

To evaluate normal usage, first complete adoption and test compliance in new sessions. Classify first DocAtlas retrieval, legitimate fallback, noncompliance, and misuse on exceptions. Compare tasks of equal difficulty and facts, with equivalent organization and without the protocol in the control. Do not count an incorrect response as savings. Separate one-time setup cost from recurring efficiency.

## Compact inputs

- `queries`: documentation topics; `symbols`: actual identifiers; `files`: code paths for a syntax map.
- `changed`: changed or to-be-changed paths; returns explicit links and documentation dependencies.
- `audit_index`: index path to audit, such as `docs/README.md`.
- `sections`: known sections (file, heading/anchor, or start_line).
- `scopes`: optional documentation scopes; `max_chars`: global budget (adaptive default 1200–8000, constrained to 256–12000).

Operations use safe internal limits. The `request` parameter accepts a natural-language question instead of structured inputs; `expand: true` broadens only when needed. The CLI offers `--request` and `--expand`. There are no hooks or automatic global registration. Results may be incomplete; use normal tools when a direct read is simpler.

Protocol integration can be performed independently of migration: an installed guide does not certify schema 2. If the hub exists but the structure is pending, retrieve context while checking results and warnings. A new query must not automatically start migration.
