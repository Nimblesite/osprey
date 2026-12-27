#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] [CANCEL-FINALLY] Prove what a deadline may end on the IR that the release build's own
# command for bin/fiber_runtime.o makes for one system: six functions cut out by name, translated as they are. Osprey's kernel
# replays each theorem. Then each theorem gets a broken copy of the C that makes a case of it false and that Lean refuses.
#   deadline-release-ir-lean.sh <osprey> <linux|windows>
# The proofs are EmittedLinuxDeadline.lean and EmittedWindowsDeadline.lean.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
system=${2:?linux or windows}
out="$root/target/proof/deadline-$system-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/release-ir.sh"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
functions=(fiber_continue_as fiber_shield_enter fiber_shield_leave fiber_deadline_reached fiber_deadline_expired fiber_commit_result)
mkdir -p "$out/emitted" "$out/broken"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
case $system in
  linux) name=Linux clock=clock_gettime object=bin/fiber_runtime.o ;;
  windows) name=Windows clock=QueryPerformanceCounter object="bin/fiber_runtime.o windows" ;;
  *) echo "no proofs for $system" >&2; exit 1 ;;
esac
module="Emitted${name}Fiber" proofs="Emitted${name}Deadline"

cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

# compile DIR FILE...: these Lean files of the proofs, over the emitted module in DIR.
compile() {
  local dir=$1 file
  shift
  for file in "$@"; do LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true -o "$dir/$file.olean" "$file.lean" || return 1; done
}

# translate DIR [TREE]: the functions as a Lean module in DIR, from this repository or from a broken copy.
translate() {
  local dir=$1 tree=${2:-$root}
  subject_ir "$dir/runtime.ll" "$object" "$tree"
  "$mlir_bin/llvm-extract" -S "${functions[@]/#/--func=}" "$dir/runtime.ll" -o "$dir/functions.ll"
  import_ir "$dir/functions.ll" "$dir/functions.mlir"
  "$out/ir_lean" "$dir/functions.mlir" "$module" --allow-declared > "$dir/$module.lean"
  grep -m1 "Translated ${#functions[@]} of ${#functions[@]}" "$dir/$module.lean"
  LEAN_PATH=$lean_path lean -DwarningAsError=true --root="$dir" -o "$dir/$module.olean" "$dir/$module.lean"
  compile "$dir" CompareStops FiberDeadline FiberDeadlineProofs DeadlineCases "${name}DeadlineCalls"
}

# holds DIR: each theorem's case, run on the code in DIR.
holds() { LEAN_PATH="$1:$lean_path" lean --run "${name}DeadlineCases.lean"; }

translate "$out/emitted"
grep -q "$clock" "$out/emitted/$module.lean"
compile "$out/emitted" "${name}DeadlineSteps" "$proofs"
holds "$out/emitted" | tee "$out/cases"
if grep -q ' false$' "$out/cases"; then echo "a case of a theorem is false of the shipped code" >&2; exit 1; fi

theorems=()
for theorem in late_result_is_refused ended_stays_ended accepted_result_stays finally_is_never_ended late_work_ends \
  never_ended_early skipped_poll_loses_nothing; do
  theorems+=("${name}Deadline.$theorem=propext, Quot.sound")
done
theorems+=("${name}Deadline.outside_a_fiber_nothing_ends=none")
export_and_replay_batch "$out/emitted" "$proofs" "$proofs" "${theorems[@]}"

# reject THEOREM FILE EDIT: with this mistake in the C, a case of the theorem is false and Lean refuses the proofs.
reject() {
  local theorem=$1 file=$2 edit=$3 dir="$out/broken/$1" runtime=src/toolchain/compiler/runtime
  mkdir -p "$dir/$(dirname "$runtime")"
  cp -R "$root/$runtime" "$dir/$(dirname "$runtime")"
  sed -E "$edit" "$root/$runtime/$file" > "$dir/$runtime/$file"
  if cmp -s "$root/$runtime/$file" "$dir/$runtime/$file"; then echo "the edit for $theorem changed nothing" >&2; return 1; fi
  translate "$dir" "$dir" > "$dir/log" 2>&1 || { cat "$dir/log" >&2; return 1; }
  holds "$dir" > "$dir/cases"
  grep -qx "$theorem false" "$dir/cases" || { echo "$theorem still holds of the broken code" >&2; return 1; }
  if compile "$dir" "${name}DeadlineSteps" "$proofs" > "$dir/log" 2>&1; then echo "accepted a break of $theorem" >&2; return 1; fi
  grep -qF ': error: (kernel)' "$dir/log" || { cat "$dir/log" >&2; return 1; }
  echo "REJECT $theorem"
}

# A commit in a `finally` forgets that the deadline ended the work before.
spawn reject late_result_is_refused fiber_runtime.c 's/osp_deadline_accepts_result\(fiber->expired, /osp_deadline_accepts_result(false, /'
# The end is not marked, so a clock that goes back takes it away.
spawn reject ended_stays_ended fiber_deadline.h 's/^  \*expired = true;$//'
# An accepted result is not marked.
spawn reject accepted_result_stays fiber_runtime.c 's/^  fiber->committed = true;$//'
# Every end of a `finally` closes all of them.
spawn reject finally_is_never_ended fiber_poll.h 's/osp_deadline_shields_after_leave\(f->shields\)/0/'
# A clock that cannot be read says that it is early.
spawn reject late_work_ends fiber_deadline.h 's/^#define FIBER_CLOCK_FAILED UINT64_MAX$/#define FIBER_CLOCK_FAILED 0/'
# The deadline passes a tick too soon.
spawn reject never_ended_early fiber_deadline.h 's/return fiber_ticks_now\(\) >= cutoff;/return fiber_ticks_now() + 1 >= cutoff;/'
# The poll stays off after a `finally`.
spawn reject skipped_poll_loses_nothing fiber_poll.h '/after_leave/,/^}/ s/osp_fiber_poll_armed = fiber_can_expire\(f\);//'
# A thread without a fiber is treated as if it had one.
spawn reject outside_a_fiber_nothing_ends fiber_runtime.c 's/if \(!fiber \|\| !fiber->timed\) return 1;/if (!fiber->timed) return 1;/'
await_all
