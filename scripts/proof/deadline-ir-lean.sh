#!/usr/bin/env bash
# [IR-LEAN-DEADLINE] [ERR-DEADLINE] Prove Osprey's emitted timed-fiber LLVM IR
# (`spin`, `__fiber_thunk_0`, `__fiber_deadline_0`, `timedSpin`,
# `__fiber_thunk_1`, `__fiber_deadline_1`, `timedBoxed` in
# `src/osprey/examples/proof/safety/deadline_poll.osp`) via `ir_lean` and
# Osprey's proof kernel across ARC, ownership, GC and wasm32, then verify four
# LLVM IR mutants lose their theorems in Lean's kernel.
#   deadline-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/deadline-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/examples/proof/safety/deadline_poll.osp"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/ownership" "$out/gc" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
"$1" "$program" --llvm --memory=ownership > "$out/ownership.ll"
"$1" "$program" --llvm --memory=gc > "$out/gc.ll"
"$1" "$program" --target=wasm32 --compile -o "$out/deadline_poll.wasm" >/dev/null 2>&1
wasm_out=$(node "$root/scripts/wasm/wasm-smoke.mjs" "$out/deadline_poll.wasm")
printf '%s\n' "$wasm_out" | grep -qx 'expired 42' || { echo "wasm32 deadline_poll output mismatch: $wasm_out" >&2; exit 1; }
echo "VERIFIED backend=wasm32 WASI runtime (expired 42)"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate_opt() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null |
    "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedDeadlineMod --allow-declared spin __fiber_thunk_ __fiber_deadline_ timedSpin timedBoxed > "$dir/EmittedDeadlineMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedDeadlineMod.olean" "$dir/EmittedDeadlineMod.lean"
  LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true -o "$dir/EmittedDeadlineHarness.olean" EmittedDeadlineHarness.lean
}

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/llvm-extract" --rfunc '.*' -S "$ir" -o "$dir/checked.ll"
  "$mlir_bin/opt" -O2 -S "$dir/checked.ll" -o "$dir/optimized.ll"
  translate_opt "$dir/optimized.ll" "$dir"
}

prove_module() {
  local dir=$1 mod=${2:-EmittedDeadlineChecks}
  LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true -o "$dir/$mod.olean" "$mod.lean"
}

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 7 of ' "$out/emitted/EmittedDeadlineMod.lean"
prove_module "$out/emitted" EmittedDeadlineChecks

# Also verify emitted deadline poll, commit ordering and cleanup on ownership and GC backends.
translate "$out/ownership.ll" "$out/ownership"
grep -m1 'Translated 7 of ' "$out/ownership/EmittedDeadlineMod.lean"
prove_module "$out/ownership" EmittedDeadlineChecks
echo "VERIFIED backend=ownership (deadline_poll, 16/16 theorems)"
translate "$out/gc.ll" "$out/gc"
grep -m1 'Translated 7 of ' "$out/gc/EmittedDeadlineMod.lean"
prove_module "$out/gc" EmittedDeadlineGcChecks
echo "VERIFIED backend=gc (deadline_poll, 16/16 theorems)"

export_and_replay() {
  local dir=$1 mod=$2 name=$3 axioms=$4
  LEAN_PATH="$dir:$lean_path" "$exporter" "$mod" -- "$mod.$name" > "$dir/$name.ndjson"
  replay "$name.ndjson" "$mod.$name" "$axioms" "$dir"
}

for dir in "$out/emitted" "$out/ownership"; do
  for name in spin_every_cycle_polls thunk_spin_every_cycle_polls thunk_boxed_commit_precedes_cleanup \
              timed_spin_guards_await timed_boxed_guards_await \
              spin_polls_and_aborts_with_target_1 spin_zero_completes_without_abort spin_unarmed_skips_clock_call \
              thunk_spin_expires_cleanly thunk_boxed_commits_before_release \
              thunk_boxed_tie_expires_and_frees_box deadline_failure_0_builds_failure \
              deadline_failure_1_builds_failure timed_spin_post_await_expired_aborts_and_frees_handle \
              timed_spin_post_await_ok_returns_result timed_boxed_forwards_budget_and_failure_thunk; do
    spawn export_and_replay "$dir" EmittedDeadlineChecks "$name" "none"
  done
done
for name in spin_every_cycle_polls_gc thunk_spin_every_cycle_polls_gc thunk_boxed_commit_precedes_cleanup_gc \
            timed_spin_guards_await_gc timed_boxed_guards_await_gc \
            spin_polls_and_aborts_with_target_1_gc spin_zero_completes_without_abort_gc spin_unarmed_skips_clock_call_gc \
            thunk_spin_expires_cleanly_gc thunk_boxed_commits_before_release_gc \
            thunk_boxed_tie_expires_gc deadline_failure_0_builds_failure_gc \
            deadline_failure_1_builds_failure_gc timed_spin_post_await_expired_aborts_gc \
            timed_spin_post_await_ok_returns_result_gc timed_boxed_forwards_budget_and_failure_thunk_gc; do
  spawn export_and_replay "$out/gc" EmittedDeadlineGcChecks "$name" "none"
done
await_all

reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1"
  shift 2
  sed -E "$edit" "$out/emitted/optimized.ll" > "$dir.ll"
  if cmp -s "$out/emitted/optimized.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate_opt "$dir.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at EmittedDeadlineChecks.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. Drop `fiber_deadline_reached()` polls in `@spin` and `@__fiber_thunk_0` (keeps decl via `@timedSpin`).
reject drop-spin-poll '/^define .* @(spin|__fiber_thunk_0)\(/,/^}/ s/(%[a-zA-Z0-9_.]+) = (tail )?call i64 @fiber_deadline_reached\(\)/\1 = add i64 0, 0/' \
  spin_every_cycle_polls thunk_spin_every_cycle_polls spin_polls_and_aborts_with_target_1 thunk_spin_expires_cleanly
# 2. Skip `fiber_commit_result()` in `@__fiber_thunk_1` (keeps decl via `@__fiber_thunk_0`).
reject skip-commit '/^define .* @__fiber_thunk_1\(/,/^}/ s/(%[a-zA-Z0-9_.]+) = (tail )?call i64 @fiber_commit_result\(\)/\1 = add i64 0, 1/' \
  thunk_boxed_commit_precedes_cleanup thunk_boxed_tie_expires_and_frees_box
# 3. Run cleanup `osp_release` BEFORE `fiber_commit_result()` in `@__fiber_thunk_1`.
reject release-before-commit '/^define .* @__fiber_thunk_1\(/,/^}/ {
  s/(%[a-zA-Z0-9_.]+ = (tail )?call i64 @fiber_commit_result\(\))/tail call void @osp_release(ptr nonnull %r6)\
  \1/
}' \
  thunk_boxed_commit_precedes_cleanup
# 4. Skip post-await `fiber_deadline_expired()` guard in `@timedSpin` (keeps decl via `@timedBoxed`).
reject skip-post-await-expiry '/^define .* @timedSpin\(/,/^}/ s/(%[a-zA-Z0-9_.]+) = (tail )?call i64 @fiber_deadline_expired\(\)/\1 = add i64 0, 0/' \
  timed_spin_guards_await timed_spin_post_await_expired_aborts_and_frees_handle
# 5. Drop `osp_release` cleanup in `@__fiber_thunk_1` so expired thunk leaks `Box`.
reject leak-cleanup-release '/^define .* @__fiber_thunk_1\(/,/^}/ s/(tail )?call void @osp_release\(ptr (nonnull )?%[a-zA-Z0-9_.]+\)/; dropped osp_release/' \
  thunk_boxed_tie_expires_and_frees_box
# 6. Force the armed flag read to `0` in `@spin` and `@__fiber_thunk_0`, so a timed fiber never polls.
reject skip-armed-poll '/^define .* @(spin|__fiber_thunk_0)\(/,/^}/ s/(%[a-zA-Z0-9_.]+) = load i8, ptr %[a-zA-Z0-9_.]+(, align 1)?/\1 = add i8 0, 0/' \
  spin_every_cycle_polls thunk_spin_every_cycle_polls spin_polls_and_aborts_with_target_1 thunk_spin_expires_cleanly
