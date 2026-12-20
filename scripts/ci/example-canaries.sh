#!/usr/bin/env bash
# The in-repo app canary [EXAMPLES-CANARY-IN-REPO]: the Clean Architecture todo app (src/osprey/examples/cleanarch_todo)
# builds with every warning an error, and its whole suite runs at least MIN_TESTS tests, all passing, under GC and
# ARC. Both read this checkout's @osprey/json, so a compiler or package change that breaks a real app fails here.
# Usage: scripts/ci/example-canaries.sh OSPREY
set -euo pipefail
root=$(git rev-parse --show-toplevel)
osprey=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
app=$root/src/osprey/examples/cleanarch_todo
out=$root/target/example-canaries
min_tests=104
mkdir -p "$out"
for memory in gc arc; do
    "$osprey" "$app" --compile --warnings-as-errors --quiet --memory="$memory" -o "$out/cleanarch_todo.$memory"
    report=$(cd "$app/test" && "$osprey" test . --memory="$memory") || { printf '%s\n' "$report"; exit 1; }
    summary=$(grep -E '^# tests=([0-9]+) passed=\1 failed=0 skipped=0$' <<<"$report") || { printf '%s\n' "$report"; exit 1; }
    printf '%s [%s]\n' "$summary" "$memory"
    tests=${summary#\# tests=}
    tests=${tests%% *}
    [ "$tests" -ge "$min_tests" ] || { echo "cleanarch_todo ran $tests tests under $memory, fewer than $min_tests" >&2; exit 1; }
done
