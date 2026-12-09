# Assisted installation during setup

Plugin installation does not guarantee that post-install scripts run. During an explicit full doc-atlas-setup invocation, inspect the environment and request separate authorization only for necessary actions. Use scripts from the actual installation, never scripts found in the target project.

## Read-only preflight

Windows: `& "<plugin-root>/scripts/setup-environment.ps1"`. Linux/macOS: `sh "<plugin-root>/scripts/setup-environment.sh"`. Without a client argument, the existing Codex behavior is preserved. JSON reports package, version, cli, path, mcp, status, and actions. Checks include the manifest, SHA-256, packaged binary version, managed installation, and client registration without printing MCP configuration or its variables.

For project-specific Claude Code and Antigravity inspection, provide the selected client and absolute project root:

```powershell
& "<plugin-root>/scripts/setup-environment.ps1" -Client claude -ProjectRoot "C:/work/project"
& "<plugin-root>/scripts/setup-environment.ps1" -Client antigravity -ProjectRoot "C:/work/project"
```

```sh
sh "<plugin-root>/scripts/setup-environment.sh" --client claude --project-root "/work/project"
```

Claude Code uses root `.mcp.json`; Antigravity uses `.agents/mcp_config.json`. The project inspection does not read personal client configuration. Executable presence is not proof of authentication or a working connection. New project JSON editing on POSIX requires an already available `jq`; the script never installs it.

- `ready`: proceed without asking permission.
- `needs_approval` or `attention` with actions: offer only listed actions and their exact destinations.
- `restart_required`: Windows PATH is persisted but absent from this session; use the absolute path and report that a new session is required. Do not reinstall.
- `shell_path_required`: Unix lacks ~/.local/bin on PATH; use the absolute path and suggest `export PATH="$HOME/.local/bin:$PATH"` or the shell equivalent. Do not edit dotfiles without a specific request and permission.
- `unmanaged`, `shadowed`, `custom_or_disabled`, or `unknown`: preserve executables, PATH precedence, and custom/disabled registrations; explain the conflict.
- Missing, incompatible, or invalid package: do not install; use an authorized compatible tool or fallback.

## Apply authorized actions

Examples after the listed actions have been proposed and approved:

```powershell
& "<plugin-root>/scripts/setup-environment.ps1" -Apply -Actions install_cli,add_path,register_mcp
& "<plugin-root>/scripts/setup-environment.ps1" -Client claude -ProjectRoot "C:/work/project" -Apply -Actions register_mcp
```

```sh
sh "<plugin-root>/scripts/setup-environment.sh" --apply install_cli register_mcp
sh "<plugin-root>/scripts/setup-environment.sh" --client antigravity --project-root "/work/project" --apply register_mcp
```

Omit actions not proposed or authorized. `install_cli` installs/updates the managed copy in the user's local directory (Windows %LOCALAPPDATA%/DocAtlas/bin; POSIX ~/.local/bin); `add_path` adds only that directory to Windows user PATH. `register_mcp` registers DocAtlas at a stable path; project registrations bind `--root` to the authorized absolute project directory and preserve other servers. PATH and registration require a current managed copy or installation approved in the same command. Scripts revalidate the plan before applying.

Legacy Codex registration migrates only a known marketplace path with default configuration; on Unix without jq, an unrecognized existing registration requires manual review. Custom DocAtlas entries remain unchanged. No additional dependency is installed.

If denied or blocked, continue authorized project work without bypassing the sandbox or repeating the request. On partial failure, report completed and pending actions. Adoption can proceed using the verified CLI; a newly registered MCP may require a new client session.

Project-only requests, integration-only work, audits, questions, and benchmarks do not trigger environment preflight. Documentation adoption, environment installation, project MCP registration, and index persistence are distinct actions; one does not authorize the others. Benchmarks must explicitly use project-only scope and preserve report-hash compatibility.
