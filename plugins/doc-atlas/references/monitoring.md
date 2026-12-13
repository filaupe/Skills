# Local monitoring

The stats and gain commands read operational history without recording new operations. The default scope is global. Examples:

```powershell
docatlas gain
docatlas stats --global
docatlas stats --days 30
docatlas stats --project --days 7
docatlas stats --project --root D:/project --json
docatlas stats --codex-log C:/path/rollout.jsonl
```

## What is measured

- Operation/source (MCP/CLI) counts, errors, response bytes, and processing latency excluding database write time.
- Reuse, changes, and removals in document/symbol indexes, parsing, and AST reuse. Percentages use reuse/(reuse+changes), excluding removals.
- Empty evidence groups, limited calls, explicit refinements (expand/sections), and exact repetitions within 24 hours, not semantic equivalence.
- The number of setup-status calls reporting up_to_date; this does not establish that the agent stopped its task.

## Interpreting savings

The estimate compares full files selected as evidence, without rereading their text, against response bytes. Both use an approximation of four UTF-8 bytes per token. A larger response produces negative gain. Operations with no evidence, errors, empty groups, or limited retrieval are excluded; setup and audits have no baseline. Check comparable_calls coverage. This metric does not represent billed tokens or include prompts, LLM cache, additional calls, previous results, or the counterfactual of the same task without DocAtlas.

## Codex: actual tokens and protocol

Explicitly provide one or more JSONL logs (recognized codex exec --json or rollout format). Reports aggregate recorded tokens from completed and interrupted/in-progress turns when usage exists, including cached and uncached tokens, and count the first recognized retrieval. --eligible declares that all completed turns in the selected logs required retrieval; only then is the successful first-call project_context rate shown. This is approximate: it measures neither argument accuracy, all protocol exceptions, nor tasks in unselected logs. The Codex section is independent of --days/--project and is not stored in the database. Never provide logs you are not authorized to read.

## Privacy and storage

Windows: %LOCALAPPDATA%/DocAtlas/metrics/usage-v1.sqlite3. Linux/macOS: $XDG_STATE_HOME/docatlas/metrics/usage-v1.sqlite3, otherwise ~/.local/state/docatlas/metrics/usage-v1.sqlite3. The host can set DOCATLAS_METRICS_DIR to a dedicated absolute directory outside the project. The database stores only counts, timings, fixed operation names, versions, and salted project identifiers/fingerprints; no text, project paths, or raw results. Hashes support repetition detection and are not absolute anonymization. The database is local and unencrypted; protect the user's directory.

DOCATLAS_METRICS=0 disables collection without deleting history. DOCATLAS_METRICS_DEBUG=1 reports collection errors on stderr. If a sandbox blocks external writes, the operation continues and its metric may be omitted: never bypass permissions. Coverage of every call is not guaranteed. Use separate storage or disable collection for tests/benchmarks.

## Observed Codex, Claude Code, and Antigravity usage

```text
docatlas usage import --client codex --file codex.jsonl --manifest control.json
docatlas usage import --client claude --file claude.jsonl
docatlas usage import --client antigravity --file agy.jsonl
docatlas usage compare --client codex --days 7
docatlas gain --client codex --days 7 --json
```

Import one execution file per call. Codex accepts codex exec --json events or recognized rollouts. Claude Code and Antigravity accept JSON results or headless JSONL streams. For comparison, use fresh sessions with one prompt per execution. Streams can expose tool calls. Unavailable fields remain `null`.

Normalized Claude input includes cache creation and reads. Codex input already includes cache reads. Antigravity results use final totals published by the source log. Cache and reasoning details remain separate fields and are not added twice. Tool and DocAtlas counts reflect recognized adapter events, not actions inferred from response text.

For comparison eligibility, provide `--manifest` with these JSON fields:

| Field | Value |
| --- | --- |
| `schema` | `1` |
| `client_version`, `provider`, `model`, `effort` | Version and configuration identifiers actually used |
| `pair_id`, `task_id` | Stable identifiers matching both arms |
| `variant` | `control` or `docatlas` |
| `fixture_sha256`, `prompt_sha256`, `config_sha256` | 64 hexadecimal digits. Configuration represents common conditions, including permissions and excluding DocAtlas activation |
| `rtk_enabled` | Boolean indicating RTK use |
| `task_success` | Boolean from explicit answer evaluation. Use `null` or omit while factual correctness is unknown |
| `duration_ms` | Optional executor-observed duration, used only if the client provides none |

Comparison requires one arm of each variant for the same client, equivalent configuration, completed execution, correct answers, and available token measurements. It aggregates consumption differences by client, provider, and model. The --days window uses local import time. A pair is excluded if only one arm falls in that window. `gain --client` adds an actual-usage section to the global context-estimate report.

Imports use `agent/agent-usage-v1.sqlite3` inside the private metrics directory above. This database accepts only normalized records and salted identifiers without copying conversations, source paths, or raw logs. Reimporting the same record is idempotent. A pending evaluation can be completed by reimporting the same data with an explicit manifest outcome. Other changes to imported records cause conflicts. Explicit imports are independent of automatic collection controlled by DOCATLAS_METRICS.

## Efficiency diagnostics

- `comparable_coverage_percent` is the share of calls eligible for strict comparison. `selected_evidence_compression_percent` measures compression of selected files, including partial calls, and is not estimated agent-token savings. `incomplete_selected_calls` counts calls excluded by the strict criterion.
- `limit_reasons` distinguishes incomplete search, output budgets, partial matches, unavailable groups, intentionally bounded snippets, index/graph limits, and cache fallback. Reasons can overlap; do not sum them as unique calls. An intentionally bounded excerpt with delivered evidence does not imply search failure.
- `by_surface` separates CLI/MCP; `docs_restored` and `source_restored` count persistent restorations. `deduplicated_items` counts exact items removed within a batch, not avoided calls between turns. `artifact_bytes` counts bytes written to explicitly requested files; `response_bytes` remains tool output volume, not necessarily model-visible context.
- The existing database remains readable: new optional numeric columns are added on the new version's first write. `detailed_calls` reports coverage of new fields; historical absence is not zero occurrences. Reading gain/stats never modifies the database.
- Compare equivalent results and never treat partial-evidence compression, index reuse, or repetitions as causal token savings. For real effects, compare equivalent controlled tasks with/without DocAtlas and actual recorded tokens.

## Comparing releases

`docatlas gain --operation-version 0.8.0-beta.9 --days 7 --json` and `docatlas stats --version 0.8.0-beta.9` filter local operations by the exact recorded version. The top-level `docatlas --version` still prints the executable version. JSON includes `by_version` alongside the operation and surface breakdowns. This filter does not apply to imported agent usage or explicitly selected logs.

- `median_saved_tokens` is the median signed difference in bytes divided by four across strict comparisons. `top1_positive_gain_percent` and `top5_positive_gain_percent` measure the share of gross positive gain attributable to the largest one and five calls. Losses reduce net savings and remain in the median. An empty sample or a zero positive denominator yields `null` for the respective statistic.
- `classified_calls` indicates outcome coverage. `operational_errors` counts failed operations. `validation_findings` counts calls reporting validation errors. `incomplete_results` counts incomplete searches, limited output or unavailable groups. These counters can overlap. CLI validation still exits with code 1 for findings.
- Historical failures remain in `legacy_unclassified_errors` when their cause cannot be reconstructed. The compatibility field `errors` counts stored unsuccessful operations, including these historical failures. Existing records are never rewritten.
- Heading pages that omit any titles are excluded from strict gain. Empty pages contribute no evidence. `alias_only` distinguishes exact declared aliases that still need excerpt verification. These matches also stay outside strict comparisons.
