#!/usr/bin/env bash
# [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] Prove when a fiber or a channel
# is freed, in a build with inlining off, which is NOT THE SHIPPED BUILD. The
# fiber runtime is compiled with its archive command and inlining off so `held_init`, `held_hold` and `held_release` stay
# functions of their own; LLVM's importer turns them into MLIR, @osprey/xdsl
# reads that, and EmittedFiberLifetime.lean proves what each call does and that
# whatever holders do, the last to let go frees the object and nothing touches
# it after. Every theorem is replayed in Osprey's proof kernel under each
# backend, and each broken version of the compiled code must lose its theorem.
#   fiber-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/fiber-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
# The three functions, compiled with the archive's flags and inlining off. Aliasing metadata says
# nothing about what an instruction does and the reader has no use for it.
# Inlining is off, so this is NOT the IR of the archive: there `held_init`, `held_hold` and `held_release` have no
# IR of their own (they are copied into their callers).
runtime_ir "$cc" "$out/runtime.ll" bin/fiber_runtime.o "$RUNTIME_IR_INLINING_OFF"
"$mlir_bin/llvm-extract" -S --func=held_init --func=held_hold --func=held_release "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)
# One variant of the compiled code, from LLVM IR to a checked Lean module.
translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedRuntime > "$dir/EmittedRuntime.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedRuntime.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedRuntime.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedRuntime.olean" "$dir/EmittedRuntime.lean"
}
prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedFiberLifetime.olean" EmittedFiberLifetime.lean; }
translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 3 of 3' "$out/emitted/EmittedRuntime.lean"
grep -c 'atomicrmw' "$out/emitted/EmittedRuntime.lean" | grep -qx 2
prove_module "$out/emitted"
# Osprey's kernel replays each theorem; the axioms are pinned.
fiber_theorems=(EmittedFiberLifetime.every_trace=propext)
for name in init hold release_last release_null release freed_is_final spawned_fiber_is_freed used_channel_is_freed; do
  fiber_theorems+=("EmittedFiberLifetime.$name=none")
done
spawn_replay_chunks "$out/emitted" EmittedFiberLifetime EmittedFiberLifetime 3 "${fiber_theorems[@]}"
await_all
# Each mutant is valid LLVM IR in the supported subset. It must reach its
# theorem and be refused there by Lean's kernel.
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
    kernel_rejected_at EmittedFiberLifetime.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}
# A release that counts up never frees; one that frees unless it is the last
# frees under the other holders; a hold that overwrites the count loses them;
# a hold that never looks at the object misses that it is gone; an object made
# with one holder too few is freed under its handle.
reject leak 's/atomicrmw sub /atomicrmw add /' release_last release spawned_fiber_is_freed used_channel_is_freed
reject early-free 's/icmp eq i64 (%[0-9]+), 1$/icmp ne i64 \1, 1/' release_last release spawned_fiber_is_freed used_channel_is_freed
reject lost-hold 's/atomicrmw add /atomicrmw xchg /' hold every_trace spawned_fiber_is_freed used_channel_is_freed
reject blind-hold '/atomicrmw add /d' freed_is_final hold every_trace
reject short-count 's/store i64 %1, ptr %0/store i64 1, ptr %0/' init spawned_fiber_is_freed
