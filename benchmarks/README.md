# Benchmarks

## Observed tokens by client

`python benchmarks/run-agent-pairs.py --plan-only` shows the planned 126 executions (seven cases, three pairs per case, three clients) without starting clients, accessing accounts, or writing logs. `--client`, `--cases`, and `--pairs` select smaller samples.

For execution, use a dedicated test VM or container without personal files, credentials, installations, or inherited managed configuration. On Windows, use Python 3.13 or later so directory creation restricts the ACL. Provide only dedicated benchmark keys through `DOCATLAS_BENCH_CODEX_API_KEY`, `DOCATLAS_BENCH_ANTHROPIC_API_KEY`, and `DOCATLAS_BENCH_GEMINI_API_KEY`, according to the selected clients. Supply local JSON with one entry per client (`codex`, `claude`, `antigravity`), each containing `executable` (absolute native binary path), `version`, `provider`, `model` (full ID), and `effort`. Keep profiles identical within pairs. Antigravity's API-key mode uses `modelProvider: gemini` according to its [CLI authentication documentation](https://antigravity.google/docs/install/?tab=cli).

```text
python benchmarks/run-agent-pairs.py --execute --isolated-host --profiles profiles.json --binary DOCATLAS_PATH --private-output NEW_DIRECTORY --cases 1 --pairs 1
docatlas usage import --client codex --file ARM_DIRECTORY/usage.jsonl --manifest ARM_DIRECTORY/manifest.json
docatlas usage compare --client codex
```

The runner uses fresh copies of the synthetic metadata-project fixture, alternating order and disposable homes for each arm. MCP configuration and the managed guide are added only to the DocAtlas arm. Shared files and prompts have identical hashes within a pair. Each manifest starts with `task_success: null`. Use status.json's `markers_match` for triage. After checking the response against logs and fixture evidence, explicitly set the manifest to `true` for a successful correct answer or `false` for an evaluated incorrect answer. Reimport an already imported pending arm with its reviewed manifest. The comparator uses only pairs with both answers approved.

Client timeouts/errors are recorded in status.json and the matrix attempts subsequent arms. It exits with an error if any failures occurred. Fixture changes or isolation-preparation failures stop execution. Also verify effective permissions and actual MCP usage before publishing numbers.

Output must be outside repositories and contains private logs, manifests, and temporary state. Importers read only explicitly selected files. `python benchmarks/test-agent-pairs.py` checks the matrix and artifacts with simulated subprocesses. Flag, authentication, and isolation compatibility depends on the installed client and requires a real execution in the dedicated environment. A dry run or passing synthetic test does not establish client compatibility or the target of more than 30% actual-token savings.

## Reruns and real-agent protocol

Reports dated 2026-12-06 describe an earlier candidate, not the published version: [initial matrix](results/improvements-initial-20261206.json) and [incremental persistence](results/symbol-persistence-20261206.json). The strict initial criterion passed in 18/21 tasks (85.71%); the Windows x64 persistence test showed a median reduction of 92.47% for one changed file and 92.34% for four. The final matrix was interrupted by a usage limit; partial results do not certify the pre-release. Do not reuse incompatible checkpoints after changing binaries, skills, or prompts. Context estimate gain is not measured token savings.

`run-improvements.ps1` compares a previous version and candidate in pairs with explicitly selected binaries and plugin directories:

```powershell
./benchmarks/run-improvements.ps1 -CodexHome AUTHENTICATED_ISOLATED_PATH -BaselineBinary PREVIOUS_BINARY_PATH -BaselinePlugin PREVIOUS_PLUGIN_PATH -CandidateBinary target/release/docatlas.exe -CandidatePlugin plugins/doc-atlas
```

The runner reads guide version 5 or 6 from each selected plugin, including comparisons where both versions use the same guide. Use a separate CODEX_HOME previously authenticated by the account owner; never copy credentials or link to the personal directory. The runner rejects the personal directory because Codex processes may update skills and clean logs there. Agents run sequentially in synthetic projects under target/; fixture hashes are preserved and the runner records tokens, marker-based correctness, first retrieval, MCP arguments, and status invocation. Defaults run three rerun pairs and 21 relevant tasks per version; `-CaseLimit 1 -SetupRepetitions 1` selects a quick check. Sanitized reports and raw events stay under target/; raw events can contain local paths. Sample size and shared cache limit conclusions. Compare tokens only for correct-answer pairs and never treat characters as tokens.

`protocol_ok` requires expected structured fields in the first call. This is stricter than v5 policy, which also permits request. Natural-language calls and fallback after failure are counted separately. Run `./scripts/test-improvements-scoring.ps1` to check scoring criteria.

### Resume without repeating completed agents

After interruption, repeat the original invocation with `-ResumeReport target/docatlas-improvements/<id>/report.json`. The runner creates a new report, preserves previous results/logs, and retries only cases unassessed due to usage/authentication limits. Accuracy, compliance, and timeout failures are retained. Do not change binaries, references, skills, model, or matrix parameters between attempts. Legacy checkpoints require their original default timeout; newer checkpoints also verify the suite digest.

- `-PlanOnly`: validates the checkpoint without starting Codex.
- `-MaxNewRuns 4`: limits new individual executions to four, not four pairs.
- `remaining_runs`: pending executions; `interrupted_attempts`: interruption history. Never claim a target is established by a partial matrix.

Each attempt produces an atomic checkpoint. Use the newest report on the next resumption and preserve previous directories. To test without LLM tokens, run `./scripts/test-improvements-resume.ps1`.

The Rust core includes a reproducible offline benchmark:

```text
cargo run --release --locked -- bench
cargo run --release --locked -- bench --areas 2 --topics 2 --samples 4
```

Distributed binaries can also run docatlas bench without Rust/Cargo. Temporary synthetic fixtures use identical documents and exact queries across three strategies: native text search, flat indexes, and adaptive indexes. Measurements include retrieved characters, files read, simulated operations, hits, and local time; they do not measure LLM tokens or behavior. Direct search measures returned JSON; indexed strategies measure index and section text. These numbers are not equivalent to historical Python benchmarks and must not be interpreted as search speedup.

- [Rust result with 240 documents](results/native-240.json)
- [Validator comparison](results/validator-rust-vs-python.json): the same 240-document/13-index synthetic fixture, ten alternating executions per implementation on Windows x64, and median wall time including process startup. Both had identical coverage and no errors. This is not a performance promise for other environments.
- [Historical 0.2.0 offline result](results/offline-240.json)

The previous Python implementation and optional real-Codex benchmark harness are archived in legacy/python-0.2 for historical reproduction. They are not installed with the skill, do not run in active CI, are unnecessary for use, and their real mode was not executed during migration.

## Real Codex benchmark (Windows)

After installing the corresponding version and registering MCP, run:

```powershell
.\benchmarks\run-matrix.ps1 -Questions 8 -Parallel 3
```

The matrix uses fixed synthetic data and fresh read-only sessions. It compares disabled plugin/MCP, automatic activation, explicit skill invocation, and direct MCP calls. Three questions also use an unindexed corpus. A code-only test measures impact outside documentation. It records input/cache/output tokens, correctness, MCP/terminal calls, elapsed time, and errors. Hooks are disabled only for the test. Model caching and concurrency can influence time and uncached consumption. Version 0.5 prompts are neutral about terminal use to avoid steering. Control disables both the plugin and independently registered MCP.

Raw results remain local and may contain environment paths; do not publish unsanitized logs. Do not compare consumed tokens with offline character estimates or infer causality from a single run.

## Real comparison: HTTPX and Typer

`run-real-comparison.py` compares the same ten documentation cases, repeated three times, in HTTPX 0.28.1 (`26d48e0634e6ee9cdc0533996db289ce4b430177`) and Typer 0.15.4 (`38cbb1f4784f116cfc77c0fff7ecd3cad8aa2275`). `results/real-comparison-20261205.json` contains individual measurements. Expected markers were checked in source documents; path and evidence correctness are measured separately. No LLM calls are made.

The isolated Linux x64 environment uses a local release DocAtlas build, QMD 2.9.0 with BM25 only, and Graphify (graphifyy 0.9.112) with AST extraction only and no LLM. Python is required by the benchmark, not DocAtlas. Install comparison tools only in an isolated environment. The script expects httpx/typer directories and prebuilt indexes. With QMD and Graphify already available, prepare collections:

```sh
qmd --index httpx collection add /bench/httpx/docs --name httpx --mask '**/*.md'
qmd --index typer collection add /bench/typer/docs --name typer --mask '**/*.md'
graphify extract /bench/httpx --code-only --no-cluster --max-workers 4 --out /bench/results/httpx-graph
graphify extract /bench/typer --code-only --no-cluster --max-workers 4 --out /bench/results/typer-graph
python3 benchmarks/run-real-comparison.py --docatlas /bench/docatlas --qmd /path/to/qmd --graphify /path/to/graphify --repetitions 3 --out /bench/results/docatlas-real-comparison.json
```

Median latency includes CLI startup. Persistent caches are warmed before comparisons, with cold cost measured separately. Syntax analysis compares 226 declarations in six Python files against the independent ast library (name, path, and line). Graphify is evaluated using its prebuilt AST graph; its broader graph features are not equivalent to DocAtlas's targeted parser. QMD embeddings/reranking were not tested. Neither character nor timing measurements establish Codex-token savings. Questions form a small sample; three repetitions do not represent thirty independent questions.

## Release 0.6.0: adoption and recurring use

The published Windows x64 binary was tested before marketplace installation; release evaluation uses its identical hash and local release skill. In three explicit adoption scenarios (new, legacy schema 1, and an existing 120-document project), the hub and managed AGENTS guide were installed, validation found no errors, and source files were preserved. The 120-document rerun was byte-identical. Its one warning concerned a long document. See sanitized reports.

- [Adoption (new and legacy)](results/adoption-0.6.0-summary.json)
- [Native BM25 comparison, 240 documents](results/knowledge-0.6.0-240.json)
- [Recurring Codex evaluation after actual setup](results/release-0.6.0-evaluation-20261205-211545.json)

The recurring benchmark compares seven neutral prompts in three modes: control (already indexed corpus, plugin disabled), adopted (actual persistent guide, default MCP exposure), and direct (same adopted corpus, compact eager MCP exposure). The data are synthetic, not representative production workloads. Setup cost is separate. Evaluation used gpt-6-luna, low effort, fresh ephemeral sessions, and shared prompt cache; one adopted mixed case failed. No MCP/native retrieval occurred in recurring sessions. Total tokens increased in both enabled modes, so the release does not establish recurring token savings. Native-engine speed and successful adoption are separate findings.

Reproduce with run-release-evaluation.ps1 -Installed after registration, or provide -Binary for an equivalent candidate before installation. Only aggregate/marker data is published; raw JSONL stays in the temporary fixture directory.

## Separate skills (0.6.1) and preserved fixtures

Active runners run-adoption.ps1 and run-protocol-evaluation.ps1 use $doc-atlas-setup and shared layout. To evaluate a local candidate, pass -Binary target/release/docatlas.exe. Historical 0.3–0.6.0 runners, including old activation matrices, retain original skill names, paths, prompts, and reproduction conditions. Run them with the matching checkout and installation, not as tests of the new layout. Existing benchmark prompts, scoring expressions, and multilingual example catalogs may retain Portuguese when changing them would invalidate historical comparison or checkpoint digests. Do not copy private-project results into this repository.

## Offline retrieval comparison

Run `node benchmarks/compare-retrieval.mjs --baseline PREVIOUS_EXE --candidate CURRENT_EXE --tokenizer-dir TRUSTED_DIRECTORY --repetitions 5`. Use two distinct release binaries, ripgrep on PATH and an existing trusted local tokenizer directory containing the VS Code tokenizer worker `tikTokenizerWorker.js` and packed `o200k_base.tiktoken`. The runner executes that worker and checks a known encoding. It installs nothing and prints only aggregate synthetic results.

The runner checks 45 known contracts and eight PT/EN declaration questions. It alternates execution order and compares full document reads, targeted ripgrep, individual and batched topics, known sections, and source lookup with one explicit symbol retry on a miss. The control uses known keywords and identifiers. Contract checks require matching facts and paths for tool output. Source checks require the declaration and its location. Compare costs only when final correctness is equal. Each timing includes local lookup and process startup, excluding tokenization. Token counts cover the returned text including retries. Use the paired agent runner for prompts, model output, cache effects and actual agent consumption.
