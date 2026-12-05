#!/usr/bin/env bash
set -uo pipefail
cd /work || exit 2
mkdir -p out
export CARGO_BUILD_JOBS=8
export MACOSX_DEPLOYMENT_TARGET=11.0
rustc -Vv
cargo zigbuild --version
zig version
rustup target list --installed
: > out/build-status.tsv
build() {
  local target="$1" platform="$2" exe="$3"
  echo "=== BUILD $platform ($target) ==="
  if ! rustup target add "$target" || ! cargo zigbuild --locked --release --target "$target"; then
    printf '%s\t%s\t%s\n' "$platform" "$target" failed >> out/build-status.tsv
    return 1
  fi
  mkdir -p "out/$platform"
  cp "target/$target/release/$exe" "out/$platform/$exe" || return 1
  chmod 755 "out/$platform/$exe"
  file "out/$platform/$exe" || true
  printf '%s\t%s\t%s\n' "$platform" "$target" built >> out/build-status.tsv
}
build x86_64-unknown-linux-musl linux-x64 docatlas || true
if test -x out/linux-x64/docatlas; then
  echo '=== Linux x64 runtime ==='
  if out/linux-x64/docatlas --version && out/linux-x64/docatlas validate --root examples/doc-atlas/small-project && out/linux-x64/docatlas validate --root examples/doc-atlas/large-project && out/linux-x64/docatlas bench --areas 3 --topics 15 --samples 6; then
    printf 'linux-x64\truntime\tpassed\n' >> out/build-status.tsv
  else printf 'linux-x64\truntime\tfailed\n' >> out/build-status.tsv; fi
fi
build aarch64-unknown-linux-musl linux-arm64 docatlas || true
if test -x out/linux-arm64/docatlas; then
  echo '=== Linux ARM64 runtime ==='
  runner=""
  if ! out/linux-arm64/docatlas --version; then
    if ! command -v qemu-aarch64 >/dev/null; then apt-get update -qq && apt-get install -y -qq qemu-user >/tmp/docatlas-qemu-install.log 2>&1 || true; fi
    if command -v qemu-aarch64 >/dev/null; then runner=qemu-aarch64; else runner=false; fi
  fi
  if $runner out/linux-arm64/docatlas --version && $runner out/linux-arm64/docatlas validate --root examples/doc-atlas/small-project && $runner out/linux-arm64/docatlas validate --root examples/doc-atlas/large-project; then
    printf 'linux-arm64\truntime\tpassed\n' >> out/build-status.tsv
  else printf 'linux-arm64\truntime\tnot-passed\n' >> out/build-status.tsv; fi
fi
build x86_64-apple-darwin macos-x64 docatlas || true
build aarch64-apple-darwin macos-arm64 docatlas || true
build aarch64-pc-windows-gnullvm windows-arm64 docatlas.exe || true
cat out/build-status.tsv
