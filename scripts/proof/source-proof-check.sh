#!/usr/bin/env bash
# [PROOF-COVERAGE-BROKEN] The score tool's own check of every proof about a Lean source that shipped code is generated from. For
# each `proof` line of the manifest that is held against such a source it has Lean check the proofs beside that source, asks the auditor what each theorem
# is about, breaks every definition one break at a time and writes down which theorems are then false. `proof-coverage breaks`
# makes the breaks from the source as it is; there is no list of them to forget one in. A break that Lean does not compile
# stops the run: it would show nothing.
#   source-proof-check.sh [PROOFS...]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"

# try_break FOLDER SOURCE_MODULE NAMESPACE PROOFS DEFINITION/BREAK: what the theorems say of that broken copy.
try_break() {
  local dir=$1/breaks/$5 name=$2
  (cd "$dir" && lean -o "$name.olean" "$name.lean") > "$dir/log" 2>&1 \
    || { cat "$dir/log" >&2; echo "source-proof-check: $5 does not compile, so it breaks nothing" >&2; return 1; }
  # shellcheck disable=SC2046 # one word for each theorem
  LEAN_PATH="$dir:$1:$work:$lean_path" lean --run "$guard/Breaks.lean" "$4" "$3.${5%%/*}" $(asked "$4") \
    | awk -v at="${5%%/*}"$'\t'"${5#*/}" '{print at "\t" $0}' > "$dir/answers"
}

check() {
  local proofs=$1 source out name namespace found
  source=$(awk -F' [|] ' -v proof="/$proofs.lean" '$2 == "proof" && $3 ~ /\.lean$/ && substr($1, length($1) - length(proof) + 1) == proof {print $3}' "$guard/manifest.txt")
  [ -n "$source" ] || { echo "source-proof-check: the manifest holds $proofs against no Lean source" >&2; return 1; }
  out="$work/$proofs" name=$(basename "$source" .lean) found="$root/target/proof/breaks/$proofs.txt"
  namespace=$(sed -n 's/^namespace //p' "$root/$source")
  rm -rf "$out"
  mkdir -p "$out/breaks"
  : > "$found"
  if ! (cd "$(dirname "$root/$source")" && lean -o "$out/$name.olean" "$name.lean") > "$out/source.log" 2>&1; then
    unproven "$proofs" "Lean does not accept the source: $(why "$out/source.log")"
  else
    question "$proofs" "$out" "$name"
  fi
  if [ -n "$(asked "$proofs")" ]; then
    "$root/target/release/proof-coverage" --repo "$root" breaks "$source" "$out/breaks"
    (cd "$out/breaks" && find . -name "$name.lean" | sed "s|^\./||; s|/$name.lean$||" | LC_ALL=C sort) > "$out/list"
    [ -s "$out/list" ] || { echo "source-proof-check: $source has nothing to break" >&2; return 1; }
    xargs -P "${PROOF_JOBS:-$(getconf _NPROCESSORS_ONLN)}" -I{} bash "$0" --one "$out" "$name" "$namespace" "$proofs" {} < "$out/list"
    while IFS= read -r at; do cat "$out/breaks/$at/answers"; done < "$out/list" > "$found"
  fi
  bash "$root/scripts/proof/run-id.sh" --sign "source-$proofs" "$found" "$answers/$proofs.answer"
}

if [ "${1:-}" = --one ]; then shift; try_break "$@"; exit; fi
[ $# -gt 0 ] || { mapfile -t all < <(sed -nE 's/^[^#]*\/([A-Za-z]+)\.lean \| proof \| [^|]*\.lean .*/\1/p' "$guard/manifest.txt"); set -- "${all[@]}"; }
mkdir -p "$work" "$answers" "$root/target/proof/breaks"
(cd "$guard" && lean -o "$work/Breaks.olean" Breaks.lean)
for proofs in "$@"; do check "$proofs"; done
