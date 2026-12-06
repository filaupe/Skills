#!/bin/sh
# Explicit registration and user-local CLI installation. No network or runtime install.
set -eu
skip_cli=false
case "${1:-}" in
    '') ;;
    --skip-cli-install) skip_cli=true ;;
    *) echo "Usage: $0 [--skip-cli-install]" >&2; exit 2 ;;
esac
plugin_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in Linux) os=linux;; Darwin) os=macos;; *) echo "Unsupported OS" >&2; exit 1;; esac
case "$(uname -m)" in x86_64|amd64) arch=x64;; aarch64|arm64) arch=arm64;; *) echo "Unsupported architecture" >&2; exit 1;; esac
bin="$plugin_root/bin/$os-$arch/docatlas"
test -x "$bin" || { echo "Packaged executable missing or not executable" >&2; exit 1; }
if test "$skip_cli" = false; then
    sh "$plugin_root/scripts/install-cli.sh"
    bin="$HOME/.local/bin/docatlas"
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) ;;
        *) printf '%s\n' 'To enable in your shell, add $HOME/.local/bin to PATH:' 'export PATH="$HOME/.local/bin:$PATH"' ;;
    esac
fi
actual_version=$("$bin" --version)
expected_version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*$/\1/p' "$plugin_root/plugin.json")
test "$actual_version" = "docatlas $expected_version" || { echo 'Packaged binary version does not match plugin manifest' >&2; exit 1; }
printf '%s\n' "$actual_version"
codex mcp add docatlas -- "$bin" mcp
echo 'DocAtlas MCP registered. Start a new Codex session in a project.'
