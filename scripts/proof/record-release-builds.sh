#!/usr/bin/env bash
# [PROOF-COVERAGE-RELEASE] Record which compiler built the C runtime of each target of the newest published release, read
# from the archives themselves: every object names its compiler in `.comment`. An archive that names none is recorded as
# unknown, and one built with several is recorded with all of them; neither ever equals the compiler a proof is about.
# Run it after every release.
#   record-release-builds.sh        writes scripts/proof/release-builds.txt
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
list="$root/scripts/proof/release-builds.txt"
releases=https://github.com/Nimblesite/osprey/releases
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tag=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$releases/latest")
tag=${tag##*/}
{
  echo "# [PROOF-COVERAGE-RELEASE] target | triple | the compiler that its published C runtime archives name."
  echo "# Written from release $tag by scripts/proof/record-release-builds.sh. Never edit it by hand."
  while read -r target triple; do
    mkdir "$work/$target"
    curl -fsSL "$releases/download/$tag/osprey-${tag#v}-$target.tar.gz" | tar -xz -C "$work/$target"
    compilers=$(find "$work/$target" -name 'lib*_runtime_*.a' ! -name '*osprey_runtime*' -exec strings -a {} + |
      grep -E '^(GCC: |[A-Za-z ]*clang version )' | LC_ALL=C sort -u | paste -sd ';' -) || true
    echo "$target | $triple | ${compilers:-unknown: its objects name no compiler}"
  done << 'TARGETS'
linux-x64 x86_64-pc-linux-gnu
darwin-arm64 arm64-apple-macosx
win32-x64 x86_64-w64-windows-gnu
TARGETS
} > "$work/list"
mv "$work/list" "$list"
