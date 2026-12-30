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
  - which failure `pathFailureOf` reports: nothing here is about it;
  - `osp_ffi_address_ok`, which compares unsigned words and is still written by hand.
  Trusted: Lean.
-/

namespace runtime.HostRulesProofs

open runtime.HostRules
open Int64Facts

private theorem most : (65536 : Int64).toInt = 65536 := by decide

/-- A read-only path never reports a write bit, every path reports the read bits, the search bits are reported for
    directories only, and no bit outside the nine permission bits is ever set.
    If this is false: on Windows `fileMode` says that a read-only file can be written, that a file cannot be read, or
    that a plain file can be searched like a directory, and a program that trusts it writes where it must not. -/
theorem win_mode_bits_exact (readonly directory : Bool) :
    winModeBits readonly directory &&& 146 = (if readonly then 0 else 146) ∧
    winModeBits readonly directory &&& 292 = 292 ∧
    winModeBits readonly directory &&& 73 = (if directory then 73 else 0) ∧
    winModeBits readonly directory &&& 511 = winModeBits readonly directory := by
  cases readonly <;> cases directory <;> decide

/-- The claim above leaves no choice: the three masks together are all nine bits, and it says what is under each. -/
private theorem win_mode_bits_exact_only (mode : Bool → Bool → Int64)
    (claim : ∀ readonly directory : Bool,
      mode readonly directory &&& 146 = (if readonly then 0 else 146) ∧
      mode readonly directory &&& 292 = 292 ∧
      mode readonly directory &&& 73 = (if directory then 73 else 0) ∧
      mode readonly directory &&& 511 = mode readonly directory) : mode = winModeBits := by
  funext readonly directory
  have here := claim readonly directory
  have there := win_mode_bits_exact readonly directory
  have both : ∀ m n x y : Int64, x &&& m = y &&& m → x &&& n = y &&& n → x &&& (m ||| n) = y &&& (m ||| n) := by
    intro m n x y one other
    simp only [← Int64.toBitVec_inj, Int64.toBitVec_and, Int64.toBitVec_or, BitVec.and_or_distrib_left] at *
    rw [one, other]
  have all := both _ 73 _ _ (both 146 292 _ _ (here.1.trans there.1.symm) (here.2.1.trans there.2.1.symm))
    (here.2.2.1.trans there.2.2.1.symm)
  exact here.2.2.2.symm.trans (all.trans there.2.2.2)

/-- `secureRandomBytes` accepts a count exactly when it is a size of at most 65536 bytes, and the block it then asks
    the allocator for is never empty and otherwise holds exactly the bytes drawn.
    If this is false: a negative count is turned into a huge size and the draw runs past the block, a count above the
    documented 65536 is drawn, a count inside it is refused, or the block is smaller than the bytes written to it. -/
theorem random_draw_fits (count : Int64) :
    (randomCountOk count = true ↔ 0 ≤ count.toInt ∧ (randomBufferBytes count).toInt ≤ 65536) ∧
    (randomBufferBytes count).toInt = max 1 count.toInt := by
  have fill : (randomBufferBytes count).toInt = if 0 < count.toInt then count.toInt else 1 := by
    unfold randomBufferBytes
    split <;> rename_i h <;> simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt] at h <;> simp [h, one_toInt]
  refine ⟨?_, by rw [fill]; split <;> omega⟩
  · rw [fill]
    simp only [randomCountOk, randomBytesMax, Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le,
      zero_toInt, most]
    split <;> omega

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

-- WEAK: it only repeats the code.
/-- What `ffiIndexOk` answers, as numbers. CONSTRUCTED, NOT YET PROVEN. -/
private theorem index_numbers (index count : Int64) :
    ffiIndexOk index count = true ↔ 0 ≤ index.toInt ∧ index.toInt < count.toInt := by
  simp [ffiIndexOk, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, zero_toInt]

/-- A span is accepted exactly when it has elements of a positive size and all of its bytes, counted in exact integers,
    fit the capacity: the product never wraps.
    If this is false: `ffiAllocate` or `ffiBorrow` takes an array whose size in bytes wrapped around, and a later read
    or write lands outside the memory that was allocated; or an array that fits is refused. -/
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

/-- An index is accepted exactly when every byte of its element lies inside the bytes of the span, counted in exact
    integers, whatever the size of an element: `extra` is that size less one, so it covers every size from one byte up. A
    span that `ffi_valid_span_iff` accepts has elements of such a size, and all of its bytes fit the capacity.
    If this is false: `ffiRead`, `ffiWrite` or `ffiBorrow` touches bytes before or after the array, or refuses an element
    that lies wholly inside it. -/
theorem ffi_index_exact (index count : Int64) (extra : Nat) :
    ffiIndexOk index count = true ↔
      0 ≤ index.toInt * (extra + 1) ∧ index.toInt * (extra + 1) + (extra + 1) ≤ count.toInt * (extra + 1) := by
  have wide : (0 : Int) < extra + 1 := by omega
  have spread : (index.toInt + 1) * (extra + 1 : Int) = index.toInt * (extra + 1) + (extra + 1) := by
    rw [Int.add_mul, Int.one_mul]
  rw [index_numbers, ← spread]
  constructor
  · rintro ⟨first, last⟩
    exact ⟨Int.mul_nonneg first (by omega), Int.mul_le_mul_of_nonneg_right (by omega) (by omega)⟩
  · rintro ⟨first, last⟩
    have := Int.le_of_mul_le_mul_right last wide
    exact ⟨Int.nonneg_of_mul_nonneg_left first wide, by omega⟩

end runtime.HostRulesProofs
