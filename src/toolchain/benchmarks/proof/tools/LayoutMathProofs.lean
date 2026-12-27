/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import layout_math

/-!
  What the compiler's C record arithmetic answers, for every 64-bit offset and size and every
  alignment of at least 1
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-RUST]). This file imports
  `src/toolchain/crates/osprey-codegen/src/c_struct/layout_math.lean`, the one that the build of
  `osprey-codegen` writes its Rust from, so a wrong rule there fails here.
  `make _test_layout_proofs` checks it on every CI run.

  Stated: rounding an offset up lands on the least multiple of the alignment that is not below
  the offset, the end of a field is the offset plus the size, and each "fits" test is true exactly
  when the true answer is a 64-bit word. Where a test is false, the function's answer has wrapped
  modulo `2 ^ 64`. For an alignment of `0` the padding is `0` and nothing is said about multiples.

  Not proved here:
  - that the compiler asks the "fits" test before it uses an answer, and refuses the record when
    the test is false. `align_up` and `field_end` in `c_struct.rs` do that by hand, and
    `c_struct::tests::align_up_rejects_u64_overflow` tests it (`record-refusal`);
  - that a whole record gets the layout the C ABI gives it. `CStructLayout::build` calls these
    functions field by field, and `c_struct::c_layouts` tests that against Clang;
  - the generator. The Rust is written from these definitions by `osprey-lean`, which is not
    proved: `make _test_rust_agrees_with_lean` runs Lean and the generated Rust on the same
    chosen inputs and compares every answer.
  Trusted: Lean and the Rust compiler.
-/

namespace codegen.LayoutMathProofs

open codegen.LayoutMath

/-- The true bytes to skip after `n` to reach a multiple of `a`. -/
def skip (n a : Nat) : Nat := if a ≤ 1 then 0 else if n % a = 0 then 0 else a - n % a

private theorem rest_exact (offset align : UInt64) :
    (offset - offset / align * align).toNat = offset.toNat % align.toNat := by
  have small : offset.toNat / align.toNat * align.toNat ≤ offset.toNat := Nat.div_mul_le_self _ _
  have word := offset.toNat_lt
  have product : (offset / align * align).toNat = offset.toNat / align.toNat * align.toNat := by
    rw [UInt64.toNat_mul, UInt64.toNat_div]; exact Nat.mod_eq_of_lt (by omega)
  have below : offset / align * align ≤ offset := by rw [UInt64.le_iff_toNat_le, product]; exact small
  rw [UInt64.toNat_sub_of_le _ _ below, product]
  have := Nat.div_add_mod offset.toNat align.toNat
  rw [Nat.mul_comm] at this; omega

/-- The padding is the true number of bytes to skip, for every offset and alignment. -/
theorem padding_exact (offset align : UInt64) :
    (padding offset align).toNat = skip offset.toNat align.toNat := by
  unfold padding skip
  by_cases narrow : align ≤ 1
  · have : align.toNat ≤ 1 := by simpa [UInt64.le_iff_toNat_le] using narrow
    simp [narrow, this]
  · have wide : ¬ align.toNat ≤ 1 := by simpa [UInt64.le_iff_toNat_le] using narrow
    have rest := rest_exact offset align
    simp only [narrow, wide, if_false]
    by_cases even : offset - offset / align * align = 0
    · have : offset.toNat % align.toNat = 0 := by rw [← rest, even]; rfl
      simp [even, this]
    · have odd : ¬ offset.toNat % align.toNat = 0 := by
        intro zero; apply even; apply UInt64.toNat_inj.mp; rw [rest, zero]; rfl
      have under : offset.toNat % align.toNat < align.toNat := Nat.mod_lt _ (by omega)
      have below : offset - offset / align * align ≤ align := by
        rw [UInt64.le_iff_toNat_le, rest]; omega
      simp only [beq_iff_eq, even, odd, if_false]
      rw [UInt64.toNat_sub_of_le _ _ below, rest]

private theorem sum_fits (a b : UInt64) : a ≤ a + b ↔ a.toNat + b.toNat < 2 ^ 64 := by
  have := a.toNat_lt; have := b.toNat_lt
  rw [UInt64.le_iff_toNat_le, UInt64.toNat_add]
  constructor
  · intro kept
    by_cases fits : a.toNat + b.toNat < 2 ^ 64
    · exact fits
    · have : (a.toNat + b.toNat) % 2 ^ 64 = a.toNat + b.toNat - 2 ^ 64 := by
        rw [Nat.mod_eq_sub_mod (by omega)]; exact Nat.mod_eq_of_lt (by omega)
      omega
  · intro fits; rw [Nat.mod_eq_of_lt fits]; omega

private theorem sum_exact {a b : UInt64} (fits : a.toNat + b.toNat < 2 ^ 64) :
    (a + b).toNat = a.toNat + b.toNat := by
  rw [UInt64.toNat_add]; exact Nat.mod_eq_of_lt fits

/-- `alignedFits` is true exactly when the rounded offset is a 64-bit word.
    If this is false: a C record whose field offset wraps past 64 bits is accepted, and the field is read at a wrong address. -/
theorem alignedFits_iff (offset align : UInt64) :
    alignedFits offset align = true ↔ offset.toNat + skip offset.toNat align.toNat < 2 ^ 64 := by
  unfold alignedFits
  rw [decide_eq_true_iff, sum_fits, padding_exact]

/-- When it fits, `aligned` is the offset plus the true padding: nothing wrapped. -/
theorem aligned_exact {offset align : UInt64} (fits : alignedFits offset align = true) :
    (aligned offset align).toNat = offset.toNat + skip offset.toNat align.toNat := by
  unfold aligned
  rw [sum_exact (by rw [padding_exact]; exact (alignedFits_iff offset align).mp fits), padding_exact]

/-- The true rounded offset is a multiple of the alignment. -/
theorem skip_lands (n : Nat) {a : Nat} (real : 1 ≤ a) : (n + skip n a) % a = 0 := by
  unfold skip
  by_cases narrow : a ≤ 1
  · have : a = 1 := by omega
    simp [this, Nat.mod_one]
  · simp only [narrow, if_false]
    by_cases even : n % a = 0
    · simp [even]
    · have under : n % a < a := Nat.mod_lt _ (by omega)
      have split := Nat.div_add_mod n a
      simp only [even, if_false]
      have : n + (a - n % a) = a * (n / a + 1) := by rw [Nat.mul_add]; omega
      rw [this]; exact Nat.mul_mod_right _ _

/-- The true padding is less than the alignment. -/
theorem skip_small (n : Nat) {a : Nat} (real : 1 ≤ a) : skip n a < a := by
  unfold skip; split
  · omega
  · split <;> omega

/-- No multiple of the alignment lies between the offset and the true rounded offset. -/
theorem skip_least {n a m : Nat} (multiple : m % a = 0) (after : n ≤ m) : n + skip n a ≤ m := by
  unfold skip
  by_cases narrow : a ≤ 1
  · simp [narrow]; exact after
  · simp only [narrow, if_false]
    by_cases even : n % a = 0
    · simp [even]; exact after
    · simp only [even, if_false]
      have under : n % a < a := Nat.mod_lt _ (by omega)
      have split := Nat.div_add_mod n a
      have whole := Nat.div_add_mod m a
      rw [multiple] at whole
      have more : n / a < m / a := by
        apply Nat.lt_of_not_le; intro fewer
        have := Nat.mul_le_mul_left a fewer
        omega
      have := Nat.mul_le_mul_left a (Nat.succ_le_of_lt more)
      rw [Nat.mul_succ] at this
      omega

/-- What the compiler gets from `align_up`: when it fits, the least multiple of the alignment
    that is not below the offset, less than one alignment away.
    If this is false: Osprey puts a C struct field at another offset than the C compiler does, so a value passed to C is read from the wrong bytes. -/
theorem aligned_is_the_least_multiple {offset align : UInt64} (real : 1 ≤ align.toNat)
    (fits : alignedFits offset align = true) :
    (aligned offset align).toNat % align.toNat = 0
    ∧ offset.toNat ≤ (aligned offset align).toNat
    ∧ (aligned offset align).toNat < offset.toNat + align.toNat
    ∧ ∀ m, m % align.toNat = 0 → offset.toNat ≤ m → (aligned offset align).toNat ≤ m := by
  rw [aligned_exact fits]
  have small := skip_small offset.toNat real
  exact ⟨skip_lands _ real, by omega, by omega, fun _ multiple after => skip_least multiple after⟩

/-- `endFits` is true exactly when the end of the field is a 64-bit word.
    If this is false: a C record whose size wraps past 64 bits is accepted, and memory past the record is read or written. -/
theorem endFits_iff (offset size : UInt64) :
    endFits offset size = true ↔ offset.toNat + size.toNat < 2 ^ 64 := by
  unfold endFits; rw [decide_eq_true_iff, sum_fits]

/-- When it fits, `fieldEnd` is the offset plus the size: nothing wrapped.
    If this is false: the next field starts at a wrong offset or the record gets a wrong size, so Osprey and C disagree on where the fields are. -/
theorem fieldEnd_exact {offset size : UInt64} (fits : endFits offset size = true) :
    (fieldEnd offset size).toNat = offset.toNat + size.toNat :=
  sum_exact ((endFits_iff offset size).mp fits)

end codegen.LayoutMathProofs
