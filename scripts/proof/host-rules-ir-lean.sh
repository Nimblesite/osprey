#!/usr/bin/env bash
# [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [FAILURE-EXPLICIT]
# Prove the compiled C of the host builtins' pure decisions in `file_runtime.c`
# (`osp_win_mode_bits`, `osp_path_absent`, `osp_random_count_ok`) via `ir_lean`
# and the memory guards of ffi_runtime.c [FFI-CHECKED-MEMORY]. Replay
# its theorems in Osprey's proof kernel across gc, arc and wasm32, then verify nine
# LLVM IR mutants lose their theorems in Lean's kernel.
#   host-rules-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/host-rules-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$cc" -S -emit-llvm -O2 -fno-inline -std=c11 -D_GNU_SOURCE -I "$runtime" "$runtime/file_runtime.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=osp_win_mode_bits --func=osp_path_absent --func=osp_random_count_ok --func=osp_ffi_index_ok --func=osp_ffi_valid_span --func=osp_ffi_address_ok "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedHostRt --allow-declared > "$dir/EmittedHostRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedHostRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedHostRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedHostRt.olean" "$dir/EmittedHostRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedHostRules.olean" EmittedHostRules.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 6 of 6' "$out/emitted/EmittedHostRt.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=${2:-none}
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedHostRules -- "EmittedHostRules.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedHostRules.$name" "$axioms" "$out/emitted"
}

# ENGINE LIMITATION: random_negative_refused and random_min_refused (the `icmp ult` of a
# negative count, `Int.emod` of a negative Int) pass Lean's kernel above but exceed 20
# minutes in Osprey's kernel, so they are not replayed until that reduction is fast.
for name in win_mode_exact win_mode_file_writable win_mode_file_readonly win_mode_dir_writable \
            win_mode_dir_readonly absent_enoent absent_enotdir present_no_error present_eacces \
            present_eisdir present_negative random_zero_ok random_cap_ok random_past_cap_refused \
            random_max_refused ffi_first ffi_last ffi_empty ffi_negative ffi_past_end ffi_max ffi_index_exact ffi_span_exact ffi_address_exact; do
  spawn export_and_replay "$name" "none"
done
spawn export_and_replay ffi_index_safe "propext"
spawn export_and_replay ffi_span_safe "propext, Quot.sound"
await_all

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
    kernel_rejected_at EmittedHostRules.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. A read-only file reported writable (0444 becomes 0666).
reject readonly-writable 's/i64 292, i64 438/i64 438, i64 438/' win_mode_file_readonly
# 2. A writable file reported executable (0666 becomes 0777).
reject file-executable 's/i64 292, i64 438/i64 292, i64 511/' win_mode_file_writable
# 3. ENOTDIR no longer means absent.
reject enotdir-present 's/icmp eq i64 %0, 20/icmp eq i64 %0, 21/' absent_enotdir present_eisdir
# 4. The random cap off by one (65536 refused).
reject random-cap-short 's/icmp ult i64 %0, 65537/icmp ult i64 %0, 65536/' random_cap_ok
# 5. Accepting index == count reads past the array.
reject ffi-inclusive 's/icmp slt i64 %0, %1/icmp sle i64 %0, %1/' ffi_empty ffi_past_end ffi_index_exact
reject ffi-zero-count 's/icmp sgt i64 %0, 0/icmp sge i64 %0, 0/' ffi_span_exact
reject ffi-zero-stride 's/icmp sgt i64 %1, 0/icmp sge i64 %1, 0/' ffi_span_exact
reject ffi-oversize 's/icmp sle i64 %0, %8/icmp sge i64 %0, %8/' divBranch
reject ffi-wrap 's/icmp ule i64 %0, %1/icmp uge i64 %0, %1/' ffi_address_exact
