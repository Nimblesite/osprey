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
  "$mlir_bin/mlir-translate" --import-llvm "$ir" | "$mlir_bin/mlir-opt" --mlir-print-op-generic > "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" Emitted 'grow$mono' 'growWhen$mono' 'keep$mono' relabel foe pairUp span elements lastUses paths pick wrapped literals errors find divide borrows takes detailed told verdict updates wide stores linkText heldText missing tagger joiner folded closures pickOne runWith returned nameWhen boxOf deepest reasonOf partsOfWholes partsOnOnePath > "$dir/Emitted.lean"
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
  "OwnershipRecord.compiledRelabelLedger=propext, Quot.sound" \
  "OwnershipRecord.compiledIdentity=none" \
  "OwnershipRecord.compiledFieldTransfer=none"
spawn export_and_replay_batch "$out/emitted" LlvmSubset LlvmSubset \
  "LlvmSubset.run_follows_ledger=propext, Quot.sound"
soundness_specs=()
for name in srem_i8_min_neg1_is_ub srem_i64_zero_is_ub srem_i8_normal \
  shl_i8_at_width_is_poison lshr_i8_at_width_is_poison ashr_i8_at_width_is_poison \
  smax_i8_wraps_signed_operands smin_i8_wraps_signed_operands \
  sadd_sat_i8_wraps_signed_operands sadd_sat_i8_clamps_high sadd_sat_i8_clamps_low \
  zext_i1_neg1_is_one sext_i8_255_is_neg1 evalOvf_i8_wraps_operands evalOvf_i8_overflows \
  evalOvf_ssub_i72_wide compare_slt_i8_wraps_operands compare_eq_i8_wraps_operands \
  balanced_owner_frame_succeeds omitted_owner_frame_pop_faults \
  valid_slots_owner_frame_succeeds oob_slots_owner_frame_faults wrong_lifo_owner_frame_pop_faults \
  empty_list_is_immortal_singleton reuse_sealed_builder_faults \
  builder_push_of_latches_managed_and_owns_elem drop_zero_retains_and_aliases_source \
  view_read_after_source_release_faults_uaf append_empty_singleton_twice_succeeds \
  builder_push_mismatched_managed_faults \
  store_narrow_inside_wide_invalidates_wide store_wide_over_narrow_invalidates_narrow \
  store_adjacent_i8_preserves_neighbor \
  fcmp_oeq_pos_neg_zero fcmp_oeq_nan_false fcmp_oeq_nonzero_false \
  frem_pos_exact frem_neg_preserves_sign frem_by_zero_is_nan frem_exact_multiple_neg_zero \
  frem_inf_divisor_keeps_dividend frem_neg_inf_divisor_keeps_neg_dividend frem_inf_dividend_is_nan \
  frem_subnormal_exact frem_normal_to_subnormal_exact frem_huge_over_min_subnormal_zero \
  umax_i8_unsigned_wraps umin_i8_unsigned_wraps \
  sprintf_i64_min_and_concat sprintf_i64_small_buf_faults_oob sprintf_bad_format_faults \
  concat_parts_freed_part_faults_uaf view_into_alias_and_release_succeeds \
  view_into_small_dst_faults_oob str_compare_and_len_sound; do
  soundness_specs+=("LlvmSubset.$name=none")
done
spawn_replay_chunks "$out/emitted" LlvmSubset.Soundness LlvmSubset.Soundness 20 "${soundness_specs[@]}"
arith_specs=()
for name in quotientPrefix_eq_div quotientAt_eq_div truncatedQuotient_eq_tdiv \
  truncatedRem_eq_tmod parityFast_eq_emod2 fastBmod_eq_bmod; do
  arith_specs+=("LlvmSubset.$name=propext, Quot.sound")
done
for name in subPrefix_eq_sub natSubAt_eq_sub subNatNatFast_eq \
  signedAddFast_eq_add signedSubFast_eq_sub signedAdd_eq_add \
  intLe_iff intLt_iff; do
  arith_specs+=("LlvmSubset.$name=propext")
done
spawn export_and_replay_batch "$out/emitted" LlvmSubset.Arithmetic LlvmSubset.Arithmetic "${arith_specs[@]}"
spawn export_and_replay_batch "$out/emitted" EmittedOwnership EmittedOwnership \
  "EmittedOwnership.growScalar=none" \
  "EmittedOwnership.growManaged=none" \
  "EmittedOwnership.growWhen=none"
strings_none=()
for name in compiledSpans compiledSpanDot compiledElements compiledLastUses \
  compiledPickZero compiledPickNonZero compiledWrappedZero compiledWrappedNonZero \
  compiledLiterals compiledFindZero compiledDivideZero \
  compiledFoe compiledFoeBox compiledVerdictZero compiledToldZero \
  compiledDetailedZero compiledWide \
  compiledLinkTextSolo compiledHeldText compiledMissingZero compiledMissingKeptZero \
  compiledMissingKeptPos compiledPairUpOwned compiledJoinerMoves compiledTaggerMoves \
  compiledFoldedZero compiledFoldedThree compiledPickOneTrue compiledPickOneFalse \
  compiledPartsOfWholes compiledPartsOnOnePath; do
  strings_none+=("EmittedOwnershipStrings.$name=none")
done
strings_ledger=()
for name in compiledSpansLedger compiledElementsLedger compiledLastUsesLedger \
  compiledPathsLedger compiledLiteralsLedger compiledErrorsLedger compiledBorrowsLedger \
  compiledTakesLedger compiledUpdatesLedger compiledStoresLedger compiledMissingKeptLedger \
  compiledJoinerLedger compiledTaggerLedger compiledFoldedLedger compiledClosuresLedger \
  compiledPickOneLedger compiledNameWhenLedger compiledBoxOfLedger compiledRunWithLedger \
  compiledReturnedLedger compiledPartsOfWholesLedger compiledPartsOnOnePathLedger; do
  strings_ledger+=("EmittedOwnershipStrings.$name=propext, Quot.sound")
done
spawn_replay_chunks "$out/emitted" EmittedOwnershipStrings EmittedOwnershipStrings.none 12 "${strings_none[@]}"
spawn_replay_chunks "$out/emitted" EmittedOwnershipStrings EmittedOwnershipStrings.ledger 6 "${strings_ledger[@]}"
await_all
# Semantics mutants [IR-LEAN-SOUNDNESS]: breaking a guard, frame pop check,
# builder seal consumption, view source liveness, sprintf size check or string
# part liveness check must fail Soundness.lean.
reject_semantics() {
  local fault=$1 file=$2 edit=$3 theorem=$4 dir="$out/mutations/sem-$1"
  rm -rf "$dir" && mkdir -p "$dir/LlvmSubset"
  ln -sf "$tools/.lake/build/lib/lean/LlvmSubset/"*.olean "$dir/LlvmSubset/"
  mutate_lean "LlvmSubset/$file" "$edit" "$dir/LlvmSubset/$file"
  if [[ $file == Runtime.lean ]]; then
    rm -f "$dir/LlvmSubset/Runtime.olean" "$dir/LlvmSubset/StringRuntime.olean" "$dir/LlvmSubset/Exec.olean" "$dir/LlvmSubset/Soundness.olean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$dir" -o "$dir/LlvmSubset/Runtime.olean" "$dir/LlvmSubset/Runtime.lean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$tools" -o "$dir/LlvmSubset/StringRuntime.olean" LlvmSubset/StringRuntime.lean
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$tools" -o "$dir/LlvmSubset/Exec.olean" LlvmSubset/Exec.lean
  elif [[ $file == StringRuntime.lean ]]; then
    rm -f "$dir/LlvmSubset/StringRuntime.olean" "$dir/LlvmSubset/Exec.olean" "$dir/LlvmSubset/Soundness.olean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$dir" -o "$dir/LlvmSubset/StringRuntime.olean" "$dir/LlvmSubset/StringRuntime.lean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$tools" -o "$dir/LlvmSubset/Exec.olean" LlvmSubset/Exec.lean
  else
    rm -f "$dir/LlvmSubset/Exec.olean" "$dir/LlvmSubset/Soundness.olean"
    LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$dir" -o "$dir/LlvmSubset/Exec.olean" "$dir/LlvmSubset/Exec.lean"
  fi
  if LEAN_PATH="$dir:$lean_path" lean -DwarningAsError=true --root="$tools" -o "$dir/LlvmSubset/Soundness.olean" LlvmSubset/Soundness.lean > "$dir/proof.log" 2>&1; then
    echo "accepted semantics mutant $fault" >&2
    return 1
  fi
  rejected_at "LlvmSubset/Soundness.lean" "$theorem" "$dir/proof.log" ': error' || return 1
  echo "REJECT $fault at $theorem"
}
spawn reject_semantics drop-srem-min-guard Exec.lean 's/if intEq b 0 || (intEq a (Int.negOfNat (2 \^ (bits - 1))) && intEq b (-1)) then/if intEq b 0 then/' srem_i8_min_neg1_is_ub
spawn reject_semantics drop-frame-pop-check Exec.lean 's/requireFrames entryFrames/let _ := entryFrames; pure ()/' omitted_owner_frame_pop_faults
spawn reject_semantics drop-builder-seal-kill Runtime.lean 's/killBlk builder/pure ()/' reuse_sealed_builder_faults
spawn reject_semantics drop-view-source-live Runtime.lean 's/let srcBlk ← liveBlk .useAfterFree backing/let srcBlk ← (fun s => match getBlk s.mem backing with | some b => .ok (b, s) | none => .error .badPointer)/; s/touch backing srcBlk.cells srcBlk.obj/pure ()/' view_read_after_source_release_faults_uaf
spawn reject_semantics drop-sprintf-size-guard StringRuntime.lean 's/if Nat.ble need blk.size then/if let _ := need; true then/' sprintf_i64_small_buf_faults_oob
spawn reject_semantics drop-view-into-size-guard StringRuntime.lean 's/!(Nat.ble 56 dstBlk.size)/!(Nat.ble 0 dstBlk.size)/' view_into_small_dst_faults_oob
await_all
# Each mutant is valid LLVM IR in the supported subset. It must reach the
# theorem and be refused there by Lean's kernel.
check_record_update
for fault in leak double-free early-free stale-phi; do
  grow_mutation "$fault" "$out/emitted.ll" "$out/mutations/$fault.ll"
  theorem=growScalar
  if [[ $fault == stale-phi ]]; then theorem=growWhen; fi
  spawn reject_module "$fault" EmittedOwnership "$theorem"
done
awk '
  /^define / {in_fn = /@spans\(/}
  in_fn && !changed && /call void @osp_ownership_free\(/ {changed=1; next}
  {print}
  END {exit changed != 1}
' "$out/emitted.ll" > "$out/mutations/spans-leak.ll"
spawn reject_module spans-leak EmittedOwnershipStrings compiledSpans
await_all

