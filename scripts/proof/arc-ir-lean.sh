#!/usr/bin/env bash
# [IR-LEAN-ARC] [GC-ARC-PERCEUS] Prove the Perceus ARC runtime compiled with
# inlining off, which is NOT THE SHIPPED BUILD. `memory_arc.c` is compiled with its archive command and inlining off so `osp_retain`,
# `tracked_drop` and `arc_drop_hdr` stay functions of their own; LLVM's importer
# turns them into MLIR, @osprey/xdsl (`ir_lean --allow-declared`) translates
# them into `EmittedArc`, and `EmittedArcRuntime.lean` proves what each does to
# the lock and the count, and that called one after another they reclaim a block
# once, by its last owner, and never touch a parked or immortal one.
# `arc_live_inc` and `arc_live_dec` become `EmittedArcCounters`, and `EmittedArcLiveCounters.lean` proves the word each
# leaves in every counter, for every word, and that the counters are exact sums over any order of calls.
# Every theorem is replayed in Osprey's proof kernel under each backend (gc,
# arc, wasm32), and each broken mutant of the compiled IR must lose its theorem.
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
# Inlining is off, so this is NOT the IR of the archive: there `arc_drop_hdr`, `arc_live_inc` and `arc_live_dec`
# have no IR of their own, and the other functions proved here carry copies of their callees.
runtime_ir "$cc" "$out/runtime.ll" bin/memory_arc.o "$RUNTIME_IR_INLINING_OFF"
"$mlir_bin/llvm-extract" -S --func=osp_retain --func=osp_retain_body --func=osp_mem_sole_owner --func=tracked_drop --func=arc_drop_hdr --func=osp_mem_set_layout --func=arc_let_go --func=arc_hold "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
# [IR-LEAN-ARC-COUNTERS] The counters of live objects, a module of their own: they keep their state in module globals.
"$mlir_bin/llvm-extract" -S --func=arc_live_inc --func=arc_live_dec "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/counters.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Counts lean4export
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

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 8 of 8' "$out/emitted/EmittedArc.lean"
prove_module "$out/emitted"
# [IR-LEAN-ARC] The two functions that change a count, AS SHIPPED: the archive's own command, inlining on. Both are
# `noinline`, so the archive holds this code.
runtime_ir "$cc" "$out/shipped.ll" bin/memory_arc.o
"$mlir_bin/llvm-extract" -S --func=arc_let_go --func=arc_hold "$out/shipped.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/step.ll"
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
for name in retain_null retain_foreign retain_parked retain_immortal retain_immortal_any retain_saturates \
            retain_body_null retain_body_parked retain_body_immortal_any retain_body_saturates \
            sole_owner_one sole_owner_shared sole_owner_parked sole_owner_immortal_any \
            sole_owner_other_layout \
            drop_null drop_foreign drop_parked drop_immortal drop_immortal_any drop_last \
            drop_hdr_null drop_hdr_parked drop_hdr_immortal drop_hdr_immortal_any drop_hdr_last \
            parked_for_good immortal_for_good reclaimed_exactly_once \
            set_layout_null set_layout_foreign set_layout_managed set_layout_string set_layout_near_string; do
  spawn export_and_replay EmittedArcRuntime "$name" "none"
done
# Those about every owned count reason about whether it fits its word.
for name in retain_shared retain_body_shared retain_body_is_retain drop_shared drop_hdr_shared every_trace; do
  spawn export_and_replay EmittedArcRuntime "$name" "propext"
done
for name in let_go_immortal hold_immortal; do
  spawn export_and_replay EmittedArcCount "$name" "none"
done
for name in let_go_shared hold_counted only_the_last_drop_reclaims an_extra_hold_changes_nothing; do
  spawn export_and_replay EmittedArcCount "$name" "propext"
done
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

# LLVM IR mutants: each broken runtime must lose its theorem in Lean's kernel. `subject` names the compiled
# functions, their Lean module and the file of theorems about them.
subject=(emitted EmittedArc EmittedArcRuntime)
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

# 1. Resurrect parked block (`rc >= 0` instead of `rc > 0` — the exact bug we found and fixed!).
reject resurrect-parked 's/icmp sgt i32 (%[0-9]+), 0/icmp sge i32 \1, 0/' retain_parked drop_parked drop_hdr_parked parked_for_good
# 2. Early-free on shared object (`rc != 0` instead of `rc == 1` triggers reclaim).
reject early-free '/define .*@arc_let_go\(/,/^}/ s/icmp eq i32 (%[0-9]+), 1$/icmp ne i32 \1, 1/' drop_last drop_shared drop_hdr_shared reclaimed_exactly_once
# 3. Leak on drop (incrementing instead of decrementing `rc`).
reject leak-drop 's/add nsw i32 (%[0-9]+), -1/add nsw i32 \1, 1/' drop_last every_trace reclaimed_exactly_once
# 4. Saturation bug (wrapping at INT32_MAX instead of immortalizing to -1).
reject no-saturation 's/select i1 (%[0-9]+), i32 -1, i32 (%[0-9]+)/select i1 \1, i32 \2, i32 -1/' retain_saturates retain_shared retain_body_shared
# 5. Missing unlock (calling heap_lock instead of heap_unlock on exit).
reject missing-unlock 's/call fastcc void @heap_unlock\(\)/call fastcc void @heap_lock()/' retain_shared drop_last set_layout_managed
# 6. Wrong layout kind (marking every non-string layout and no string one).
reject wrong-kind 's/icmp eq i64 (%[0-9]+), 7$/icmp ne i64 \1, 7/' set_layout_managed set_layout_string
# 7. Dropped layout write (the header keeps its old `meta`).
reject dropped-layout 's/store i64 %1, ptr %6, align 8/store i64 0, ptr %6, align 8/' set_layout_managed set_layout_string
# 8. A counted immortal (every count but 0 goes up and down, so a long-lived singleton ends reclaimed).
reject counted-immortal 's/icmp sgt i32 (%[0-9]+), 0/icmp ne i32 \1, 0/' immortal_for_good
# 9. A shared block rewritten in place (the answer for one owner given to every other count).
reject shared-in-place '/define .*@osp_mem_sole_owner\(/,/^}/ s/icmp eq i32 (%[0-9]+), 1$/icmp ne i32 \1, 1/' sole_owner_one sole_owner_shared

# 9b. The shell asks about the wrong count (a block is reclaimed while an owner still holds it).
reject frees-one-early '/define .*@arc_let_go\(/,/^}/ s/icmp eq i32 (%[0-9]+), 1$/icmp eq i32 \1, 2/' drop_last drop_hdr_last every_trace reclaimed_exactly_once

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
