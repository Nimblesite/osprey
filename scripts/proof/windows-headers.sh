#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RELEASE] The C headers of the MSYS2 environment that builds the Windows release, so that clang can make
# Windows IR of the runtime on another system. Each package is pinned by its version and hash, and only `include` is unpacked.
#   windows-headers.sh DIR     prints the folder of headers under DIR
set -euo pipefail
out=$1
packages=(
  "headers-14.0.0.r777.g38da246f8-2 b4e4ac07e2985c7e9e8c2a2f012ab01bc868f2e7bf8e981d9fe24fffd2283468"
  "winpthreads-14.0.0.r777.g38da246f8-2 69f8c86b48ef19de90537423be321ce315bb0342213532b448330a48d1408f79"
  "openssl-3.6.5-1 773e021ebad83f14b5c103db467411e8ff064663e1c7e7f730e2be72f4117064"
)
# hash_of FILE: its SHA-256. macOS has no sha256sum.
hash_of() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
mkdir -p "$out"
exec 9> "$out/lock"
! command -v flock > /dev/null || flock 9
for package in "${packages[@]}"; do
  read -r name sha <<< "$package"
  file="mingw-w64-ucrt-x86_64-$name-any.pkg.tar.zst"
  if [ ! -f "$out/$file" ] || [ "$(hash_of "$out/$file")" != "$sha" ]; then
    curl -fsSL --retry 5 --retry-all-errors -o "$out/$file" "https://repo.msys2.org/mingw/ucrt64/$file"
  fi
  [ "$(hash_of "$out/$file")" = "$sha" ] || { echo "windows-headers: $file is not the pinned package" >&2; exit 1; }
  # Unpacked once: another check may be reading them.
  [ ! -f "$out/$name.$sha" ] || continue
  zstd -dcq "$out/$file" | tar -x -C "$out" ucrt64/include
  touch "$out/$name.$sha"
done
echo "$out/ucrt64/include"
