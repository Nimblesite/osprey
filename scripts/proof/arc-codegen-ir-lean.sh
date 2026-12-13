#!/usr/bin/env bash
# [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] Prove the compiler's own `--memory=arc`
# LLVM IR for `single_owner.test.osp` (`foeName`, `pairUp`, `relabel`, and the closures and fold of `tagger`, `joiner`, `folded`):
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# and four compiler-bug LLVM IR mutants (missing retain, leak, double-release,
# early-release) must each lose their theorem in Lean's kernel.
#   arc-codegen-ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/arc-codegen-ir-lean"
tools="$root/src/toolchain/benchmarks/proof/tools"
program="$root/src/osprey/tests/regressions/ownership/single_owner.test.osp"
source "$root/scripts/proof/replay.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  "$mlir_bin/mlir-translate" --import-llvm "$ir" 2> /dev/null | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedArcCodegenMod relabel foe pairUp span elements lastUses paths pick wrapped literals errors find divide borrows takes detailed told verdict updates wide stores linkText heldText missing tagger joiner folded > "$dir/EmittedArcCodegenMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArcCodegenMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArcCodegenMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedArcCodegenMod.olean" "$dir/EmittedArcCodegenMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 33 of ' "$out/emitted/EmittedArcCodegenMod.lean"
prove_module "$out/emitted" EmittedArcCodegen
prove_module "$out/emitted" EmittedArcCodegenStrings

export_and_replay() {
  local module=$1 name=$2 axioms=$3
  LEAN_PATH="$out/emitted:$lean_path" "$exporter" "$module" -- "$module.$name" > "$out/emitted/$name.ndjson"
  replay "$name.ndjson" "$module.$name" "$axioms" "$out/emitted"
}

for name in compiledArcFoeNameLedger compiledArcPairUpLedger compiledArcRelabelLedger; do
  spawn export_and_replay EmittedArcCodegen "$name" "propext, Quot.sound"
done
spawn export_and_replay EmittedArcCodegen compiledArcFoeNameOrder "none"
for name in compiledArcSpans compiledArcSpanDot compiledArcElements compiledArcLastUses \
  compiledArcPickZero compiledArcPickNonZero compiledArcWrappedZero compiledArcWrappedNonZero \
  compiledArcPaths compiledArcLiterals compiledArcFindZero compiledArcDivideZero compiledArcErrors \
  compiledArcBorrows compiledArcFoe compiledArcFoeBox compiledArcVerdictZero compiledArcToldZero \
  compiledArcDetailedZero compiledArcTakes compiledArcWide compiledArcUpdates compiledArcStoresZero \
  compiledArcLinkTextSolo compiledArcHeldText compiledArcMissingZero compiledArcMissingKeptZero \
  compiledArcMissingKeptPos compiledArcJoinerMoves compiledArcTaggerMoves compiledArcFoldedZero \
  compiledArcFoldedThree; do
  spawn export_and_replay EmittedArcCodegenStrings "$name" "none"
done
for name in compiledArcSpansLedger compiledArcElementsLedger compiledArcLastUsesLedger \
  compiledArcPathsLedger compiledArcLiteralsLedger compiledArcErrorsLedger compiledArcBorrowsLedger \
  compiledArcTakesLedger compiledArcUpdatesLedger compiledArcStoresLedger compiledArcMissingKeptLedger \
  compiledArcJoinerLedger compiledArcTaggerLedger compiledArcFoldedLedger; do
  spawn export_and_replay EmittedArcCodegenStrings "$name" "propext, Quot.sound"
done
await_all

# Mutate `foeName` or `spans` in the compiler's `--memory=arc` IR to inject ARC bugs.
arc_mutation() {
  awk -v fault="$1" '
    /^define / {in_fn = /@foeName\(/; in_spans = /@spans\(/}
    in_fn && fault == "missing-retain" && /call void @osp_retain\(/ {changed++; next}
    in_fn && fault == "leak-release" && /call void @osp_release\(/ {changed++; next}
    in_fn && fault == "double-release" && /call void @osp_release\(/ {changed++; print; print; next}
    in_fn && fault == "early-release" && /call void @osp_retain\(/ {retain = $0; next}
    in_fn && fault == "early-release" && /call void @osp_release\(/ {changed++; print; print retain; next}
    in_spans && fault == "spans-leak-release" && !changed && /call void @osp_release\(/ {changed=1; next}
    {print}
    END {exit changed != 1}
  ' "$2" > "$3"
}

reject() {
  local fault=$1 module=$2 theorem=$3 dir="$out/mutations/$1"
  arc_mutation "$fault" "$out/emitted.ll" "$dir.ll"
  translate "$dir.ll" "$dir"
  if prove_module "$dir" "$module" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  kernel_rejected_at "$module.lean" "$theorem" "$dir/proof.log" || return 1
  echo "REJECT $fault at $theorem"
}

reject missing-retain EmittedArcCodegen compiledArcFoeName
reject leak-release EmittedArcCodegen compiledArcFoeName
reject double-release EmittedArcCodegen compiledArcFoeName
reject early-release EmittedArcCodegen compiledArcFoeName
reject spans-leak-release EmittedArcCodegenStrings compiledArcSpans
