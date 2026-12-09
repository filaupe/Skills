#!/bin/sh
# Test the POSIX flow with a fake package, isolated HOME and fake Codex.
set -eu
repo=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
base=$(mktemp -d)
trap 'rm -rf -- "$base"' EXIT HUP INT TERM
export HOME="$base/home"
export CODEX_HOME="$base/codex"
export DOCATLAS_TEST_MCP_STATE="$base/mcp-command"
export DOCATLAS_TEST_MCP_MODE="$base/mcp-mode"
package="$base/package"
stub="$base/stub"
mkdir -p "$HOME" "$CODEX_HOME" "$package/scripts" "$package/bin/linux-x64" "$stub"
cp "$repo/plugins/doc-atlas/scripts/setup-environment.sh" "$repo/plugins/doc-atlas/scripts/install-cli.sh" "$package/scripts/"
# Fake platform and executable isolate the logic even when testing under Git Bash.
cat > "$stub/uname" <<'STUB'
#!/bin/sh
case "$1" in -s) echo Linux;; -m) echo x86_64;; *) exit 1;; esac
STUB
cat > "$package/bin/linux-x64/docatlas" <<'STUB'
#!/bin/sh
test "$1" = --version || exit 2
printf '%s\n' 'docatlas 0.8.0-beta.1'
STUB
cat > "$stub/codex" <<'STUB'
#!/bin/sh
test "$1" = mcp || exit 2
case "$2" in
    get)
        if ! test -f "$DOCATLAS_TEST_MCP_STATE"; then
            printf '%s\n' "Error: No MCP server named 'docatlas' found." >&2
            exit 1
        fi
        configured=$(cat "$DOCATLAS_TEST_MCP_STATE")
        mode=$(cat "$DOCATLAS_TEST_MCP_MODE" 2>/dev/null || echo default)
        enabled=true
        tools=null
        if test "$mode" = disabled; then enabled=false; fi
        if test "$mode" = custom; then tools='["project_context"]'; fi
        if test "${4:-}" = --json; then
            printf '{"name":"docatlas","enabled":%s,"transport":{"type":"stdio","command":"%s","args":["mcp"],"cwd":null,"env":null,"env_vars":[]},"enabled_tools":%s,"disabled_tools":null,"startup_timeout_sec":null,"tool_timeout_sec":null,"disabled_reason":null}\n' "$enabled" "$configured" "$tools"
        else
            printf 'docatlas\n  enabled: %s\n  transport: stdio\n  command: %s\n  args: mcp\n  cwd: -\n  env: -\n' "$enabled" "$configured"
        fi ;;
    add)
        test "$3" = docatlas && test "$4" = -- && test "$6" = mcp || exit 2
        printf '%s\n' "$5" > "$DOCATLAS_TEST_MCP_STATE"
        printf '%s\n' default > "$DOCATLAS_TEST_MCP_MODE" ;;
    *) exit 2 ;;
esac
STUB
chmod +x "$stub/uname" "$stub/codex" "$package/bin/linux-x64/docatlas"
PATH="$stub:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH
printf '{\n  "version": "0.8.0-beta.1"\n}\n' > "$package/plugin.json"
if command -v sha256sum >/dev/null 2>&1; then
    hash=$(sha256sum "$package/bin/linux-x64/docatlas" | awk '{print $1}')
else
    hash=$(shasum -a 256 "$package/bin/linux-x64/docatlas" | awk '{print $1}')
fi
printf '%s  linux-x64/docatlas\n' "$hash" > "$package/bin/SHA256SUMS"
check="$package/scripts/setup-environment.sh"
dest="$HOME/.local/bin/docatlas"
marker="$HOME/.local/bin/.docatlas-managed-sha256"
status() { sh "$check"; }
assert_contains() { printf '%s\n' "$1" | grep -Fq "$2" || { printf 'FAIL: expected %s in %s\n' "$2" "$1" >&2; exit 1; }; }
must_fail() { if "$@" >/dev/null 2>&1; then echo 'FAIL: unsafe or unnecessary action accepted' >&2; exit 1; fi; }
s=$(status)
assert_contains "$s" '"package":"verified"'
assert_contains "$s" '"cli":"missing"'
assert_contains "$s" '"actions":["install_cli","register_mcp"]'
test ! -e "$dest" && test ! -e "$DOCATLAS_TEST_MCP_STATE"
must_fail sh "$check" --apply
must_fail sh "$check" install_cli
must_fail sh "$check" --apply register_mcp
test ! -e "$dest" && test ! -e "$DOCATLAS_TEST_MCP_STATE"
s=$(sh "$check" --apply install_cli)
assert_contains "$s" '"cli":"current"'
assert_contains "$s" '"actions":["register_mcp"]'
test ! -e "$DOCATLAS_TEST_MCP_STATE"
s=$(sh "$check" --apply register_mcp)
assert_contains "$s" '"mcp":"current"'
assert_contains "$s" '"status":"shell_path_required"'
assert_contains "$s" '"actions":[]'
must_fail sh "$check" --apply install_cli
PATH="$HOME/.local/bin:$PATH"
export PATH
s=$(status)
assert_contains "$s" '"status":"ready"'
assert_contains "$s" '"actions":[]'
# Legacy registrations are recognized only if jq is present and every setting is default.
old="$CODEX_HOME/plugins/cache/filaupe-skills/doc-atlas/0.7.0/bin/linux-x64/docatlas"
printf '%s\n' "$old" > "$DOCATLAS_TEST_MCP_STATE"
s=$(status)
if command -v jq >/dev/null 2>&1; then
    assert_contains "$s" '"mcp":"legacy_default"'
else
    assert_contains "$s" '"mcp":"custom_or_disabled"'
fi
printf '%s\n' custom > "$DOCATLAS_TEST_MCP_MODE"
s=$(status)
assert_contains "$s" '"mcp":"custom_or_disabled"'
assert_contains "$s" '"actions":[]'
must_fail sh "$check" --apply register_mcp
test "$(cat "$DOCATLAS_TEST_MCP_STATE")" = "$old"
printf '%s\n' disabled > "$DOCATLAS_TEST_MCP_MODE"
s=$(status)
assert_contains "$s" '"mcp":"custom_or_disabled"'
must_fail sh "$check" --apply register_mcp
printf '%s\n' "$dest" > "$DOCATLAS_TEST_MCP_STATE"
printf '%s\n' default > "$DOCATLAS_TEST_MCP_MODE"
# A managed previous binary may be upgraded; an unmanaged or linked one may not.
printf '#!/bin/sh\nprintf "docatlas 0.7.0\\n"\n' > "$dest"
chmod +x "$dest"
if command -v sha256sum >/dev/null 2>&1; then sha256sum "$dest" | awk '{print $1}' > "$marker"
else shasum -a 256 "$dest" | awk '{print $1}' > "$marker"; fi
s=$(status)
assert_contains "$s" '"cli":"outdated"'
s=$(sh "$check" --apply install_cli)
assert_contains "$s" '"status":"ready"'
# The clients are discovered, never launched by the project preflight.
printf '#!/bin/sh\nexit 99\n' > "$stub/claude"
cp "$stub/claude" "$stub/agy"
chmod +x "$stub/claude" "$stub/agy"
s=$(sh "$check" --client claude)
assert_contains "$s" '"mcp":"project_required"'
assert_contains "$s" '"client_availability":"available"'
must_fail sh "$check" --client claude --project-root .
client_project="$base/client project"
mkdir -p "$client_project/.agents"
if command -v jq >/dev/null 2>&1; then
    for client in claude antigravity; do
        if test "$client" = claude; then config="$client_project/.mcp.json"
        else config="$client_project/.agents/mcp_config.json"; fi
        printf '%s\n' '{"mcpServers":{"other":{"command":"preserve-me"}},"custom":{"keep":true}}' > "$config"
        before=$(cat "$config")
        s=$(sh "$check" --client "$client" --project-root "$client_project")
        assert_contains "$s" '"mcp":"missing"'
        test "$(cat "$config")" = "$before"
        s=$(sh "$check" --client "$client" --project-root "$client_project" --apply register_mcp)
        assert_contains "$s" '"mcp":"current"'
        jq -e --arg root "$client_project" '.custom.keep == true and .mcpServers.other.command == "preserve-me" and .mcpServers.docatlas.args == ["mcp","--root",$root]' "$config" >/dev/null
        must_fail sh "$check" --client "$client" --project-root "$client_project" --apply register_mcp
        jq '.mcpServers.docatlas.args = ["mcp","--root","/different"]' "$config" > "$base/custom.json"
        mv "$base/custom.json" "$config"
        before=$(cat "$config")
        s=$(sh "$check" --client "$client" --project-root "$client_project")
        assert_contains "$s" '"mcp":"custom_or_disabled"'
        must_fail sh "$check" --client "$client" --project-root "$client_project" --apply register_mcp
        test "$(cat "$config")" = "$before"
    done
else
    s=$(sh "$check" --client claude --project-root "$client_project")
    assert_contains "$s" '"mcp":"json_tool_unavailable"'
    must_fail sh "$check" --client claude --project-root "$client_project" --apply register_mcp
    echo 'SKIP: project JSON merge checks require jq; missing-jq fallback passed.'
fi
printf '#!/bin/sh\nexit 2\n' > "$stub/docatlas"
chmod +x "$stub/docatlas"
PATH="$stub:$HOME/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export PATH
s=$(status)
assert_contains "$s" '"path":"shadowed"'
assert_contains "$s" '"actions":[]'
printf '%s\n' invalid > "$marker"
s=$(status)
assert_contains "$s" '"cli":"unmanaged"'
assert_contains "$s" '"actions":[]'
printf '{\n  "version": "0.0.1"\n}\n' > "$package/plugin.json"
s=$(status)
assert_contains "$s" '"package":"version_mismatch"'
assert_contains "$s" '"actions":[]'
echo 'PASS: POSIX read-only preflight, consent gating, upgrade, repeat and conflict checks.'
