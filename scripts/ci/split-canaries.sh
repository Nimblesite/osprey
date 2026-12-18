#!/usr/bin/env bash
# Canaries of the Flutter and AI split repositories against this compiler [REPO-SPLIT-CANARY]: each
# repository's main in target/downstream/<name>, its registry packages laid by its own setup, then a
# few of its own suites under GC and ARC. Each repository's full suite runs in its own CI.
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|osprey-flutter ...]
set -euo pipefail
root=$(git rev-parse --show-toplevel)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
[ "$#" -gt 0 ] || set -- osprey-ai osprey-flutter
for name in "$@"; do
    case "$name" in
        osprey-ai) only=(einops vector-search) ;;
        osprey-flutter) only=(flutter_counter) ;;
        *) echo "split-canaries: unknown repository $name" >&2; exit 2 ;;
    esac
    bash "$root/scripts/ci/downstream.sh" --checkout-only "$name"
    dir="$root/target/downstream/$name"
    (cd "$dir" && make setup COMPILER="$compiler" && python3 scripts/test.py --compiler "$compiler" --only "${only[@]}")
done
