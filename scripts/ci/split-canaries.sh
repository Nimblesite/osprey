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
# Usage: scripts/ci/split-canaries.sh <compiler> [osprey-ai|flosprey|osprey-examples|osprey-packages|osprey-native|osprey-native-checks|perception|mutantkit ...]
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

# A canary's steps are never called before `||` or in an `if`: there bash ignores a step that fails.

# Runs one suite under ARC. Fails unless it reported its live objects, and every process 0 of them.
arc_suite() {
    local compiler=$1 suite=$2 log
    log=$(mktemp)
    OSPREY_ARC_DEBUG=1 "$compiler" test "$suite" --memory=arc 2>&1 | tee "$log"
    if ! grep -q '^\[osp-arc\] exit: ' "$log" || grep '^\[osp-arc\] exit: ' "$log" | grep -qv ' exit: 0 live objects,'; then
        echo "$suite: ARC exited with live objects or no report" >&2
        return 1
    fi
    rm -f "$log"
}

# Runs one runner and prints "TALLY <n>", the checks it counted itself. Fails unless it counted some and none failed.
tallied() {
    local log checks
    log=$(mktemp)
    "$@" 2>&1 | tee "$log"
    checks=$(sed -nE 's/^([1-9][0-9]*) (checks|passed), 0 failed.*/\1/p' "$log" | tail -n 1)
    [ -n "$checks" ] || { echo "$*: no tally" >&2; return 1; }
    echo "TALLY $checks"
    rm -f "$log"
}

# Checks projects, four at a time, with warnings as errors, and prints "TALLY <n>", how many passed. Fails when one does, or on none.
checked() {
    local compiler=$1
    shift
    [ "$#" -gt 0 ] || { echo "no project to check" >&2; return 1; }
    printf '%s\n' "$@" | xargs -P 4 -I{} "$compiler" {} --check --quiet --warnings-as-errors
    echo "TALLY $#"
}

# The folder of each project git tracks that matches the given paths.
projects() { git ls-files -- "$@" | sed -E 's|/?osprey\.toml$||; s|^$|.|'; }

# Sums TAP "# tests=N passed=N failed=0 skipped=0", of at least MIN_SUITES suites, and "TALLY <n>" lines.
tap_tally() {
    local name=$1 min_suites=$2 log=$3
    awk -v name="$name" -v min_s="$min_suites" '
        /^TALLY [1-9][0-9]*$/ { checks += $2 }
        /^# tests=[1-9][0-9]* passed=[1-9][0-9]* failed=0 skipped=0$/ {
            split($2, t, "="); split($3, p, "=")
            if (t[2] != p[2]) bad = 1
            checks += t[2]; suites += 1
        }
        END {
            if (bad || suites < min_s) { printf "%s: %d suites, %d checks, bad=%d\n", name, suites, checks, bad + 0; exit 1 }
            printf "%d checks, 0 failed\n", checks
        }' "$log"
}
export -f arc_suite tallied checked projects tap_tally

# Runs STEPS, a function that prints what it counted, and ends with the sum of it.
summed() {
    local min_suites=$1 steps=$2 log
    shift 2
    log=$(mktemp)
    "$steps" "$@" 2>&1 | tee "$log"
    tap_tally "$steps" "$min_suites" "$log"
    rm -f "$log"
}

# Osprey AI [REPO-SPLIT-CANARY-FLUTTER-AI]: all packages and ports, the weightless GPT-2 suite, the real ollama and
# openai clients against the Qwen server, and every project checked.
ai_canary() {
    local compiler=$1 found
    tallied python3 scripts/test.py --compiler "$compiler"
    tallied python3 scripts/gpt2.py --compiler "$compiler"
    tallied make _qwen-clients COMPILER="$compiler"
    found=$(projects '*osprey.toml' ':!scripts/packages')
    checked "$compiler" $found
}

# Flosprey: every golden suite, the Bookstore sample, and every project checked that its own list does not know as failing.
flosprey_canary() {
    local compiler=$1 found
    tallied python3 scripts/test.py --compiler "$compiler" --group suites
    found=$(projects 'src/*osprey.toml' | grep -vxFf <(awk '$1 == "check" { print $2 }' scripts/known-failures.txt))
    checked "$compiler" $found
}

# Osprey Native's other half: every project checked, and the doctests of its two documented packages.
native_checks_canary() {
    local compiler=$1 found
    found=$(cd target/downstream/osprey-native && projects '*osprey.toml')
    checked "$compiler" $found
    "$compiler" src/osprey/packages/native --doctests | doctested
    "$compiler" src/osprey/packages/design --doctests | doctested
}

# Passes on a doctest run and prints "TALLY <n>", how many passed. Fails unless some ran and none failed.
doctested() { awk '{ print } /^doctests: [1-9][0-9]* passed, 0 failed$/ { n = $2 } END { if (!n) exit 1; print "TALLY " n }'; }

# Ensures libclang is discoverable for MutantKit's C generator suite on Linux and macOS.
mutantkit_libclang() {
    if [ "$(uname -s)" = Linux ] && ! compgen -G '/usr/lib/*/libclang.so' >/dev/null && ! compgen -G '/usr/lib/llvm-*/lib/libclang.so' >/dev/null; then
        bash scripts/install-libclang.sh
    elif [ "$(uname -s)" = Darwin ] && [ -d /Library/Developer/CommandLineTools/usr/lib ]; then
        export DYLD_FALLBACK_LIBRARY_PATH="/Library/Developer/CommandLineTools/usr/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
    fi
}

# MutantKit's engine, generator and model packages checked with warnings as errors plus six GC+ARC suites (zero live objects).
mutantkit_canary() {
    local compiler=$1 pkg packages=src/osprey/packages
    mutantkit_libclang
    export MUTANTKIT_OSPREY="$compiler"
    checked "$compiler" "$packages"/{generator-shared,model,model/roundtrip,{engine,generator-{osprey,python,c,antt}}{,/cli}}
    for pkg in model engine generator-osprey generator-python generator-c generator-antt; do
        "$compiler" test "$packages/$pkg/tests" --memory=gc
        arc_suite "$compiler" "$packages/$pkg/tests"
    done
}

# Perception's host-free suites [REPO-SPLIT-CANARY]: OSC doctests, OSC and Pocket Orchestra under GC and ARC
# (zero live objects), and the synth DSP suite under GC.
perception_canary() {
    local compiler=$1 suite
    "$compiler" src/osc --doctests | doctested
    for suite in src/osc/tests src/osprey/examples/pocket_orchestra/test; do
        "$compiler" test "$suite" --memory=gc
        arc_suite "$compiler" "$suite"
    done
    "$compiler" test src/synth/tests --memory=gc
}

for name in "$@"; do
    case "$name" in
        osprey-ai) setup=setup floor=182 run=(summed 0 ai_canary "$compiler") ;;
        flosprey) setup=_setup floor=53 run=(summed 0 flosprey_canary "$compiler") ;;
        osprey-examples) setup=setup floor=179 run=(env OSPREY_AST="$root/src/toolchain/schemas/ast.td" scripts/test.sh "$compiler") ;;
        osprey-packages) setup=_toolchain floor=1416 run=(bash "$root/scripts/ci/packages-canary.sh" "$compiler") ;;
        osprey-native) setup= floor=54 run=(bash scripts/ci/native-suites.sh "$compiler") ;;
        osprey-native-checks) setup= floor=414 run=(summed 0 native_checks_canary "$compiler") ;;
        perception) setup=packages floor=189 run=(summed 5 perception_canary "$compiler") ;;
        mutantkit) setup= floor=175 run=(summed 12 mutantkit_canary "$compiler") ;;
        *) echo "split-canaries: unknown repository $name" >&2; exit 2 ;;
    esac
    dir="$root/target/downstream/$name"
    log="$root/target/downstream/$name.canary.log"
    if bash "$root/scripts/ci/canary-breaker.sh" "$name"; then continue; fi
    if [[ "$name" = osprey-native* ]]; then
        bash "$root/scripts/ci/downstream.sh" osprey-native
        lay_needs "$root/target/downstream/osprey-native/scripts/split-repos"
        dir=$root
    else
        bash "$root/scripts/ci/downstream.sh" --checkout-only "$name"
        [ -z "$setup" ] || (cd "$dir" && make "$setup" COMPILER="$compiler")
    fi
    (cd "$dir" && "${run[@]}") | tee "$log"
    counted "$name" "$floor" "$log"
done
