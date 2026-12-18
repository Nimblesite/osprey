#!/usr/bin/env bash
# Canaries of the split repositories that build with released tools against this compiler [REPO-SPLIT-CANARY]:
# each repository's main in target/downstream/<name>, its registry packages laid by its own setup, then its own
# checks. osprey-ai and osprey-flutter run a few of their suites under GC and ARC; osprey-examples runs every
# example's checks, with the AST map read against this checkout's ast.td [EXAMPLES-CANARY]. Each repository's
# full suite runs in its own CI.
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|osprey-flutter|osprey-examples ...]
set -euo pipefail
# osprey-flutter's main cannot merge its canary fix (Nimblesite/osprey-flutter#3) until its CI, pinned to
# v0.44.0, can pass, and it needs the release carrying osprey#664 and osprey#685 for that. Until then the
# canary runs that pull request's commit; it goes back to main as soon as #3 merges (osprey#686).
FLUTTER_REF=dce13561e02267292853a947baf5ee60465fbe03
root=$(git rev-parse --show-toplevel)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
[ "$#" -gt 0 ] || set -- osprey-ai osprey-flutter osprey-examples
for name in "$@"; do
    case "$name" in
        osprey-ai) only=(einops vector-search) ;;
        osprey-flutter) only=(flutter_counter) ;;
        osprey-examples) only=() ;;
        *) echo "split-canaries: unknown repository $name" >&2; exit 2 ;;
    esac
    bash "$root/scripts/ci/downstream.sh" --checkout-only "$name"
    dir="$root/target/downstream/$name"
    if [ "$name" = osprey-flutter ]; then
        git -C "$dir" fetch --quiet --depth 1 origin "$FLUTTER_REF"
        git -C "$dir" checkout --quiet --detach FETCH_HEAD
        echo "split-canaries: osprey-flutter at $FLUTTER_REF"
    fi
    if [ "$name" = osprey-examples ]; then
        (cd "$dir" && make setup COMPILER="$compiler" && OSPREY_AST="$root/src/toolchain/schemas/ast.td" scripts/test.sh "$compiler")
    else
        (cd "$dir" && make setup COMPILER="$compiler" && python3 scripts/test.py --compiler "$compiler" --only "${only[@]}")
    fi
done
