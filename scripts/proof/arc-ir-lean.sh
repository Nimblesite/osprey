#!/usr/bin/env bash
# [IR-LEAN-ARC] [GC-ARC-PERCEUS] Prove the Perceus ARC runtime of the code that
# runs. `memory_arc.c` is compiled as it ships with inlining off so `osp_retain`,
# `tracked_drop` and `arc_drop_hdr` stay functions of their own; LLVM's importer
# turns them into MLIR, @osprey/xdsl (`ir_lean --allow-declared`) translates
# them into `EmittedArc`, and `EmittedArcRuntime.lean` proves them to be exact
# lock-balanced refinements of `ArcLifetime.step` and `ArcLifetime.reclaims`.
# Every theorem is replayed in Osprey's proof kernel under each backend (gc,
# arc, wasm32), and each broken mutant of the compiled IR must lose its theorem.
#   arc-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/arc-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$cc" -S -emit-llvm -O2 -fno-inline -std=c11 -D_GNU_SOURCE -I "$runtime" "$runtime/memory_arc.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=osp_retain --func=osp_retain_body --func=osp_mem_sole_owner --func=tracked_drop --func=arc_drop_hdr --func=osp_mem_set_layout "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset ArcLifetime lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedArc --allow-declared > "$dir/EmittedArc.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArc.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArc.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedArc.olean" "$dir/EmittedArc.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedArcRuntime.olean" EmittedArcRuntime.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 6 of 6' "$out/emitted/EmittedArc.lean"
prove_module "$out/emitted"

export_and_replay() {
  local mod=$1 name=$2 axioms=$3
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" "$mod" -- "$mod.$name" > "$out/emitted/$mod.$name.ndjson"
  replay "$mod.$name.ndjson" "$mod.$name" "$axioms" "$out/emitted"
}

# Replay ArcLifetime state-machine theorems (pinned axioms).
for name in parked_is_absorbing parked_never_reclaims immortal_is_absorbing immortal_never_reclaims \
            reclaim_iff_last_release no_double_reclaim immortal_forever retain_at_max_saturates; do
  spawn export_and_replay ArcLifetime "$name" "none"
done
spawn export_and_replay ArcLifetime alloc_balanced_release_reclaims_once "propext"

# Replay EmittedArcRuntime theorems over the actual compiled LLVM IR (propext only!).
for name in retain_null retain_foreign retain_parked retain_immortal retain_immortal_any \
            retain_saturates retain_one retain_near_max \
            retain_body_null retain_body_parked retain_body_immortal_any retain_body_saturates \
            retain_body_one retain_body_is_retain \
            sole_owner_one sole_owner_shared sole_owner_parked sole_owner_immortal_any \
            sole_owner_other_layout \
            drop_null drop_foreign drop_parked drop_immortal drop_immortal_any \
            drop_last drop_two drop_three \
            drop_hdr_null drop_hdr_parked drop_hdr_immortal drop_hdr_immortal_any \
            drop_hdr_last drop_hdr_two \
            retain_one_is_step retain_saturates_is_step retain_immortal_is_step \
            drop_last_is_step drop_two_is_step drop_parked_is_step drop_immortal_is_step \
            set_layout_null set_layout_foreign set_layout_managed set_layout_string set_layout_near_string; do
  spawn export_and_replay EmittedArcRuntime "$name" "none"
done
await_all

# LLVM IR mutants: each broken runtime must lose its theorem in Lean's kernel.
reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1"
  shift 2
  sed -E "$edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at EmittedArcRuntime.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. Resurrect parked block (`rc >= 0` instead of `rc > 0` — the exact bug we found and fixed!).
reject resurrect-parked 's/icmp sgt i32 (%[0-9]+), 0/icmp sge i32 \1, 0/' retain_parked drop_parked drop_hdr_parked
# 2. Early-free on shared object (`rc != 0` instead of `rc == 0` triggers reclaim).
reject early-free 's/icmp eq i32 (%[0-9]+), 0/icmp ne i32 \1, 0/' drop_last drop_two
# 3. Leak on drop (incrementing instead of decrementing `rc`).
reject leak-drop 's/add nsw i32 (%[0-9]+), -1/add nsw i32 \1, 1/' drop_last drop_two
# 4. Saturation bug (wrapping at INT32_MAX instead of immortalizing to -1).
reject no-saturation 's/select i1 (%[0-9]+), i32 -1, i32 (%[0-9]+)/select i1 \1, i32 \2, i32 -1/' retain_saturates retain_one
# 5. Missing unlock (calling heap_lock instead of heap_unlock on exit).
reject missing-unlock 's/call fastcc void @heap_unlock\(\)/call fastcc void @heap_lock()/' retain_one drop_last set_layout_managed
# 6. Wrong layout kind (marking every non-string layout and no string one).
reject wrong-kind 's/icmp eq i64 (%[0-9]+), 7$/icmp ne i64 \1, 7/' set_layout_managed set_layout_string
# 7. Dropped layout write (the header keeps its old `meta`).
reject dropped-layout 's/store i64 %1, ptr %6, align 8/store i64 0, ptr %6, align 8/' set_layout_managed set_layout_string
