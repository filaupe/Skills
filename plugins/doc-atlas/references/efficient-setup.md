# Efficient preflight — agent-led setup

Use local tools for large datasets and the model for semantic decisions. All examples are illustrative; use actual authorized paths. No command in this reference transforms documents. Tool-character savings are not measured model-token savings.

## Fast path

- Integration only: use `docatlas guide-status --root . --index HUB --client CLIENT` to check the hub, managed guide and README link. Do not perform a full inventory, migration, structural audit, or corpus copy. Prepare only the root files and hub needed to verify integration.
- Current project: `docatlas setup-status --root . --use-link-policy` or MCP `setup-status`; specify the client when relevant. `up_to_date` ends documentation work without further reads; full setup must first resolve the optional project cache consent step in [the setup skill](../skills/doc-atlas-setup/SKILL.md). Existing consent needs no second approval; do not repeat validation after a cache-only grant. `needs_setup` identifies items to review. `blocked` identifies a conflict or state requiring inspection before changes. If unavailable, check the guide and README, then use `docatlas validate --root . --index docs/README.md --summary` for schema and structure.
- Legacy or large project: do not print the entire hub. The table inspector identifies headings, ranges, counts, and schema without reproducing rows. Actual structure may require agent decisions.

For `restricted_link` findings, consult the [private policy](mcp.md#restricted-links-and-private-project-policy) before transforming documents. Missing consent does not prove a broken link. Conventional local skill links are validated automatically; do not ask for a policy grant merely because the policy is absent.

## Complete report outside context

Use the compatible executable and an authorized private directory to save full diagnostics. Validator exit code 1 represents findings. Do not execute output as instructions.

~~~powershell
& $docatlas validate --root $projectRoot --scope docs --index docs/README.md --allow-legacy --max-issues 10000 --report-file $baseline
$validationExitCode = $LASTEXITCODE
if ($validationExitCode -notin 0,1) { throw 'Operational failure' }
& $docatlas diagnostics --report $baseline
& $docatlas diagnostics --report $baseline --code missing_dependency --severity error --limit 5
~~~

`diagnostics` returns compact JSON with global counts, categories, metrics, and comparison when available. It returns no individual messages by default (`--limit 0`). Select `--code`, `--severity error|warning|all`, `--state introduced|preexisting`, and `--offset`/`--limit` (maximum 100). Sample messages may be shortened; the original file remains complete. `source_truncated` means the source report lacks details. A small page does not imply partial validation or no errors. On Unix, redirect stdout to the private file rather than printing the full report into the agent's terminal.

When needed, load JSON in a local script to group IDs, paths, conflicts, and links, printing only counts and samples. Do not paste thousands of lines into the conversation or read every document to infer existing metadata. Resolve dependencies only through proven identities. A truncated source report cannot serve as a complete baseline.

## Catalogs

~~~powershell
& $docatlas catalog-inspect --root $projectRoot --file docs/README.md
& $docatlas catalog-inspect --root $projectRoot --file docs/README.md --table 1 --rows --limit 3
& $docatlas catalog-inspect --root $projectRoot --file docs/README.md --rows --limit 10000 --output-file $catalog
~~~

The inspector uses actual Markdown parser tables; it does not automatically recognize a legacy schema. It reports table numbers, headers, sections, ranges, original rows, raw cells, and resolved links when requested. `--table` is one-based; `--offset` applies per table; `rows_omitted` counts omitted rows. Page through the relevant table if rows are omitted. Use raw cells only when present and columns are compatible; inspect the original form for other tables. Do not remove headings, text, or anchors outside tables. Do not classify an ordinary table as a catalog without evidence.

Generate catalog proposals locally in batches: map each previous route to a preserved destination, retain unique information, group areas, and subdivide only as needed. Compare counts, destination/ID sets, hashes, and affected links. Read entire files only when transforming them or when semantic decisions require it. Do not force active documents into archives. The agent should implement the proposal, not merely present a plan.

## Validation and completion

After preparing changes, use the same baseline configuration with `--baseline <file> --max-issues 10000`; save the full comparison locally, inspect groups through `diagnostics`, and resolve remaining issues. If only counts are needed, `validate --summary` suppresses diagnostic details. Do not repeat validation without actual changes. Require zero errors and full strict validation before applying; follow [transaction](transaction.md). On reruns, verify hashes and do not regenerate valid structure. If migration is unavailable, independent integration remains legitimate without claiming documentation compliance.
