#!/usr/bin/env bash
# [PROOF-COVERAGE-BROKEN] The score tool's own check of every proof about a Lean source that shipped code is generated from. For
# each `proof` line of the manifest that is held against such a source it has Lean check the proofs beside that source, asks the auditor what each theorem
# is about, breaks every definition one break at a time and writes down which theorems are then false. `proof-coverage breaks`
# makes the breaks from the source as it is; there is no list of them to forget one in. A break that Lean does not compile
# stops the run: it would show nothing.
#   source-proof-check.sh [PROOFS...]
#   source-proof-check.sh --only-ask PROOFS...   without the breaks, for check-signatures.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"

# try_break FOLDER SOURCE_MODULE NAMESPACE PROOFS DEFINITION/BREAK: what the theorems say of that broken copy.
try_break() {
  local dir=$1/breaks/$5 name=$2 broken=${5%%/*}
  # A break of several definitions at once is a question about every theorem that speaks of one of them.
  [ "$broken" != together ] || broken=$(find "$1/breaks" -mindepth 1 -maxdepth 1 -type d ! -name together -exec basename {} \; | LC_ALL=C sort | paste -sd';' -)
  (cd "$dir" && LEAN_PATH="$1:$lean_path" lean -o "$name.olean" "$name.lean") > "$dir/log" 2>&1 \
    || { cat "$dir/log" >&2; echo "source-proof-check: $5 does not compile, so it breaks nothing" >&2; return 1; }
  # shellcheck disable=SC2046 # one word for each theorem
  LEAN_PATH="$dir:$1:$work:$lean_path" lean --run "$guard/Breaks.lean" "$4" "$3.${broken//;/;$3.}" $(asked "$4") \
    | awk -v at="${5%%/*}"$'\t'"${5#*/}" '{print at "\t" $0}' > "$dir/answers"
}

# inputs_of PROOFS FOLDER: adds to the answer for which numbers no wrong answer of the code makes a theorem false [PROOF-GUARD-HOLES].
inputs_of() {
  [ -n "$(asked "$1")" ] || return 0
  LEAN_PATH="$2:$work:$lean_path" lean --run "$guard/Holes.lean" "$1" "$answers/$1.answer" "$guard/signatures.txt" > "$2/inputs" 2> "$2/inputs.log" \
    || { cat "$2/inputs.log" >&2; echo "source-proof-check: nobody knows which inputs $1 leaves out" >&2; return 1; }
  cat "$2/inputs" >> "$answers/$1.answer"
}

# prepare PROOFS: has Lean check the source and the proofs, asks the auditor, and lists the breaks to try, one on each line.
prepare() {
  local proofs=$1 source out name namespace
  source=$(awk -F' [|] ' -v proof="/$proofs.lean" '$2 == "proof" && $3 ~ /\.lean$/ && substr($1, length($1) - length(proof) + 1) == proof {print $3}' "$guard/manifest.txt")
  [ -n "$source" ] || { echo "source-proof-check: the manifest holds $proofs against no Lean source" >&2; return 1; }
  out="$work/$proofs" name=$(basename "$source" .lean)
  namespace=$(sed -n 's/^namespace //p' "$root/$source")
  rm -rf "$out"
  mkdir -p "$out/breaks"
  : > "$out/list"
  if ! prove "$name" "$out" > "$out/source.log" 2>&1; then
    unproven "$proofs" "Lean does not accept the source: $(why "$out/source.log")"
  else
    PROOF_GUARD_CLAIMS=1 question "$proofs" "$out" "$name"
    inputs_of "$proofs" "$out"
  fi
  [ -n "$(asked "$proofs")" ] || return 0
  "$root/target/release/proof-coverage" --repo "$root" breaks "$source" "$out/breaks" 2> "$out/refused" \
    || { echo "source-proof-check: $source: $(why "$out/refused")" >&2; return 1; }
  (cd "$out/breaks" && find . -name "$name.lean" | sed "s|^\./||; s|/$name.lean$||" | LC_ALL=C sort \
    | sed "s|^|$out $name $namespace $proofs |") > "$out/list"
  [ -s "$out/list" ] || { echo "source-proof-check: $source has nothing to break" >&2; return 1; }
}

# finish PROOFS: puts the answers about its breaks in one file and signs it.
finish() {
  local proofs=$1 out="$work/$1" found="$root/target/proof/breaks/$1.txt" at
  while read -r _ _ _ _ at; do cat "$out/breaks/$at/answers"; done < "$out/list" > "$found"
  bash "$root/scripts/proof/run-id.sh" --sign "source-$proofs" "$found" "$answers/$proofs.answer"
}

case "${1:-}" in
  --one) shift; try_break "$@"; exit ;;
  --prepare) prepare "$2"; exit ;;
  --only-ask) only_ask=1; shift ;;
esac
[ $# -gt 0 ] || { mapfile -t all < <(sed -nE 's/^[^#]*\/([A-Za-z]+)\.lean \| proof \| [^|]*\.lean .*/\1/p' "$guard/manifest.txt"); set -- "${all[@]}"; }
mkdir -p "$work" "$answers" "$root/target/proof/breaks"
(cd "$guard" && lean -o "$work/Sampling.olean" Sampling.lean)
jobs=$(fitting 3)
printf '%s\n' "$@" | xargs -P "$jobs" -I{} bash "$0" --prepare {}
if [ -n "${only_ask:-}" ]; then
  for proofs in "$@"; do bash "$root/scripts/proof/run-id.sh" --sign "source-$proofs" "$answers/$proofs.answer"; done
  exit
fi
for proofs in "$@"; do cat "$work/$proofs/list"; done > "$work/breaks.txt"
xargs -r -P "$jobs" -L1 bash "$0" --one < "$work/breaks.txt"
for proofs in "$@"; do finish "$proofs"; done
