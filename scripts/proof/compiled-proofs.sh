#!/usr/bin/env bash
# [PROOF-GUARD-MUTANTKIT] The compiled code that the proofs of compiled-proofs.txt are about: for each of its lines it compiles the
# shipped code and translates the IR to Lean, into target/proof/compiled/GATE. mutantkit.sh judges the proofs beside that.
#   compiled-proofs.sh --shipped OSPREY IR_LEAN GATE...
#   compiled-proofs.sh --translate IR_LEAN GATE IR FOLDER   the gate's functions in this IR, for signed-breaks-compiled.sh
# Code that cannot be translated leaves the reason in emitted/untranslated, and its proofs fail with it.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/judge-tools.sh"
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
  ! grep -m1 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2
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

# shipped GATE: the shipped code of a gate, compiled and translated, in the gate's folder.
shipped() {
  local out="$work/$1" module
  module=$(field "$1" 2)
  rm -rf "${work:?}/$1"
  mkdir -p "$out/emitted"
  compiled "$(field "$1" 3)" "$out" || exit 1
  if ! subject "$1" "$out/shipped.ll" "$out/emitted" > "$out/translated.log" 2>&1; then
    why "$out/translated.log" > "$out/emitted/untranslated"
    return
  fi
}

case "${1:-}" in
  --one) osprey=$2 ir_lean=$3; shipped "$4" ;;
  --shipped)
    osprey=$2 ir_lean=$3
    shift 3
    printf '%s\n' "$@" | xargs -P "$(fitting 3)" -I{} bash "$0" --one "$osprey" "$ir_lean" {} ;;
  --translate) ir_lean=$2; subject "$3" "$4" "$5" ;;
  *) sed -n '2,8s/^# *//p' "$0" >&2; exit 2 ;;
esac
