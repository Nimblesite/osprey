#!/usr/bin/env bash
# [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] Prove the deadline check on the IR that the release build's own command
# makes of fiber_runtime.c: the two functions cut out by name, translated as they are, nothing rewritten by hand.
#   deadline-release-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/deadline-release-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/release-ir.sh"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
release_ir "${OSPREY_PROOF_CLANG:-cc}" "$out/runtime.ll" bin/fiber_runtime.o
# translated MODULE FUNCTION...: these functions of the release IR as a Lean module.
translated() {
  local module=$1 name held=()
  shift
  for name in "$@"; do held+=("--func=$name"); done
  "$mlir_bin/llvm-extract" -S "${held[@]}" "$out/runtime.ll" -o "$out/$module.ll"
  import_ir "$out/$module.ll" "$out/emitted/$module.mlir"
  "$out/ir_lean" "$out/emitted/$module.mlir" "$module" --allow-declared > "$out/emitted/$module.lean"
  grep -m1 "Translated $# of $#" "$out/emitted/$module.lean"
}
translated EmittedFiberRelease fiber_deadline_reached fiber_deadline_from_budget
translated EmittedDeadlineCallsRt fiber_shield_enter fiber_shield_leave fiber_deadline_remaining_ms \
  fiber_deadline_expired fiber_commit_result fiber_deadline_from_budget
cd "$tools"
lake build LlvmSubset
lean_path=$(lake env printenv LEAN_PATH)
for pair in EmittedFiberRelease:EmittedDeadlineReached EmittedDeadlineCallsRt:EmittedDeadlineCalls; do
  module=${pair%:*} proof=${pair#*:}
  lake env lean -DwarningAsError=true --root="$out/emitted" -o "$out/emitted/$module.olean" "$out/emitted/$module.lean"
  LEAN_PATH="$out/emitted:$lean_path" lake env lean -DwarningAsError=true -o "$out/emitted/$proof.olean" "$proof.lean"
done
