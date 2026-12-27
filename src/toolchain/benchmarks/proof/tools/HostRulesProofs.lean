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
    what the rule allows and nothing more. `pathFailureOf` and `randomBufferBytes` are the steps
    that used to follow a rule in C, so what the caller does with those two answers is generated too;
  - `osp_ffi_address_ok`, which compares unsigned words and is still written by hand.
  Trusted: Lean.
-/

namespace runtime.HostRulesProofs

open runtime.HostRules
open Int64Facts

private theorem most : (65536 : Int64).toInt = 65536 := by decide

/-- What a call that takes a missing path for done reports: nothing exactly when nothing failed or the failure is one of
    the platform's two numbers for a path that is not there, and in every other case the very failure that happened.
    If this is false: removing a file that you may not remove reports success and the file is still there, or removing
    one that is already gone fails, or the error you get names another failure than the one that happened. -/
theorem path_failure_kept (err noEntry notDirectory : Int64) :
    (pathFailureOf err noEntry notDirectory = 0 ↔ err = 0 ∨ err = noEntry ∨ err = notDirectory) ∧
    (pathFailureOf err noEntry notDirectory = 0 ∨ pathFailureOf err noEntry notDirectory = err) := by
  unfold pathFailureOf pathAbsentOf
  by_cases first : err = noEntry <;> by_cases second : err = notDirectory <;> simp [first, second]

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

/-- `secureRandomBytes` accepts a count exactly when it is a size of at most 65536 bytes, and the block it then asks
    the allocator for is never empty and otherwise holds exactly the bytes drawn.
    If this is false: a negative count is turned into a huge size and the draw runs past the block, a count above the
    documented 65536 is drawn, a count inside it is refused, or the block is smaller than the bytes written to it. -/
theorem random_draw_fits (count : Int64) :
    (randomCountOk count = true ↔ 0 ≤ count.toInt ∧ (randomBufferBytes count).toInt ≤ 65536) ∧
    1 ≤ (randomBufferBytes count).toInt ∧
    (0 < count.toInt → randomBufferBytes count = count) := by
  have fill : (randomBufferBytes count).toInt = if 0 < count.toInt then count.toInt else 1 := by
    unfold randomBufferBytes
    split <;> rename_i h <;> simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt] at h <;> simp [h, one_toInt]
  refine ⟨?_, ?_, ?_⟩
  · rw [fill]
    simp only [randomCountOk, randomBytesMax, Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le,
      zero_toInt, most]
    split <;> omega
  · rw [fill]; split <;> omega
  · intro some
    unfold randomBufferBytes
    simp [Int64.lt_iff_toInt_lt, zero_toInt, some]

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

/-- What `ffiIndexOk` answers, as numbers. -/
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

/-- An index into an accepted span is accepted exactly when every byte of its element lies inside the bytes of the
    span's elements, counted in exact integers.
    If this is false: `ffiRead` or `ffiWrite` touches bytes before or after the array, or refuses an element that
    lies wholly inside it.
    Given span: runtime.HostRules.ffiValidSpan (ffi_runtime.c#osp_ffi_borrow asks it in the same call; ffi_runtime.c#element reads the count and stride of a cell, and ffi_runtime.c#osp_ffi_allocate makes a cell only from a span that it accepted) -/
theorem ffi_index_exact (index count stride capacity : Int64)
    (span : ffiValidSpan count stride capacity = true) :
    ffiIndexOk index count = true ↔
      0 ≤ index.toInt * stride.toInt ∧ index.toInt * stride.toInt + stride.toInt ≤ count.toInt * stride.toInt := by
  obtain ⟨_, wide, _⟩ := (ffi_valid_span_iff count stride capacity).mp span
  have spread : (index.toInt + 1) * stride.toInt = index.toInt * stride.toInt + stride.toInt := by
    rw [Int.add_mul, Int.one_mul]
  rw [index_numbers, ← spread]
  constructor
  · rintro ⟨first, last⟩
    exact ⟨Int.mul_nonneg first (by omega), Int.mul_le_mul_of_nonneg_right (by omega) (by omega)⟩
  · rintro ⟨first, last⟩
    refine ⟨?_, ?_⟩
    · exact Int.nonneg_of_mul_nonneg_left first wide
    · have := Int.le_of_mul_le_mul_right last wide
      omega

/-- Every byte of an accepted element lies inside the capacity that its span was accepted for.
    If this is false: `ffiRead`, `ffiWrite` or `ffiBorrow` reads or writes outside the memory of the array.
    Given span: runtime.HostRules.ffiValidSpan (as for ffi_index_exact)
    Given inside: runtime.HostRules.ffiIndexOk (ffi_runtime.c#element and ffi_runtime.c#osp_ffi_borrow ask it before they touch the element) -/
theorem ffi_element_stays_inside (index count stride capacity : Int64)
    (span : ffiValidSpan count stride capacity = true) (inside : ffiIndexOk index count = true) :
    0 ≤ index.toInt * stride.toInt ∧
      index.toInt * stride.toInt + stride.toInt ≤ capacity.toInt := by
  obtain ⟨_, _, fit⟩ := (ffi_valid_span_iff count stride capacity).mp span
  have := (ffi_index_exact index count stride capacity span).mp inside
  omega

end runtime.HostRulesProofs
