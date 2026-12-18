#!/usr/bin/env bash
# Canaries of the split repositories that build with released tools against this compiler [REPO-SPLIT-CANARY]:
# each repository's main in target/downstream/<name>, its registry packages laid by its own setup, then its own
# checks. osprey-ai and osprey-flutter run a few of their suites under GC and ARC; osprey-examples runs every
# example's checks, with the AST map read against this checkout's ast.td [EXAMPLES-CANARY]. Each repository's
# full suite runs in its own CI.
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|osprey-flutter|osprey-examples ...]
set -euo pipefail
root=$(git rev-parse --show-toplevel)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
[ "$#" -gt 0 ] || set -- osprey-ai osprey-flutter osprey-examples
for name in "$@"; do
    case "$name" in
        osprey-ai) only=(einops vector-search) setup=setup ;;
        osprey-flutter) only=(flutter_counter) setup=_setup ;;
        osprey-examples) only=() setup=setup ;;
        *) echo "split-canaries: unknown repository $name" >&2; exit 2 ;;
    esac
    if bash "$root/scripts/ci/canary-breaker.sh" "$name"; then continue; fi
    bash "$root/scripts/ci/downstream.sh" --checkout-only "$name"
    dir="$root/target/downstream/$name"
    if [ "$name" = osprey-examples ]; then
        (cd "$dir" && make setup COMPILER="$compiler" && OSPREY_AST="$root/src/toolchain/schemas/ast.td" scripts/test.sh "$compiler")
    else
        (cd "$dir" && make "$setup" COMPILER="$compiler" && python3 scripts/test.py --compiler "$compiler" --only "${only[@]}")
    fi
done
