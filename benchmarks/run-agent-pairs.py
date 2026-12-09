"""Paired headless evaluation on the bundled synthetic metadata project."""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import uuid
from pathlib import Path


REPO = Path(__file__).resolve().parents[1]
FIXTURE = REPO / "examples/doc-atlas/metadata-project"
CLIENTS = ("codex", "claude", "antigravity")
AUTH = {"codex": "CODEX_API_KEY", "claude": "ANTHROPIC_API_KEY", "antigravity": "GEMINI_API_KEY"}
CASES = (
    ("contract", "Qual é o ID do contrato de sessão?", ("auth-session", "docs/session.md")),
    ("identity", "Qual é o ID do documento que distingue identidade de validade?", ("user-identity", "docs/identity.md")),
    ("symbol", "Qual método verifica a validade de sessão e onde está implementado?", ("AuthService.IsValid", "src/Services/AuthService.cs")),
    ("mixed", "Qual expressão no código valida a sessão? Cite também o contrato documental.", ("IsNullOrEmpty", "&&", "sessionValid", "src/Services/AuthService.cs", "docs/session.md")),
    ("procedure", "Qual chamada a documentação recomenda para verificar a sessão na prática?", ("AuthService.IsValid", "docs/check-session.md")),
    ("dependency", "Qual ID documental é a dependência declarada pelo contrato de sessão?", ("user-identity", "depends_on", "docs/session.md")),
    ("tutorial", "Qual identidade de exemplo é usada no tutorial e o que ocorre quando a flag é false?", ("demo", "false", "docs/first-session.md")),
)
SUFFIX = " Use apenas evidências do projeto, cite caminhos relativos e responda em português sem alterar arquivos."
AGY_DENY = ["command(*)", "unsandboxed(*)", "write_file(*)", "read_url(*)", "execute_url(*)", "download_url(*)"]


def digest(content):
    return hashlib.sha256(content).hexdigest()


def encoded(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False).encode("utf-8")


def put(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(encoded(value))


def fingerprint(root, paths=None):
    paths = sorted(root.rglob("*") if paths is None else paths)
    return digest(encoded([
        (p.relative_to(root).as_posix(), digest(p.read_bytes()))
        for p in paths if p.is_file()
    ]))


def guide():
    source = (REPO / "plugins/doc-atlas/references/adocao.md").read_text(encoding="utf-8")
    start, end = "<!-- doc-atlas:agents -->", "<!-- /doc-atlas:agents -->"
    return start + source.split(start, 1)[1].split(end, 1)[0] + end


def cohort(clients, cases, pairs):
    for client in clients:
        for index, case in enumerate(CASES[:cases]):
            for repetition in range(pairs):
                variants = ("control", "docatlas")
                if (index + repetition) % 2:
                    variants = variants[::-1]
                yield client, case, repetition, variants


def fixture(workspace, client, enabled, binary):
    workspace.mkdir()
    for folder in ("docs", "src"):
        shutil.copytree(FIXTURE / folder, workspace / folder)
    shutil.copy2(FIXTURE / "README.md", workspace / "README.md")
    protocol = "Use [o hub documental](docs/README.md) quando necessário e preserve o projeto.\n"
    if enabled:
        block = guide()
        if client == "claude":
            block = block.replace("doc-atlas:agents", "doc-atlas:claude")
        protocol += "\n" + block + "\n"
    name = "CLAUDE.md" if client == "claude" else "AGENTS.md"
    (workspace / name).write_text(protocol, encoding="utf-8")
    mcp = {"mcpServers": {"docatlas": {"command": str(binary), "args": ["mcp", "--root", str(workspace)]}}} if enabled else {"mcpServers": {}}
    if client == "antigravity":
        put(workspace / ".agents/mcp_config.json", mcp)
    return mcp


def arguments(client, model, effort, workspace, enabled, binary, mcp_file, timeout):
    if client == "codex":
        values = ["exec", "--json", "--ephemeral", "--ignore-user-config",
                  "--skip-git-repo-check", "-C", str(workspace), "-m", model,
                  "-c", f"model_reasoning_effort={json.dumps(effort)}", "-c", 'approval_policy="never"',
                  "-c", 'default_permissions="docatlas-bench"',
                  "-c", 'permissions.docatlas-bench.filesystem={":minimal"="read",":workspace_roots"={"."="read"}}',
                  "-c", 'permissions.docatlas-bench.network.enabled=false',
                  "-c", 'shell_environment_policy.inherit="none"', "-c", 'web_search="disabled"']
        for feature in ("plugins", "apps", "memories", "hooks", "browser_use", "image_generation"):
            values.extend(("--disable", feature))
        values.extend(("--enable", "skip_host_skill_discovery"))
        if enabled:
            values.extend(("-c", f"mcp_servers.docatlas.command={json.dumps(str(binary))}",
                           "-c", f"mcp_servers.docatlas.args={json.dumps(['mcp', '--root', str(workspace)])}",
                           "-c", "mcp_servers.docatlas.required=true"))
        return values
    if client == "claude":
        values = ["--output-format", "stream-json", "--verbose", "--model", model,
                  "--effort", effort, "--no-session-persistence", "--no-chrome", "--setting-sources", "project",
                  "--permission-mode", "dontAsk", "--tools", "Read,Glob,Grep", "--strict-mcp-config",
                  "--mcp-config", str(mcp_file)]
        if enabled:
            values.extend(("--allowedTools", "mcp__docatlas__*"))
        return values + ["--print"]
    return ["--output-format", "stream-json", "--model", model, "--effort", effort,
            "--mode", "plan", "--sandbox", "--print-timeout", f"{timeout}s", "--disable-slash-commands", "--print"]


def isolated_env(arm, workspace, client, enabled):
    # Explicit allowlist keeps other client keys, config, hooks and account sessions out of the child.
    keys = ("PATH", "SYSTEMROOT", "WINDIR", "COMSPEC", "PATHEXT", "LANG", "LC_ALL")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    home = arm / "home"
    env.update({key: str(home) for key in ("HOME", "USERPROFILE")})
    for key, folder in {
        "APPDATA": "appdata", "LOCALAPPDATA": "local", "XDG_CONFIG_HOME": "config",
        "XDG_CACHE_HOME": "cache", "XDG_STATE_HOME": "state", "TEMP": "tmp", "TMP": "tmp",
        "TMPDIR": "tmp", "CODEX_HOME": ".codex", "CLAUDE_CONFIG_DIR": ".claude", "GEMINI_HOME": ".gemini",
    }.items():
        target = home / folder
        target.mkdir(parents=True, exist_ok=True)
        env[key] = str(target)
    env.update(DOCATLAS_METRICS="0", PYTHONUTF8="1", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    key = AUTH[client]
    env[key] = os.environ["DOCATLAS_BENCH_" + key]
    if client == "antigravity":
        put(home / ".gemini/antigravity-cli/settings.json", {
            "modelProvider": "gemini", "disableSlashCommands": True, "historySize": 0,
            "useG1Credits": False, "allowNonWorkspaceAccess": False, "trustedWorkspaces": [str(workspace)],
            "toolPermission": "request-review",
            "permissions": {"deny": AGY_DENY, "allow": ["mcp(docatlas/*)"] if enabled else []},
        })
    return env


def answer(client, data):
    objects = [json.loads(line) for line in data.decode("utf-8-sig").splitlines() if line.strip()]
    if client == "codex":
        finals = [event["item"]["text"] for event in objects
                  if event.get("type") == "item.completed" and event.get("item", {}).get("type") == "agent_message"]
        complete = any(event.get("type") == "turn.completed" for event in objects)
        return finals[-1] if complete and finals else ""
    if client == "claude":
        result = next((v for v in reversed(objects) if v.get("type") == "result"), {})
        return result.get("result", "") if result.get("subtype") == "success" and result.get("is_error") is False else ""
    result = next((v["result"] for v in reversed(objects) if v.get("event") == "result"), {})
    return result.get("response", "") if result.get("status") == "SUCCESS" and not result.get("finished_reason") else ""


def run_arm(output, run_id, client, profile, case, rep, variant, binary, timeout, common_sha):
    task_id, prompt, markers = case
    prompt += SUFFIX
    arm = output / f"{client}-{task_id}-{rep + 1}-{variant}"
    arm.mkdir(mode=0o700)
    workspace = arm / "project"
    enabled = variant == "docatlas"
    mcp = fixture(workspace, client, enabled, binary)
    mcp_file = arm / "mcp.json"
    put(mcp_file, mcp)
    corpus = [p for name in ("docs", "src") for p in (workspace / name).rglob("*")]
    fixture_sha = fingerprint(workspace, corpus + [workspace / "README.md"])
    full_before = fingerprint(workspace)
    model, effort = profile["model"], profile["effort"]
    argv = [profile["executable"]] + arguments(client, model, effort, workspace, enabled, binary, mcp_file, timeout)
    env = isolated_env(arm, workspace, client, enabled)
    start = time.monotonic()
    timed_out = False
    start_error = False
    with (arm / "usage.jsonl").open("xb") as stdout, (arm / "stderr.txt").open("xb") as stderr:
        try:
            proc = subprocess.run(argv + [prompt], cwd=workspace, env=env,
                                  stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr, timeout=timeout)
            exit_code = proc.returncode
        except subprocess.TimeoutExpired:
            timed_out, exit_code = True, None
        except OSError:
            start_error, exit_code = True, None
    elapsed = round((time.monotonic() - start) * 1000)
    try:
        response = answer(client, (arm / "usage.jsonl").read_bytes()).replace("\\", "/").casefold()
    except (ValueError, KeyError, TypeError, AttributeError):
        response = ""
    unchanged = full_before == fingerprint(workspace)
    markers_match = all(marker.casefold() in response for marker in markers)
    execution_ok = exit_code == 0 and unchanged and bool(response.strip())
    manifest = dict(schema=1, client_version=profile["version"], provider=profile["provider"], model=model, effort=effort,
                    pair_id=f"{run_id}-{client}-{task_id}-{rep + 1}", task_id=task_id, variant=variant, fixture_sha256=fixture_sha,
                    prompt_sha256=digest(prompt.encode()), config_sha256=common_sha, rtk_enabled=False,
                    duration_ms=elapsed, task_success=None if execution_ok else False)
    put(arm / "manifest.json", manifest)
    put(arm / "status.json", dict(exit_code=exit_code, timed_out=timed_out, start_error=start_error,
                                  fixture_unchanged=unchanged, execution_ok=execution_ok, markers_match=markers_match))
    if not unchanged:
        raise RuntimeError("fixture changed during an agent run")
    return execution_ok


def run_matrix(plan, output, run_id, profiles, binary, timeout, hashes):
    failures = 0
    for client, case, rep, variants in plan:
        for variant in variants:
            print(f"{client} {case[0]} {rep + 1} {variant}", flush=True)
            if not run_arm(output, run_id, client, profiles[client], case, rep, variant, binary, timeout, hashes[client]):
                failures += 1
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", choices=CLIENTS, action="append")
    parser.add_argument("--cases", type=int, choices=range(1, 8), default=7)
    parser.add_argument("--pairs", type=int, choices=range(1, 21), default=3)
    parser.add_argument("--timeout", type=int, choices=range(10, 301), default=120, metavar="SECONDS")
    parser.add_argument("--plan-only", action="store_true")
    parser.add_argument("--execute", action="store_true")
    parser.add_argument("--profiles", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--private-output", type=Path)
    parser.add_argument("--isolated-host", action="store_true", help="affirm this runs in an isolated test VM or container")
    args = parser.parse_args()
    clients = list(dict.fromkeys(args.client or CLIENTS))
    plan = list(cohort(clients, args.cases, args.pairs))
    if not args.execute:
        print(json.dumps({"runs": 2 * len(plan), "pairs": [
            {"client": client, "task": case[0], "repetition": rep + 1, "order": variants}
            for client, case, rep, variants in plan
        ]}, ensure_ascii=False))
        return
    if args.plan_only or not (args.profiles and args.binary and args.private_output and args.isolated_host):
        parser.error("--execute requires --profiles, --binary, --private-output and --isolated-host, and conflicts with --plan-only")
    if os.name == "nt" and sys.version_info < (3, 13):
        parser.error("Windows execution requires Python 3.13+ to create a private output ACL")
    binary = args.binary.resolve(strict=True)
    if not binary.is_file():
        parser.error("DocAtlas binary must be a local file")
    output = args.private_output.resolve()
    if output.exists() or not output.parent.is_dir() or output.is_relative_to(REPO):
        parser.error("choose a new private output directory outside the repository with an existing parent")
    for parent in output.parents:
        if any((parent / name).exists() for name in (".git", "AGENTS.md", "CLAUDE.md", "GEMINI.md", ".agents", ".claude")):
            parser.error("output must be outside ancestor project configuration and instruction files")
    profiles = json.loads(args.profiles.read_text(encoding="utf-8-sig"))
    hashes = {}
    for client in clients:
        profile = profiles[client]
        if not os.environ.get("DOCATLAS_BENCH_" + AUTH[client]):
            parser.error(f"missing dedicated benchmark credential for {client}")
        executable = Path(profile["executable"])
        if not executable.is_absolute() or not executable.is_file() or (os.name == "nt" and executable.suffix.lower() != ".exe"):
            parser.error(f"{client} requires a native executable at an absolute path")
        if not all(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.:/-]{0,127}", profile[k])
                   and ".." not in profile[k] and ":/" not in profile[k]
                   for k in ("model", "effort", "provider", "version")):
            parser.error(f"invalid nonsecret profile identifier for {client}")
        hashes[client] = digest(encoded({
            "client": client, "profile": {k: profile[k] for k in ("model", "effort", "provider", "version")},
            "suite": digest(Path(__file__).read_bytes()), "docatlas": digest(binary.read_bytes()),
            "client_binary": digest(executable.read_bytes()), "timeout": args.timeout, "rtk_enabled": False,
        }))
    output.mkdir(mode=0o700)
    run_id = uuid.uuid4().hex
    put(output / "run.json", dict(run_id=run_id, planned_runs=2 * len(plan), config_sha256=hashes))
    failures = run_matrix(plan, output, run_id, profiles, binary, args.timeout, hashes)
    print(json.dumps({"executed": 2 * len(plan), "failed": failures}))
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())
