#!/usr/bin/env bash
# [PROOF-KERNEL-NAMES] Fails when the proof kernel gives a name a meaning of its own. The compiler
# lists every text the kernel's source holds, and the program in kernel/names declares something
# else under each of them and under every name of the largest recorded Lean export. A rule that goes
# by a name instead of by what is declared under it disagrees with one of those declarations.
# Usage: scripts/proof/kernel-names.sh COMPILER [KERNEL]
set -euo pipefail
cd "$(dirname "$0")/../.."
osprey=$(realpath "$1")
kernel=${2:-src/osprey/examples/proof/kernel}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

# A text with a hole is tried with `T` in the hole; a text with a space is a message.
texts='.. | objects
  | if .kind == "Str" then ._0
    elif .kind == "InterpolatedStr" then ._0 | map(if .kind == "Text" then ._0 else "T" end) | join("")
    else empty end
  | select(. != "" and (test("\\s") | not))'
for source in "$kernel"/src/*.ospml; do "$osprey" --ast-json "$source"; done > "$out/trees"
jq -r "$texts" "$out/trees" | LC_ALL=C sort -u > "$out/words"
echo "kernel names: $(wc -l < "$out/words") texts in $kernel/src"
for memory in gc arc; do
  "$osprey" "$kernel/names" --compile --quiet --memory=$memory -o "$out/names-$memory"
  "$out/names-$memory" "$out/words" "$kernel/exports/string_cases.ndjson"
done
