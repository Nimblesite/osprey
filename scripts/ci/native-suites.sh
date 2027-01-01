#!/usr/bin/env bash
# Osprey Native's host-free suites against this compiler, under GC and ARC [REPO-SPLIT-CANARY-NATIVE]: each package
# and example app below, from its main laid over this checkout by scripts/ci/downstream.sh. A suite passes only when
# it exits 0, reports at least one test, all passed and none skipped, and under ARC ends with no live object. The last line is "<n> checks, <m> failed".
# Usage: scripts/ci/native-suites.sh OSPREY [WORKERS]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
osprey=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=target/native-suites
rm -rf "$out"
mkdir -p "$out"
suites=(
    packages/{graphics,markup,native,shadcn,signal_flow,uitest,vscode,workbench}/tests
    packages/shadcn/{capi,letters,ui}/tests
    packages/design/tests/{kit,material}
    examples/{agent,casting,microgrid,mobile/inbox,orrery,storage,tally,talon/app,theme_studio}/test
    examples/shadcn_gallery/examples/recording/{data/tests,tests}
    examples/shadcn_gallery/examples/tests
    examples/gpui/{flock,painting}/test
)
suite() {
    local osprey=$1 out=$2 suite=$3 memory=$4 log status=0
    log=$out/${suite//\//_}.$memory.log
    OSPREY_ARC_DEBUG=1 "$osprey" test "src/osprey/$suite" --memory="$memory" >"$log" 2>&1 || status=$?
    # Every program the suite ran reports its live objects, and at least one must.
    if [ "$memory" = arc ] && { ! grep -q '^\[osp-arc\] exit: ' "$log" || grep '^\[osp-arc\] exit: ' "$log" | grep -qv ' exit: 0 live objects,'; }; then
        status=leak
    fi
    # The agent suite prints its own "<n> passed, 0 failed"; every other prints the runner's TAP summary.
    if [ "$status" = 0 ] && grep -qE '^# tests=([1-9][0-9]*) passed=\1 failed=0 skipped=0$|^[1-9][0-9]* passed, 0 failed$' "$log"; then
        echo "PASS native $suite [$memory]"
    else
        printf 'FAIL native %s [%s] (exit %s)\n%s\n' "$suite" "$memory" "$status" "$(tail -n 40 "$log")"
    fi
}
export -f suite
for memory in gc arc; do printf '%s\n' "${suites[@]/%/ $memory}"; done |
    xargs -P "${2:-4}" -L 1 bash -c 'suite "$@"' bash "$osprey" "$out" | tee "$out/summary.txt"
failed=$(grep -c '^FAIL native ' "$out/summary.txt" || true)
echo "$(grep -cE '^(PASS|FAIL) native ' "$out/summary.txt") checks, $failed failed"
[ "$failed" = 0 ]
