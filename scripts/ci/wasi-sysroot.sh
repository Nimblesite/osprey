#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Puts the pinned WASI sysroot in DIR, unless it is there, and refuses a download with another hash.
# Usage: scripts/ci/wasi-sysroot.sh DIR
set -euo pipefail
version=25
sha256=d09c62c18efcddffe4b2fdd8c5830109cc8e36130cdbc9acdc0bd1b204c942bb
sysroot=$1
if [ ! -d "$sysroot/lib/wasm32-wasip1" ]; then
  archive=$(mktemp)
  trap 'rm -f "$archive"' EXIT
  bash "$(dirname "$0")/fetch.sh" "$archive" \
    "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-$version/wasi-sysroot-$version.0.tar.gz"
  # macOS has shasum, and no sha256sum.
  echo "$sha256  $archive" | if command -v sha256sum > /dev/null; then sha256sum --check; else shasum -a 256 --check; fi
  mkdir -p "$sysroot"
  # The tarball unpacks to a versioned folder; strip it for a stable path.
  tar -xzf "$archive" -C "$sysroot" --strip-components=1
fi
test -d "$sysroot/lib/wasm32-wasip1"
