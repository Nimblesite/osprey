#!/usr/bin/env bash
# Canaries of the split repositories that build with released tools against this compiler [REPO-SPLIT-CANARY]: each
# repository's main in target/downstream/<name>, its registry packages laid by its own setup, then its own checks
# under GC and ARC. osprey-ai runs every package, application port and the Qwen model's suite, which needs no weights;
# flosprey runs every golden suite and the Bookstore sample; osprey-examples runs every example's checks, with the AST
# map read against this checkout's ast.td [EXAMPLES-CANARY]; osprey-native, laid over this checkout and so only in CI,
# runs its host-free suites [REPO-SPLIT-CANARY-NATIVE]: its proof workbench imports the export of
# src/toolchain/benchmarks/proof/tools/SameSyntax.lean, src/osprey/examples/proof/kernel/exports/same_syntax.ndjson,
# and refuses it with a swapped proof. osprey-packages builds its client and registry server and runs its frontend,
# consumer flow and registry API suites [REPO-SPLIT-CANARY-PACKAGES]. A canary must end with "<n> checks, 0 failed" for at least its
# floor of checks [REPO-SPLIT-CANARY-FLOOR]: a selection that matches nothing, or a suite that shrank, fails here and
# never passes empty. A floor is the count last seen and only goes up.
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|flosprey|osprey-examples|osprey-packages|osprey-native|perception ...]
set -euo pipefail
root=$(git rev-parse --show-toplevel)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
[ "$#" -gt 0 ] || set -- osprey-ai flosprey osprey-examples osprey-packages perception

# Fails unless the run's last line reports at least FLOOR checks and none failed.
counted() {
    local name=$1 floor=$2 log=$3 last checks
    last=$(tail -n 1 "$log")
    checks=$(sed -n 's/^\([0-9][0-9]*\) checks, 0 failed.*/\1/p' <<<"$last")
    [ -n "$checks" ] || { echo "split-canaries: $name ended with '$last', not '<n> checks, 0 failed'" >&2; return 1; }
    [ "$checks" -ge "$floor" ] || { echo "split-canaries: $name ran $checks checks, fewer than its floor of $floor" >&2; return 1; }
    echo "CANARY $name: $checks checks, 0 failed (floor $floor)"
}

# Lays the folders osprey-native's apps read from other split repositories, "<repository> <commit> <path>" a line,
# from each repository's main.
lay_needs() {
    local repo _ path
    while read -r repo _ path; do
        bash "$root/scripts/ci/downstream.sh" --checkout-only "$repo"
        rm -rf "${root:?}/$path"
        mkdir -p "$(dirname "$root/$path")"
        cp -R "$root/target/downstream/$repo/$path" "$root/$path"
    done <"$1"
}

# Perception's host-free suites [REPO-SPLIT-CANARY]: OSC doctests, OSC and Pocket Orchestra under GC and ARC
# (zero live objects), and the synth DSP suite under GC. Ends with "<n> checks, 0 failed".
perception_canary() {
    local compiler=$1 log status=0
    log=$(mktemp)
    trap 'rm -f "$log"' RETURN
    {
        "$compiler" src/osc --doctests
        for suite in src/osc/tests src/osprey/examples/pocket_orchestra/test; do
            "$compiler" test "$suite" --memory=gc
            OSPREY_ARC_DEBUG=1 "$compiler" test "$suite" --memory=arc
        done
        "$compiler" test src/synth/tests --memory=gc
    } 2>&1 | tee "$log" || status=$?
    [ "$status" = 0 ] || return "$status"
    if ! grep -q '^\[osp-arc\] exit: ' "$log" || grep '^\[osp-arc\] exit: ' "$log" | grep -qv ' exit: 0 live objects,'; then
        echo "perception-canary: ARC exited with live objects or no report" >&2
        return 1
    fi
    awk '
        /^doctests: [1-9][0-9]* passed, 0 failed$/ { checks += $2; suites += 1 }
        /^# tests=[1-9][0-9]* passed=[1-9][0-9]* failed=0 skipped=0$/ {
            split($2, t, "="); split($3, p, "=")
            if (t[2] != p[2]) bad = 1
            checks += t[2]; suites += 1
        }
        END {
            if (bad || suites < 6) { printf "perception-canary: %d suites, %d checks, bad=%d\n", suites, checks, bad + 0; exit 1 }
            printf "%d checks, 0 failed\n", checks
        }' "$log"
}

for name in "$@"; do
    case "$name" in
        osprey-ai) setup=setup floor=40 run=(python3 scripts/test.py --compiler "$compiler") ;;
        flosprey) setup=_setup floor=32 run=(python3 scripts/test.py --compiler "$compiler" --group suites) ;;
        osprey-examples) setup=setup floor=179 run=(env OSPREY_AST="$root/src/toolchain/schemas/ast.td" scripts/test.sh "$compiler") ;;
        osprey-packages) setup=_toolchain floor=382 run=(bash "$root/scripts/ci/packages-canary.sh" "$compiler") ;;
        osprey-native) setup= floor=44 run=(bash scripts/ci/native-suites.sh "$compiler") ;;
        perception) setup=packages floor=184 run=(perception_canary "$compiler") ;;
        *) echo "split-canaries: unknown repository $name" >&2; exit 2 ;;
    esac
    dir="$root/target/downstream/$name"
    log="$root/target/downstream/$name.canary.log"
    if bash "$root/scripts/ci/canary-breaker.sh" "$name"; then continue; fi
    if [ "$name" = osprey-native ]; then
        bash "$root/scripts/ci/downstream.sh" "$name"
        lay_needs "$dir/scripts/split-repos"
        dir=$root
    else
        bash "$root/scripts/ci/downstream.sh" --checkout-only "$name"
        (cd "$dir" && make "$setup" COMPILER="$compiler")
    fi
    (cd "$dir" && "${run[@]}") | tee "$log"
    counted "$name" "$floor" "$log"
done
