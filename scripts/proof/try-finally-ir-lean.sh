#!/usr/bin/env bash
# [ERR-MODEL-GAPS-FINALLY] [IR-LEAN-SAFETY] Prove Osprey's emitted
# `try { body } finally { cleanup }` LLVM IR (`tryWithCleanup`,
# `tryNestedCleanup`) via ir_lean and Osprey's proof kernel across every
# applicable backend: ARC, ownership, GC and wasm32.
#   try-finally-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/try-finally-ir-lean"
out="${OSPREY_TRY_FINALLY_PROOF_OUT:-$out}"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/try_finally.osp"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/ownership" "$out/gc" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
"$1" "$program" --llvm --memory=ownership > "$out/ownership.ll"
"$1" "$program" --llvm --memory=gc > "$out/gc.ll"
"$1" "$program" --target=wasm32 --compile -o "$out/try_finally.wasm" >/dev/null 2>&1
wasm_out=$(node "$root/scripts/wasm/wasm-smoke.mjs" "$out/try_finally.wasm")
printf '%s\n' "$wasm_out" | grep -qx '501 612' || { echo "wasm32 try_finally output mismatch: $wasm_out" >&2; exit 1; }
echo "VERIFIED backend=wasm32 WASI runtime (501 612)"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/llvm-extract" --rfunc '.*' -S "$ir" -o "$dir/checked.ll"
  "$mlir_bin/opt" -O2 -S "$dir/checked.ll" -o "$dir/optimized.ll"
  "$mlir_bin/mlir-translate" --import-llvm "$dir/optimized.ll" 2> /dev/null |
    "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedTryFinallyMod tryWithCleanup tryNestedCleanup osp.any.str.union.ArithKind > "$dir/EmittedTryFinallyMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTryFinallyMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedTryFinallyMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedTryFinallyMod.olean" "$dir/EmittedTryFinallyMod.lean"
}

prove_module() {
  local dir=$1 mod=${2:-EmittedTryFinallyChecks}
  LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true -o "$dir/$mod.olean" "$mod.lean"
}

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 3 of ' "$out/emitted/EmittedTryFinallyMod.lean"
prove_module "$out/emitted" EmittedTryFinallyChecks

# Also verify emitted cleanup on ownership and tracing GC backends.
translate "$out/ownership.ll" "$out/ownership"
grep -m1 'Translated 3 of ' "$out/ownership/EmittedTryFinallyMod.lean"
prove_module "$out/ownership" EmittedTryFinallyChecks
echo "VERIFIED backend=ownership (tryWithCleanup + tryNestedCleanup + ArithKind, liveHeap=0)"
translate "$out/gc.ll" "$out/gc"
grep -m1 'Translated 3 of ' "$out/gc/EmittedTryFinallyMod.lean"
prove_module "$out/gc" EmittedTryFinallyGcChecks
echo "VERIFIED backend=gc (tryWithCleanup + tryNestedCleanup + ArithKind)"

export_and_replay() {
  local dir=$1 mod=$2 name=$3 axioms=$4
  LEAN_PATH="$dir:$lean_path" "$exporter" "$mod" -- "$mod.$name" > "$dir/$name.ndjson"
  replay "$name.ndjson" "$mod.$name" "$axioms" "$dir"
}

for dir in "$out/emitted" "$out/ownership"; do
  for name in tryWithCleanup_normal tryWithCleanup_div_zero tryWithCleanup_overflow \
              tryNestedCleanup_normal tryNestedCleanup_div_zero tryNestedCleanup_outer_overflow \
              arithKind_overflow arithKind_div_zero arithKind_rem_zero arithKind_unknown; do
    spawn export_and_replay "$dir" EmittedTryFinallyChecks "$name" "none"
  done
  for name in tryWithCleanup_ledger tryNestedCleanup_ledger arithKind_ledger; do
    spawn export_and_replay "$dir" EmittedTryFinallyChecks "$name" "propext, Quot.sound"
  done
done
for name in tryWithCleanup_gc_normal tryWithCleanup_gc_div_zero tryWithCleanup_gc_overflow \
            tryNestedCleanup_gc_normal tryNestedCleanup_gc_div_zero tryNestedCleanup_gc_outer_overflow \
            arithKind_gc_overflow arithKind_gc_div_zero arithKind_gc_rem_zero arithKind_gc_unknown; do
  spawn export_and_replay "$out/gc" EmittedTryFinallyGcChecks "$name" "none"
done
for name in tryWithCleanup_gc_ledger tryNestedCleanup_gc_ledger arithKind_gc_ledger; do
  spawn export_and_replay "$out/gc" EmittedTryFinallyGcChecks "$name" "propext, Quot.sound"
done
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
  if prove_module "$dir" EmittedTryFinallyChecks > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at EmittedTryFinallyChecks.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# Locate the cleanup-store registers inside `tryNestedCleanup` so mutations
# stay anchored to the exact cleanup instructions across SSA renumbering.
inner_reg=$(awk '/^define internal.*@tryNestedCleanup\(/,/^}/' "$out/emitted.ll" |
  sed -nE 's/^[[:space:]]*(%r[0-9]+) = add i64 %r[0-9]+, 1$/\1/p')
outer_reg=$(awk '/^define internal.*@tryNestedCleanup\(/,/^}/' "$out/emitted.ll" |
  sed -nE 's/^[[:space:]]*(%r[0-9]+) = add i64 %r[0-9]+, 2$/\1/p')
[ -n "$inner_reg" ] && [ -n "$outer_reg" ] || { echo "could not locate cleanup registers" >&2; exit 1; }

# 1. Drop single/inner `finally` cleanup store.
reject skip-cleanup "s/store i64 ${inner_reg}, i64\\* %r4/; skipped cleanup store/" \
  tryWithCleanup_normal tryWithCleanup_div_zero tryWithCleanup_overflow \
  tryNestedCleanup_normal tryNestedCleanup_div_zero tryNestedCleanup_outer_overflow
# 2. Drop outer nested `finally` cleanup store.
reject skip-outer-cleanup "s/store i64 ${outer_reg}, i64\\* %r4/; skipped outer cleanup store/" \
  tryNestedCleanup_normal tryNestedCleanup_div_zero tryNestedCleanup_outer_overflow
# 3. Corrupt outer cleanup marker (`mark(2)` -> `mark(9)`).
reject corrupt-cleanup-order "s/(${outer_reg} = add i64 %r[0-9]+), 2/\\1, 9/" \
  tryNestedCleanup_normal tryNestedCleanup_div_zero tryNestedCleanup_outer_overflow
# 4. Corrupt the DivideByZero tag check (`1` -> `7`) in `osp.any.str.union.ArithKind`.
reject corrupt-arith-kind "s/icmp eq i64 %r1, 1/icmp eq i64 %r1, 7/" \
  arithKind_div_zero
