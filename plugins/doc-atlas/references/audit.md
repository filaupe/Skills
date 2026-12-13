# Audit (read-only)

Use the shared executable described in [native core](native.md): `docatlas validate --root . --index docs/README.md --max-issues 30 --brief`. Exit code 1 can indicate valid findings; read the output. An omitted scope defaults to the hub directory in both native validation and MCP audits. Pass the same explicit scopes on both surfaces. For an approved private policy use `validate --use-link-policy` to match project MCP link checks. Use `--scope` for other authorized directories and `--exclude` for deliberate exclusions. `--allow-legacy` enables migration preflight.

The core checks coverage, routes, links and anchors, cycles, duplicate IDs, dependencies, and advisory limits. Compact output retains paths, lines, counts, and truncation. Avoid duplicating inventory or manual reads. If unavailable, conduct a bounded manual audit. Check semantics and generator-specific rules when relevant. Do not edit files during an audit.

Diagnostics have codes and category counts; use CLI `--baseline` to compare stages without hiding pre-existing errors. In-place originals have their own declared coverage; lack of validation of historical bytes does not prove their internal links are valid. See [structure](structure.md) and [transaction](transaction.md).
