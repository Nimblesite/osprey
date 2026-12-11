#!/usr/bin/env bash
# [ERR-MODEL-SEVEN-EXAMPLES] Replay proofs about the emitted C prototype.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
tools="$root/src/toolchain/benchmarks/proof/tools"
out=$(mktemp -d "${TMPDIR:-/tmp}/osprey-price-proof.XXXXXX")
trap 'rm -rf "$out"' EXIT
source "$root/scripts/proof/replay.sh"

compiler=${OSPREY_BIN:-osprey}
compiler=$(command -v "$compiler")
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
"$compiler" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

LEAN_PATH="$lean_path" "$exporter" LlvmSubset.Exec -- LlvmSubset.truncatedQuotient_eq_tdiv > "$out/quotient.ndjson"
replay quotient.ndjson LlvmSubset.truncatedQuotient_eq_tdiv 'propext, Quot.sound'
LEAN_PATH="$lean_path" "$exporter" LlvmSubset.Exec -- LlvmSubset.signedAdd_eq_add > "$out/add.ndjson"
replay add.ndjson LlvmSubset.signedAdd_eq_add propext

translate() {
  local dir=$1
  cat > "$dir/wrapper.c" <<'SOURCE'
#define main benchmark_main
#include "try_expr.c"
#undef main
int64_t checked_price(int64_t a, int64_t b, int64_t c, int64_t d) {
    return price_try(a, b, c, d);
}
SOURCE
  "$mlir_bin/clang" -O2 -S -emit-llvm "$dir/wrapper.c" -o "$dir/full.ll"
  "$mlir_bin/llvm-extract" --func=checked_price -S "$dir/full.ll" -o "$dir/price.ll"
  "$mlir_bin/mlir-translate" --import-llvm "$dir/price.ll" |
    "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/price.mlir"
  "$out/ir_lean" "$dir/price.mlir" PriceIR checked_price > "$dir/PriceIR.lean"
  grep -qF 'Translated 1 of 1 defined functions' "$dir/PriceIR.lean"
  LEAN_PATH="$lean_path" lean --root="$dir" -o "$dir/PriceIR.olean" "$dir/PriceIR.lean"
}

prove() {
  local dir=$1
  LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$here" -o "$dir/EmittedPriceChecks.olean" "$here/EmittedPriceChecks.lean"
}

cp "$here/try_expr.c" "$out/"
translate "$out"
prove "$out"
while read -r _ name _; do
  theorem="EmittedPriceChecks.$name"
  LEAN_PATH="$out:$lean_path" "$exporter" EmittedPriceChecks -- "$theorem" > "$out/$name.ndjson"
  replay "$name.ndjson" "$theorem" none
done < <(rg '^theorem ' "$here/EmittedPriceChecks.lean")

reject_missing_guard() {
  local name=$1 edit=$2 theorem=$3 dir="$out/$1"
  mkdir "$dir"
  mutate_lean "$here/try_expr.c" "$edit" "$dir/try_expr.c"
  translate "$dir"
  if prove "$dir" > "$dir/proof.log" 2>&1 ||
     ! kernel_rejected_at "$here/EmittedPriceChecks.lean" "$theorem" "$dir/proof.log"; then
    cat "$dir/proof.log" >&2
    return 1
  fi
  printf 'REJECTED %s (%s)\n' "$name" "$theorem"
}

reject_missing_guard no-zero-check '/^    if (d == 0) goto fault;$/d' handles_zero_divisor
reject_missing_guard no-overflow-check '/^    if (c == INT64_MIN && d == -1) goto fault;$/d' handles_division_overflow
