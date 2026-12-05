"""Synthetic retrieval benchmark; no model calls by default.

The offline simulation measures text exposed to a hypothetical agent, not LLM
tokens. The optional --live mode calls Codex on synthetic fixtures only.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

AREAS = ("auth", "payments", "inventory", "shipping", "analytics", "support",
         "billing", "catalog", "search", "notifications", "security", "operations")
TOPICS = ("limits", "retries", "errors", "timeouts", "configuration", "permissions",
          "events", "storage", "monitoring", "migration", "backups", "routing",
          "validation", "queues", "caching", "audit", "sessions", "logging",
          "deployment", "integrations")
MODES = ("native", "flat", "adaptive")
START = "<!-- doc-atlas:index -->"
END = "<!-- /doc-atlas:index -->"
HEADER = "| Assunto | Quando consultar | Documento / seção |"


def write(root, relative, content):
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def table(rows, schema=None):
    start = f"---\ndocumentation_schema: {schema}\n---\n\n" if schema else ""
    start += "# Documentation index\n\n"
    if schema == 1:
        start += "| ID | Assunto | Quando consultar | Documento / seção |\n| --- | --- | --- | --- |\n"
        return start + "".join(f"| DOC-{i:04d} | {name} | {hint} | [{name}]({path}) |\n"
                               for i, (name, hint, path) in enumerate(rows, 1))
    return start + START + "\n" + HEADER + "\n| --- | --- | --- |\n" + "".join(
        f"| {name} | {hint} | [{name}]({path}) |\n" for name, hint, path in rows
    ) + END + "\n"


def create_fixture(root: Path, mode: str, areas: int, topics: int):
    """Same fact documents across all variants; only navigation differs."""
    rows, questions = [], []
    for ai, area in enumerate(AREAS[:areas]):
        local = []
        for ti, topic in enumerate(TOPICS[:topics]):
            name = f"{area} {topic}"
            key = f"{area}-{topic}"
            answer = f"VALUE-{ai + 1:02d}-{ti + 1:02d}"
            path = f"docs/{area}/{topic}.md"
            content = f"# {name}\n\n## Contract\n\n{key}: {answer}\n"
            # Realistic distractor text: same topic and area separately, not exact key.
            content += "\n## Background\n\n" + ("This module belongs to " + area +
                       ". Review " + topic + " behavior with the relevant service.\n") * 12
            content += "\n## Operations\n\n" + ("Use approved configuration and verify expected behavior.\n" * 8)
            write(root, path, content)
            rows.append((name, f"Find {key} contract and operations", f"{area}/{topic}.md#contract"))
            local.append((name, f"Find {key} contract", f"{topic}.md#contract"))
            questions.append({"key": key, "answer": answer, "path": path, "area": area, "topic": topic})
        if mode == "adaptive":
            write(root, f"docs/{area}/README.md", table(local))
    if mode == "flat":
        write(root, "docs/README.md", table(rows, 1))
        write(root, "AGENTS.md", "# Documentation\n\nUse [docs/README.md](docs/README.md) as the complete documentation index. Read the relevant document or section; consult related documents only when necessary.\n")
    elif mode == "adaptive":
        # Small projects remain flat; hierarchy only when flat budget is exceeded.
        candidate = table(rows, 2)
        if len(candidate) <= 4000 and len(rows) <= 40:
            for area in AREAS[:areas]:
                (root / f"docs/{area}/README.md").unlink()
            write(root, "docs/README.md", candidate)
        else:
            write(root, "docs/README.md", table(
                [(area, f"{area} contracts and operations", f"{area}/README.md") for area in AREAS[:areas]], 2
            ))
        write(root, "AGENTS.md", "# Documentation\n\nConsult documentation only when relevant; open known paths directly. Use [docs/README.md](docs/README.md) for unknown topics. Read only the relevant section; if necessary use targeted search. Update only affected documents and indexes.\n")
    else:
        write(root, "AGENTS.md", "# Project\n\nUse the project's files to answer accurately.\n")
    return questions


def extract_contract(text):
    # Deterministic slice representing a native line-range read.
    lines = text.splitlines()
    start = lines.index("## Contract")
    stop = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("## ")), len(lines))
    return "\n".join(lines[start:stop])


def simulate(root, mode, question):
    """Deterministic navigation proxy; no LLM and no token estimator."""
    started = time.perf_counter()
    context = []
    reads = 0
    calls = 0

    def read(path):
        nonlocal reads
        reads += 1
        return (root / path).read_text(encoding="utf-8")

    # Include the always-loaded instruction cost in all three scenarios.
    context.append(read("AGENTS.md"))
    if mode == "native":
        # A targeted keyword search exposes matching lines, not every scanned file.
        # Simulate one search operation (like rg), followed by a selected section read.
        matches = []
        calls += 1
        for path in sorted((root / "docs").rglob("*.md")):
            text = read(path.relative_to(root))
            for i, line in enumerate(text.splitlines(), 1):
                if question["key"].lower() in line.lower():
                    matches.append((path.relative_to(root).as_posix(), i, line))
        context.append("\n".join(f"{p}:{n}:{line}" for p, n, line in matches))
        selected = matches[0][0] if len(matches) == 1 else None
    else:
        hub = read("docs/README.md")
        context.append(hub)
        calls += 1
        index_text = hub
        base = Path("docs")
        # Detect the area route only when there is no document match in the hub.
        if question["key"] not in hub:
            area_path = f"{question['area']}/README.md"
            if f"({area_path})" in hub:
                base = base / question["area"]
                index_text = read(base / "README.md")
                context.append(index_text)
                calls += 1
        match = next((line for line in index_text.splitlines() if question["key"] in line), "")
        link = re.search(r"\]\(([^)#]+)(?:#[^)]*)?\)", match)
        selected = (base / link[1]).as_posix() if link else None
    answer = None
    if selected:
        calls += 1
        section = extract_contract(read(selected))
        context.append(section)
        match = re.search(re.escape(question["key"]) + r": (VALUE-\d+-\d+)", section)
        answer = match[1] if match else None
    return {
        "correct": answer == question["answer"] and selected == question["path"],
        "context_chars": sum(len(x) for x in context),
        "files_read": reads,
        "simulated_calls": calls,
        "elapsed_ms": (time.perf_counter() - started) * 1000,
    }


def parse_events(stdout):
    """Codex exec JSONL: sum turn usage, count emitted command/tool executions."""
    usage = {"input_tokens": 0, "cached_input_tokens": 0, "output_tokens": 0}
    turns = 0
    calls = 0
    answer = ""
    for line in stdout.splitlines():
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("type") == "turn.completed":
            data = event.get("usage", {})
            if all(isinstance(data.get(key), int) for key in ("input_tokens", "output_tokens")):
                turns += 1
                for key in usage:
                    usage[key] += int(data.get(key, 0) or 0)
        elif event.get("type") == "item.completed":
            item = event.get("item", {})
            if item.get("type") == "agent_message":
                answer = item.get("text", "")
            elif item.get("type") in ("command_execution", "mcp_tool_call", "web_search", "file_change",
                                      "dynamic_tool_call", "collab_tool_call"):
                calls += 1
    return {"usage": usage if turns else None, "tool_calls": calls, "answer": answer}


def live(root, question, model, effort, executable):
    # No real repository data, no writing to the fixture, fresh ephemeral sessions.
    prompt = ("Find the contract value for " + question["key"] +
              ". Consult repository files. Answer exactly VALUE-XX-XX, without explanations. "
              "Do not modify files or access the network.")
    command = [executable, "exec", "--json", "--ephemeral", "--ignore-user-config",
               "--sandbox", "read-only", "--skip-git-repo-check", "--cd", str(root),
               "--model", model, "-c", f"model_reasoning_effort={json.dumps(effort)}", prompt]
    started = time.perf_counter()
    try:
        run = subprocess.run(command, capture_output=True, encoding="utf-8", errors="replace", timeout=300)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return {"correct": False, "error": type(exc).__name__, "usage": None}
    metrics = parse_events(run.stdout)
    metrics["elapsed_ms"] = (time.perf_counter() - started) * 1000
    metrics["correct"] = run.returncode == 0 and metrics["answer"].strip() == question["answer"]
    metrics.pop("answer", None)
    if run.returncode or metrics["usage"] is None:
        metrics["error"] = f"exit={run.returncode}; usage {'missing' if metrics['usage'] is None else 'present'}"
    return metrics


def summarize(runs, live_mode):
    result = {"trials": len(runs), "correct": sum(r["correct"] for r in runs)}
    if live_mode:
        measured = [r for r in runs if r.get("usage") is not None and not r.get("error")]
        result["measured_trials"] = len(measured)
        result["failed_trials"] = sum(bool(r.get("error")) for r in runs)
        if measured:
            for field in ("input_tokens", "cached_input_tokens", "output_tokens"):
                result["median_" + field] = statistics.median(r["usage"][field] for r in measured)
            result["median_tool_calls"] = statistics.median(r["tool_calls"] for r in measured)
            result["median_elapsed_ms"] = round(statistics.median(r["elapsed_ms"] for r in measured), 3)
    else:
        for field in ("context_chars", "files_read", "simulated_calls", "elapsed_ms"):
            result["median_" + field] = round(statistics.median(r[field] for r in runs), 3)
    return result


def run_benchmark(areas, topics, samples, repetitions=1, live_mode=False, model=None, effort="medium"):
    output = {}
    with tempfile.TemporaryDirectory(prefix="doc-atlas-bench-") as temporary:
        roots = {mode: Path(temporary) / mode for mode in MODES}
        for mode, root in roots.items():
            questions = create_fixture(root, mode, areas, topics)
        # Equally spaced deterministic questions, identical order in every variant.
        n = min(samples, len(questions))
        indexes = [i * len(questions) // n for i in range(n)]
        picked = [questions[i] for i in indexes]
        results = {mode: [] for mode in MODES}
        executable = shutil.which("codex") if live_mode else None
        if live_mode and not executable:
            raise RuntimeError("Codex CLI not found")
        for repeat in range(repetitions):
            for i, question in enumerate(picked):
                # Rotate variant order to reduce ordering bias.
                offset = (i + repeat) % len(MODES)
                for mode in MODES[offset:] + MODES[:offset]:
                    item = (live(roots[mode], question, model, effort, executable)
                            if live_mode else simulate(roots[mode], mode, question))
                    results[mode].append(item)
        for mode in MODES:
            output[mode] = summarize(results[mode], live_mode)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--areas", type=int, default=12, choices=range(1, len(AREAS) + 1))
    parser.add_argument("--topics", type=int, default=20, choices=range(1, len(TOPICS) + 1))
    parser.add_argument("--samples", type=int, default=24)
    parser.add_argument("--repetitions", type=int, default=1)
    parser.add_argument("--live", action="store_true", help="Opt in: calls Codex and consumes quota")
    parser.add_argument("--model", help="Explicit model required for live benchmark")
    parser.add_argument("--effort", default="medium", choices=("low", "medium", "high", "xhigh"))
    args = parser.parse_args()
    if args.samples < 1 or args.repetitions < 1:
        parser.error("samples and repetitions must be positive")
    if args.live and not args.model:
        parser.error("--live requires --model; it consumes model quota")
    result = {
        "mode": "codex_live" if args.live else "offline_proxy",
        "model": args.model if args.live else None,
        "effort": args.effort if args.live else None,
        "documents": args.areas * args.topics,
        "notes": ("Actual reported Codex usage; synthetic fixtures; failed trials excluded from usage medians."
                  if args.live else "Characters exposed, not tokens; simulated tool calls; synthetic exact-key queries."),
        "results": run_benchmark(args.areas, args.topics, args.samples, args.repetitions,
                                 args.live, args.model, args.effort),
    }
    print(json.dumps(result, indent=2, ensure_ascii=True))


if __name__ == "__main__":
    main()
