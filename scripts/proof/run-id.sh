#!/usr/bin/env bash
# [PROOF-COVERAGE-ONE-RUN] One run gives one score, from zero.
#   run-id.sh --start             delete every piece of evidence and name a new run: the exact code, and a number of its own.
#   run-id.sh --sign NAME FILE... write down that this run found out each FILE as it is now. The score tool reads no other
#                                 file. Without a run under way it does nothing: a gate that runs alone is in no score.
#   run-id.sh --check             fail unless the code is still what it was when the run started.
# The jobs of one CI run share its number, so what they find out is one run's. Another run's never is.
set -euo pipefail
root=${PROOF_RUN_ROOT:-$(cd "$(dirname "$0")/../.." && pwd)}
run="$root/target/proof/run"
# The tree of the files as they are now, committed or not. The index stays as it is.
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
  --sign)
    [ -s "$run" ] || exit 0
    name=$2
    shift 2
    [ $# -gt 0 ] || { echo "run-id: $name found out nothing" >&2; exit 1; }
    mkdir -p "$root/target/proof/signed"
    for file in "$@"; do
      file=$(cd "$(dirname "$file")" && pwd -P)/$(basename "$file")
      printf '%s\t%s\t%s\n' "$(cat "$run")" "$(git hash-object --no-filters "$file")" "${file#"$(cd "$root" && pwd -P)"/}"
    done > "$root/target/proof/signed/$name.txt" ;;
  --check)
    [ -s "$run" ] && [ "$(cut -d' ' -f1 "$run")" = "$(code)" ] || { echo "run-id: the code changed during the run, so the run gives no score" >&2; exit 1; } ;;
  *) echo "usage: run-id.sh --start | --sign NAME FILE... | --check" >&2; exit 2 ;;
esac
