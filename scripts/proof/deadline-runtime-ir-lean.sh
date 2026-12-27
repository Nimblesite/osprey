#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RT] [ERR-DEADLINE] [ERR-MODEL-GAPS-CLOCK]
# Prove the deadline functions of `fiber_runtime.c` as Linux ships them: the clock they read, both conversions
# between milliseconds and ticks, and what each poll of a fiber answers. The runtime is compiled as `make _runtime`
# compiles it, without the test clock. `ir_lean --allow-declared` translates it, every theorem replays in Osprey's
# proof kernel across gc, arc and wasm32, and Lean's kernel refuses seven broken copies of `fiber_deadline.h`.
# macOS and Windows read another clock and convert its ticks with `fiber_qpc_*`: tests cover those, no theorem does.
#   deadline-runtime-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/deadline-runtime-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
[[ $(uname) == Linux ]] || { echo "this gate is about the Linux build of the runtime: run it on Linux" >&2; exit 1; }
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
functions=(fiber_ticks_now fiber_ticks_from_ms fiber_ticks_to_ms fiber_deadline_from_budget fiber_cutoff_reached
  fiber_cutoff_remaining_ms fiber_shielded fiber_state_reached fiber_state_remaining_ms)

# emit <header, or none> <file>: the IR of the functions, from the runtime's own source, or with a broken copy of
# `fiber_deadline.h` read first, whose include guard then keeps the real one out. The lifetime markers around the
# clock's `struct timespec` go: they only say when its stack slot is free again, and nothing reads it after that.
emit() {
  local header=$1 ir=$2
  # Inlining is off, so this is NOT the IR of the archive: there none of these nine functions has IR of its own.
  runtime_ir "$cc" "$ir.whole" bin/fiber_runtime.o "$RUNTIME_IR_INLINING_OFF" \
    ${header:+-include stdbool.h -include stdint.h -include time.h -include "$header"}
  "$mlir_bin/llvm-extract" -S "${functions[@]/#/--func=}" "$ir.whole" | sed -E '/call void @llvm\.lifetime\.(start|end)\./d; s/, !tbaa ![0-9]+//' > "$ir"
}
emit "" "$out/emitted.ll"
# The whole unit the proved functions were taken from, where the score reads it.
cp "$out/emitted.ll.whole" "$out/runtime.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedDeadlineRt --allow-declared > "$dir/EmittedDeadlineRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedDeadlineRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedDeadlineRt.olean" "$dir/EmittedDeadlineRt.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/EmittedDeadlineRuntime.olean" EmittedDeadlineRuntime.lean; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 9 of 9' "$out/emitted/EmittedDeadlineRt.lean"
prove_module "$out/emitted"

export_and_replay() {
  local name=$1 axioms=$2
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" EmittedDeadlineRuntime -- "EmittedDeadlineRuntime.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "EmittedDeadlineRuntime.$name" "$axioms" "$out/emitted"
}

for name in clock_counts_nanoseconds clock_error_is_zero ms_to_ticks no_budget_is_no_ticks ms_to_ticks_saturates \
            ticks_to_ms_rounds_up from_budget_normal from_budget_nothing_left from_budget_saturates \
            cutoff_reached_before_is_false cutoff_reached_at_tie_is_true remaining_ms_before_and_after \
            untimed_never_expires committed_ignores_late_clock active_before_cutoff_runs \
            active_at_tie_sets_expired expired_flag_is_sticky \
            shielded_ignores_expired_flag no_shield_leaves_the_deadline_on open_finally_shields committed_return_shields \
            remaining_committed_is_neg_one remaining_at_tie_marks_expired remaining_expired_is_zero remaining_before_cutoff_waits; do
  spawn export_and_replay "$name" "none"
done
await_all

# reject <fault> <edit> <theorem>...: the runtime with one mistake in its own C loses the theorems named.
reject() {
  local fault=$1 edit=$2 dir="$out/mutations/$1" theorem
  shift 2
  mkdir -p "$dir"
  sed -E "$edit" "$runtime/fiber_deadline.h" > "$dir/fiber_deadline.h"
  if cmp -s "$runtime/fiber_deadline.h" "$dir/fiber_deadline.h"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  emit "$dir/fiber_deadline.h" "$dir/emitted.ll"
  translate "$dir/emitted.ll" "$dir"
  if prove_module "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  for theorem in "$@"; do
    kernel_rejected_at EmittedDeadlineRuntime.lean "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

# 1. A deadline past the last tick wraps around and is over at once.
spawn reject deadline-wraps 's/return add > UINT64_MAX - now \? UINT64_MAX : now \+ add;/return now + add;/' from_budget_saturates
# 2. At the very tick of the cutoff the fiber still runs.
spawn reject tie-commits 's/return fiber_ticks_now\(\) >= cutoff;/return fiber_ticks_now() > cutoff;/' \
  cutoff_reached_at_tie_is_true active_at_tie_sets_expired
# 3. A committed return, or an open `finally`, no longer holds the deadline off.
spawn reject shield-ignored 's/return committed \|\| shields != 0;/return committed \&\& shields != 0;/' \
  open_finally_shields committed_return_shields
# The parameter stays read, since the archive's flags turn an unused one into an error.
spawn reject cleanup-expires 's/if \(!timed \|\| shielded\)/(void)shielded; if (!timed)/' \
  committed_ignores_late_clock shielded_ignores_expired_flag remaining_committed_is_neg_one
# 4. An expired fiber is not marked.
spawn reject skip-expired-mark 's/\*expired = true/*expired = false/' active_at_tie_sets_expired remaining_at_tie_marks_expired
# 5. What is left of a millisecond is dropped, so a wait ends before its deadline.
spawn reject rounds-down 's/ \+ \(ticks % 1000000ULL != 0 \? 1ULL : 0ULL\)//' ticks_to_ms_rounds_up remaining_before_cutoff_waits
# 6. The seconds of the clock counted in microseconds.
spawn reject clock-unit 's/tv_sec \* 1000000000ULL/tv_sec * 1000000ULL/' clock_counts_nanoseconds
await_all
