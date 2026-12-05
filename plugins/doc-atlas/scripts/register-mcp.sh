#!/bin/sh
# Explicit, user-invoked registration. No network or installation of runtimes.
set -eu
plugin_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in Linux) os=linux;; Darwin) os=macos;; *) echo "Unsupported OS" >&2; exit 1;; esac
case "$(uname -m)" in x86_64|amd64) arch=x64;; aarch64|arm64) arch=arm64;; *) echo "Unsupported architecture" >&2; exit 1;; esac
bin="$plugin_root/skills/doc-atlas/bin/$os-$arch/docatlas"
test -x "$bin" || { echo "Packaged executable missing or not executable" >&2; exit 1; }
"$bin" --version
codex mcp add docatlas -- "$bin" mcp
echo 'DocAtlas MCP registered. Start a new Codex session in a project.'
