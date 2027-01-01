#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] [CANCEL-FINALLY] Prove what a deadline may end on the IR that the release build's own
# command for bin/fiber_runtime.o makes for one system: six functions cut out by name, translated as they are. Osprey's kernel
# replays the theorem, which has to be false once any of the functions does nothing but give one answer. Then the theorem gets
# broken copies of the C, each of which makes a case of it false and is refused by Lean.
#   deadline-release-ir-lean.sh <osprey> <linux|windows>
# The proofs are EmittedLinuxDeadline.lean and EmittedWindowsDeadline.lean.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
system=${2:?linux or windows}
out="$root/target/proof/deadline-$system-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
take_part "${DEADLINE_RELEASE_PART:-all}"
source "$root/scripts/proof/release-ir.sh"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
functions=(fiber_continue_as fiber_shield_enter fiber_shield_leave fiber_deadline_reached fiber_deadline_expired fiber_commit_result)
mkdir -p "$out/emitted" "$out/broken"
ensure_ir_lean "$1" "$out/ir_lean"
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

# holds DIR: each case of the theorem, run on the code in DIR.
holds() { LEAN_PATH="$1:$lean_path" lean --run "${name}DeadlineCases.lean"; }

if [[ $part != mutants ]]; then
  translate "$out/emitted"
  grep -q "$clock" "$out/emitted/$module.lean"
  compile "$out/emitted" "${name}DeadlineSteps" "$proofs"
  holds "$out/emitted" | tee "$out/cases"
  if grep -q ' false$' "$out/cases"; then echo "a case is false of the shipped code, or the theorem holds of useless code" >&2; exit 1; fi

  export_and_replay_batch "$out/emitted" "$proofs" "$proofs" "${name}Deadline.deadline_ends_exactly_the_late_work=propext, Quot.sound"
fi

if [[ $part != proofs ]]; then
# reject CASE FILE EDIT: with this mistake in the C, the theorem is false for the case and Lean refuses the proof.
reject() {
  local case=$1 file=$2 edit=$3 dir="$out/broken/$1" runtime=src/toolchain/compiler/runtime
  mkdir -p "$dir/$(dirname "$runtime")"
  cp -R "$root/$runtime" "$dir/$(dirname "$runtime")"
  sed -E "$edit" "$root/$runtime/$file" > "$dir/$runtime/$file"
  if cmp -s "$root/$runtime/$file" "$dir/$runtime/$file"; then echo "the edit for $case changed nothing" >&2; return 1; fi
  translate "$dir" "$dir" > "$dir/log" 2>&1 || { cat "$dir/log" >&2; return 1; }
  holds "$dir" > "$dir/cases"
  grep -qx "$case false" "$dir/cases" || { echo "$case still holds of the broken code" >&2; return 1; }
  if compile "$dir" "${name}DeadlineSteps" "$proofs" > "$dir/log" 2>&1; then echo "accepted a break of $case" >&2; return 1; fi
  grep -qF ': error: (kernel)' "$dir/log" || { cat "$dir/log" >&2; return 1; }
  echo "REJECT $case"
}

# A commit in a `finally` forgets that the deadline ended the work before.
spawn reject result_after_the_end fiber_runtime.c 's/osp_deadline_accepts_result\(fiber->expired, /osp_deadline_accepts_result(false, /'
# The end is not marked, so a clock that goes back takes it away.
spawn reject end_is_kept fiber_deadline.h 's/^  \*expired = true;$//'
# An accepted result is not marked.
spawn reject result_is_kept fiber_runtime.c 's/^  fiber->committed = true;$//'
# Every end of a `finally` closes all of them.
spawn reject inside_a_finally fiber_poll.h 's/osp_deadline_shields_after_leave\(f->shields\)/0/'
# A clock that cannot be read says that it is early.
spawn reject clock_that_fails fiber_deadline.h 's/^#define FIBER_CLOCK_FAILED UINT64_MAX$/#define FIBER_CLOCK_FAILED 0/'
# The deadline passes a tick too soon.
spawn reject before_the_cutoff fiber_deadline.h 's/return fiber_ticks_now\(\) >= cutoff;/return fiber_ticks_now() + 1 >= cutoff;/'
# The poll stays off after a `finally`.
spawn reject after_a_finally fiber_poll.h '/after_leave/,/^}/ s/osp_fiber_poll_armed = fiber_can_expire\(f\);//'
# A thread without a fiber is treated as if it had one.
spawn reject outside_a_fiber fiber_runtime.c 's/if \(!fiber \|\| !fiber->timed\) return 1;/if (!fiber->timed) return 1;/'
await_all
fi
