# Local integrations

All three integrations use the same executable, MCP server, and skills from `plugins/doc-atlas`. The server retains the project root selected at startup; tool arguments cannot replace it. For each authorized project, replace both absolute paths in the client example and merge the `docatlas` entry without overwriting other servers. Claude Code uses root `.mcp.json`; Antigravity uses `.agents/mcp_config.json`.

The package includes native manifests in `.claude-plugin` and `.antigravity-plugin`, both pointing to the shared skills at the package root. Keep `references` and `scripts` alongside them. Verify the executable's version and SHA-256 before configuring it; do not install or modify personal configuration automatically.

For Claude Code, project integration uses `CLAUDE.md`: copy the managed protocol from [adoption](../plugins/doc-atlas/references/adoption.md), changing only the markers to `doc-atlas:claude` and `/doc-atlas:claude`. Antigravity uses the existing `AGENTS.md` guide. Run `docatlas setup-status --root PATH --client claude` or `--client antigravity` to inspect the project. `client_availability: unknown` does not establish installation or connection.

Persistent indexes require explicit consent per canonical project and cache directory. Directory options select a location but do not authorize persistence. Unsafe, unavailable, revoked, or corrupt caches fall back to memory with an explanation. Diagnostic caching has its own opt-in. See the main README for publication and marketplace testing limits.
