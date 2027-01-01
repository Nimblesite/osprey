#!/usr/bin/env bash
# [FERROUI-WASM] Puts FerroUI's browser library beside the playground's other artifacts, in
# src/osprey/examples/wasm/build/ferroui: kept when it is the one this checkout's inputs name, else the one a deploy of
# main built from the same inputs (seconds), else `make ferroui-browser` (10 to 12 minutes).
# Usage: scripts/wasm/ferroui-library.sh [name]   `name` only prints the library's name.
set -euo pipefail
cd "$(dirname "$0")/../.."
export LC_ALL=C
build=src/osprey/examples/wasm/build

# The name .github/actions/ferroui-browser gives it: GitHub's hashFiles, the SHA-256 of the inputs' SHA-256 digests.
digest() {
  for file in scripts/ferroui-capi-version scripts/make/ferroui-browser.mk scripts/wasm/ferroui-abi.mjs \
    src/osprey/packages/ferroui/src/abi_*.osp $(find src/toolchain/ferroui-browser -type f | sort); do
    openssl dgst -sha256 -binary "$file"
  done | openssl dgst -sha256 -r | cut -d' ' -f1
}
name=ferroui-browser-$(digest)
[ "${1:-}" != name ] || { echo "$name"; exit 0; }

whole() { [ -s "$build/ferroui/ferroui-loader.js" ] && [ -s "$build/ferroui/ferroui_osprey_browser.wasm" ]; }
if whole && [ "$(cat "$build/ferroui.name" 2>/dev/null)" = "$name" ]; then exit 0; fi

mkdir -p "$build"
rm -rf "$build/ferroui" "$build/ferroui.name"
echo "==> FerroUI's browser library: $name"
if ! GITHUB_REPOSITORY=${GITHUB_REPOSITORY:-Nimblesite/osprey} scripts/ci/main-artifact.sh "$name" "$build/ferroui" || ! whole; then
  echo "==> no deploy of main has it; building it (10 to 12 minutes)"
  make ferroui-browser
fi
whole || { echo "FAIL: FerroUI's browser library is missing from $build/ferroui" >&2; exit 1; }
echo "$name" > "$build/ferroui.name"
