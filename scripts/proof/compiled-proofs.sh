#!/usr/bin/env bash
# [PROOF-COVERAGE-OWN-CHECK] The score tool's own check of every proof about compiled code. It takes no answer from the gates:
# for each line of compiled-proofs.txt it compiles the shipped code, translates the IR, has Lean check the proofs beside that
# translation, asks the guard's auditor what each theorem is about, then breaks the IR and asks which theorems are false.
#   compiled-proofs.sh OSPREY IR_LEAN [GATE...]      steps 1 to 4
#   compiled-proofs.sh --break IR_LEAN [GATE...]   step 5, once every gate has its answers and the release IR is there
#   compiled-proofs.sh --translate IR_LEAN GATE IR FOLDER   the gate's functions in this IR, for signed-breaks-compiled.sh
# A proof that this run cannot check is unproven, with the reason in its answer file. A tool that does not run stops it all.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"
source "$root/scripts/proof/release-ir.sh"
source "$root/scripts/proof/ir-import.sh"
table="$root/scripts/proof/compiled-proofs.txt"
mlir_bin=${MLIR_BIN:?the LLVM tools}

# field GATE NUMBER: one field of a gate's line.
field() { awk -F' [|] ' -v gate="$1" -v number="$2" '$1 == gate {print $number; found = 1} END {exit !found}' "$table"; }

# compiled GATE: the shipped IR, whole, in shipped.ll.
compiled() {
  local subject=$1 out=$2 words
  read -ra words <<< "$subject"
  if [[ ${words[0]} == bin/* ]]; then
    subject_ir "$out/shipped.ll" "$subject"
  else
    emit "$osprey" "$out/shipped.ll" "${words[@]}"
  fi
}

# translate IR FOLDER MODULE FUNCTION...: the Lean of these functions of an IR module.
translate() {
  local ir=$1 dir=$2 module=$3
  shift 3
  mkdir -p "$dir"
  import_ir "$ir" "$dir/ir.mlir" || return 1
  "$ir_lean" "$dir/ir.mlir" "$module" "$@" > "$dir/$module.lean" || return 1
  ! grep -m1 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2 || return 1
  LEAN_PATH="$lean_path" lean --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
}

# subject GATE IR FOLDER: the functions of the gate that the IR defines, translated. The others are not in what ships.
subject() {
  local gate=$1 ir=$2 dir=$3 module functions name held=()
  module=$(field "$gate" 2)
  read -ra functions <<< "$(field "$gate" 4)"
  if [[ $(field "$gate" 3) != bin/* ]]; then translate "$ir" "$dir" "$module" "${functions[@]}"; return; fi
  mkdir -p "$dir"
  for name in "${functions[@]}"; do
    if grep -qE "^define .*@$name\(" "$ir"; then held+=("--func=$name"); else echo "$name"; fi
  done > "$dir/absent"
  [ ${#held[@]} -gt 0 ] || { echo "none of its functions is in the release build: each is inlined away" >&2; return 1; }
  # What may alias, and how long a slot of the stack is used, are hints: neither changes an answer [IR-LEAN-POISON].
  "$mlir_bin/llvm-extract" -S "${held[@]}" "$ir" \
    | sed -E '/call void @llvm\.lifetime\.(start|end)\./d; s/, !tbaa(\.struct)? ![0-9]+//' > "$dir/subject.ll"
  translate "$dir/subject.ll" "$dir" "$module" --allow-declared
}

gates() { grep -v '^#' "$table" | sed 's/ |.*//'; }

one_gate() {
  local gate=$1 out="$work/$1" module proof absent=""
  mkdir -p "$out"
  module=$(field "$gate" 2)
  compiled "$(field "$gate" 3)" "$out"
  if ! subject "$gate" "$out/shipped.ll" "$out/emitted" > "$out/translated.log" 2>&1; then
    for proof in $(field "$gate" 5); do unproven "$proof" "the shipped code cannot be translated: $(why "$out/translated.log")"; done
    return
  fi
  [ ! -s "$out/emitted/absent" ] || absent="; not in the release build: $(paste -sd' ' "$out/emitted/absent")"
  for proof in $(field "$gate" 5); do question "$proof" "$out/emitted" "$module" "$absent"; done
}

# broken GATE BREAK: which theorems are false of one broken copy, on lines `function<TAB>break<TAB>answer<TAB>theorem<TAB>statement`.
broken() {
  local gate=$1 dir=$2 module proof sound function name how
  module=$(field "$gate" 2)
  IFS=$'\t' read -r function name how < "$dir/what"
  subject "$gate" "$dir/shipped.ll" "$dir/emitted" > "$dir/log" 2>&1 || { echo "compiled-proofs: $gate $function $how does not translate: $(why "$dir/log")" >&2; : > "$dir/answers"; return; }
  for proof in $(field "$gate" 5); do
    sound=$(asked "$proof")
    [ -n "$sound" ] || continue
    # shellcheck disable=SC2086 # one word for each theorem
    LEAN_PATH="$dir/emitted:$work/$gate/emitted:$work:$lean_path" lean --run "$guard/Breaks.lean" "$proof" "$module.${name//;/;$module.}" $sound \
      | awk -v at="$function"$'\t'"$how" '{print at "\t" $0}'
  done > "$dir/answers"
}

# mixes GATE PROOF: which mixes of useless functions its theorems accept [PROOF-GUARD-MIXES].
mixes() {
  local gate=$1 proof=$2 sound
  mkdir -p "$work/$gate/mixes"
  sound=$(asked "$proof")
  [ -n "$sound" ] || return 0
  # shellcheck disable=SC2086 # one word for each theorem
  LEAN_PATH="$work/$gate/emitted:$work:$lean_path" lean --run "$guard/Breaks.lean" --mixes "$proof" "$(field "$gate" 2)" $sound > "$work/$gate/mixes/$proof"
}

# each_break GATE...: `gate<TAB>folder<TAB>function<TAB>break` of every broken copy.
each_break() {
  local gate what function name how
  for gate in "$@"; do
    for what in "$work/$gate/breaks"/*/what; do
      [ -f "$what" ] || continue
      IFS=$'\t' read -r function name how < "$what"
      printf '%s\t%s\t%s\t%s\n' "$gate" "$(dirname "$what")" "$function" "$how"
    done
  done
}
# The ordinary input of each function, or its first break when it takes no number.
first() { awk -F'\t' -v ordinary="$ordinary" '{ key = $1 FS $3 } !(key in at) || $4 == ordinary { at[key] = $1 FS $2 } END { for (key in at) print at[key] }' | sort; }
# The other breaks of each function whose first one made a theorem false.
rest() {
  local gate dir function how
  while IFS=$'\t' read -r gate dir function how; do
    [ ! -f "$dir/answers" ] || continue
    if awk -F'\t' -v f="$function" '$1 == f && $3 == "false" { found = 1 } END { exit !found }' "$work/$gate/breaks"/*/answers 2>/dev/null; then printf '%s\t%s\n' "$gate" "$dir"; fi
  done
}

ordinary=at-23456
# Lean takes up to 6 GB for one proof about compiled code.
jobs=$(fitting 6)
self="$root/scripts/proof/compiled-proofs.sh"
case "${1:-}" in
  --one) osprey=$2 ir_lean=$3; one_gate "$4" ;;
  --translate) ir_lean=$2; subject "$3" "$4" "$5" ;;
  --one-break) ir_lean=$2; broken "$3" "$4" ;;
  --mixes) mixes "$2" "$3" ;;
  --break)
    ir_lean=$2
    shift 2
    [ $# -gt 0 ] || { mapfile -t all < <(gates); set -- "${all[@]}"; }
    (cd "$guard" && lean -o "$work/Sampling.olean" Sampling.lean)
    mkdir -p "$root/target/proof/breaks"
    for gate in "$@"; do "$root/target/release/proof-coverage" --repo "$root" break-ir "$gate" "$work/$gate/breaks"; done
    # First one ordinary input of each function. Nothing else can prove a function for every input when no theorem notices that,
    # so only the functions that pass are broken in the other ways too.
    each_break "$@" | first | xargs -r -P "$jobs" -L1 bash "$self" --one-break "$ir_lean"
    each_break "$@" | rest | xargs -r -P "$jobs" -L1 bash "$self" --one-break "$ir_lean"
    for gate in "$@"; do for proof in $(field "$gate" 5); do echo "$gate $proof"; done; done | xargs -r -P "$jobs" -L1 bash "$self" --mixes
    for gate in "$@"; do
      { [ ! -d "$work/$gate/breaks" ] || find "$work/$gate/breaks" -name answers -exec cat {} +; find "$work/$gate/mixes" -type f -exec cat {} +; } | LC_ALL=C sort > "$root/target/proof/breaks/$gate.txt"
      bash "$root/scripts/proof/run-id.sh" --sign "breaks-$gate" "$root/target/proof/breaks/$gate.txt"
    done ;;
  *)
    osprey=$1 ir_lean=$2
    shift 2
    [ $# -gt 0 ] || { mapfile -t all < <(gates); set -- "${all[@]}"; }
    mkdir -p "$work" "$answers"
    printf '%s\n' "$@" | xargs -P "$jobs" -I{} bash "$self" --one "$osprey" "$ir_lean" {}
    for gate in "$@"; do
      files=("$work/$gate/shipped.ll")
      for proof in $(field "$gate" 5); do files+=("$answers/$proof.answer"); done
      [ ! -f "$work/$gate/emitted/$(field "$gate" 2).lean" ] || files+=("$work/$gate/emitted/$(field "$gate" 2).lean")
      bash "$root/scripts/proof/run-id.sh" --sign "compiled-$gate" "${files[@]}"
    done ;;
esac
