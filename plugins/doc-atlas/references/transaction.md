# Agent-led documentation transaction

The agent decides classification, content, and changes. The Rust core neither migrates nor writes project files. The optional Windows applicator installs only prepared, verified Markdown file versions; it does not create content, classify documents, or fix dependencies.

## Prepare

1. Define the root, hub, scopes, affected files, and permissions. Preserve local changes. Inventory originals and record SHA-256 hashes, including files that must remain unchanged. Use an authorized private temporary directory outside the project and plugin repository. Do not copy credentials, dependencies, generated files, or links/reparse points; the validation copy must include all necessary documents and local references, with identical scope and ignore rules. Do not execute project software. Report limitations if a faithful copy cannot be built. Ordinary links into conventional skill directories need their safe local targets in the authorized staging copy; do not substitute symlinks or silently map the copy to a different project. Explicit mappings outside the copy still require operator authorization.
2. Save complete initial validator diagnostics as UTF-8 JSON outside the project without printing them into context; see [efficient preflight](efficient-setup.md). Use `validate --root <source> --index <hub> --scope <scope> --allow-legacy --max-issues 10000 --report-file <private-file.json>`. For a missing hub, record that previous coverage diagnostics do not apply. Exit code 1 represents findings, not permission to ignore them. Do not compare truncated reports.
3. Prepare only necessary transformations in the copy. Use identical prevalidation settings and `--baseline <report.json>` to distinguish new, pre-existing, and resolved findings. Compare paths, codes, messages, and multiplicity; line changes do not create false new findings. Moves or changed messages may require manual review. Even pre-existing errors prevent compliance. Do not exclude areas to make validation pass.
4. Verify inventory and preservation: each original has a destination or remains in place, references remain verifiable, unaffected bodies remain unchanged, and no IDs/facts disappear. Only if prevalidation has zero errors, mark schema 2 in the copy. Run again without `--allow-legacy` or `--baseline`; require a complete report, zero errors, and exit code 0. Advisory warnings do not require artificial changes.

## Apply or roll back

Prepare an explicit Markdown addition/replacement plan with previous hash (or null for new files), resulting hash, and staged files. Require preconditions before each write, original backups, and an application journal outside the repository. Do not use reset, clean, automatic stash, or destructive checkout. Apply destinations before the hub; promote the schema last. Validate the real root and compare final hashes. On failure, restore only this operation's changes without overwriting files changed by others. Preserve the journal on conflicts; do not claim global atomicity or infallible rollback. Do not commit or push.

On Windows, `scripts/apply-doc-plan.ps1` at the plugin root is an optional alternative using existing PowerShell. It needs no new runtime or Git. It does not support deletions or moves: preserve paths or handle authorized moves with a separate plan and rollback. On other systems, follow the same steps using authorized local tools; if backup and recovery are unavailable, limit work to the copy and diagnostics.

### Plan format (synthetic example)

```json
{
  "plan_schema": 1,
  "mode": "migration",
  "index": "docs/README.md",
  "scopes": [
    "docs"
  ],
  "files": [
    {
      "path": "docs/README.md",
      "before": "<previous SHA-256>",
      "after": "<resulting SHA-256>"
    },
    {
      "path": "docs/new.md",
      "before": null,
      "after": "<resulting SHA-256>"
    }
  ]
}
```

Replace hash placeholders with actual 64-digit hexadecimal values; explicitly use `before: null`, not `{}`. Use literal relative paths with `/`, only scoped Markdown and the selected root guide/README.md. Optional plan `client` selects `codex`, `claude`, or `antigravity`; omitted values preserve Codex behavior. The equivalent `-Client` argument is recorded in the journal and must agree with a plan value. Claude plans use CLAUDE.md and `doc-atlas:claude` markers; other clients use AGENTS.md and `doc-atlas:agents`. Guide updates preserve custom content outside the managed block and reject duplicate, malformed, or future-version blocks. The staged copy, journal, and project directories must be absolute and separate. Prepare the file list with the agent; never generate a plan from the whole disk. This example is not a ready-to-run plan.

```powershell
& $applicator -ProjectRoot $projectRoot -StagedRoot $stagedRoot -Plan $planJson -JournalDir $journalDir -Binary $docatlas
```

The applicator checks hashes, verifies both staged and final integration through the matching native `guide-status` command, runs strict documentation validation for migration, saves originals, and records attempted files before writing. Journal v2 has an immutable `journal.json` header and incremental `events.jsonl` records with sequence numbers and a flush per event; it does not depend on File.Replace. Existing files are written under exclusive locks with verified hashes and backups, preserving ACLs. Hardlinks and reparse points are rejected; an exclusive journal lock prevents simultaneous application and recovery. Interruption during a write can leave partial bytes: recovery restores only known hashes; ambiguous states require manual review. Do not change permissions or bypass the sandbox. Recover older journals with their original applicator. On ordinary failure, it rolls back attempted files still matching expected hashes and records conflicts. A correctly applied plan returns `NO_CHANGE`. Mixed state or concurrent changes block another application. After process interruption, inspect the journal and explicitly run:

```powershell
& $applicator -ProjectRoot $projectRoot -JournalDir $journalDir -Recover
```

Recovery accepts only pending transactions and intact journals. Incomplete event records, invalid sequences, or hash conflicts block automatic recovery; preserve backups. Rollback preserves bytes and does not promise restoration of all filesystem metadata. Power loss, disk failure, permissions, or concurrent edits can require manual review. Do not run with concurrent writers. Do not delete backups before confirming the result.

## Independent integration and reruns

When a usable real hub exists, a `mode: integration` transaction can install or update only the root guide and README even before documentation compliance passes. It neither requires schema 2 nor changes the hub. The same preparation, hashes, backups, and rollback apply. Integration is not an approved migration. Record protocol integration and schema validation separately as complete, pending, or blocked. Without a safe hub, do not create fictitious links.

On reruns, diagnose the current state, identify only the remaining delta, and do not repeat completed changes. Recover any pending journal before starting another transaction on the same files. If schema, content, guide, and links are correct, write no files and update no dates. Audits do not apply plans.

The Windows applicator requires a matching binary with `guide-status` support for integration and migrations that update the managed guide. Use `-Binary` to select it explicitly. The native check verifies the selected client protocol, hub and README before and after application. It supports a usable legacy hub without requiring schema 2 or scanning the corpus. Treat a failed check or an incompatible binary as a blocker for that application.
