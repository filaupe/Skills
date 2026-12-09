# Skills repository guidelines

## Repository language

- Write repository-owned code, comments, documentation, skill instructions, user-facing messages, and file names in English.
- Preserve multilingual input and fixtures needed for compatibility, original third-party licenses, and historical benchmark evidence. Do not impose an English requirement on user projects or conversations.
- Preserve public identifiers and data contracts unless a change is explicitly authorized.

## Marketplace publishing and validation

- Local code, CLI, and MCP tests are allowed before publication, but do not validate the marketplace installed in Codex.
- Test marketplace installation or updates only after committing and pushing changes, publishing the package to the distribution branch, and confirming its version, source commit, and binary checksums.
- Use `main` for source and `marketplace` for official distribution. If a separate candidate must be validated, publish a verifiable package on a dedicated remote branch and use it temporarily, keeping only one plugin installation active. Restore the official channel afterward.
- Never create, register, or install local test marketplaces, or manually alter Codex caches to bypass a pending or failed publication.
- If publication is blocked, preserve the last official installation, report the blocker, and do not claim the marketplace was updated or validated. Check plugin, CLI, and MCP compatibility after updating and avoid duplicate skills.

## Third-party project privacy

- Never include names, paths, code, documentation, logs, screenshots, data, individual metrics, or identifiers from private projects in published commits, issues, releases, artifacts, or benchmarks.
- Use only synthetic fixtures for versioned tests and public examples. Authorized tests on real projects must stay local; do not copy their data to this repository or CI artifacts.
- Before committing or publishing, inspect the diff and packaged files. Store operational reports, caches, and metrics databases in private directories outside repositories.
