/- [IR-LEAN-SOUNDNESS] Regression theorems pinning LLVM Language Reference and
   Osprey C-runtime semantics inside `LlvmSubset` (checked on every build, zero
   axioms, zero `sorry`). Covers every audit defect from `error-model.md`. -/
import LlvmSubset.Exec
namespace LlvmSubset

/-! ### 1. LLVM integer UB, poison shifts, bit-width normalization & casts -/

theorem srem_i8_min_neg1_is_ub :
    binary .srem 8 (.int (-128)) (.int (-1)) = .error .undefinedDivision := rfl

theorem srem_i64_zero_is_ub :
    binary .srem 64 (.int 42) (.int 0) = .error .undefinedDivision := rfl

theorem srem_i8_normal :
    binary .srem 8 (.int (-7)) (.int 3) = .ok (.int (-1)) := rfl

theorem shl_i8_at_width_is_poison :
    binary .shl 8 (.int 1) (.int 8) = .error .unsupported := rfl

theorem lshr_i8_at_width_is_poison :
    binary .lshr 8 (.int 1) (.int 8) = .error .unsupported := rfl

theorem ashr_i8_at_width_is_poison :
    binary .ashr 8 (.int (-1)) (.int 8) = .error .unsupported := rfl

theorem smax_i8_wraps_signed_operands :
    binary .smax 8 (.int 255) (.int 1) = .ok (.int 1) := rfl

theorem smin_i8_wraps_signed_operands :
    binary .smin 8 (.int 255) (.int 1) = .ok (.int (-1)) := rfl

theorem sadd_sat_i8_wraps_signed_operands :
    binary .saddSat 8 (.int 255) (.int 3) = .ok (.int 2) := rfl

theorem sadd_sat_i8_clamps_high :
    binary .saddSat 8 (.int 127) (.int 10) = .ok (.int 127) := rfl

theorem sadd_sat_i8_clamps_low :
    binary .saddSat 8 (.int (-128)) (.int (-10)) = .ok (.int (-128)) := rfl

theorem zext_i1_neg1_is_one :
    cast .zext (.int 1) (.int 64) (.int (-1)) = .int 1 := rfl

theorem sext_i8_255_is_neg1 :
    cast .sext (.int 8) (.int 64) (.int 255) = .int (-1) := rfl

theorem evalOvf_i8_wraps_operands :
    evalOvf .sadd 8 (.int 255) (.int 1) = .ok (.pair 0 false) := rfl

theorem evalOvf_i8_overflows :
    evalOvf .sadd 8 (.int 127) (.int 1) = .ok (.pair (-128) true) := rfl

theorem evalOvf_ssub_i72_wide :
    evalOvf .ssub 72 (.int (2 ^ 70)) (.int 1) = .ok (.pair (2 ^ 70 - 1) false) := rfl

theorem compare_slt_i8_wraps_operands :
    compare .slt 8 (.int 255) (.int 1) = .ok (.int 1) := rfl

theorem compare_eq_i8_wraps_operands :
    compare .eq 8 (.int 255) (.int (-1)) = .ok (.int 1) := rfl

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

/-! ### 5. Bit-exact IEEE-754 binary64 `fcmp` and `frem` ([IR-LEAN-FLOAT64]) -/

theorem fcmp_oeq_pos_neg_zero :
    fcompare .oeq (.int 0) (.int (-9223372036854775808)) = .ok (.int 1) := rfl

theorem fcmp_oeq_nan_false :
    fcompare .oeq (.int 9221120237041090560) (.int 9221120237041090560) = .ok (.int 0) := rfl

theorem fcmp_oeq_nonzero_false :
    fcompare .oeq (.int 4620130267728707584) (.int 0) = .ok (.int 0) := rfl

theorem frem_pos_exact :
    evalFrem (.int 4620130267728707584) (.int 4611686018427387904)
      = .ok (.int 4609434218613702656) := rfl

theorem frem_neg_preserves_sign :
    evalFrem (.int (-4603241769126068224)) (.int 4611686018427387904)
      = .ok (.int (-4613937818241073152)) := rfl

theorem frem_by_zero_is_nan :
    evalFrem (.int 4620130267728707584) (.int 0) = .ok (.int 9221120237041090560) := rfl

theorem frem_exact_multiple_neg_zero :
    evalFrem (.int (-4604930618986332160)) (.int 4613937818241073152)
      = .ok (.int (-9223372036854775808)) := rfl

theorem frem_inf_divisor_keeps_dividend :
    evalFrem (.int 4620130267728707584) (.int 9218868437227405312)
      = .ok (.int 4620130267728707584) := rfl

theorem frem_neg_inf_divisor_keeps_neg_dividend :
    evalFrem (.int (-4603241769126068224)) (.int (-4503599627370496))
      = .ok (.int (-4603241769126068224)) := rfl

theorem frem_inf_dividend_is_nan :
    evalFrem (.int 9218868437227405312) (.int 4611686018427387904)
      = .ok (.int 9221120237041090560) := rfl

theorem frem_subnormal_exact :
    evalFrem (.int 7) (.int 3) = .ok (.int 1) := rfl

theorem frem_normal_to_subnormal_exact :
    evalFrem (.int 4503599627370498) (.int 4503599627370496) = .ok (.int 2) := rfl

theorem frem_huge_over_min_subnormal_zero :
    evalFrem (.int 9214364837600034816) (.int 1) = .ok (.int 0) := rfl

theorem umax_i8_unsigned_wraps :
    binary .umax 8 (.int (-1)) (.int 1) = .ok (.int (-1)) := rfl

theorem umin_i8_unsigned_wraps :
    binary .umin 8 (.int (-1)) (.int 1) = .ok (.int 1) := rfl

end LlvmSubset
