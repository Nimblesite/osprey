#!/usr/bin/env bash
# [IR-LEAN] Prove theorems about the code the compiler emitted, through the
# IR to Lean framework: the compiler's LLVM IR, LLVM's own importer to MLIR,
# the @osprey/xdsl reader, and the LlvmSubset semantics in Lean. Every theorem
# is replayed in Osprey's proof kernel under each backend, and each broken
# version of the emitted code must lose its theorem.
#   [IR_LEAN_PART=proofs|mutants] ir-lean.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/ir-lean"
part=${IR_LEAN_PART:-all}
case "$part" in
  all|proofs) ;;
  mutants) out="$out-mutants" ;;
  *) printf 'Unknown ownership proof part: %s\n' "$part" >&2; exit 2 ;;
esac
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
program="$root/src/osprey/tests/regressions/ownership/single_owner.test.osp"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$program" --llvm --memory=ownership > "$out/emitted.ll"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
cd "$tools"
lake build LlvmSubset lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)
# One variant of the emitted code, from LLVM IR to a checked Lean module.
translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  clang -Wno-override-module -c -x ir "$ir" -o /dev/null
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" Emitted 'grow$mono' 'growWhen$mono' 'keep$mono' relabel foe pairUp span elements lastUses paths pick wrapped literals errors find divide borrows takes detailed told verdict updates wide stores linkText heldText missing tagger joiner folded closures pickOne runWith returned nameWhen boxOf choose vetted verdictOf captures deepest reasonOf partsOfWholes partsOnOnePath __closure_fn_ osp.CursorMath.outside.i64 > "$dir/Emitted.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/Emitted.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/Emitted.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/Emitted.olean" "$dir/Emitted.lean"
}
prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }
if [[ $part != mutants ]]; then
  translate "$out/emitted.ll" "$out/emitted"
  grep -m1 'Translated' "$out/emitted/Emitted.lean"
  spawn prove_module "$out/emitted" EmittedOwnership
  spawn prove_module "$out/emitted" OwnershipRecord
  spawn prove_module "$out/emitted" EmittedOwnershipStrings
  await_all
  # Schedule the eight heaviest reduction theorems solo first (gc/arc/wasm in
  # parallel per theorem) to keep GC heaps small and maximize core utilization.
  for name in compiledClosures compiledReturned compiledUpdates compiledTakes \
    compiledStoresZero compiledBorrows compiledPaths compiledErrors; do
    spawn export_and_replay_batch "$out/emitted" EmittedOwnershipStrings "$name" \
      "EmittedOwnershipStrings.$name=none"
  done
  spawn export_and_replay_batch "$out/emitted" OwnershipRecord OwnershipRecord \
    "OwnershipRecord.compiledIdentity=none" \
    "OwnershipRecord.compiledFieldTransfer=none"
  # The functions that answer, and the general theorem that says what their answers took.
  spawn export_and_replay_batch "$out/emitted" EmittedOwnership EmittedOwnership \
    "LlvmSubset.run_follows_ledger=propext, Quot.sound" \
    "OwnershipLedger.nothing_after_free=propext, Quot.sound" \
    "EmittedOwnership.growScalar=propext, Quot.sound" \
    "EmittedOwnership.growManaged=propext, Quot.sound" \
    "EmittedOwnership.growWhen=propext, Quot.sound"
  strings_none=()
  for name in compiledSpans compiledSpanDot compiledElements compiledLastUses \
    compiledPickZero compiledPickNonZero compiledWrappedZero compiledWrappedNonZero \
    compiledLiterals compiledFindZero compiledDivideZero \
    compiledFoe compiledFoeBox compiledVerdictZero compiledToldZero \
    compiledDetailedZero compiledWide \
    compiledLinkTextSolo compiledHeldText compiledMissingZero compiledMissingKeptZero \
    compiledMissingKeptPos compiledPairUpOwned compiledJoinerMoves compiledTaggerMoves \
    compiledFoldedZero compiledFoldedThree compiledPickOneTrue compiledPickOneFalse \
    compiledPartsOfWholes compiledPartsOnOnePath \
    compiledRunWith compiledNameWhenTaken compiledNameWhenNot compiledBoxOfSmall \
    compiledBoxOfTaken compiledChooseGiven compiledChooseBuilt compiledVettedSuccess compiledVettedError \
    compiledReasonOfHalted compiledReasonOfPassed compiledVerdictOf compiledCaptures; do
    strings_none+=("EmittedOwnershipStrings.$name=none")
  done
  spawn_replay_chunks "$out/emitted" EmittedOwnershipStrings EmittedOwnershipStrings.none 12 "${strings_none[@]}"
  await_all
fi
[[ $part != proofs ]] || exit 0

reject_module() {
  local fault=$1 module=$2 dir="$out/mutations/$1"
  shift 2
  translate "$dir.ll" "$dir"
  if prove_module "$dir" "$module" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at "$module.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}
source "$root/scripts/proof/ownership-record.sh"
# A ledger that lets a freed allocation be read, or freed again, must lose the
# theorem that rules it out.
reject_ledger() {
  local fault=$1 edit=$2 theorem=$3 file="$out/mutations/ledger-$1.lean"
  mutate_lean OwnershipLedger.lean "$edit" "$file"
  if lake env lean "$file" > "$out/mutations/ledger-$fault.log" 2>&1; then
    echo "accepted ledger mutation $fault" >&2
    return 1
  fi
  rejected_at "$file" "$theorem" "$out/mutations/ledger-$fault.log" ': error' || return 1
  echo "REJECT ledger $fault at $theorem"
}
spawn reject_ledger read-after-free 's/if c.live && c.owners.contains slot then some c else none/some c/' dead_refuses
spawn reject_ledger double-free 's/if c = owned owner then \(some {.*}\) else none/\1/' dead_refuses
await_all
# Each mutant is valid LLVM IR in the supported subset. It must reach the
# theorem and be refused there by Lean's kernel.
check_record_update
for fault in leak double-free early-free managed-double-free stale-phi; do
  grow_mutation "$fault" "$out/emitted.ll" "$out/mutations/$fault.ll"
  case $fault in
    stale-phi) theorem=growWhen ;;
    managed-*) theorem=growManaged ;;
    *) theorem=growScalar ;;
  esac
  spawn reject_module "$fault" EmittedOwnership "$theorem"
done
# Drop the first free of a function.
drop_free() {
  awk -v name="@$1(" '
    /^define / {in_fn = index($0, name)}
    in_fn && !changed && /call void @osp_ownership_free\(/ {changed=1; next}
    {print}
    END {exit changed != 1}
  ' "$out/emitted.ll" > "$out/mutations/$1-leak.ll"
}
drop_free spans
spawn reject_module spans-leak EmittedOwnershipStrings compiledSpans
drop_free boxOf
spawn reject_module boxOf-leak EmittedOwnershipStrings compiledBoxOfSmall
drop_free vetted
spawn reject_module vetted-leak EmittedOwnershipStrings compiledVettedError
await_all

