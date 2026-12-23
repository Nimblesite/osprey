#!/usr/bin/env bash
# [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] Prove the compiler's own `--memory=arc`
# LLVM IR for `single_owner.test.osp` (`foeName`, `pairUp`, `relabel`, and the closures and fold of `tagger`, `joiner`, `folded`, and the ledger of `closures`):
#   osprey --llvm --memory=arc -> mlir-translate | mlir-opt -> ir_lean -> Lean
# Every theorem is replayed in Osprey's proof kernel across gc, arc and wasm32,
# and compiler-bug LLVM IR mutants (a missing retain, a leak, a double release, an
# early release and a release of a borrowed record) must each lose their theorem in
# Lean's kernel.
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
  "$out/ir_lean" "$dir/emitted.mlir" EmittedArcCodegenMod relabel foe pairUp span elements lastUses paths pick wrapped literals errors find divide borrows takes detailed told verdict updates wide stores linkText heldText missing tagger joiner folded closures pickOne runWith returned nameWhen boxOf grown gather choose vetted deepest reasonOf partsOfWholes partsOnOnePath > "$dir/EmittedArcCodegenMod.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArcCodegenMod.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedArcCodegenMod.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedArcCodegenMod.olean" "$dir/EmittedArcCodegenMod.lean"
}

prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 46 of ' "$out/emitted/EmittedArcCodegenMod.lean"
spawn prove_module "$out/emitted" EmittedArcCodegen
spawn prove_module "$out/emitted" EmittedArcCodegenStrings
await_all

# Schedule the six heaviest reduction theorems solo first (with gc/arc/wasm in
# parallel) so they keep minimal GC live heaps and never serialize behind one
# another; batch the remaining fast theorems to amortize lean4export & loading.
for name in compiledArcUpdates compiledArcTakes compiledArcStoresZero \
  compiledArcBorrows compiledArcPaths compiledArcErrors; do
  spawn export_and_replay_batch "$out/emitted" EmittedArcCodegenStrings "$name" \
    "EmittedArcCodegenStrings.$name=none"
done

arc_specs=()
for name in compiledArcFoeNameLedger compiledArcPairUpLedger compiledArcRelabelLedger compiledArcClosuresLedger; do
  arc_specs+=("EmittedArcCodegen.$name=propext, Quot.sound")
done
arc_specs+=("EmittedArcCodegen.compiledArcFoeNameOrder=none" "EmittedArcCodegen.compiledArcToldOrder=none")
spawn export_and_replay_batch "$out/emitted" EmittedArcCodegen EmittedArcCodegen "${arc_specs[@]}"

arc_string_none=()
for name in compiledArcSpans compiledArcSpanDot compiledArcElements compiledArcLastUses \
  compiledArcPickZero compiledArcPickNonZero compiledArcWrappedZero compiledArcWrappedNonZero \
  compiledArcLiterals compiledArcFindZero compiledArcDivideZero \
  compiledArcFoe compiledArcFoeBox compiledArcVerdictZero compiledArcToldZero \
  compiledArcDetailedZero compiledArcWide \
  compiledArcLinkTextSolo compiledArcHeldText compiledArcMissingZero compiledArcMissingKeptZero \
  compiledArcMissingKeptPos compiledArcJoinerMoves compiledArcTaggerMoves compiledArcFoldedZero \
  compiledArcFoldedThree compiledArcGatherThree compiledArcGrown compiledArcPickOneTrue compiledArcPickOneFalse \
  compiledArcPartsOfWholes compiledArcPartsOnOnePath; do
  arc_string_none+=("EmittedArcCodegenStrings.$name=none")
done
arc_string_ledger=()
for name in compiledArcSpansLedger compiledArcElementsLedger compiledArcLastUsesLedger \
  compiledArcPathsLedger compiledArcLiteralsLedger compiledArcErrorsLedger compiledArcBorrowsLedger \
  compiledArcTakesLedger compiledArcUpdatesLedger compiledArcStoresLedger compiledArcMissingKeptLedger \
  compiledArcJoinerLedger compiledArcTaggerLedger compiledArcFoldedLedger \
  compiledArcPickOneLedger compiledArcNameWhenLedger compiledArcBoxOfLedger \
  compiledArcRunWithLedger compiledArcReturnedLedger compiledArcAccumulatorLedger \
  compiledArcPartsOfWholesLedger compiledArcPartsOnOnePathLedger; do
  arc_string_ledger+=("EmittedArcCodegenStrings.$name=propext, Quot.sound")
done
spawn_replay_chunks "$out/emitted" EmittedArcCodegenStrings EmittedArcCodegenStrings.none 13 "${arc_string_none[@]}"
spawn_replay_chunks "$out/emitted" EmittedArcCodegenStrings EmittedArcCodegenStrings.ledger 7 "${arc_string_ledger[@]}"
await_all

# Mutate the compiler's `--memory=arc` IR to inject ARC bugs: in `foeName` and
# `relabel`, which borrow their record, in `updates`, which lends `relabel` one and
# must then release it, in `partsOfWholes`, which does so for `foeName`, in `told`,
# which owns one and reads a field out of it, or in `spans`.
arc_mutation() {
  awk -v fault="$1" '
    /^define / {in_lent = /@foeName\(/; in_owned = /@told\(/; in_spans = /@spans\(/
      in_relabel = /@relabel\(/; in_lender = /@updates\(/; in_wholes = /@partsOfWholes\(/}
    in_lent && fault == "lent-missing-retain" && /call void @osp_retain\(/ {changed++; next}
    in_lent && fault == "lent-release" && /^  ret / {changed++; print "  call void @osp_release(i8* %$p0)"}
    in_relabel && fault == "relabel-lent-release" && /^  ret / {changed++; print "  call void @osp_release(i8* %$p0)"}
    in_lender && fault == "lender-leak" && /call i8\* @relabel\(/ {lent++}
    in_lender && fault == "lender-leak" && lent == 1 && /call void @osp_release\(/ && ++released == 2 {changed++; next}
    in_wholes && fault == "foe-lender-leak" && /load i8\*, i8\*\* %arc\.s0$/ {lent = $1}
    in_wholes && fault == "foe-lender-leak" && lent && index($0, "@osp_release(i8* " lent ")") {changed++; next}
    in_owned && fault == "missing-retain" && /call void @osp_retain\(/ {changed++; next}
    in_owned && fault == "leak-release" && /call void @osp_release\(/ {changed++; next}
    in_owned && fault == "double-release" && /call void @osp_release\(/ {changed++; print; print; next}
    in_owned && fault == "early-release" && /call void @osp_retain\(/ {retain = $0; next}
    in_owned && fault == "early-release" && /call void @osp_release\(/ {changed++; print; print retain; next}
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

spawn reject lent-missing-retain EmittedArcCodegen compiledArcFoeName
spawn reject lent-release EmittedArcCodegen compiledArcFoeName
spawn reject relabel-lent-release EmittedArcCodegen compiledArcRelabel
spawn reject lender-leak EmittedArcCodegenStrings compiledArcUpdates
spawn reject foe-lender-leak EmittedArcCodegenStrings compiledArcPartsOfWholes
spawn reject missing-retain EmittedArcCodegenStrings compiledArcToldZero
spawn reject leak-release EmittedArcCodegenStrings compiledArcToldZero
spawn reject double-release EmittedArcCodegenStrings compiledArcToldZero
spawn reject early-release EmittedArcCodegenStrings compiledArcToldZero
spawn reject spans-leak-release EmittedArcCodegenStrings compiledArcSpans
await_all
