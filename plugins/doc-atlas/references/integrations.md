# Client integrations

Claude Code and Antigravity use the same skills and executable as Codex. Check the distributed executable's version and SHA-256. In an authorized project, configure the `docatlas` server with `command` set to the executable's absolute path and `args` set to `["mcp", "--root", "ABSOLUTE_PROJECT_PATH"]`.

For Claude Code, merge the entry into `mcpServers` in the root `.mcp.json`. For Antigravity, use `.agents/mcp_config.json`. Preserve other entries. Native manifests ship with the package; keep `skills`, `references`, and `scripts` together. Do not install or change personal settings without authorization.

For Claude Code, copy the [adoption](adoption.md) protocol to `CLAUDE.md`, using `<!-- doc-atlas:claude -->` and `<!-- /doc-atlas:claude -->` markers. For Antigravity use the `AGENTS.md` guide. Check with `docatlas setup-status --root PATH --client claude` or `--client antigravity`. `client_availability: unknown` does not establish installation or connectivity.

Persistent index caching is optional and may fall back to memory if the cache cannot be used safely.
