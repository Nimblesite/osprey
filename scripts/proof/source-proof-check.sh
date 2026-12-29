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

# How many broken copies one Lean asks about: it keeps some memory of each.
batch=20

# compile_break FOLDER SOURCE_MODULE NAMESPACE PROOFS DEFINITION/BREAK: has Lean compile that broken copy.
compile_break() {
  local dir=$1/breaks/$5 name=$2
  (cd "$dir" && LEAN_PATH="$1:$lean_path" lean -o "$name.olean" "$name.lean") > "$dir/log" 2>&1 \
    || { cat "$dir/log" >&2; echo "source-proof-check: $5 does not compile, so it breaks nothing" >&2; return 1; }
}

# ask_breaks LIST: what the theorems say of the broken copies in LIST, which are all of one proof file.
ask_breaks() {
  local out name namespace proofs at broken
  while read -r out name namespace proofs at; do
    # Only a theorem that speaks of a definition that the copy changes can notice it.
    IFS= read -r broken < "$out/breaks/$at/changed"
    printf '%s\t%s\t%s\n' "$out/breaks/$at" "$at" "$namespace.${broken//;/;$namespace.}"
  done < "$1" > "$1.lines"
  read -r out _ _ proofs _ < "$1"
  cut -f1 "$1.lines" | sed 's|$|/answers|' | tr '\n' '\0' | xargs -0 rm -f
  while [ -s "$1.lines" ]; do
    # shellcheck disable=SC2046 # one word for each theorem
    LEAN_PATH="$out:$work:$lean_path" lean --run "$guard/Breaks.lean" --many "$proofs" $(asked "$proofs") < "$1.lines"
    IFS=$'\t' read -r at _ < "$1.lines"
    [ -f "$at/answers" ] || { echo "source-proof-check: no answer about $at" >&2; return 1; }
    while IFS=$'\t' read -r at broken; do [ -f "$at/answers" ] || printf '%s\t%s\n' "$at" "$broken"; done < "$1.lines" > "$1.left"
    mv "$1.left" "$1.lines"
  done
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
  mkdir -p "$out/breaks" "$out/mixes"
  : > "$out/list"
  if only_explains "$proofs"; then return; fi
  if ! prove "$name" "$out" > "$out/source.log" 2>&1; then
    unproven "$proofs" "$(refusal "$out/source.log" "Lean does not accept the source")"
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

# mix PROOFS THEOREM: which mixes of useless answers the theorem accepts [PROOF-GUARD-MIXES].
mix() {
  local out="$work/$1"
  LEAN_PATH="$out:$work:$lean_path" lean --run "$guard/Breaks.lean" --mixes "$1" \
    "$(sed -n 's/^shipped\t//p' "$answers/$1.answer" | tr '\t' '\n' | LC_ALL=C sort -u | paste -sd';' -)" "$2" > "$out/mixes/$2" 2> "$out/mixes/$2.log" \
    && [ -s "$out/mixes/$2" ] || { cat "$out/mixes/$2.log" >&2; echo "source-proof-check: nobody knows which useless code $2 accepts" >&2; return 1; }
}

# finish PROOFS: puts the answers about its breaks in one file and signs it.
finish() {
  local proofs=$1 out="$work/$1" found="$root/target/proof/breaks/$1.txt" at
  while read -r _ _ _ _ at; do cat "$out/breaks/$at/answers"; done < "$out/list" > "$found"
  find "$out/mixes" -type f ! -name '*.log' -exec cat {} + | LC_ALL=C sort >> "$found"
  bash "$root/scripts/proof/run-id.sh" --sign "source-$proofs" "$found" "$answers/$proofs.answer"
}

case "${1:-}" in
  --compile) shift; compile_break "$@"; exit ;;
  --ask) ask_breaks "$2"; exit ;;
  --prepare) prepare "$2"; exit ;;
  --mix) mix "$2" "$3"; exit ;;
esac
[ $# -gt 0 ] || { mapfile -t all < <(sed -nE 's/^[^#]*\/([A-Za-z]+)\.lean \| proof \| [^|]*\.lean .*/\1/p' "$guard/manifest.txt"); set -- "${all[@]}"; }
mkdir -p "$work" "$answers" "$root/target/proof/breaks"
compile_guard "$work"
jobs=$(fitting 3)
printf '%s\n' "$@" | xargs -P "$jobs" -I{} bash "$0" --prepare {}
for proofs in "$@"; do cat "$work/$proofs/list"; done > "$work/breaks.txt"
xargs -r -P "$(getconf _NPROCESSORS_ONLN)" -L1 bash "$0" --compile < "$work/breaks.txt"
rm -rf "$work/batches"
mkdir -p "$work/batches"
for proofs in "$@"; do split -l "$batch" -a 3 "$work/$proofs/list" "$work/batches/$proofs."; done
# Some versions of `split` make an empty file of an empty list: a proof file with nothing to ask has one.
find "$work/batches" -type f -size +0 | LC_ALL=C sort | xargs -r -P "$jobs" -L1 bash "$0" --ask
for proofs in "$@"; do for theorem in $(asked "$proofs"); do echo "$proofs $theorem"; done; done | xargs -r -P "$jobs" -L1 bash "$0" --mix
for proofs in "$@"; do finish "$proofs"; done
