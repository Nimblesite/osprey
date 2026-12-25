#!/usr/bin/env bash
# [MEM-OWNERSHIP-STATIC-VERIFICATION] Read the ownership code that the current compiler and the C runtime compile to, write
# it down as OwnershipCode.lean, and check the theorems of OwnershipLowering.lean about it. Then break that code in one
# place at a time: Lean's kernel must refuse the theorem named for each break.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out=${OSPREY_OWNERSHIP_PROOF_DIR:-"$root/target/proof/ownership"}
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
program="$root/src/osprey/tests/regressions/ownership/single_owner.test.osp"
mkdir -p "$out/lean" "$out/mutations"
"$1" "$program" --llvm --memory=ownership > "$out/ownership.ll"
# The reflections read LLVM 21+ IR, which addresses fields by byte offset;
# clang 18 spells the same fields as struct-typed GEPs. CI pins the proof
# compiler with OSPREY_PROOF_CLANG.
clang=${OSPREY_PROOF_CLANG:-clang}
validate_ir() { "$clang" -Wno-override-module -c -x ir "$1" -o /dev/null; }
validate_ir "$out/ownership.ll"
runtime="$root/src/toolchain/compiler/runtime"
# _GNU_SOURCE as every runtime build sets it (config.mk): glibc declares
# pthread_getattr_np, which the stack guard reads, only under it.
compile_runtime() {
  "$clang" -O1 -fno-inline -fno-discard-value-names -D_GNU_SOURCE -I "$runtime" "${@:3}" \
    -S -emit-llvm "$1" -o "$2"
}
shim=(-include "$runtime/osp_arc_shim.h")
compile_runtime "$runtime/list_runtime.c" "$out/list.ll" "${shim[@]}"
compile_runtime "$runtime/map_runtime_hamt.c" "$out/hamt.ll" "${shim[@]}"
compile_runtime "$runtime/map_runtime.c" "$out/map.ll" "${shim[@]}"
compile_runtime "$runtime/string_runtime.c" "$out/strings.ll" "${shim[@]}"
compile_runtime "$runtime/memory_ownership.c" "$out/heap.ll"
compile_runtime "$tools/ownership-pair-walk.c" "$out/pair-walk.ll" -O2 -finline
cd "$tools"
lake build lean4export +LlvmSubset.Tactic
exporter=$(lake env which lean4export)
lean_path=$(lake env printenv LEAN_PATH)
lean -DwarningAsError=true -o "$out/lean/OwnershipSteps.olean" OwnershipSteps.lean
# Write the code module into DIR and compile it, with one of the compiled files replaced: code DIR [UNIT FILE].
code() {
  local dir=$1 unit files=()
  for unit in ownership list map strings heap pair-walk hamt; do
    if [[ $unit == "${2:-}" ]]; then files+=("$3"); else files+=("$out/$unit.ll"); fi
  done
  mkdir -p "$dir"
  node "$root/scripts/proof/ownership-lowering.mjs" "$program" "${files[@]}" > "$dir/OwnershipCode.lean"
  # An argument that the code ignores is a fact about the code, for the theorems to find.
  LEAN_PATH="$out/lean" lean -DwarningAsError=true -Dlinter.unusedVariables=false --root="$dir" \
    -o "$dir/OwnershipCode.olean" "$dir/OwnershipCode.lean"
}
prove() { LEAN_PATH="$1:$out/lean:$lean_path" lean -DwarningAsError=true -o "$1/OwnershipLowering.olean" OwnershipLowering.lean; }
code "$out/lean"
prove "$out/lean"
# allocatedPath comes along inside the theorems that use it. compiledCollisionSurvivors stays with Lean's kernel:
# Osprey's cannot yet follow the arithmetic tactic that proves it.
theorems=(compiledGrow compiledGrowWhen runtimeRootOrigins renderedStringOrigin stringResultOrigins compiledFreeNull compiledPairFields compiledChildDrop compiledWorklistPush compiledPairQueue compiledGrowthBytes compiledPop compiledBodyReclaim compiledPushPop compiledLiveDebit compiledReclaimPrefix compiledLiveCredit compiledAccountingRoundTrip compiledResultTake compiledResultBorrow compiledResultBorrowUses compiledCompatibilityReturns compiledMapMissFrame compiledSlotRetains compiledSlotWrite compiledCollisionRanges compiledCollisionWrite)
specs=()
for name in "${theorems[@]}"; do
  if [[ $name == compiledAccountingRoundTrip ]]; then axioms=propext; else axioms=none; fi
  specs+=("OwnershipLowering.$name=$axioms")
done
spawn_replay_chunks "$out/lean" OwnershipLowering ownership 9 "${specs[@]}"

# reject FAULT UNIT THEOREM…: with UNIT taken from mutations/FAULT.ll, which has to be valid IR, Lean's kernel refuses
# the proofs at each THEOREM.
reject() { spawn check_rejected "$@"; }
check_rejected() {
  local fault=$1 unit=$2 theorem dir="$out/mutations/$1"
  shift 2
  validate_ir "$dir.ll"
  code "$dir" "$unit" "$dir.ll"
  if prove "$dir" > "$dir/proof.log" 2>&1; then
    echo "accepted $fault" >&2
    return 1
  fi
  for theorem in "$@"; do
    kernel_rejected_at OwnershipLowering.lean "$theorem" "$dir/proof.log" || { echo "$fault passes $theorem" >&2; return 1; }
    echo "REJECT $fault at $theorem"
  done
}
# recompile FAULT SOURCE FLAG…: compile a changed C file into mutations/FAULT.ll.
recompile() { compile_runtime "$2" "$out/mutations/$1.ll" "${@:3}"; }
# edit FAULT FILE SED-SCRIPT: change a C file of the runtime into mutations/FAULT.c.
edit() {
  sed "$3" "$runtime/$2" > "$out/mutations/$1.c"
  ! cmp -s "$runtime/$2" "$out/mutations/$1.c"
}

for fault in leak double-free early-free stale-phi; do
  grow_mutation "$fault" "$out/ownership.ll" "$out/mutations/$fault.ll"
  theorem=compiledGrow
  if [[ $fault == stale-phi ]]; then theorem=compiledGrowWhen; fi
  reject "$fault" ownership "$theorem"
done

# Return the input in place of the fresh list, and recompile through the same ownership shim.
edit alias list_runtime.c '/^OspreyList \*osprey_list_append_of(/,/^}/s/return fresh;/return l;/'
recompile alias "$out/mutations/alias.c" "${shim[@]}"
reject alias list runtimeRootOrigins

edit borrowed-string string_runtime.c '/^char \*osp_string_dup_internal(/,/^}/s/return out;/return (char *)s;/'
recompile borrowed-string "$out/mutations/borrowed-string.c" "${shim[@]}"
reject borrowed-string strings renderedStringOrigin

edit borrowed-concat string_runtime.c '/^char \*osp_string_concat(/,/^}/s/return out;/return (char *)left;/'
recompile borrowed-concat "$out/mutations/borrowed-concat.c" "${shim[@]}"
reject borrowed-concat strings stringResultOrigins

mkdir -p "$out/mutations/drop"
cp "$runtime/memory_ownership.c" "$out/mutations/drop/"
sed '/^static void tracked_drop(/,/^}/s/if (!body)/if (body)/' \
  "$runtime/memory_tracked_heap.h" > "$out/mutations/drop/memory_tracked_heap.h"
recompile inverted-drop "$out/mutations/drop/memory_ownership.c"
reject inverted-drop heap compiledFreeNull

for fault in duplicate-child omitted-child-bit; do
  awk -v fault="$fault" '
    /^define / {pair = /@pairUp\(/}
    pair && fault == "duplicate-child" && /store i8\* %\$p1, i8\*\* %r/ {sub(/%\$p1/, "%$p0")}
    pair && fault == "omitted-child-bit" && /@osp_alloc_tagged_noinit/ {sub(/i64 1537\)/, "i64 513)")}
    {print}
  ' "$out/ownership.ll" > "$out/mutations/$fault.ll"
done
reject duplicate-child ownership compiledPairFields compiledPairQueue
reject omitted-child-bit ownership compiledPairFields

awk '/^define / {walk = /@proof_pair_drop\(/}
     walk && /call .*@arc_drop_child\(/ && ++drops == 2 {next} {print}' \
  "$out/pair-walk.ll" > "$out/mutations/missing-child-drop.ll"
reject missing-child-drop pair-walk compiledPairFields

for fault in queue-child-twice retain-moving-state; do
  awk -v fault="$fault" '
    /^define / {inside = /@arc_drop_hdr\(/}
    inside && fault == "queue-child-twice" && /call .*@arc_wl_push\(/ {print}
    inside && fault == "retain-moving-state" {sub(/store i32 1,/, "store i32 2,")}
    {print}
  ' "$out/heap.ll" > "$out/mutations/$fault.ll"
  reject "$fault" heap compiledChildDrop
done

awk '/^define / {inside = /@arc_wl_push\(/}
     inside && / = add i64 / {nextTop = $1}
     inside && / = getelementptr inbounds .*ptr / {sub(/i64 %[^, ]+$/, "i64 " nextTop)}
     {print}' "$out/heap.ll" > "$out/mutations/wrong-worklist-slot.ll"
reject wrong-worklist-slot heap compiledWorklistPush

sed '/^define .*@proof_growth_bytes(/,/^}/s/1152921504606846975/1152921504606846974/' \
  "$out/pair-walk.ll" > "$out/mutations/small-growth-limit.ll"
reject small-growth-limit pair-walk compiledGrowthBytes

for fault in stale-pop duplicate-reclaim; do
  awk -v fault="$fault" '
    /^define / {pop = /@arc_release_zero_locked\(/; drop = /@arc_drop_body\(/}
    pop && / = phi i64 / {depth = $1}
    pop && fault == "stale-pop" && / = getelementptr inbounds / {sub(/i64 %[^, ]+$/, "i64 " depth)}
    drop && fault == "duplicate-reclaim" && /call .*@arc_free_or_recycle\(/ {print}
    {print}
  ' "$out/heap.ll" > "$out/mutations/$fault.ll"
done
reject stale-pop heap compiledPop compiledPushPop
reject duplicate-reclaim heap compiledBodyReclaim

for fault in skipped-live-count skipped-live-bytes debit-state-field keep-live-header double-credit stale-peak; do
  awk -v fault="$fault" '
    /^define / {debit = /@arc_live_dec\(/; credit = /@arc_live_inc\(/; reclaim = /@arc_free_or_recycle\(/}
    credit && fault == "double-credit" && / = add i64 .*, 1$/ {sub(/1$/, "2")}
    credit && fault == "stale-peak" && /store i64 .*@g_peak_bytes,/ {next}
    debit && fault == "skipped-live-count" && /store i64 .*@g_live,/ {next}
    debit && fault == "skipped-live-bytes" && /store i64 .*@g_live_bytes,/ {next}
    reclaim && fault == "debit-state-field" && / = getelementptr .*i64 12$/ {sub(/12$/, "8")}
    reclaim && fault == "keep-live-header" && /store i32 0, ptr/ {sub(/store i32 0/, "store i32 1")}
    {print}
  ' "$out/heap.ll" > "$out/mutations/$fault.ll"
done
reject skipped-live-count heap compiledLiveDebit
reject skipped-live-bytes heap compiledLiveDebit compiledAccountingRoundTrip
reject debit-state-field heap compiledReclaimPrefix
reject keep-live-header heap compiledReclaimPrefix
reject double-credit heap compiledLiveCredit compiledAccountingRoundTrip
reject stale-peak heap compiledLiveCredit

for fault in attached-message freed-message null-fallback; do
  awk -v fault="$fault" '
    /^define / {inside = /@missing\(/}
    inside && / = select i1 / {
      message = $1
      if (fault == "null-fallback") sub($7, $9 ",")
    }
    inside && /^  store i8\* null, i8\*\* %r[0-9]+$/ {
      if (fault == "attached-message") next
      if (fault == "freed-message") print "  call void @osp_ownership_free(i8* " message ")"
    }
    {print}
  ' "$out/ownership.ll" > "$out/mutations/$fault.ll"
  reject "$fault" ownership compiledResultTake
done

for fault in detached-borrow early-parent-free wrong-borrow-fallback leaked-render-buffer unwritten-return; do
  awk -v fault="$fault" '
    /^define / {inside = /@missingKept\(/}
    inside && / = bitcast .* to i8\*$/ {parent = $1}
    inside && fault == "leaked-render-buffer" && /call void @osp_ownership_free/ && !omitted++ {next}
    inside && / = phi i8\* / {joined = $1}
    inside && fault == "unwritten-return" && $1 == "store" && $3 == joined "," && $5 ~ /^%r/ {next}
    inside && / = getelementptr \{.*i32 0, i32 2$/ {field = $1}
    inside && / = call i64 @osp_strlen\(/ {
      print
      if (fault == "detached-borrow") print "  store i8* null, i8** " field
      if (fault == "early-parent-free") print "  call void @osp_ownership_free(i8* " parent ")"
      next
    }
    inside && fault == "wrong-borrow-fallback" && / = select i1 / {sub($9 "$", substr($7, 1, length($7)-1))}
    {print}
  ' "$out/ownership.ll" > "$out/mutations/$fault.ll"
done
reject detached-borrow ownership compiledResultBorrow compiledResultBorrowUses
reject early-parent-free ownership compiledResultBorrow
reject wrong-borrow-fallback ownership compiledResultBorrowUses
reject leaked-render-buffer ownership compiledResultBorrow
reject unwritten-return ownership compiledResultBorrow

# Recompile the changed hook so Clang recomputes its memory effects.
edit unique-drop memory_ownership.c 's/osp_release_unique(void \*body) { (void)body; }/osp_release_unique(void *body) { tracked_drop(body); }/'
recompile unique-drop "$out/mutations/unique-drop.c"
reject unique-drop heap compiledCompatibilityReturns

# A child miss returns no owned replacement.
for fault in release-miss return-parent; do
  action='osp_release(new_child); return NULL;'
  if [[ $fault == return-parent ]]; then action='return node;'; fi
  edit "$fault" map_runtime_hamt.c "/if (!\\*shrunk)/{n;s/return NULL;/$action/;}"
  recompile "$fault" "$out/mutations/$fault.c" "${shim[@]}"
  reject "$fault" hamt compiledMapMissFrame
done

# `list_runtime.c` includes `list_trie.h` through `list_flat.h`, so all three
# stand together, and the compiled IR has to change.
mkdir -p "$out/mutations/slot"
cp "$runtime/list_runtime.c" "$runtime/list_flat.h" "$out/mutations/slot/"
sed 's/if (i != slot) osp_retain/if (i == slot) osp_retain/' "$runtime/list_trie.h" > "$out/mutations/slot/list_trie.h"
! cmp -s "$runtime/list_trie.h" "$out/mutations/slot/list_trie.h"
recompile retain-overwritten "$out/mutations/slot/list_runtime.c" "${shim[@]}"
! cmp -s "$out/list.ll" "$out/mutations/retain-overwritten.ll"
reject retain-overwritten list compiledSlotRetains

awk '/^define / {slot = /@replace_slot\(/} slot {changed += sub(/store i64 %value,/, "store i64 0,")} {print} END {exit changed != 1}' \
  "$out/list.ll" > "$out/mutations/zero-slot.ll"
reject zero-slot list compiledSlotWrite

for fault in collision-prefix collision-offset collision-value; do
  awk -v fault="$fault" '
    /^define / {words = /@collision_words\(/}
    words && fault == "collision-prefix" && /@retain_slots\(/ {changed += sub(/i32 noundef %at,/, "i32 noundef %count,")}
    words && fault == "collision-offset" && /getelementptr .*i8, ptr/ {changed += sub(/, i64 8$/, ", i64 16")}
    words && fault == "collision-value" {changed += sub(/store i64 %value,/, "store i64 0,")}
    {print} END {exit changed != 1}' "$out/hamt.ll" > "$out/mutations/$fault.ll"
done
# The slot is addressed in halves of a word.
awk '/^define / {words = /@collision_words\(/}
     words && /getelementptr inbounds (nuw )?i64, ptr/ && ++slots == 2 {changed += sub(/i64, ptr/, "[4 x i8], ptr")}
     {print} END {exit changed != 1}' "$out/hamt.ll" > "$out/mutations/collision-width.ll"
reject collision-prefix hamt compiledCollisionRanges
reject collision-offset hamt compiledCollisionRanges
reject collision-value hamt compiledCollisionWrite
reject collision-width hamt compiledCollisionWrite
await_all
