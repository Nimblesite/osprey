#!/usr/bin/env bash
# [PROOF-COVERAGE-ONE-RUN] The name of the run that a score is measured in. One run gives one score, from zero.
#   run-id.sh --start  delete every piece of evidence and name a new run: the exact code, and a number of its own.
#   run-id.sh          print the name of the run under way, or `none`: what a gate finds out then counts in no score.
#   run-id.sh --check  fail unless the code is still what it was when the run started.
# The jobs of one CI run share its number, so their evidence is one run's. Another run's never is.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
run="$root/target/proof/run"
# The tree of the files as they are now, committed or not, without touching the index.
code() {
  local index
  index=$(mktemp)
  cp "$(git -C "$root" rev-parse --path-format=absolute --git-path index)" "$index"
  GIT_INDEX_FILE=$index git -C "$root" add -A
  GIT_INDEX_FILE=$index git -C "$root" write-tree
  rm -f "$index"
}
case "${1:-}" in
  --start)
    rm -rf "$root/target/proof"
    mkdir -p "$root/target/proof"
    echo "$(code) ${GITHUB_RUN_ID:-$(date +%s)-$$}" > "$run" ;;
  --check)
    [ "$(cut -d' ' -f1 "$run")" = "$(code)" ] || { echo "run-id: the code changed during the run, so it gives no score" >&2; exit 1; } ;;
  '') if [ -s "$run" ]; then cat "$run"; else echo none; fi ;;
  *) echo "usage: run-id.sh [--start | --check]" >&2; exit 2 ;;
esac
