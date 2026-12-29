#!/usr/bin/env bash
# [IR-LEAN-ARC] [GC-ARC-PERCEUS] Prove the Perceus ARC runtime as it ships: `memory_arc.c` compiled with the command that builds
# `bin/memory_arc.o` in the release archives, inlining on. LLVM's importer turns seven of its functions into MLIR, @osprey/xdsl
# (`ir_lean --allow-declared`) translates them into `EmittedArc`, and `EmittedArcRuntime.lean` proves what each does to a block, to
# memory that is no block and to the lock, for any address, count and layout. `EmittedArcCount.lean` is about the two of them that
# change a count, alone (`EmittedArcStep`).
# `arc_live_inc` and `arc_live_dec` become `EmittedArcCounters`, and `EmittedArcLiveCounters.lean` proves the word each
# leaves in every counter, for every word, and that the counters are exact sums over any order of calls. NOT THE SHIPPED BUILD:
# the archives hold no code of their own for these two, so they are compiled with inlining off.
# Every theorem is replayed in Osprey's proof kernel under each backend (gc, arc, wasm32). The C code is then broken in one place at
# a time: each time the compiled code must answer something else than the named theorems claim, and Lean must refuse the proofs.
#   arc-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/arc-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
# functions <ir> <function...>: those functions alone, without the type hints that `ir_lean` has no use for.
functions() {
  local ir=$1
  shift
  "$mlir_bin/llvm-extract" -S "${@/#/--func=}" "$ir" | sed -E 's/, !tbaa ![0-9]+//'
}
shipped=(osp_retain osp_retain_body osp_mem_sole_owner tracked_drop osp_mem_set_layout arc_let_go arc_hold)
runtime_ir "$cc" "$out/shipped.ll" bin/memory_arc.o
functions "$out/shipped.ll" "${shipped[@]}" > "$out/emitted.ll"
functions "$out/shipped.ll" arc_let_go arc_hold > "$out/step.ll"
# [IR-LEAN-ARC-COUNTERS] The counters of live objects, a module of their own, compiled alone.
runtime_ir "$cc" "$out/runtime.ll" bin/memory_arc.o "$RUNTIME_IR_INLINING_OFF"
functions "$out/runtime.ll" arc_live_inc arc_live_dec > "$out/counters.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Counts LlvmSubset.Placed lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

# translate <ir> <folder> [module]: the compiled functions as the Lean module of that name.
translate() {
  local ir=$1 dir=$2 module=${3:-EmittedArc}
  mkdir -p "$dir"
  import_ir "$ir" "$dir/$module.mlir"
  "$out/ir_lean" "$dir/$module.mlir" "$module" --allow-declared > "$dir/$module.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
}

# prove_module <folder> [proof]: the theorems of that file, about the module in the folder.
prove_module() {
  local proof=${2:-EmittedArcRuntime}
  LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$proof.olean" "$proof.lean"
}

# prove_shipped <folder>: the theorems about whole functions, and the two files under them.
prove_shipped() {
  prove_module "$1" EmittedArcHeap && prove_module "$1" EmittedArcSteps && prove_module "$1" EmittedArcRuntime
}

# answers <folder>: whether the compiled code in the folder does on ordinary inputs what each theorem claims, a line for each.
answers() { LEAN_PATH="$1:$lean_path" lean --run "$root/scripts/proof/arc-breaks/Breaks.lean"; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 7 of 7' "$out/emitted/EmittedArc.lean"
prove_shipped "$out/emitted"
answers "$out/emitted" > "$out/emitted/answers"
if grep -v ' true$' "$out/emitted/answers" >&2; then
  echo "the runtime as it ships contradicts these theorems" >&2
  exit 1
fi
translate "$out/step.ll" "$out/emitted" EmittedArcStep
grep -m1 'Translated 2 of 2' "$out/emitted/EmittedArcStep.lean"
prove_module "$out/emitted" EmittedArcCount
translate "$out/counters.ll" "$out/emitted" EmittedArcCounters
grep -m1 'Translated 2 of 2' "$out/emitted/EmittedArcCounters.lean"
prove_module "$out/emitted" EmittedArcLiveCounters

export_and_replay() {
  local mod=$1 name=$2 axioms=$3
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" "$mod" -- "$mod.$name" > "$out/emitted/$mod.$name.ndjson"
  replay "$mod.$name.ndjson" "$mod.$name" "$axioms" "$out/emitted"
}

# Osprey's kernel replays each theorem; the axioms are pinned.
claims=()
while read -r name _; do claims+=("EmittedArcRuntime.$name=propext, Quot.sound"); done < "$out/emitted/answers"
export_and_replay_batch "$out/emitted" EmittedArcRuntime EmittedArcRuntime "${claims[@]}"
spawn export_and_replay EmittedArcCount owners_are_counted "propext"
# The counters, for every word and every order of calls.
for name in inc_untracked dec_untracked; do
  spawn export_and_replay EmittedArcLiveCounters "$name" "none"
done
for name in inc_exact dec_exact; do
  spawn export_and_replay EmittedArcLiveCounters "$name" "propext"
done
for name in every_trace all_freed_is_where_it_started; do
  spawn export_and_replay EmittedArcLiveCounters "$name" "propext, Quot.sound"
done
await_all

# broken <fault> <file> <function> <edit> <theorem...>: the runtime's C with one function edited, compiled as it ships. The compiled code must contradict each
# of these theorems on an ordinary input, and Lean must refuse the proofs. `arc_count.h` is what `arc_count.lean` generates.
broken() {
  local fault=$1 file=$2 edit="/$3\\(/,/^}/ { $4; }" dir="$out/mutations/$1" tree
  shift 4
  tree="$dir/tree/src/toolchain/compiler/runtime"
  mkdir -p "$tree"
  cp "$runtime"/*.[ch] "$tree/"
  sed -E "$edit" "$runtime/$file" > "$tree/$file"
  if cmp -s "$runtime/$file" "$tree/$file"; then
    echo "the $fault break changed nothing" >&2
    return 1
  fi
  RUNTIME_IR_TREE="$dir/tree" runtime_ir "$cc" "$dir/runtime.ll" bin/memory_arc.o
  functions "$dir/runtime.ll" "${shipped[@]}" > "$dir/emitted.ll"
  translate "$dir/emitted.ll" "$dir"
  if prove_shipped "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  answers "$dir" > "$dir/answers"
  local theorem
  for theorem in "$@"; do
    grep -qx "$theorem false" "$dir/answers" || { echo "$fault leaves $theorem true" >&2; return 1; }
    echo "REJECT $fault at $theorem"
  done
}
while IFS='|' read -r fault file function edit theorems; do
  spawn broken "${fault% }" "${file//[ ]/}" "${function//[ ]/}" "$edit" $theorems
done < <(grep '^[a-z]' "$root/scripts/proof/arc-breaks/breaks.txt")
await_all

# LLVM IR mutants of the other two modules: each must lose its theorem in Lean's kernel. `subject` names the compiled functions,
# their Lean module and the file of theorems about them.
reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1" ir="$out/${subject[0]}.ll"
  shift 2
  sed -E "$edit" "$ir" > "$dir.ll"
  if cmp -s "$ir" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir" "${subject[1]}"
  if prove_module "$dir" "${subject[2]}" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at "${subject[2]}.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# The shipped count functions: the same early free, and a count that pins one owner late.
subject=(step EmittedArcStep EmittedArcCount)
reject shipped-frees-early '/define .*@arc_let_go\(/,/^}/ s/icmp eq i32 (%[0-9]+), 1$/icmp eq i32 \1, 2/' let_go_last
reject shipped-no-pin 's/select i1 (%[0-9]+), i32 -1, i32 (%[0-9]+)/select i1 \1, i32 \2, i32 -1/' hold_largest

subject=(counters EmittedArcCounters EmittedArcLiveCounters)
# 10. Bytes rounded down when a block is freed (the counter of live bytes never returns to zero).
reject freed-bytes-rounded 's/= sub i64 (%[0-9]+), %0/= sub i64 \1, 8/' dec_exact
# 11. A freed block counted in (the counter of live objects only rises).
reject freed-counted-in 's/= add i64 (%[0-9]+), -1/= add i64 \1, 1/' dec_exact
# 12. A peak that never rises.
reject peak-stuck 's/store i64 %7, ptr @g_peak_bytes/store i64 %8, ptr @g_peak_bytes/' inc_exact
# 13. An allocation counted twice.
reject counted-twice 's/= add i64 (%[0-9]+), 1$/= add i64 \1, 2/' inc_exact
# 14. Counting while it is switched off.
reject counted-when-off 's/br i1 %2, label %3, label %8/br i1 %2, label %8, label %3/' dec_untracked dec_exact
