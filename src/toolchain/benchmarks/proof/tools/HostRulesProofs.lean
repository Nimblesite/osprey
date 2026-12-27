import host_rules
import Int64Facts

/-!
  What the host builtins' and the checked FFI memory's pure decisions answer, for every
  input ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C]). This file imports
  `src/toolchain/compiler/runtime/host_rules.lean`, the one that the runtime's build writes
  `host_rules_gen.h` from, so a wrong rule there fails here.
  `make _test_host_rules_proofs` checks it.

  Not proved here:
  - the generator. The C is written from these definitions by `osprey-lean`, which is not proved;
  - the C compiler, and that C's `int64_t` and `bool` behave as Lean's `Int64` and `Bool`;
  - that the runtime calls each rule with the facts its parameters are named for, or does
    what the rule allows and nothing more;
  - `osp_ffi_address_ok`, which compares unsigned words and is still written by hand.
  Trusted: Lean.
-/

namespace runtime.HostRulesProofs

open runtime.HostRules
open Int64Facts

private theorem most : (65536 : Int64).toInt = 65536 := by decide

/-- A failure counts as "the path is not there" only for the platform's two numbers for
    it, so a refused permission or any other failure is never swallowed. -/
theorem path_absent_iff (err noEntry notDirectory : Int64) :
    pathAbsentOf err noEntry notDirectory = true ↔ err = noEntry ∨ err = notDirectory := by
  simp [pathAbsentOf]

/-- A read-only path never reports a write bit, every path reports the read bits, and the
    search bits are reported for directories only. -/
theorem win_mode_bits_exact (readonly directory : Bool) :
    winModeBits readonly directory &&& 146 = (if readonly then 0 else 146) ∧
    winModeBits readonly directory &&& 292 = 292 ∧
    winModeBits readonly directory &&& 73 = (if directory then 73 else 0) ∧
    winModeBits readonly directory &&& 511 = winModeBits readonly directory := by
  cases readonly <;> cases directory <;> decide

/-- `secureRandomBytes` draws only 0 to 65536 bytes. -/
theorem random_count_iff (count : Int64) :
    randomCountOk count = true ↔ 0 ≤ count.toInt ∧ count.toInt ≤ 65536 := by
  simp [randomCountOk, randomBytesMax, Int64.le_iff_toInt_le, zero_toInt, most]

/-- An index is accepted only inside the array. -/
theorem ffi_index_iff (index count : Int64) :
    ffiIndexOk index count = true ↔ 0 ≤ index.toInt ∧ index.toInt < count.toInt := by
  simp [ffiIndexOk, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, zero_toInt]

private theorem quotient_bound {count stride capacity : Int} (items : 0 < count) (wide : 0 < stride) :
    count ≤ capacity.tdiv stride ↔ count * stride ≤ capacity := by
  by_cases room : 0 ≤ capacity
  · rw [Int.tdiv_eq_ediv_of_nonneg room]
    exact Int.le_ediv_iff_mul_le wide
  · have none : capacity.tdiv stride ≤ 0 := by
      have flip : capacity.tdiv stride = -((-capacity).tdiv stride) := by
        rw [Int.neg_tdiv, Int.neg_neg]
      rw [flip, Int.tdiv_eq_ediv_of_nonneg (by omega)]
      have : 0 ≤ (-capacity) / stride := Int.ediv_nonneg (by omega) (by omega)
      omega
    have positive : 0 < count * stride := Int.mul_pos items wide
    constructor <;> intro <;> omega

/-- A span is accepted only when it has elements of a positive size and all of its bytes,
    counted in exact integers, fit the capacity: the product never wraps. -/
theorem ffi_valid_span_iff (count stride capacity : Int64) :
    ffiValidSpan count stride capacity = true ↔
      0 < count.toInt ∧ 0 < stride.toInt ∧ count.toInt * stride.toInt ≤ capacity.toInt := by
  simp only [ffiValidSpan, Bool.and_eq_true, decide_eq_true_eq, gt_iff_lt, Int64.lt_iff_toInt_lt,
    Int64.le_iff_toInt_le, zero_toInt, and_assoc]
  constructor
  · rintro ⟨items, wide, fit⟩
    rw [toInt_div (by omega)] at fit
    exact ⟨items, wide, (quotient_bound items wide).mp fit⟩
  · rintro ⟨items, wide, fit⟩
    refine ⟨items, wide, ?_⟩
    rw [toInt_div (by omega)]
    exact (quotient_bound items wide).mpr fit

/-- Every byte of an accepted element lies inside an accepted span: for an accepted index
    the end of its element, in exact integers, is at most the capacity. -/
theorem ffi_element_stays_inside (index count stride capacity : Int64)
    (span : ffiValidSpan count stride capacity = true) (inside : ffiIndexOk index count = true) :
    0 ≤ index.toInt * stride.toInt ∧
      index.toInt * stride.toInt + stride.toInt ≤ capacity.toInt := by
  obtain ⟨_, wide, fit⟩ := (ffi_valid_span_iff count stride capacity).mp span
  obtain ⟨first, last⟩ := (ffi_index_iff index count).mp inside
  have step : (index.toInt + 1) * stride.toInt ≤ count.toInt * stride.toInt :=
    Int.mul_le_mul_of_nonneg_right (by omega) (by omega)
  have start : 0 ≤ index.toInt * stride.toInt := Int.mul_nonneg first (by omega)
  have spread : (index.toInt + 1) * stride.toInt = index.toInt * stride.toInt + stride.toInt := by
    rw [Int.add_mul, Int.one_mul]
  omega

end runtime.HostRulesProofs
