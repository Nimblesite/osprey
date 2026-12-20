#!/usr/bin/env bash
# One split repository app's smoke journeys [REPO-SPLIT-CANARY]: each named test of SUITE runs alone, from
# DIR, under MEMORY (`default` passes no flag), and must run exactly one passing test, so a renamed or
# missing journey fails rather than passing empty. Each app's full suite runs in its own repository's CI.
# Usage: scripts/ci/app-smoke.sh OSPREY DIR SUITE MEMORY JOURNEY...
set -euo pipefail
osprey="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
dir=$2 suite=$3 memory=$4
shift 4
if [ -n "${APP_SMOKE_INDEX:-}" ]; then
    case "$APP_SMOKE_INDEX" in
        *[!0-9]*) echo "FAIL: invalid APP_SMOKE_INDEX='$APP_SMOKE_INDEX'" >&2; exit 2 ;;
    esac
    if [ "$APP_SMOKE_INDEX" -lt 1 ] || [ "$APP_SMOKE_INDEX" -gt "$#" ]; then
        echo "FAIL: APP_SMOKE_INDEX=$APP_SMOKE_INDEX out of range 1..$#" >&2; exit 2
    fi
    set -- "${!APP_SMOKE_INDEX}"
fi
flags=()
[ "$memory" = default ] || flags=(--memory="$memory")
cd "$dir"
for journey in "$@"; do
    report=$("$osprey" test "$suite" ${flags[@]+"${flags[@]}"} --filter "$journey") || { printf '%s\n' "$report"; exit 1; }
    printf '%s\n' "$report"
    grep -q '^# tests=1 passed=1 failed=0' <<<"$report" || { echo "FAIL: $suite ran no '$journey'" >&2; exit 1; }
done
