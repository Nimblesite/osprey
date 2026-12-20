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
     clamps negative indices to `0` and past-end indices to `length`.
   - `osp_list_can_drop_flat_in_place` (#565): for ALL 3 booleans and ALL arbitrary
     64-bit `own`, `n`, `len`, in-place flat offset advance requires `own == 3`
     (SPINE), `n >= 0`, and `n < len`.
   - `osp_list_can_concat_flat_in_place` (#565): for ALL 3 booleans and ALL arbitrary
     64-bit `own`, `offset`, `len`, `cap`, `b_len`, returns `1` (direct append at
     `offset + len`), `2` (in-place `memmove` to `0` + append), or `0` (grow/rebuild),
     never accepting non-SPINE, non-positive `b_len`, negative fields, or OOB spans. -/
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
        EmittedListRt.«osp_list_can_drop_flat_in_place»,
        EmittedListRt.«osp_list_can_concat_flat_in_place»,
        EmittedListRt.fn7, EmittedListRt.fn8, EmittedListRt.fn9,
        EmittedListRt.fn10, EmittedListRt.fn11,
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

/-! ### 4. `osp_list_can_drop_flat_in_place` (#565) -/

/-- Exact characterization of `osp_list_can_drop_flat_in_place` over ALL 3 flags
    and ALL arbitrary 64-bit `own`, `n`, `len` (#565). -/
theorem can_drop_flat_exact
    (sameMade isScalar isFlat : Bool) (own n len : Int) :
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int own, .int n, .int len]
      = .ok (flag (sameMade && isScalar && isFlat &&
                   intEq (asSigned 64 own) 3 &&
                   intLt (-1) (asSigned 64 n) &&
                   intLt (asSigned 64 n) (asSigned 64 len))) := by
  unfold_flat
  repeat (rw [andFlag]; unfold_flat)
  have h3 : asSigned 64 3 = 3 := rfl
  have hm1 : asSigned 64 (-1) = -1 := rfl
  rw [h3, hm1]

/-- SHARED (0), FRONT (1), and TAIL-only (2) headers can NEVER advance a flat
    list's offset in place. -/
theorem non_spine_never_drops_flat (sameMade isScalar isFlat : Bool) :
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int 0, .int 1, .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int 1, .int 1, .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int 2, .int 1, .int 64] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_⟩ <;> cases sameMade <;> cases isScalar <;> cases isFlat <;> kernel_rfl

/-- Negative (`n == -1`) or full/past-end (`n == len`) drops NEVER advance offset
    in place (the caller returns empty or unchanged instead). -/
theorem neg_or_past_end_never_drops_flat (sameMade isScalar isFlat : Bool) :
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int 3, .int (-1), .int 64] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int 3, .int 64, .int 64] = .ok (.int 0) := by
  refine ⟨?_, ?_⟩ <;> cases sameMade <;> cases isScalar <;> cases isFlat <;> kernel_rfl

/-! ### 5. `osp_list_can_concat_flat_in_place` (#565) -/

def concatFlatOk
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen capMinusOff : Int) : Bool :=
  intLe (unsigned 64 len) (unsigned 64 capMinusOff) &&
  (intLe (unsigned 64 offset) (unsigned 64 cap) &&
  (intLt (-1) (asSigned 64 cap) &&
   (sameMade && isScalar && isFlat &&
    intEq (asSigned 64 own) 3 &&
    intLt 0 (asSigned 64 bLen))))

def concatFlatAction (rem spare bLen : Int) : Int :=
  if intLt (unsigned 64 spare) (unsigned 64 bLen) then
    if intLt (unsigned 64 rem) (unsigned 64 bLen) then 0 else 2
  else 1

private theorem bool_and_false (b : Bool) : (b && false) = false := by
  cases b <;> rfl

private theorem bool_false_and (b : Bool) : (false && b) = false := rfl

private theorem execBody_step_int {callFn fuel instr rest env dst x st}
    (hp : instr.changesState = false)
    (he : execPure env instr = .ok ((dst, .int x) :: env)) :
    execBody callFn fuel (instr :: rest) env st =
      execBody callFn fuel rest ((dst, .int x) :: env) st := by
  dsimp [execBody, settledWhen]
  rw [hp, execInstr_computes callFn fuel env instr hp]
  dsimp [liftM, MonadLiftT.monadLift, MonadLift.monadLift, StateT.lift, StateT.bind,
    Functor.map, Bind.bind, Except.bind, Except.map]
  rw [he]
  dsimp [forcePrefix, forceVal]
  try exact forceInt_id x (fun x => execBody callFn fuel rest ((dst, .int x) :: env) st)

private theorem step_const {callFn fuel dst v rest env st} :
    execBody callFn fuel (.const dst v :: rest) env st =
      execBody callFn fuel rest ((dst, .int v) :: env) st :=
  execBody_step_int rfl rfl

private theorem step_bin {callFn fuel dst op ty l r rest env st vl vr res}
    (hl : evalOp env l = .ok (.int vl)) (hr : evalOp env r = .ok (.int vr))
    (hb : binary op ty.bits (.int vl) (.int vr) = .ok (.int res)) :
    execBody callFn fuel (.bin dst op ty l r :: rest) env st =
      execBody callFn fuel rest ((dst, .int res) :: env) st := by
  refine execBody_step_int rfl ?_
  dsimp [execPure, bound, ofTwo, Functor.map, Except.map, Bind.bind, Except.bind]
  rw [hl, hr]; dsimp; rw [hb]

private theorem step_and {callFn fuel dst l r rest env st a b}
    (hl : evalOp env l = .ok (.int (if a = true then 1 else 0)))
    (hr : evalOp env r = .ok (.int (if b = true then 1 else 0))) :
    execBody callFn fuel (.bin dst .and (.int 1) l r :: rest) env st =
      execBody callFn fuel rest ((dst, .int (if (a && b) = true then 1 else 0)) :: env) st :=
  step_bin hl hr (andFlag a b)

private theorem step_icmp {callFn fuel dst pred ty l r rest env st vl vr res}
    (hl : evalOp env l = .ok (.int vl)) (hr : evalOp env r = .ok (.int vr))
    (hc : LlvmSubset.compare pred ty.bits (.int vl) (.int vr) = .ok (.int res)) :
    execBody callFn fuel (.icmp dst pred ty l r :: rest) env st =
      execBody callFn fuel rest ((dst, .int res) :: env) st := by
  refine execBody_step_int rfl ?_
  dsimp [execPure, bound, ofTwo, Functor.map, Except.map, Bind.bind, Except.bind]
  rw [hl, hr]; dsimp; rw [hc]

private theorem step_select {callFn fuel dst c t f rest env st b vt vf}
    (hc : evalOp env c = .ok (.int (if b = true then 1 else 0)))
    (ht : evalOp env t = .ok (.int vt)) (hf : evalOp env f = .ok (.int vf)) :
    execBody callFn fuel (.select dst c t f :: rest) env st =
      execBody callFn fuel rest ((dst, .int (if b then vt else vf)) :: env) st := by
  refine execBody_step_int rfl ?_
  dsimp [execPure, bound, selected, Functor.map, Except.map, Bind.bind, Except.bind]
  rw [hc]
  cases b
  · dsimp [isZeroVal]; rw [intEq_zero_zero]; dsimp; rw [hf]
  · dsimp [isZeroVal]; rw [intEq_one_zero]; dsimp; rw [ht]

/-- Exact characterization of `osp_list_can_concat_flat_in_place` over ALL 3 flags
    and ALL arbitrary 64-bit `own`, `offset`, `len`, `cap`, `bLen` (#565). -/
theorem can_concat_flat_exact
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen rem spare capMinusOff : Int)
    (hrem : binary .sub 64 (.int cap) (.int len) = .ok (.int rem))
    (hspare : binary .sub 64 (.int rem) (.int offset) = .ok (.int spare))
    (hcapOff : binary .sub 64 (.int cap) (.int offset) = .ok (.int capMinusOff)) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int (if concatFlatOk sameMade isScalar isFlat own offset len cap bLen capMinusOff
                   then concatFlatAction rem spare bLen else 0)) := by
  have h3 : asSigned 64 3 = 3 := rfl
  have hm1 : asSigned 64 (-1) = -1 := rfl
  have h0 : asSigned 64 0 = 0 := rfl
  dsimp [run, EmittedListRt.module, EmittedListRt.«osp_list_can_concat_flat_in_place»,
    EmittedListRt.fn11, runBlocks, flag, concatFlatOk, concatFlatAction,
    forcePrefix, forceVal, List.append, List.zip, List.zipWith, List.length,
    List.get?Internal, getElem?, Bind.bind, StateT.bind, Except.bind, Except.map, Functor.map]
  repeat (rw [forceInt_id]; dsimp [forcePrefix, forceVal])
  repeat first
    | rw [step_const]
    | rw [step_and rfl rfl]
    | rw [step_bin rfl rfl hrem]
    | rw [step_bin rfl rfl hspare]
    | rw [step_bin rfl rfl hcapOff]
    | rw [step_icmp rfl rfl rfl]
    | rw [step_select rfl rfl rfl]
  dsimp [execBody, Pure.pure, StateT.pure, Bind.bind, StateT.bind, Except.bind,
    Except.map, Functor.map, liftM, MonadLiftT.monadLift, MonadLift.monadLift,
    StateT.lift, leave, evalOp, lookupReg, Ty.bits]
  rw [h3, hm1, h0]

/-- SHARED (0), FRONT (1), and TAIL-only (2) headers NEVER mutate a flat buffer
    on `listConcat`, for ALL `offset`, `len`, `cap`, `bLen`. -/
theorem non_spine_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen rem spare capMinusOff : Int)
    (hrem : binary .sub 64 (.int cap) (.int len) = .ok (.int rem))
    (hspare : binary .sub 64 (.int rem) (.int offset) = .ok (.int spare))
    (hcapOff : binary .sub 64 (.int cap) (.int offset) = .ok (.int capMinusOff))
    (hnot : intEq (asSigned 64 own) 3 = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact sameMade isScalar isFlat own offset len cap bLen
        rem spare capMinusOff hrem hspare hcapOff]
  unfold concatFlatOk
  rw [hnot, bool_and_false, bool_false_and, bool_and_false, bool_and_false, bool_and_false]
  rfl

/-- Non-positive `bLen <= 0` NEVER triggers in-place concat, for ALL headers. -/
theorem nonpos_blen_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen rem spare capMinusOff : Int)
    (hrem : binary .sub 64 (.int cap) (.int len) = .ok (.int rem))
    (hspare : binary .sub 64 (.int rem) (.int offset) = .ok (.int spare))
    (hcapOff : binary .sub 64 (.int cap) (.int offset) = .ok (.int capMinusOff))
    (hblen : intLt 0 (asSigned 64 bLen) = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact sameMade isScalar isFlat own offset len cap bLen
        rem spare capMinusOff hrem hspare hcapOff]
  unfold concatFlatOk
  rw [hblen, bool_and_false, bool_and_false, bool_and_false, bool_and_false]
  rfl

/-- Out-of-bounds `len >u cap - offset` NEVER triggers in-place concat,
    preventing any buffer overwrite (and automatically rejecting negative `len`). -/
theorem oob_span_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen rem spare capMinusOff : Int)
    (hrem : binary .sub 64 (.int cap) (.int len) = .ok (.int rem))
    (hspare : binary .sub 64 (.int rem) (.int offset) = .ok (.int spare))
    (hcapOff : binary .sub 64 (.int cap) (.int offset) = .ok (.int capMinusOff))
    (hoob : intLe (unsigned 64 len) (unsigned 64 capMinusOff) = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact sameMade isScalar isFlat own offset len cap bLen
        rem spare capMinusOff hrem hspare hcapOff]
  unfold concatFlatOk
  rw [hoob]
  rfl

/-- Concrete action (`0` grow, `1` direct append, `2` memmove+append) and
    boundary/negative witnesses for `osp_list_can_concat_flat_in_place` (#565). -/
theorem concat_flat_witnesses :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int 64, .int 20] = .ok (.int 1) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 10, .int 30, .int 64, .int 24] = .ok (.int 1) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 10, .int 30, .int 64, .int 25] = .ok (.int 2) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 160, .int 480, .int 640, .int 160] = .ok (.int 2) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 160, .int 480, .int 640, .int 161] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 2, .int 0, .int 10, .int 64, .int 20] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int 64, .int 0] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int (-1), .int 10, .int 64, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int (-1), .int 64, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int (-1), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 40, .int 30, .int 64, .int 1] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end EmittedFlatListRules
