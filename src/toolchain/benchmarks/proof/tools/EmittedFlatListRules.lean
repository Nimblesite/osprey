/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] [BUILTIN-LIST-APPEND] [BUILTIN-LIST-SLICE] (#619, #511)
   Proves the compiled C of the flat scalar list ownership, capacity growth,
   and slice-bound clamping decisions in `src/toolchain/compiler/runtime/list_runtime.c`
   (`list_rules_def.h`):
   - `osp_list_can_fill_flat`: for ALL 3 booleans and ALL arbitrary 64-bit `own`,
     `len`, `cap`, in-place flat write requires `own == 3` (SPINE), `len >= 0`,
     and `len < cap` (never SHARED/FRONT/TAIL, never negative, never OOB at `len == cap`).
   - `osp_list_flat_next_cap` is in `EmittedFlatListGrowth.lean`.
   - `osp_list_slice_bound` (#511): for ALL arbitrary 64-bit `index` and `length`,
     clamps negative indices to `0` and past-end indices to `length`.
   - `osp_list_can_drop_flat_in_place` (#565): for ALL 3 booleans and ALL arbitrary
     64-bit `own`, `n`, `len`, in-place flat offset advance requires `own == 3`
     (SPINE), `n >= 0`, and `n < len`.
   - `osp_list_can_concat_flat_in_place` (#565): for ALL 3 booleans and ALL arbitrary
     64-bit `own`, `offset`, `len`, `cap`, `b_len`, returns `1` (direct append at
     `offset + len`), `2` (in-place `memmove` to `0` + append), or `0` (grow/rebuild),
     never accepting non-SPINE, non-positive `b_len`, negative fields, or OOB spans.

   WHAT THIS IS ABOUT: each rule compiled as a function of its own (`-DOSP_PROOF_NOINLINE`) with the command that
   builds `bin/list_runtime.o`. NOT THE SHIPPED BUILD: in the archives every rule is `always_inline` and has no IR
   of its own. It is copied into its callers in `list_runtime.c`, and nothing here is about those copies.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedListRt

namespace EmittedFlatListRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedListRt` on `args`; its return value. -/
def run := runLeaf EmittedListRt.module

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
  run_leaf []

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

/-! ### 2. `osp_list_slice_bound` (#511) -/

/-- Exact characterization of `osp_list_slice_bound` over ALL arbitrary `index` and `length` (#511). -/
theorem slice_bound_exact (index length : Int) :
    run EmittedListRt.«osp_list_slice_bound» [.int index, .int length]
      = .ok (.int (if intLt (asSigned 64 index) 0 then 0
                   else wrap 64 (if intLt (asSigned 64 index) (asSigned 64 length) then asSigned 64 index
                                 else asSigned 64 length))) := by
  have least : binary .smin 64 (.int index) (.int length) =
      .ok (.int (wrap 64 (if intLt (asSigned 64 index) (asSigned 64 length) then asSigned 64 index
        else asSigned 64 length))) := by
    change (forceInt (asSigned 64 index) fun a => forceInt (asSigned 64 length) fun b =>
      (Except.ok (if intLt a b then a else b) : Except Fault Int)).bind (fun word => .ok (Val.int (wrap 64 word))) = _
    rw [forceInt_eq, forceInt_eq]
    rfl
  run_leaf [least]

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

/-! ### 3. `osp_list_can_drop_flat_in_place` (#565) -/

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
  run_leaf []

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

/-! ### 4. `osp_list_can_concat_flat_in_place` (#565) -/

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

/-- `a - b` as the compiled code computes it: a word of 64 bits. -/
def minus (a b : Int) : Int := wrap 64 (signedSubFast 65 a b)

private theorem minus_answers (a b : Int) :
    binary .sub 64 (.int a) (.int b) = .ok (.int (minus a b)) := rfl

/-- Exact characterization of `osp_list_can_concat_flat_in_place` over ALL 3 flags
    and ALL arbitrary 64-bit `own`, `offset`, `len`, `cap`, `bLen` (#565). -/
theorem can_concat_flat_exact
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int (if concatFlatOk sameMade isScalar isFlat own offset len cap bLen (minus cap offset)
                   then concatFlatAction (minus cap len) (minus (minus cap len) offset) bLen else 0)) := by
  run_leaf [minus_answers cap len, minus_answers (minus cap len) offset, minus_answers cap offset]

/-- SHARED (0), FRONT (1), and TAIL-only (2) headers NEVER mutate a flat buffer
    on `listConcat`, for ALL `offset`, `len`, `cap`, `bLen`. -/
theorem non_spine_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int)
    (hnot : intEq (asSigned 64 own) 3 = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact]
  unfold concatFlatOk
  rw [hnot, bool_and_false, bool_false_and, bool_and_false, bool_and_false, bool_and_false]
  rfl

/-- Non-positive `bLen <= 0` NEVER triggers in-place concat, for ALL headers. -/
theorem nonpos_blen_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int)
    (hblen : intLt 0 (asSigned 64 bLen) = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact]
  unfold concatFlatOk
  rw [hblen, bool_and_false, bool_and_false, bool_and_false, bool_and_false]
  rfl

/-- Out-of-bounds `len >u cap - offset` NEVER triggers in-place concat,
    preventing any buffer overwrite (and automatically rejecting negative `len`). -/
theorem oob_span_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int)
    (hoob : intLe (unsigned 64 len) (unsigned 64 (minus cap offset)) = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int offset, .int len, .int cap, .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact]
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
