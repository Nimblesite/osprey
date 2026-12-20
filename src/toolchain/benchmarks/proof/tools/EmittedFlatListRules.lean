/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] [BUILTIN-LIST-APPEND] [BUILTIN-LIST-SLICE] (#619, #511)
   Proves the compiled C of the flat scalar list ownership, capacity growth,
   and slice-bound clamping decisions in `src/toolchain/compiler/runtime/list_runtime.c`
   (`list_rules_def.h`):
   - `osp_list_can_fill_flat`: for ALL 3 booleans and ALL arbitrary 64-bit `own`,
     `len`, `cap`, in-place flat write requires `own == 3` (SPINE), `len >= 0`,
     and `len < cap` (never SHARED/FRONT/TAIL, never negative, never OOB at `len == cap`).
   - `osp_list_flat_next_cap`: for ALL arbitrary 64-bit `cap`, returns `64` for
     `cap <= 0`, `cap << 2` for `0 < cap < 4096`, `cap << 1` for `4096 <= cap < 1073741824`,
     and fail-closed `0` for `cap >= 1073741824` (never overflows `int32_t`).
   - `osp_list_slice_bound` (#511): for ALL arbitrary 64-bit `index` and `length`,
     clamps negative indices to `0` and past-end indices to `length`. -/
import LlvmSubset
import EmittedListRt

namespace EmittedFlatListRules
open LlvmSubset

def noCalls : CallFn := fun _ _ => fault .noFunction

def run (index : Nat) (args : List Val) : Except Fault Val :=
  match EmittedListRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    (runBlocks noCalls 4 ⟨entry :: rest⟩ 1 entry (entry.params.zip args) St.empty).map (·.1)
  | _ => .error .noFunction

def flag (b : Bool) : Val := .int (if b then 1 else 0)

private theorem andFlag (a b : Bool) :
    binary .and 1 (.int (if a = true then 1 else 0)) (.int (if b = true then 1 else 0))
      = .ok (.int (if (a && b) = true then 1 else 0)) := by
  cases a <;> cases b <;> kernel_rfl

local macro "dsimp_step" : tactic =>
  `(tactic| dsimp [forcePrefix, forceVal, forceInt, execBody, settledWhen, execInstr, execPure,
      Instr.changesState, ofTwo, evalOp, lookupReg, bound, LlvmSubset.compare,
      selected, isZeroVal, leave, Ty.bits, MonadLiftT.monadLift, liftM,
      MonadLift.monadLift, StateT.lift, StateT.bind, StateT.pure, Pure.pure,
      Bind.bind, Functor.map, Except.pure, Except.map, Except.bind])

local macro "unfold_flat" : tactic =>
  `(tactic| (
      dsimp [run, EmittedListRt.module,
        EmittedListRt.«osp_list_can_fill_flat», EmittedListRt.«osp_list_flat_next_cap»,
        EmittedListRt.«osp_list_slice_bound»,
        EmittedListRt.fn7, EmittedListRt.fn8, EmittedListRt.fn9,
        runBlocks, flag, List.append, List.zip, List.zipWith, List.length,
        List.get?Internal, getElem?]
      try dsimp_step))

/-! ### 1. `osp_list_can_fill_flat` -/

/-- Exact characterization of `osp_list_can_fill_flat` over ALL 3 flags and ALL
    arbitrary 64-bit `own`, `len`, `cap` (#619). -/
theorem can_fill_flat_exact
    (sameMade isScalar isFlat : Bool) (own len cap : Int) :
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int own, .int len, .int cap]
      = .ok (flag (sameMade && isScalar && isFlat &&
                   intEq (asSigned 64 own) 3 &&
                   intLt (-1) (asSigned 64 len) &&
                   intLt (asSigned 64 len) (asSigned 64 cap))) := by
  unfold_flat
  repeat (rw [andFlag]; unfold_flat)
  have h3 : asSigned 64 3 = 3 := rfl
  have hm1 : asSigned 64 (-1) = -1 := rfl
  rw [h3, hm1]

/-- SHARED (0), FRONT (1), and TAIL-only (2) headers can NEVER mutate a flat list in place. -/
theorem non_spine_never_fills_flat (sameMade isScalar isFlat : Bool) :
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int 0, .int 0, .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int 1, .int 0, .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int 2, .int 0, .int 64] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_⟩ <;> cases sameMade <;> cases isScalar <;> cases isFlat <;> kernel_rfl

/-- Full (`len == cap`) or negative (`len == -1`) flat buffers NEVER accept an inline write. -/
theorem full_or_neg_never_fills_flat (sameMade isScalar isFlat : Bool) :
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int 3, .int 64, .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int 3, .int (-1), .int 64] = .ok (.int 0) := by
  refine ⟨?_, ?_⟩ <;> cases sameMade <;> cases isScalar <;> cases isFlat <;> kernel_rfl

/-! ### 2. `osp_list_flat_next_cap` -/

private theorem intEq_zero_zero : intEq 0 0 = true := rfl
private theorem intEq_one_zero : intEq 1 0 = false := rfl

/-- Exact characterization of `osp_list_flat_next_cap` over ALL arbitrary 64-bit `cap` (#619). -/
theorem flat_next_cap_exact (cap s1 s2 : Int)
    (hs1 : binary .shl 64 (.int cap) (.int 1) = .ok (.int s1))
    (hs2 : binary .shl 64 (.int cap) (.int 2) = .ok (.int s2)) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap]
      = .ok (.int (if intLt (asSigned 64 cap) 1 then 64
                   else if intLt (unsigned 64 cap) 4096 then s2
                   else if intLt (unsigned 64 cap) 1073741824 then s1
                   else 0)) := by
  have h : ∀ u1, intLt (unsigned 64 cap) (unsigned 64 1073741824) = u1 →
      ∀ u2, intLt (unsigned 64 cap) (unsigned 64 4096) = u2 →
      ∀ neg, intLt (asSigned 64 cap) (asSigned 64 1) = neg →
      run EmittedListRt.«osp_list_flat_next_cap» [.int cap]
        = .ok (.int (if neg then 64 else if u2 then s2 else if u1 then s1 else 0)) := by
    intro u1 hu1 u2 hu2 neg hneg
    unfold_flat
    rw [hs1, hu1]
    cases u1 <;> (
      dsimp_step
      try rw [intEq_zero_zero]
      try rw [intEq_one_zero]
      dsimp_step
      rw [hu2, hs2]
      cases u2 <;> (
        dsimp_step
        try rw [intEq_zero_zero]
        try rw [intEq_one_zero]
        dsimp_step
        rw [hneg]
        cases neg <;> (
          dsimp_step
          try rw [intEq_zero_zero]
          try rw [intEq_one_zero]
          kernel_rfl)))
  exact h _ rfl _ rfl _ rfl

/-- For EVERY non-positive 64-bit `cap <= 0`, `osp_list_flat_next_cap` returns `64`. -/
theorem flat_next_cap_nonpos (cap s1 s2 : Int)
    (hs1 : binary .shl 64 (.int cap) (.int 1) = .ok (.int s1))
    (hs2 : binary .shl 64 (.int cap) (.int 2) = .ok (.int s2))
    (h : intLt (asSigned 64 cap) 1 = true) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 64) := by
  rw [flat_next_cap_exact cap s1 s2 hs1 hs2, h]
  rfl

/-- For EVERY positive 64-bit `cap >= 1073741824` (`cap * 2 > INT32_MAX`),
    `osp_list_flat_next_cap` returns fail-closed `0` (never wraps `int32_t`). -/
theorem flat_next_cap_overflow_zero (cap s1 s2 : Int)
    (hs1 : binary .shl 64 (.int cap) (.int 1) = .ok (.int s1))
    (hs2 : binary .shl 64 (.int cap) (.int 2) = .ok (.int s2))
    (hpos : intLt (asSigned 64 cap) 1 = false)
    (hbig1 : intLt (unsigned 64 cap) 4096 = false)
    (hbig2 : intLt (unsigned 64 cap) 1073741824 = false) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 0) := by
  rw [flat_next_cap_exact cap s1 s2 hs1 hs2, hpos, hbig1, hbig2]
  rfl

/-- Concrete growth-schedule and overflow-boundary witnesses. -/
theorem flat_next_cap_schedule :
    run EmittedListRt.«osp_list_flat_next_cap» [.int 0] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int (-5)] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 64] = .ok (.int 256) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 256] = .ok (.int 1024) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1024] = .ok (.int 4096) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 4096] = .ok (.int 8192) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741823] = .ok (.int 2147483646) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741824] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 9223372036854775807] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 3. `osp_list_slice_bound` (#511) -/

private theorem forceNat_id (n : Nat) (k : Nat → β) : forceNat n k = k n := by
  cases n <;> rfl

private theorem forceInt_id (x : Int) (k : Int → β) : forceInt x k = k x := by
  cases x with
  | ofNat n => exact forceNat_id n (fun n => k (.ofNat n))
  | negSucc n => exact forceNat_id n (fun n => k (.negSucc n))

/-- Exact characterization of `osp_list_slice_bound` over ALL arbitrary `index` and `length` (#511). -/
theorem slice_bound_exact (index length : Int) :
    run EmittedListRt.«osp_list_slice_bound» [.int index, .int length]
      = .ok (.int (if intLt (asSigned 64 index) 0 then 0
                   else wrap 64 (if intLt (asSigned 64 index) (asSigned 64 length) then asSigned 64 index
                                 else asSigned 64 length))) := by
  have h : ∀ neg, intLt (asSigned 64 index) (asSigned 64 0) = neg →
      ∀ lt, intLt (asSigned 64 index) (asSigned 64 length) = lt →
      run EmittedListRt.«osp_list_slice_bound» [.int index, .int length]
        = .ok (.int (if neg then 0 else wrap 64 (if lt then asSigned 64 index else asSigned 64 length))) := by
    intro neg hneg lt hlt
    unfold_flat
    dsimp [binary]
    rw [forceInt_id, forceInt_id, hneg, hlt]
    cases neg <;> cases lt <;> (
      dsimp_step
      try rw [intEq_zero_zero]
      try rw [intEq_one_zero]
      kernel_rfl)
  exact h _ rfl _ rfl

/-- True when `v` fits in signed 64-bit two's complement (`-2^63 ≤ v < 2^63`). -/
def inI64 (v : Int) : Bool :=
  intLe (Int.negOfNat (2 ^ 63)) v && intLt v (Int.ofNat (2 ^ 63))

private theorem wrap64_inI64 (v : Int) (h : inI64 v = true) : wrap 64 v = v := by
  change (if inI64 v then v else fastBmod 64 v) = v
  rw [h]; rfl

/-- Every negative index clamps to `0`, for ANY `length`. -/
theorem slice_bound_neg_is_zero (index length : Int)
    (hneg : intLt (asSigned 64 index) 0 = true) :
    run EmittedListRt.«osp_list_slice_bound» [.int index, .int length] = .ok (.int 0) := by
  rw [slice_bound_exact index length, hneg]
  rfl

/-- Every non-negative `i64` index past an `i64` `length` clamps to `length`. -/
theorem slice_bound_past_end_clamps (index length : Int)
    (hl : inI64 length = true)
    (hnonneg : intLt (asSigned 64 index) 0 = false)
    (hpast : intLt (asSigned 64 index) (asSigned 64 length) = false) :
    run EmittedListRt.«osp_list_slice_bound» [.int index, .int length]
      = .ok (.int length) := by
  rw [slice_bound_exact index length, hnonneg, hpast]
  change Except.ok (Val.int (wrap 64 (wrap 64 length))) = Except.ok (Val.int length)
  rw [wrap64_inI64 length hl, wrap64_inI64 length hl]

/-- Every in-bounds `i64` index (`0 ≤ index < length`) is returned unchanged. -/
theorem slice_bound_in_bounds (index length : Int)
    (hi : inI64 index = true)
    (hnonneg : intLt (asSigned 64 index) 0 = false)
    (hlt : intLt (asSigned 64 index) (asSigned 64 length) = true) :
    run EmittedListRt.«osp_list_slice_bound» [.int index, .int length]
      = .ok (.int index) := by
  rw [slice_bound_exact index length, hnonneg, hlt]
  change Except.ok (Val.int (wrap 64 (wrap 64 index))) = Except.ok (Val.int index)
  rw [wrap64_inI64 index hi, wrap64_inI64 index hi]

/-- Boundary witnesses for `osp_list_slice_bound` (#511). -/
theorem slice_bound_witnesses :
    run EmittedListRt.«osp_list_slice_bound» [.int (-1), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int (-9223372036854775808), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 0, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 4, .int 10] = .ok (.int 4) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 10, .int 10] = .ok (.int 10) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 11, .int 10] = .ok (.int 10) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 5, .int 0] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end EmittedFlatListRules
