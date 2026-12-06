#!/bin/sh
# Explicit installation in a user-local bin directory. No shell config edits.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in Linux) os=linux;; Darwin) os=macos;; *) echo 'Unsupported OS' >&2; exit 1;; esac
case "$(uname -m)" in x86_64|amd64) arch=x64;; aarch64|arm64) arch=arm64;; *) echo 'Unsupported architecture' >&2; exit 1;; esac
relative="$os-$arch/docatlas"
package="$root/bin"
source="$package/$relative"
hash() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'
    else shasum -a 256 "$1" | awk '{print $1}'; fi
}
expected=$(awk -v p="$relative" '$2==p {print $1}' "$package/SHA256SUMS")
test "${#expected}" -eq 64 && test -f "$source" && test "$(hash "$source")" = "$expected" || { echo 'Packaged checksum mismatch' >&2; exit 1; }
bindir="${1:-$HOME/.local/bin}"
case "$bindir" in /*) ;; *) echo 'Use an absolute bin directory' >&2; exit 1;; esac
test "$bindir" != / || { echo 'Refusing filesystem root' >&2; exit 1; }
mkdir -p "$bindir"
bindir=$(CDPATH= cd -- "$bindir" && pwd -P)
test "$bindir" != /
dest="$bindir/docatlas"
marker="$bindir/.docatlas-managed-sha256"
test ! -L "$dest" && test ! -L "$marker" || { echo 'Refusing linked destination' >&2; exit 1; }
if test -e "$dest"; then
    test -f "$dest" && test -f "$marker" && test "$(cat "$marker")" = "$(hash "$dest")" || { echo 'Refusing to overwrite an unmanaged executable' >&2; exit 1; }
fi
tmp=$(mktemp -d "$bindir/.docatlas-install.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT HUP INT TERM
cp "$source" "$tmp/docatlas"
chmod 755 "$tmp/docatlas"
test "$(hash "$tmp/docatlas")" = "$expected"
actual_version=$("$tmp/docatlas" --version)
expected_version=$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*$/\1/p' "$root/plugin.json")
test "$actual_version" = "docatlas $expected_version" || { echo 'Packaged CLI version does not match plugin manifest; build the current release first' >&2; exit 1; }
printf '%s\n' "$actual_version"
printf '%s\n' "$expected" > "$tmp/marker"
mv -f "$tmp/docatlas" "$dest"
mv -f "$tmp/marker" "$marker"
printf 'CLI installed at %s.\n' "$dest"
case ":$PATH:" in
    *":$bindir:"*) printf 'CLI directory is already in PATH.\n' ;;
    *) printf 'PATH unchanged; add %s to your shell PATH or use the absolute path.\n' "$bindir" ;;
esac
