#!/bin/sh
# Read-only by default. --apply must follow explicit approval of each action.
set -eu
apply=false
install_cli=false
register_mcp=false
if test "$#" -gt 0; then
    test "$1" = --apply || { echo 'Use --apply with explicitly approved actions, or omit arguments for status.' >&2; exit 2; }
    apply=true
    shift
    test "$#" -gt 0 || { echo 'Specify approved actions.' >&2; exit 2; }
    for action in "$@"; do
        case "$action" in
            install_cli) install_cli=true ;;
            register_mcp) register_mcp=true ;;
            *) echo 'Unknown action; POSIX PATH is configured separately by the user.' >&2; exit 2 ;;
        esac
    done
fi
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in Linux) os=linux;; Darwin) os=macos;; *) os=unsupported;; esac
case "$(uname -m)" in x86_64|amd64) arch=x64;; aarch64|arm64) arch=arm64;; *) arch=unsupported;; esac
relative="$os-$arch/docatlas"
source="$root/bin/$relative"
dir="$HOME/.local/bin"
dest="$dir/docatlas"
marker="$dir/.docatlas-managed-sha256"
version=''
expected=''
hash() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}'
    else return 1; fi
}
same_path() {
    test "$1" = "$2" && return 0
    test -n "$1" && test -n "$2" && test -f "$1" && test -f "$2" && test "$1" -ef "$2"
}
package_state() {
    package=unavailable
    if test "$os" = unsupported || test "$arch" = unsupported; then package=unsupported; return 0; fi
    test -f "$root/plugin.json" && test -f "$root/bin/SHA256SUMS" || return 0
    version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*$/\1/p' "$root/plugin.json")
    if ! printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([-+][A-Za-z0-9.-]+)?$'; then version=''; package=invalid; return 0; fi
    expected=$(awk -v p="$relative" '$2==p {print $1}' "$root/bin/SHA256SUMS")
    if ! printf '%s\n' "$expected" | grep -Eq '^[a-fA-F0-9]{64}$'; then package=invalid; return 0; fi
    test -f "$source" && test -x "$source" || { package=missing; return 0; }
    if test -L "$source" || test "$(hash "$source")" != "$expected"; then package=invalid; return 0; fi
    actual=$("$source" --version 2>/dev/null) || { package=version_mismatch; return 0; }
    if test "$actual" != "docatlas $version"; then package=version_mismatch; return 0; fi
    package=verified
}
cli_state() {
    cli=unmanaged
    test ! -L "$dest" && test ! -L "$marker" || return 0
    if test ! -e "$dest"; then
        if test ! -e "$marker"; then cli=missing; fi
        return 0
    fi
    test -f "$dest" && test -x "$dest" && test -f "$marker" || return 0
    actual_hash=$(hash "$dest") || { cli=unknown; return 0; }
    test "$(cat "$marker")" = "$actual_hash" || return 0
    if test "$actual_hash" = "$expected" && test "$package" = verified; then cli=current; else cli=outdated; fi
}
path_state() {
    resolved=$(command -v docatlas 2>/dev/null || :)
    if test -n "$resolved"; then
        if same_path "$resolved" "$dest"; then path=current; else path=shadowed; fi
    else
        case ":$PATH:" in
            *":$dir:"*) path=current ;;
            *) path=shell_path_required ;;
        esac
    fi
}
mcp_state() {
    mcp=unknown
    codex=$(command -v codex 2>/dev/null || :)
    if test -z "$codex"; then mcp=codex_unavailable; return 0; fi
    if command -v jq >/dev/null 2>&1; then
        if raw=$("$codex" mcp get docatlas --json 2>&1); then
            if ! printf '%s' "$raw" | jq -e '.name == "docatlas" and .enabled == true and .transport.type == "stdio"' >/dev/null 2>&1; then
                mcp=custom_or_disabled; return 0
            fi
            configured=$(printf '%s' "$raw" | jq -r '.transport.command // empty') || return 0
            if same_path "$configured" "$dest" && printf '%s' "$raw" | jq -e '.transport.args[0] == "mcp"' >/dev/null 2>&1; then
                mcp=current; return 0
            fi
            # Only known legacy package locations with exactly default settings may be migrated.
            cache="${CODEX_HOME:-$HOME/.codex}/plugins/cache/filaupe-skills/doc-atlas"
            case "$configured" in
                "$cache/"*/bin/"$os-$arch"/docatlas)
                    remainder=${configured#"$cache/"}
                    old_version=${remainder%%/*}
                    if test "$remainder" = "$old_version/bin/$os-$arch/docatlas" &&
                        printf '%s\n' "$old_version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+([-+][A-Za-z0-9.-]+)?$' &&
                        printf '%s' "$raw" | jq -e '
                          ((keys - ["name","enabled","disabled_reason","transport","enabled_tools","disabled_tools","startup_timeout_sec","tool_timeout_sec"]) | length == 0)
                          and ((.transport | keys - ["type","command","args","env","env_vars","cwd"]) | length == 0)
                          and .transport.args == ["mcp"]
                          and (.transport.cwd == null)
                          and ((.transport.env // {}) | length == 0)
                          and ((.transport.env_vars // []) | length == 0)
                          and .disabled_reason == null and .enabled_tools == null and .disabled_tools == null
                          and .startup_timeout_sec == null and .tool_timeout_sec == null' >/dev/null 2>&1; then
                        mcp=legacy_default; return 0
                    fi ;;
            esac
            mcp=custom_or_disabled; return 0
        else
            rc=$?
            if test "$rc" -eq 1 && test "$raw" = "Error: No MCP server named 'docatlas' found."; then mcp=missing; fi
            return 0
        fi
    fi
    # jq is optional. The human-readable response is enough to recognize an
    # existing stable registration or a proven missing server, never to overwrite it.
    if raw=$("$codex" mcp get docatlas 2>&1); then
        if printf '%s\n' "$raw" | grep -Fxq '  enabled: true' &&
            printf '%s\n' "$raw" | grep -Fxq '  transport: stdio' &&
            printf '%s\n' "$raw" | grep -Fxq "  command: $dest" &&
            printf '%s\n' "$raw" | grep -Eq '^  args: mcp( |$)'; then
            mcp=current
        else
            mcp=custom_or_disabled
        fi
    else
        rc=$?
        if test "$rc" -eq 1 && test "$raw" = "Error: No MCP server named 'docatlas' found."; then mcp=missing; fi
    fi
}
status() {
    package_state
    cli_state
    path_state
    mcp_state
    actions=''
    if test "$package" = verified; then
        case "$cli" in
            missing|outdated|current)
                case "$cli" in missing|outdated) actions=install_cli;; esac
                case "$mcp" in missing|legacy_default) actions="${actions:+$actions }register_mcp";; esac ;;
        esac
    fi
    case "$package:$cli:$path:$mcp" in
        verified:missing:*|verified:outdated:*|verified:current:*)
            case "$path:$mcp" in
                shadowed:*|*:custom_or_disabled|*:unknown|*:codex_unavailable) overall=attention ;;
                *) if test -n "$actions"; then overall=needs_approval
                   elif test "$path" = shell_path_required; then overall=shell_path_required
                   else overall=ready; fi ;;
            esac ;;
        *) overall=attention ;;
    esac
}
emit() {
    # Values are fixed enums and a validated manifest version, not arbitrary output.
    printf '{"status":"%s","package":"%s","version":"%s","cli":"%s","path":"%s","mcp":"%s","actions":[' "$overall" "$package" "$version" "$cli" "$path" "$mcp"
    comma=''
    for action in $actions; do printf '%s"%s"' "$comma" "$action"; comma=,; done
    printf ']}\n'
}
status
if test "$apply" = false; then emit; exit 0; fi
for action in "$@"; do
    case " $actions " in *" $action "*) ;; *) echo "Action no longer applicable or safe: $action; recheck status." >&2; exit 1;; esac
done
test "$package" = verified || { echo 'Package is not verified.' >&2; exit 1; }
if test "$register_mcp" = true && test "$cli" != current && test "$install_cli" = false; then
    echo 'Approve install_cli before registration.' >&2; exit 1
fi
if test "$install_cli" = true; then sh "$root/scripts/install-cli.sh" >/dev/null; fi
cli_state
test "$cli" = current || { echo 'Managed CLI was not verified; no MCP changes made.' >&2; exit 1; }
if test "$register_mcp" = true; then
    mcp_state
    case "$mcp" in missing|legacy_default) ;; *) echo 'MCP registration changed; preserve it.' >&2; exit 1;; esac
    "$codex" mcp add docatlas -- "$dest" mcp >/dev/null
fi
status
emit
