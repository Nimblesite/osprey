#!/usr/bin/env bash
# [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] [BUILTIN-LIST-CONCAT] [FAILURE-EXPLICIT] (#617, #565)
# Prove the compiled C of the List<T> in-place persistence ownership & concat decisions in
# `list_runtime.c` (`list_rules_gen.h`) via `ir_lean`, replay every universal ∀
# theorem in Osprey's proof kernel across gc, arc and wasm32, then verify 26
# LLVM IR mutants lose their theorems in Lean's kernel.
#   [LIST_RULES_PART=trie|flat] list-rules-ir-lean.sh <osprey> [cc]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/list-rules-ir-lean"
part=${LIST_RULES_PART:-all}
case "$part" in
  # Coverage consumes the full translated module from the trie job.
  all|trie) ;;
  flat) out="$out-flat" ;;
  *) printf 'Unknown list rules proof part: %s\n' "$part" >&2; exit 2 ;;
esac
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
source "$root/scripts/proof/ir-import.sh"
source "$root/scripts/proof/runtime-ir.sh"
cc=${2:-${OSPREY_PROOF_CLANG:-cc}}
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
mkdir -p "$out/emitted" "$out/mutations"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
runtime_ir "$cc" "$out/runtime.ll" bin/list_runtime.o
"$mlir_bin/llvm-extract" -S \
  --func=osp_list_own_after_share \
  --func=osp_list_own_after_append \
  --func=osp_list_own_after_prepend \
  --func=osp_list_can_fill_tail \
  --func=osp_list_can_append_chunk \
  --func=osp_list_can_fill_front \
  --func=osp_list_concat_uses_append \
  --func=osp_list_can_fill_flat \
  --func=osp_list_flat_next_cap \
  --func=osp_list_slice_bound \
  --func=osp_list_can_drop_flat_in_place \
  --func=osp_list_can_concat_flat_in_place \
  "$out/runtime.ll" \
  | sed -E 's/, !tbaa ![0-9]+//' > "$out/emitted.ll"
cd "$tools"
lake build LlvmSubset LlvmSubset.Counts lean4export
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)

translate() {
  local ir=$1 dir=$2
  mkdir -p "$dir"
  import_ir "$ir" "$dir/emitted.mlir"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedListRt --allow-declared > "$dir/EmittedListRt.lean"
  if grep -q 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedListRt.lean"; then
    grep 'IR-LEAN-FAILED\|REFUSED' "$dir/EmittedListRt.lean" >&2
    return 1
  fi
  lake env lean -DwarningAsError=true --root="$dir" -o "$dir/EmittedListRt.olean" "$dir/EmittedListRt.lean"
}

prove_module() {
  LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/$2.olean" "$2.lean"
}

translate "$out/emitted.ll" "$out/emitted"
grep -m1 'Translated 12 of 12' "$out/emitted/EmittedListRt.lean"
[[ $part == flat ]] || prove_module "$out/emitted" EmittedListRules
if [[ $part != trie ]]; then
  prove_module "$out/emitted" EmittedFlatListRules
  prove_module "$out/emitted" EmittedFlatListGrowth
fi

if [[ $part != flat ]]; then
  spawn_replay_chunks "$out/emitted" EmittedListRules concat_arithmetic 3 \
    "EmittedListRules.concat_uses_append_exact=propext, Quot.sound" \
    "EmittedListRules.concat_bytes_never_appends=propext, Quot.sound" \
    "EmittedListRules.concat_trimmed_history_compacts=propext, Quot.sound" \
    "EmittedListRules.concat_short_left_never_appends=propext, Quot.sound" \
    "EmittedListRules.concat_large_right_rebuilds=propext, Quot.sound"
  spawn_replay_chunks "$out/emitted" EmittedListRules list_rules 3 \
    EmittedListRules.own_after_share_exact=none \
    EmittedListRules.own_after_append_exact=none \
    EmittedListRules.own_after_prepend_exact=none \
    EmittedListRules.can_fill_tail_exact=none \
    EmittedListRules.shared_or_front_never_fills_tail=none \
    EmittedListRules.front_only_partial_never_fills_tail=none \
    EmittedListRules.full_tail_never_fills_tail=none \
    EmittedListRules.can_append_chunk_exact=none \
    EmittedListRules.non_spine_never_appends_chunk=none \
    EmittedListRules.tail_only_full_never_appends_chunk=none \
    EmittedListRules.spine_partial_never_appends_chunk=none \
    EmittedListRules.can_fill_front_exact=none \
    EmittedListRules.shared_never_fills_front=none \
    EmittedListRules.tail_or_spine_never_fills_shared_front=none \
    EmittedListRules.share_revokes_all_writes=none \
    EmittedListRules.append_partial_never_grants_spine=none \
    EmittedListRules.prepend_front_never_grants_tail_front=none \
    EmittedListRules.concat_bytes_witness=none \
    EmittedListRules.concat_trimmed_witness=none \
    EmittedListRules.concat_short_left_witness=none \
    EmittedListRules.concat_large_right_witness=none
fi
if [[ $part != trie ]]; then
  # `concat_flat_witnesses` is checked by Lean alone: the replaying kernel does not finish running the compiled
  # `or` on given words. Each of its cases is one that `can_concat_flat_exact`, replayed here, answers.
  spawn_replay_chunks "$out/emitted" EmittedFlatListRules flat_list_rules 2 \
    EmittedFlatListRules.can_fill_flat_exact=none \
    EmittedFlatListRules.non_spine_never_fills_flat=none \
    EmittedFlatListRules.full_or_neg_never_fills_flat=none \
    "EmittedFlatListRules.slice_bound_exact=propext, Quot.sound" \
    "EmittedFlatListRules.slice_bound_neg_is_zero=propext, Quot.sound" \
    "EmittedFlatListRules.slice_bound_past_end_clamps=propext, Quot.sound" \
    "EmittedFlatListRules.slice_bound_empty_is_zero=propext, Quot.sound" \
    "EmittedFlatListRules.slice_bound_in_bounds=propext, Quot.sound" \
    EmittedFlatListRules.slice_bound_witnesses=none \
    EmittedFlatListRules.can_drop_flat_exact=none \
    EmittedFlatListRules.non_spine_never_drops_flat=none \
    EmittedFlatListRules.neg_or_past_end_never_drops_flat=none \
    "EmittedFlatListRules.can_concat_flat_exact=propext, Quot.sound" \
    "EmittedFlatListRules.non_spine_never_concats_flat=propext, Quot.sound" \
    "EmittedFlatListRules.nonpos_blen_never_concats_flat=propext, Quot.sound" \
    "EmittedFlatListRules.oob_span_never_concats_flat=propext, Quot.sound"
  spawn_replay_chunks "$out/emitted" EmittedFlatListGrowth flat_list_growth 2 \
    "EmittedFlatListGrowth.flat_next_cap_exact=propext, Quot.sound" \
    "EmittedFlatListGrowth.flat_next_cap_nonpos=propext, Quot.sound" \
    "EmittedFlatListGrowth.flat_next_cap_overflow_zero=propext, Quot.sound" \
    EmittedFlatListGrowth.flat_next_cap_schedule=none
fi

reject_in() {
  local mod=$1 fault=$2 edit=$3 dir="$out/mutations/$2"
  shift 3
  sed -E "$edit" "$out/emitted.ll" > "$dir.ll"
  if cmp -s "$out/emitted.ll" "$dir.ll"; then
    echo "the $fault mutation changed nothing" >&2
    return 1
  fi
  translate "$dir.ll" "$dir"
  # The growth proofs run on definitions of the rules module, which no growth fault touches.
  [[ $mod != EmittedFlatListGrowth ]] || prove_module "$dir" EmittedFlatListRules
  if prove_module "$dir" "$mod" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  local theorem
  for theorem in "$@"; do
    kernel_rejected_at "$mod.lean" "$theorem" "$dir/proof.log" || return 1
    echo "REJECT $fault at $theorem"
  done
}

reject() { reject_in EmittedListRules "$@"; }
reject_flat() { reject_in EmittedFlatListRules "$@"; }
reject_growth() { reject_in EmittedFlatListGrowth "$@"; }

if [[ $part != flat ]]; then
  # 1. Sharing forgets to revoke ownership (returns input own level instead of 0).
  spawn reject share-keeps-own '/@osp_list_own_after_share/,/^}/ s/ret i64 0/ret i64 %0/' own_after_share_exact
  # 2. Partial-tail append_of falsely grants SPINE (3) despite sharing root.
  spawn reject append-partial-grants-spine '/@osp_list_own_after_append/,/^}/ s/i64 3, i64 2/i64 3, i64 3/' own_after_append_exact append_partial_never_grants_spine
  # 3. Front-chunk prepend_of falsely grants TAIL (2) despite sharing tail.
  spawn reject prepend-front-grants-tail '/@osp_list_own_after_prepend/,/^}/ s/i64 2, i64 1/i64 2, i64 2/' own_after_prepend_exact prepend_front_never_grants_tail_front
  # 4. append_chunk allows TAIL-only (2) headers to mutate a shared spine without RC.
  spawn reject append-chunk-allows-tail '/@osp_list_can_append_chunk/,/^}/ s/icmp eq i64 %3, 3/icmp sge i64 %3, 2/' tail_only_full_never_appends_chunk
  # 5. append_chunk accepts a partial tail (< 32) instead of exact full chunk 32.
  spawn reject append-chunk-partial-tail '/@osp_list_can_append_chunk/,/^}/ s/icmp eq i64 %4, 32/icmp ule i64 %4, 32/' spine_partial_never_appends_chunk
  # 6. fill_front allows SHARED (0) or TAIL/SPINE headers to mutate a shared front leaf.
  spawn reject fill-front-allows-shared '/@osp_list_can_fill_front/,/^}/ s/icmp eq i64 %3, 1/icmp sge i64 %3, 0/' shared_never_fills_front tail_or_spine_never_fills_shared_front
  # 7. fill_front allows FRONT-only (1) headers to mutate a shared tail leaf.
  spawn reject fill-front-allows-front-on-tail '/@osp_list_can_fill_front/,/^}/ s/icmp sgt i64 %3, 1/icmp sgt i64 %3, 0/' prepend_front_never_grants_tail_front
  # 8. fill_tail allows FRONT-only (1) headers to mutate a shared tail leaf.
  spawn reject fill-tail-allows-front '/@osp_list_can_fill_tail/,/^}/ s/icmp sgt i64 %3, 1/icmp sgt i64 %3, 0/' front_only_partial_never_fills_tail
  # 9. fill_tail allows tail_count == 32 (OOB 33rd slot write).
  spawn reject fill-tail-allows-full '/@osp_list_can_fill_tail/,/^}/ s/icmp slt i64 %4, 32/icmp sle i64 %4, 32/' full_tail_never_fills_tail
  # 10. concat ignores a_not_bytes (tries to append_block onto a byte-packed list, #565).
  spawn reject concat-allows-bytes '/@osp_list_concat_uses_append/,/^}/ s/and i1 %3, (%[0-9]+)/or i1 %3, \1/' concat_uses_append_exact concat_bytes_witness
  # 11. concat skips sliding-window compaction when a_offset > a_len (#565).
  spawn reject concat-skips-compaction '/@osp_list_concat_uses_append/,/^}/ s/icmp sle i64 %2, %0/icmp sge i64 %2, %0/' concat_uses_append_exact concat_trimmed_witness
  # 12. concat allows short/empty left list a_len <= 32 (#565).
  spawn reject concat-allows-short-left '/@osp_list_concat_uses_append/,/^}/ s/icmp sgt i64 %0, 32/icmp sge i64 %0, 0/' concat_uses_append_exact concat_short_left_witness
  # 13. concat appends large right list when b_len > a_len / 32 (#565).
  spawn reject concat-allows-large-right '/@osp_list_concat_uses_append/,/^}/ s/icmp sle i64 %1, (%[0-9]+)/icmp sge i64 %1, \1/' concat_uses_append_exact concat_large_right_witness

fi

if [[ $part != trie ]]; then
  # 14. can_fill_flat allows TAIL-only (2) headers to mutate a flat buffer (#619).
  spawn reject_flat fill-flat-allows-tail '/@osp_list_can_fill_flat/,/^}/ s/icmp eq i64 %3, 3/icmp sge i64 %3, 2/' non_spine_never_fills_flat
  # 15. can_fill_flat allows len == cap (OOB slot write, #619).
  spawn reject_flat fill-flat-allows-full '/@osp_list_can_fill_flat/,/^}/ s/icmp slt i64 %4, %5/icmp sle i64 %4, %5/' full_or_neg_never_fills_flat
  # 16. flat_next_cap allows cap == 1073741824 (int32_t overflow on cap * 2, #619).
  spawn reject_growth flat-cap-allows-overflow '/@osp_list_flat_next_cap/,/^}/ s/1073741824/1073741825/' flat_next_cap_schedule
  # 16b. flat_next_cap multiplies a small capacity by 8 instead of 4.
  spawn reject_growth flat-cap-wrong-factor '/@osp_list_flat_next_cap/,/^}/ s/shl nuw nsw i64 %0, 2/shl nuw nsw i64 %0, 3/' flat_next_cap_schedule
  # 16c. The same code with one promise it cannot keep: poison for a negative capacity ([IR-LEAN-POISON]).
  spawn reject_growth flat-cap-false-promise '/@osp_list_flat_next_cap/,/^}/ s/icmp slt i64 %0, 1/icmp samesign slt i64 %0, 1/' flat_next_cap_schedule
  # 17. slice_bound allows index == -1 instead of clamping negatives to 0 (#511).
  spawn reject_flat slice-bound-allows-neg '/@osp_list_slice_bound/,/^}/ s/icmp slt i64 %0, 0/icmp slt i64 %0, -1/' slice_bound_witnesses
  # 18. slice_bound skips upper clamp by taking smax instead of smin (#511).
  spawn reject_flat slice-bound-skips-clamp 's/llvm\.smax\.i64/llvm.smin.i64/g' slice_bound_witnesses
  # 19. can_drop_flat_in_place allows TAIL-only (2) headers to bump offset (#565).
  spawn reject_flat drop-flat-allows-tail '/@osp_list_can_drop_flat_in_place/,/^}/ s/icmp eq i64 %3, 3/icmp sge i64 %3, 2/' non_spine_never_drops_flat
  # 20. can_drop_flat_in_place allows n == len (invalid empty offset, #565).
  spawn reject_flat drop-flat-allows-eq-len '/@osp_list_can_drop_flat_in_place/,/^}/ s/icmp slt i64 %4, %5/icmp sle i64 %4, %5/' neg_or_past_end_never_drops_flat
  # 21. can_concat_flat_in_place allows TAIL-only (2) headers to mutate flat buffer (#565).
  spawn reject_flat concat-flat-allows-tail '/@osp_list_can_concat_flat_in_place/,/^}/ s/icmp eq i64 %3, 3/icmp sge i64 %3, 2/' concat_flat_witnesses
  # 22. can_concat_flat_in_place allows b_len == 0 (#565).
  spawn reject_flat concat-flat-allows-zero-blen '/@osp_list_can_concat_flat_in_place/,/^}/ s/icmp sgt i64 %7, 0/icmp sgt i64 %7, -1/' concat_flat_witnesses
  # 23. can_concat_flat_in_place returns 2 (memmove) even when b_len > cap - len (#565).
  spawn reject_flat concat-flat-overflow-memmove '/@osp_list_can_concat_flat_in_place/,/^}/ s/select i1 %29, i64 0, i64 2/select i1 %29, i64 2, i64 2/' concat_flat_witnesses
  # 24. can_concat_flat_in_place skips len <= cap - offset span check (#565).
  spawn reject_flat concat-flat-allows-oob-len '/@osp_list_can_concat_flat_in_place/,/^}/ s/icmp sle i64 %5, %[0-9]+/icmp sge i64 %5, 0/' concat_flat_witnesses
fi
await_all
