#!/usr/bin/env bash
# [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [FAILURE-EXPLICIT]
# Prove the compiled C of the host builtins' pure decisions (`host_rules.h`) as
# `file_runtime.c` and `ffi_runtime.c` carry them, via `ir_lean`. Replay its
# theorems in Osprey's proof kernel across gc, arc and wasm32, then verify that
# LLVM IR mutants lose their theorems in Lean's kernel.
#   host-rules-ir-lean.sh <osprey> host|ffi [cc]
# `host` is the file rules as `bin/file_runtime.o` carries them, `ffi` the FFI guards as `bin/ffi_runtime.o` does.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
case $2 in
  host) object=bin/file_runtime.o module=EmittedHostRt proofs=EmittedHostRules count=4
        functions=(osp_path_absent_of osp_win_mode_bits osp_random_count_ok osp_path_absent) ;;
  ffi) object=bin/ffi_runtime.o module=EmittedFfiRt proofs=EmittedFfiRules count=3
       functions=(osp_ffi_index_ok osp_ffi_valid_span osp_ffi_address_ok) ;;
  *) echo "host-rules-ir-lean: say host or ffi" >&2; exit 2 ;;
esac
out="$root/target/proof/$2-rules-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${3:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
runtime_ir "$cc" "$out/runtime.ll" "$object"
"$mlir_bin/llvm-extract" -S "${functions[@]/#/--func=}" "$out/runtime.ll" | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Words lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" "$module" --allow-declared > "$dir/$module.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$proofs.olean" "$proofs.lean"; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 "Translated $count of $count" "$out/emitted/$module.lean"
prove_module "$out/emitted"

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
    kernel_rejected_at "$proofs.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

if [[ $2 == host ]]; then
  spawn_replay_chunks "$out/emitted" EmittedHostRules host_rules 2 \
    EmittedHostRules.win_mode_every=none \
    "EmittedHostRules.absent_of_every=propext" \
    "EmittedHostRules.absent_every=propext, Quot.sound" \
    "EmittedHostRules.random_count_every=propext"
  await_all
  spawn reject readonly-writable 's/i64 292, i64 438/i64 438, i64 438/' win_mode_every
  spawn reject file-executable 's/i64 292, i64 438/i64 292, i64 511/' win_mode_every
  spawn reject enotdir-present 's/i64 noundef 20\)/i64 noundef 21)/' absent_every
  spawn reject random-cap-short 's/icmp ult i64 %0, 65537/icmp ult i64 %0, 65536/' random_count_every
else
  spawn_replay_chunks "$out/emitted" EmittedFfiRules ffi_rules 2 \
    "EmittedFfiRules.ffi_index_every=propext" \
    "EmittedFfiRules.ffi_span_every=propext, Quot.sound" \
    "EmittedFfiRules.ffi_address_every=propext"
  await_all
  spawn reject ffi-inclusive 's/icmp slt i64 %0, %1/icmp sle i64 %0, %1/' ffi_index_every
  spawn reject ffi-zero-count 's/icmp sgt i64 %0, 0/icmp sge i64 %0, 0/' divBranch
  spawn reject ffi-negative-stride 's/icmp sgt i64 %1, 0/icmp ne i64 %1, 0/' divBranch
  spawn reject ffi-oversize 's/icmp sle i64 %0, %9/icmp sge i64 %0, %9/' divBranch
  spawn reject ffi-wrap 's/icmp ule i64 %0, %1/icmp uge i64 %0, %1/' ffi_address_every
fi
await_all
