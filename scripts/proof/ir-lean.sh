#!/usr/bin/env bash
# [IR-LEAN] Prove theorems about the code the compiler emitted, through the
# IR to Lean framework: the compiler's LLVM IR, LLVM's own importer to MLIR,
# the @osprey/xdsl reader, and the LlvmSubset semantics in Lean. Every theorem
# is replayed in Osprey's proof kernel under each backend, and each broken
# version of the emitted code must lose its theorem.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/ir-lean"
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
  "$out/ir_lean" "$dir/emitted.mlir" Emitted 'grow$mono' 'growWhen$mono' 'keep$mono' relabel foe pairUp span elements lastUses paths pick wrapped literals errors find divide borrows takes detailed told verdict updates wide stores linkText heldText missing tagger joiner folded closures pickOne runWith returned nameWhen boxOf deepest reasonOf partsOfWholes partsOnOnePath __closure_fn_ > "$dir/Emitted.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/Emitted.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/Emitted.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/Emitted.olean" "$dir/Emitted.lean"
}
prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"; }
translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated' "$out/emitted/Emitted.lean"
spawn prove_module "$out/emitted" EmittedOwnership
spawn prove_module "$out/emitted" OwnershipRecord
spawn prove_module "$out/emitted" EmittedOwnershipStrings
await_all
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
# Schedule the six heaviest reduction theorems solo first (gc/arc/wasm in
# parallel per theorem) to keep GC heaps small and maximize core utilization.
for name in compiledUpdates compiledTakes compiledStoresZero \
  compiledBorrows compiledPaths compiledErrors; do
  spawn export_and_replay_batch "$out/emitted" EmittedOwnershipStrings "$name" \
    "EmittedOwnershipStrings.$name=none"
done
spawn export_and_replay_batch "$out/emitted" OwnershipRecord OwnershipRecord \
  "OwnershipRecord.compiledIdentity=none" \
  "OwnershipRecord.compiledFieldTransfer=none"
soundness_specs=()
for name in balanced_owner_frame_succeeds omitted_owner_frame_pop_faults \
  valid_slots_owner_frame_succeeds oob_slots_owner_frame_faults wrong_lifo_owner_frame_pop_faults \
  empty_list_is_immortal_singleton reuse_sealed_builder_faults \
  builder_push_of_latches_managed_and_owns_elem drop_zero_retains_and_aliases_source \
  view_read_after_source_release_faults_uaf append_empty_singleton_twice_succeeds \
  builder_push_mismatched_managed_faults \
  store_narrow_inside_wide_invalidates_wide store_wide_over_narrow_invalidates_narrow \
  store_adjacent_i8_preserves_neighbor \
  sprintf_i64_min_and_concat sprintf_i64_small_buf_faults_oob sprintf_bad_format_faults \
  concat_parts_freed_part_faults_uaf view_into_alias_and_release_succeeds \
  view_into_small_dst_faults_oob str_compare_and_len_sound; do
  soundness_specs+=("LlvmSubset.$name=none")
done
spawn_replay_chunks "$out/emitted" LlvmSubset.Soundness LlvmSubset.Soundness 20 "${soundness_specs[@]}"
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
  compiledClosures compiledReturned compiledRunWith compiledNameWhenTaken \
  compiledNameWhenNot compiledBoxOfSmall compiledBoxOfTaken; do
  strings_none+=("EmittedOwnershipStrings.$name=none")
done
spawn_replay_chunks "$out/emitted" EmittedOwnershipStrings EmittedOwnershipStrings.none 12 "${strings_none[@]}"
await_all
# Semantics mutants [IR-LEAN-SOUNDNESS]: breaking a guard, frame pop check,
# builder seal consumption, view source liveness, sprintf size check or string
# part liveness check must fail Soundness.lean.
reject_semantics() {
  local fault=$1 file=$2 edit=$3 theorem=$4 dir="$out/mutations/sem-$1"
  rm -rf "$dir" && mkdir -p "$dir/LlvmSubset"
  ln -sf "$tools/.lake/build/lib/lean/LlvmSubset/"*.olean "$dir/LlvmSubset/"
  mutate_lean "LlvmSubset/$file" "$edit" "$dir/LlvmSubset/$file"
  # The broken module, then every module that imports it.
  local module from=
  rm -f "$dir/LlvmSubset/Soundness.olean"
  for module in Runtime StringRuntime Compute Exec; do
    if [[ $module.lean == "$file" ]]; then from=$dir; elif [[ -n $from ]]; then from=$tools; else continue; fi
    rm -f "$dir/LlvmSubset/$module.olean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$from" -o "$dir/LlvmSubset/$module.olean" "$from/LlvmSubset/$module.lean"
  done
  if LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$tools" -o "$dir/LlvmSubset/Soundness.olean" LlvmSubset/Soundness.lean > "$dir/proof.log" 2>&1; then
    echo "accepted semantics mutant $fault" >&2
    return 1
  fi
  rejected_at "LlvmSubset/Soundness.lean" "$theorem" "$dir/proof.log" ': error' || return 1
  echo "REJECT $fault at $theorem"
}
spawn reject_semantics drop-frame-pop-check Exec.lean 's/requireFrames entryFrames/let _ := entryFrames; pure ()/' omitted_owner_frame_pop_faults
spawn reject_semantics drop-builder-seal-kill Runtime.lean 's/killBlk builder/pure ()/' reuse_sealed_builder_faults
spawn reject_semantics drop-view-source-live Runtime.lean 's/let srcBlk ← liveBlk .useAfterFree backing/let srcBlk ← (fun s => match getBlk s.mem backing with | some b => .ok (b, s) | none => .error .badPointer)/; s/touch backing srcBlk.cells srcBlk.obj/pure ()/' view_read_after_source_release_faults_uaf
spawn reject_semantics drop-sprintf-size-guard StringRuntime.lean 's/if Nat.ble need blk.size then/if let _ := need; true then/' sprintf_i64_small_buf_faults_oob
spawn reject_semantics drop-view-into-size-guard StringRuntime.lean 's/!(Nat.ble 56 dstBlk.size)/!(Nat.ble 0 dstBlk.size)/' view_into_small_dst_faults_oob
await_all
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
await_all

