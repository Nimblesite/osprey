/- [IR-LEAN-SOUNDNESS] Regression theorems pinning LLVM Language Reference and
   Osprey C-runtime semantics inside `LlvmSubset` (checked on every build, zero
   axioms, zero `sorry`). Covers every audit defect from `error-model.md`. -/
import LlvmSubset.Exec
namespace LlvmSubset

/-! ### 2. Ownership frame LIFO balance & omitted-pop rejection -/

private def balancedFrameFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .const 1 0,
    .call none (.ext .__osprey_owner_frame_push) [0, 1, 1],
    .call none (.ext .__osprey_owner_frame_pop) [0]
  ], .ret (some 1)⟩
]⟩

private def leakedFrameFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .const 1 0,
    .call none (.ext .__osprey_owner_frame_push) [0, 1, 1]
  ], .ret (some 1)⟩
]⟩

theorem balanced_owner_frame_succeeds :
    (match runFn ⟨[balancedFrameFn]⟩ 4 0 [] St.empty with | .ok (v, _) => some v | .error _ => none)
      = some (.int 0) := rfl

theorem omitted_owner_frame_pop_faults :
    (match runFn ⟨[leakedFrameFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .useAfterFree := rfl

private def validSlotsFrameFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .alloca 1 (.array 2 .ptr),
    .const 2 2,
    .call none (.ext .__osprey_owner_frame_push) [0, 1, 2],
    .call none (.ext .__osprey_owner_frame_pop) [0]
  ], .ret (some 2)⟩
]⟩

private def oobSlotsFrameFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .alloca 1 .ptr,
    .const 2 2,
    .call none (.ext .__osprey_owner_frame_push) [0, 1, 2],
    .call none (.ext .__osprey_owner_frame_pop) [0]
  ], .ret (some 2)⟩
]⟩

private def wrongLifoPopFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .alloca 1 (.int 64),
    .const 2 0,
    .call none (.ext .__osprey_owner_frame_push) [0, 2, 2],
    .call none (.ext .__osprey_owner_frame_push) [1, 2, 2],
    .call none (.ext .__osprey_owner_frame_pop) [0]
  ], .ret (some 2)⟩
]⟩

theorem valid_slots_owner_frame_succeeds :
    (match runFn ⟨[validSlotsFrameFn]⟩ 4 0 [] St.empty with | .ok (v, _) => some v | .error _ => none)
      = some (.int 2) := rfl

theorem oob_slots_owner_frame_faults :
    (match runFn ⟨[oobSlotsFrameFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .outOfBounds := rfl

theorem wrong_lifo_owner_frame_pop_faults :
    (match runFn ⟨[wrongLifoPopFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .useAfterFree := rfl

/-! ### 3. C-faithful list lifetimes: immortal empty, builder seal, drop alias, view UAF -/

private def emptyIdentityFn : Func := ⟨[
  ⟨[], [
    .call (some 0) (.ext .osprey_list_empty) [],
    .call (some 1) (.ext .osprey_list_empty) [],
    .call none (.ext .osp_release) [0],
    .icmp 2 .eq .ptr 0 1
  ], .ret (some 2)⟩
]⟩

theorem empty_list_is_immortal_singleton :
    (match runFn ⟨[emptyIdentityFn]⟩ 4 0 [] St.empty with
     | .ok (v, after) => some (v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none) = some (.int 1, 0) := rfl

private def reuseSealedBuilderFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 7,
    .call (some 2) (.ext .osprey_list_builder_new_of) [0],
    .call none (.ext .osprey_list_builder_push_of) [2, 1, 0],
    .call (some 3) (.ext .osprey_list_builder_seal) [2],
    .call none (.ext .osprey_list_builder_push_of) [2, 1, 0]
  ], .ret (some 3)⟩
]⟩

theorem reuse_sealed_builder_faults :
    (match runFn ⟨[reuseSealedBuilderFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .useAfterFree := rfl

private def pushOfLatchesManagedFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 1,
    .const 2 8,
    .call (some 3) (.ext .osp_alloc) [2],
    .call (some 4) (.ext .osprey_list_builder_new_of) [0],
    .call none (.ext .osprey_list_builder_push_of) [4, 3, 1],
    .call (some 5) (.ext .osprey_list_builder_seal) [4],
    .call (some 6) (.ext .osprey_list_elem_managed) [5],
    .call none (.ext .osp_release) [5]
  ], .ret (some 6)⟩
]⟩

theorem builder_push_of_latches_managed_and_owns_elem :
    (match runFn ⟨[pushOfLatchesManagedFn]⟩ 6 0 [] St.empty with
     | .ok (v, after) => some (v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none) = some (.int 1, 0) := rfl

private def dropZeroAliasesFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 9,
    .call (some 2) (.ext .osprey_list_append_of) [0, 1, 0],
    .call (some 3) (.ext .osprey_list_drop) [2, 0],
    .icmp 4 .eq .ptr 2 3,
    .call none (.ext .osp_release) [2],
    .call none (.ext .osp_release) [3]
  ], .ret (some 4)⟩
]⟩

theorem drop_zero_retains_and_aliases_source :
    (match runFn ⟨[dropZeroAliasesFn]⟩ 6 0 [] St.empty with
     | .ok (v, after) => some (v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none) = some (.int 1, 0) := rfl

private def viewAfterSourceFreedFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 10,
    .const 2 20,
    .const 3 1,
    .call (some 4) (.ext .osprey_list_append_of) [0, 1, 0],
    .call (some 5) (.ext .osprey_list_append_take) [4, 2, 0],
    .call (some 6) (.ext .osprey_list_view) [5, 3],
    .call none (.ext .osp_release) [5],
    .call (some 7) (.ext .osprey_list_get) [6, 0]
  ], .ret (some 7)⟩
]⟩

theorem view_read_after_source_release_faults_uaf :
    (match runFn ⟨[viewAfterSourceFreedFn]⟩ 6 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .useAfterFree := rfl

private def appendEmptyTwiceFn : Func := ⟨[
  ⟨[], [
    .const 0 1,
    .const 1 2,
    .const 2 0,
    .call (some 3) (.ext .osprey_list_empty) [],
    .call (some 4) (.ext .osprey_list_append_of) [3, 0, 2],
    .call (some 5) (.ext .osprey_list_append_of) [3, 1, 2],
    .call none (.ext .osp_release) [4],
    .call none (.ext .osp_release) [5]
  ], .ret (some 0)⟩
]⟩

theorem append_empty_singleton_twice_succeeds :
    (match runFn ⟨[appendEmptyTwiceFn]⟩ 6 0 [] St.empty with
     | .ok (v, after) => some (v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none) = some (.int 1, 0) := rfl

private def mismatchedBuilderPushFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 1,
    .const 2 7,
    .call (some 3) (.ext .osprey_list_builder_new_of) [0],
    .call none (.ext .osprey_list_builder_push_of) [3, 2, 0],
    .call none (.ext .osprey_list_builder_push_of) [3, 2, 1]
  ], .ret (some 0)⟩
]⟩

theorem builder_push_mismatched_managed_faults :
    (match runFn ⟨[mismatchedBuilderPushFn]⟩ 6 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .badArguments := rfl

/-! ### 4. Byte-range store overlap invalidation (both directions) & adjacent preservation -/

private def narrowInsideWideFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .const 1 42,
    .const 2 7,
    .store (.int 64) 1 0,
    .gep 3 (.int 8) 0 [.const 2],
    .store (.int 8) 2 3,
    .load 4 (.int 64) 0
  ], .ret (some 4)⟩
]⟩

theorem store_narrow_inside_wide_invalidates_wide :
    (match runFn ⟨[narrowInsideWideFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .uninitialised := rfl

private def wideOverNarrowFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .const 1 7,
    .const 2 42,
    .gep 3 (.int 8) 0 [.const 2],
    .store (.int 8) 1 3,
    .store (.int 64) 2 0,
    .load 4 (.int 8) 3
  ], .ret (some 4)⟩
]⟩

theorem store_wide_over_narrow_invalidates_narrow :
    (match runFn ⟨[wideOverNarrowFn]⟩ 4 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .uninitialised := rfl

private def adjacentBytesFn : Func := ⟨[
  ⟨[], [
    .alloca 0 (.int 64),
    .const 1 11,
    .const 2 22,
    .store (.int 8) 1 0,
    .gep 3 (.int 8) 0 [.const 1],
    .store (.int 8) 2 3,
    .load 4 (.int 8) 0
  ], .ret (some 4)⟩
]⟩

theorem store_adjacent_i8_preserves_neighbor :
    (match runFn ⟨[adjacentBytesFn]⟩ 4 0 [] St.empty with | .ok (v, _) => some v | .error _ => none)
      = some (.int 11) := rfl

/-! ### 6. String runtime, `osprey_list_view_into`, and validated `sprintf("%lld", i64)` -/

private def roFmt : List (Int × List Nat) :=
  [(65536, [37, 108, 108, 100]), (131072, [104, 105, 32]), (196608, [37, 115])]

private def sprintfOkFn (n : Int) : Func := ⟨[
  ⟨[], [
    .const 0 21,
    .const 1 65536,
    .const 2 n,
    .call (some 3) (.ext .osp_alloc) [0],
    .call (some 4) (.ext .sprintf_i64) [3, 1, 2],
    .const 5 131072,
    .call (some 6) (.ext .osp_string_concat) [5, 3],
    .call none (.ext .osp_release) [3]
  ], .ret (some 6)⟩
]⟩

private def strBytesAt (s : St) : Val → Option (List Nat)
  | .ptr b 0 =>
    match getBlk s.mem b with
    | some blk => (match blk.obj with | .str bs => some bs | _ => none)
    | none => none
  | _ => none

theorem sprintf_i64_min_and_concat :
    (match runFn ⟨[sprintfOkFn (-9223372036854775808)]⟩ 6 0 [] (St.withRodata roFmt) with
     | .ok (v, after) => some (strBytesAt after v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none)
      = some (some [104, 105, 32, 45, 57, 50, 50, 51, 51, 55, 50, 48, 51, 54, 56, 53, 52, 55, 55, 53, 56, 48, 56], 1) := rfl

private def sprintfSmallBufFn : Func := ⟨[
  ⟨[], [
    .const 0 20,
    .const 1 65536,
    .const 2 (-9223372036854775808),
    .call (some 3) (.ext .osp_alloc) [0],
    .call (some 4) (.ext .sprintf_i64) [3, 1, 2]
  ], .ret (some 4)⟩
]⟩

theorem sprintf_i64_small_buf_faults_oob :
    (match runFn ⟨[sprintfSmallBufFn]⟩ 6 0 [] (St.withRodata roFmt) with | .error e => some e | .ok _ => none)
      = some .outOfBounds := rfl

private def sprintfBadFmtFn : Func := ⟨[
  ⟨[], [
    .const 0 21,
    .const 1 196608,
    .const 2 42,
    .call (some 3) (.ext .osp_alloc) [0],
    .call (some 4) (.ext .sprintf_i64) [3, 1, 2]
  ], .ret (some 4)⟩
]⟩

theorem sprintf_bad_format_faults :
    (match runFn ⟨[sprintfBadFmtFn]⟩ 6 0 [] (St.withRodata roFmt) with | .error e => some e | .ok _ => none)
      = some .badArguments := rfl

private def concatPartsUafFn : Func := ⟨[
  ⟨[], [
    .const 0 21,
    .const 1 65536,
    .const 2 7,
    .call (some 3) (.ext .osp_alloc) [0],
    .call (some 4) (.ext .sprintf_i64) [3, 1, 2],
    .alloca 5 (.array 2 .ptr),
    .const 6 131072,
    .store .ptr 6 5,
    .gep 7 .ptr 5 [.const 1],
    .store .ptr 3 7,
    .call none (.ext .osp_release) [3],
    .const 8 2,
    .call (some 9) (.ext .osp_string_concat_parts) [8, 5]
  ], .ret (some 9)⟩
]⟩

theorem concat_parts_freed_part_faults_uaf :
    (match runFn ⟨[concatPartsUafFn]⟩ 6 0 [] (St.withRodata roFmt) with | .error e => some e | .ok _ => none)
      = some .useAfterFree := rfl

private def viewIntoAliasFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 10,
    .const 2 20,
    .const 3 30,
    .const 4 1,
    .call (some 5) (.ext .osprey_list_append_of) [0, 1, 0],
    .call (some 6) (.ext .osprey_list_append_take) [5, 2, 0],
    .call (some 7) (.ext .osprey_list_append_take) [6, 3, 0],
    .alloca 8 (.array 7 (.int 64)),
    .call (some 9) (.ext .osprey_list_view_into) [8, 7, 4],
    .call (some 10) (.ext .osprey_list_view_into) [9, 9, 4],
    .call (some 11) (.ext .osprey_list_get) [10, 0],
    .call none (.ext .osp_release) [7]
  ], .ret (some 11)⟩
]⟩

theorem view_into_alias_and_release_succeeds :
    (match runFn ⟨[viewIntoAliasFn]⟩ 6 0 [] St.empty with
     | .ok (v, after) => some (v, (after.mem.filter fun b => b.heap && b.live).length)
     | .error _ => none) = some (.int 30, 0) := rfl

private def viewIntoSmallDstFn : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 1,
    .alloca 2 (.int 64),
    .call (some 3) (.ext .osprey_list_view_into) [2, 0, 1]
  ], .ret (some 3)⟩
]⟩

theorem view_into_small_dst_faults_oob :
    (match runFn ⟨[viewIntoSmallDstFn]⟩ 6 0 [] St.empty with | .error e => some e | .ok _ => none)
      = some .outOfBounds := rfl

theorem str_compare_and_len_sound :
    (match strCompareCall (.int 131072) (.int 65536) (St.withRodata roFmt) with
     | .ok (v, _) => some v | .error _ => none) = some (.int 67) := rfl

end LlvmSubset
