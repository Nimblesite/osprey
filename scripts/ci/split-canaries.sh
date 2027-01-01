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
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|flosprey|osprey-examples|osprey-packages|osprey-native|perception|mutantkit ...]
set -euo pipefail
root=$(git rev-parse --show-toplevel)
compiler=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
[ "$#" -gt 0 ] || set -- osprey-ai flosprey osprey-examples osprey-packages perception mutantkit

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

# Fails unless every ARC process in LOG reported 0 live objects at exit.
arc_zero_leaks() {
    local name=$1 log=$2
    if ! grep -q '^\[osp-arc\] exit: ' "$log" || grep '^\[osp-arc\] exit: ' "$log" | grep -qv ' exit: 0 live objects,'; then
        echo "$name: ARC exited with live objects or no report" >&2
        return 1
    fi
}

# Osprey AI: all packages and ports plus the weightless GPT-2 suite [REPO-SPLIT-CANARY-FLUTTER-AI].
ai_canary() {
    local compiler=$1 log status=0
    log=$(mktemp)
    trap 'rm -f "$log"' RETURN
    {
        python3 scripts/test.py --compiler "$compiler"
        python3 scripts/gpt2.py --compiler "$compiler"
    } 2>&1 | tee "$log" || status=$?
    [ "$status" = 0 ] || return "$status"
    awk '
        /^[1-9][0-9]* checks, 0 failed/ { checks += $1; runs += 1 }
        END {
            if (runs < 2) { printf "ai-canary: %d runs, %d checks\n", runs, checks; exit 1 }
            printf "%d checks, 0 failed\n", checks
        }' "$log"
}

# Sums TAP "# tests=N passed=N failed=0 skipped=0", optional doctests, and optional "PASS <tag> " lines.
tap_tally() {
    local name=$1 min_suites=$2 min_extra=$3 extra_re=$4 log=$5
    awk -v name="$name" -v min_s="$min_suites" -v min_e="$min_extra" -v re="$extra_re" '
        re != "" && $0 ~ re { checks += ($1 == "doctests:" ? $2 : 1); extra += 1 }
        /^# tests=[1-9][0-9]* passed=[1-9][0-9]* failed=0 skipped=0$/ {
            split($2, t, "="); split($3, p, "=")
            if (t[2] != p[2]) bad = 1
            checks += t[2]; suites += 1
        }
        END {
            if (bad || suites < min_s || extra < min_e) {
                printf "%s: %d suites, %d extra, %d checks, bad=%d\n", name, suites, extra, checks, bad + 0
                exit 1
            }
            printf "%d checks, 0 failed\n", checks
        }' "$log"
}

# Ensures libclang is discoverable for MutantKit's C generator suite on Linux and macOS.
mutantkit_libclang() {
    if [ "$(uname -s)" = Linux ] && ! compgen -G '/usr/lib/*/libclang.so' >/dev/null && ! compgen -G '/usr/lib/llvm-*/lib/libclang.so' >/dev/null; then
        bash scripts/install-libclang.sh
    elif [ "$(uname -s)" = Darwin ] && [ -d /Library/Developer/CommandLineTools/usr/lib ]; then
        export DYLD_FALLBACK_LIBRARY_PATH="/Library/Developer/CommandLineTools/usr/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
    fi
}

# MutantKit's generator/model packages checked with warnings as errors plus four GC+ARC suites (zero live objects).
mutantkit_canary() {
    local compiler=$1 log status=0 pkg
    mutantkit_libclang
    log=$(mktemp)
    trap 'rm -f "$log"' RETURN
    {
        for pkg in generator-shared model model/roundtrip generator-osprey generator-python generator-c generator-antt generator-osprey/cli generator-python/cli generator-c/cli generator-antt/cli; do
            "$compiler" "src/osprey/packages/$pkg" --check --warnings-as-errors
            echo "PASS mutantkit-check $pkg"
        done
        for pkg in model generator-python generator-c generator-antt; do
            MUTANTKIT_OSPREY="$compiler" "$compiler" test "src/osprey/packages/$pkg/tests" --memory=gc
            OSPREY_ARC_DEBUG=1 MUTANTKIT_OSPREY="$compiler" "$compiler" test "src/osprey/packages/$pkg/tests" --memory=arc
        done
    } 2>&1 | tee "$log" || status=$?
    [ "$status" = 0 ] || return "$status"
    arc_zero_leaks mutantkit-canary "$log" || return 1
    tap_tally mutantkit-canary 8 11 '^PASS mutantkit-check ' "$log"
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
    arc_zero_leaks perception-canary "$log" || return 1
    tap_tally perception-canary 5 1 '^doctests: [1-9][0-9]* passed, 0 failed$' "$log"
}

for name in "$@"; do
    case "$name" in
        osprey-ai) setup=setup floor=54 run=(ai_canary "$compiler") ;;
        flosprey) setup=_setup floor=32 run=(python3 scripts/test.py --compiler "$compiler" --group suites) ;;
        osprey-examples) setup=setup floor=179 run=(env OSPREY_AST="$root/src/toolchain/schemas/ast.td" scripts/test.sh "$compiler") ;;
        osprey-packages) setup=_toolchain floor=1031 run=(bash "$root/scripts/ci/packages-canary.sh" "$compiler") ;;
        osprey-native) setup= floor=54 run=(bash scripts/ci/native-suites.sh "$compiler") ;;
        perception) setup=packages floor=184 run=(perception_canary "$compiler") ;;
        mutantkit) setup= floor=45 run=(mutantkit_canary "$compiler") ;;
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
        [ -z "$setup" ] || (cd "$dir" && make "$setup" COMPILER="$compiler")
    fi
    (cd "$dir" && "${run[@]}") | tee "$log"
    counted "$name" "$floor" "$log"
done
