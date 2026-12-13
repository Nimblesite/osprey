#!/usr/bin/env bash
# [ERR-MODEL-SEVEN-EXAMPLES] Replay proofs about the emitted C prototypes.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../../../.." && pwd)
tools="$root/src/toolchain/benchmarks/proof/tools"
out=$(mktemp -d "${TMPDIR:-/tmp}/osprey-price-proof.XXXXXX")
trap 'rm -rf "$out"' EXIT
source "$root/scripts/proof/replay.sh"

compiler=${OSPREY_BIN:-"$root/target/debug/osprey"}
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

price_wrapper() {
  local dir=$1
  cat > "$dir/wrapper.c" <<'SOURCE'
#define main benchmark_main
#include "try_expr.c"
#undef main
int64_t checked_price(int64_t a, int64_t b, int64_t c, int64_t d) {
    return price_try(a, b, c, d);
}
SOURCE
}

deadline_wrapper() {
  local dir=$1
  cat > "$dir/wrapper.c" <<'SOURCE'
#define main benchmark_main
#include "bench_elegance_perf.c"
#undef main
uint64_t deadline_worker(uint64_t count, FiberDeadlineCtx *ctx) {
    return loop_div_poll_every_iter(count, ctx);
}
SOURCE
}

translate() {
  local dir=$1 module=$2 fn count args=()
  shift 2
  count=$#
  for fn in "$@"; do args+=(--func="$fn"); done
  if [[ -f "$dir/planned.ll" ]]; then
    cp "$dir/planned.ll" "$dir/prototype.ll"
  else
    "$mlir_bin/clang" -O2 -S -emit-llvm "$dir/wrapper.c" -o "$dir/full.ll"
    "$mlir_bin/llvm-extract" "${args[@]}" -S "$dir/full.ll" -o "$dir/prototype.ll"
  fi
  "$mlir_bin/mlir-translate" --import-llvm "$dir/prototype.ll" |
    "$mlir_bin/mlir-opt" --mlir-print-op-generic --mlir-print-local-scope > "$dir/prototype.mlir"
  "$out/ir_lean" "$dir/prototype.mlir" "$module" "$@" > "$dir/$module.lean"
  if ! grep -qF "Translated $count of $count defined functions" "$dir/$module.lean"; then
    grep -E 'Translated|REFUSED|IR-LEAN-FAILED' "$dir/$module.lean" >&2 || true
    return 1
  fi
  LEAN_PATH="$lean_path" lean --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
}

prove() {
  local dir=$1 proof=$2
  LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$here" -o "$dir/$proof.olean" "$here/$proof.lean"
}

replay_proofs() {
  local dir=$1 proof=$2 name axioms theorems=() specs=()
  prove "$dir" "$proof"
  while read -r _ name _; do
    axioms=none
    [[ $name == *_ledger ]] && axioms='propext, Quot.sound'
    theorems+=("$proof.$name")
    specs+=("$proof.$name=$axioms")
  done < <(grep -E '^theorem ' "$here/$proof.lean")
  (( ${#theorems[@]} > 0 ))
  LEAN_PATH="$dir:$lean_path" "$exporter" "$proof" -- "${theorems[@]}" > "$dir/$proof.ndjson"
  replay_batch "$proof.ndjson" "$dir" "${specs[@]}"
}

reject_mutant() {
  local name=$1 edit=$2 theorem dir="$out/$1"
  shift 2
  mkdir "$dir"
  mutate_lean "$source" "$edit" "$dir/${source##*/}"
  "$wrapper" "$dir"
  translate "$dir" "$module" "${functions[@]}"
  if prove "$dir" "$proof" > "$dir/proof.log" 2>&1; then
    cat "$dir/proof.log" >&2
    return 1
  fi
  for theorem in "$@"; do
    if ! kernel_rejected_at "$here/$proof.lean" "$theorem" "$dir/proof.log"; then
      cat "$dir/proof.log" >&2
      return 1
    fi
    printf 'REJECTED %s (%s)\n' "$name" "$theorem"
  done
}

check_prototype() {
  cp "$source" "$out/"
  "$wrapper" "$out"
  translate "$out" "$module" "${functions[@]}"
  replay_proofs "$out" "$proof"
}

source="$here/try_expr.c" wrapper=price_wrapper module=PriceIR proof=EmittedPriceChecks
functions=(checked_price)
check_prototype
spawn reject_mutant no-zero-check '/^    if (d == 0) goto fault;$/d' handles_zero_divisor
spawn reject_mutant no-overflow-check '/^    if (c == INT64_MIN && d == -1) goto fault;$/d' handles_division_overflow
await_all

source="$here/../bench_elegance_perf.c" wrapper=deadline_wrapper module=DeadlineIR proof=EmittedDeadlineChecks
functions=(deadline_worker loop_div_poll_every_iter)
check_prototype
spawn reject_mutant late-expiry 's/< ctx->deadline/<= ctx->deadline/' poll_at_deadline
spawn reject_mutant unchecked-commit 's/return poll_expired(ctx) ? 0 : value;/(void)ctx; return value;/' \
  commit_at_deadline_without_loop every_return_checks_deadline_after_work
spawn reject_mutant unused-commit-clock \
  's/return poll_expired(ctx) ? 0 : value;/(void)atomic_load_explicit(\&ctx->tick, memory_order_relaxed); return value;/' \
  commit_at_deadline_without_loop every_return_checks_deadline_after_work
spawn reject_mutant hoisted-clock '/^static uint64_t loop_div_poll_every_iter(/,/^}/{
  s/uint64_t acc = 1;/uint64_t acc = 1; int elapsed = poll_expired(ctx);/
  s/for (uint64_t i = 0;/_Pragma("clang loop unroll(disable)") _Pragma("clang loop vectorize(disable)") for (uint64_t i = 0;/
  s/__builtin_expect(poll_expired(ctx), 0)/__builtin_expect(elapsed, 0)/
}' every_cycle_checks_deadline
await_all
test "$(grep -c 'load atomic i64.*monotonic' "$out/unused-commit-clock/prototype.ll")" -eq 2

# [ERR-MODEL-SEVEN] Hand-written IR of the planned `try`, `?:`, Result sum
# payloads and `spawn(deadline:)` lowerings, in the compiler's output shape: no C, no Clang.
planned_wrapper() { :; }
source="$here/planned.ll" wrapper=planned_wrapper module=PlannedIR proof=PlannedChecks
functions=(share_try blend_try remainder_try blendOrZero report load describe collatz_deadline steps)
check_prototype
spawn reject_mutant unchecked-product 's/br i1 %mo, label %fault, label %sum/br i1 false, label %fault, label %sum/' blend_product_overflow report_overflow
spawn reject_mutant wrong-remainder-kind 's/store i64 2, ptr %rerr/store i64 1, ptr %rerr/' blend_remainder_by_zero report_remainder_by_zero
spawn reject_mutant no-minus-one-guard 's/%nminus = icmp eq i64 %n, -1/%nminus = icmp eq i64 %n, -2/' remainder_least_by_minus_one_is_zero
spawn reject_mutant fallback-on-success 's/\[ %v, %success \], \[ 0, %entry \]/[ 0, %success ], [ 0, %entry ]/' or_zero_success
spawn reject_mutant collapsed-parse 's/store i64 1, ptr %pe, align 8/store i64 0, ptr %pe, align 8/' load_parse_keeps_position describe_parse
spawn reject_mutant lost-fault-kind 's/store i64 %ikind, ptr %fkind, align 8/store i64 0, ptr %fkind, align 8/' load_wraps_divide_by_zero describe_divide_by_zero
spawn reject_mutant planned-dead-poll 's/br i1 %live, label %body, label %expired/br label %body/' collatz_at_deadline every_cycle_polls
spawn reject_mutant planned-late-expiry 's/icmp ult i64 %tick, %deadline/icmp ule i64 %tick, %deadline/' collatz_at_deadline
spawn reject_mutant planned-signed-tick 's/icmp ult i64 %tick, %deadline/icmp slt i64 %tick, %deadline/' every_cycle_polls
spawn reject_mutant deadline-not-compared 's/icmp ult i64 %tick, %deadline/icmp ult i64 %tick, %n/' every_cycle_polls
spawn reject_mutant expiry-returns-success 's/store i64 1, ptr %etag/store i64 0, ptr %etag/' collatz_at_deadline every_cycle_polls
await_all
