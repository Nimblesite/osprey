import LlvmSubset
import Int64Facts
/-! draft -/
namespace SameAnswer
open LlvmSubset

/-- A word in a register. -/
abbrev word {w : Nat} (x : BitVec w) : Val := .int x.toInt

theorem wrap_word (w : Nat) (wide : 2 ≤ w) (v : Int) : wrap w v = (BitVec.ofInt w v).toInt := by
  rw [wrap_eq_bmod w wide, BitVec.toInt_ofInt]

theorem unsigned_word (w : Nat) (wide : 2 ≤ w) (v : Int) : unsigned w v = ((BitVec.ofInt w v).toNat : Int) := by
  have : Nat.beq w 1 = false := by
    cases h : Nat.beq w 1 with
    | false => rfl
    | true => exact absurd (Nat.eq_of_beq_eq_true h ▸ wide) (by decide)
  unfold unsigned
  rw [this, BitVec.toNat_ofInt]
  have : (0 : Int) < ((2 ^ w : Nat) : Int) := Int.ofNat_lt.mpr (Nat.pow_pos (by decide))
  simp only [Bool.false_eq_true, if_false]
  exact (Int.toNat_of_nonneg (Int.emod_nonneg v (Int.ne_of_gt this))).symm

theorem signed_word (w : Nat) (wide : 2 ≤ w) (v : Int) : asSigned w v = (BitVec.ofInt w v).toInt := by
  have : Nat.beq w 1 = false := by
    cases h : Nat.beq w 1 with
    | false => rfl
    | true => exact absurd (Nat.eq_of_beq_eq_true h ▸ wide) (by decide)
  unfold asSigned; rw [this]; exact wrap_word w wide v

theorem ltB (a b : Int) : intLt a b = decide (a < b) := by rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intLt_iff a b
theorem leB (a b : Int) : intLe a b = decide (a ≤ b) := by rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intLe_iff a b
theorem eqB (a b : Int) : intEq a b = decide (a = b) := by rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intEq_iff a b

variable {w : Nat}

theorem add (wide : 2 ≤ w) (a b : Int) :
    binary .add w (.int a) (.int b) = .ok (word (BitVec.ofInt w a + BitVec.ofInt w b)) := by
  show Except.ok (Val.int (wrap w (signedAddFast (w + 1) a b))) = _
  rw [signedAddFast_eq_add, wrap_word w wide, BitVec.ofInt_add]

theorem sub (wide : 2 ≤ w) (a b : Int) :
    binary .sub w (.int a) (.int b) = .ok (word (BitVec.ofInt w a - BitVec.ofInt w b)) := by
  show Except.ok (Val.int (wrap w (signedSubFast (w + 1) a b))) = _
  rw [signedSubFast_eq_sub, wrap_word w wide, Int.sub_eq_add_neg, BitVec.ofInt_add, BitVec.ofInt_neg, BitVec.sub_eq_add_neg]

theorem mul (wide : 2 ≤ w) (a b : Int) :
    binary .mul w (.int a) (.int b) = .ok (word (BitVec.ofInt w a * BitVec.ofInt w b)) := by
  show Except.ok (Val.int (wrap w (a * b))) = _
  rw [wrap_word w wide, BitVec.ofInt_mul]



section Bits
/-- One bit from the low end of `op x y`, and the rest above it. -/
private theorem peel (op : Nat → Nat → Nat) (bit : Nat) (a b : Nat) (low : op a b % 2 = bit)
    (high : op a b / 2 = op (a / 2) (b / 2)) : bit + 2 * op (a / 2) (b / 2) = op a b := by
  rw [← high, ← low]; omega

theorem natAnd_eq : ∀ (f a b : Nat), a < 2 ^ f → natAnd f a b = a &&& b
  | 0, a, b, h => by have : a = 0 := by simpa using h
                     subst this; simp [natAnd]
  | f + 1, 0, b, _ => by simp [natAnd]
  | f + 1, a + 1, 0, _ => by simp [natAnd]
  | f + 1, a + 1, b + 1, h => by
    show (if Nat.beq (b + 1) 255 && Nat.ble (a + 1) 255 then a + 1 else
      (if (a + 1) % 2 = 1 && (b + 1) % 2 = 1 then 1 else 0) + 2 * natAnd f ((a + 1) / 2) ((b + 1) / 2)) = _
    split
    · rename_i both
      rw [Bool.and_eq_true] at both
      have hb : b + 1 = 255 := Nat.eq_of_beq_eq_true both.1
      have ha : a + 1 ≤ 255 := Nat.le_of_ble_eq_true both.2
      rw [hb, show (255 : Nat) = 2 ^ 8 - 1 by decide, Nat.and_two_pow_sub_one_eq_mod, Nat.mod_eq_of_lt (by omega)]
    · rw [natAnd_eq f _ _ (by rw [Nat.pow_succ] at h; omega)]
      refine peel (· &&& ·) _ _ _ ?_ Nat.and_div_two
      have := Nat.and_mod_two_eq_one (a := a + 1) (b := b + 1)
      have := Nat.mod_two_eq_zero_or_one ((a + 1) &&& (b + 1))
      show ((a + 1) &&& (b + 1)) % 2 = _
      split <;> simp_all <;> omega

theorem natOr_eq : ∀ (f a b : Nat), a < 2 ^ f → b < 2 ^ f → natOr f a b = a ||| b
  | 0, a, b, h, g => by have : a = 0 := by simpa using h
                        have : b = 0 := by simpa using g
                        subst_vars; simp [natOr]
  | f + 1, 0, b, _, _ => by simp [natOr]
  | f + 1, a + 1, 0, _, _ => by simp [natOr]
  | f + 1, a + 1, b + 1, h, g => by
    show (if (a + 1) % 2 = 1 || (b + 1) % 2 = 1 then 1 else 0) + 2 * natOr f ((a + 1) / 2) ((b + 1) / 2) = _
    rw [Nat.pow_succ] at h g
    rw [natOr_eq f _ _ (by omega) (by omega)]
    refine peel (· ||| ·) _ _ _ ?_ Nat.or_div_two
    have := Nat.or_mod_two_eq_one (a := a + 1) (b := b + 1)
    have := Nat.mod_two_eq_zero_or_one ((a + 1) ||| (b + 1))
    show ((a + 1) ||| (b + 1)) % 2 = _
    split <;> simp_all

theorem natXor_eq : ∀ (f a b : Nat), a < 2 ^ f → b < 2 ^ f → natXor f a b = a ^^^ b
  | 0, a, b, h, g => by have : a = 0 := by simpa using h
                        have : b = 0 := by simpa using g
                        subst_vars; simp [natXor]
  | f + 1, 0, b, _, _ => by simp [natXor]
  | f + 1, a + 1, 0, _, _ => by simp [natXor]
  | f + 1, a + 1, b + 1, h, g => by
    show (if ((a + 1) % 2 = 1) != ((b + 1) % 2 = 1) then 1 else 0) + 2 * natXor f ((a + 1) / 2) ((b + 1) / 2) = _
    rw [Nat.pow_succ] at h g
    rw [natXor_eq f _ _ (by omega) (by omega)]
    refine peel (· ^^^ ·) _ _ _ ?_ Nat.xor_div_two
    have := Nat.xor_mod_two_eq_one (a := a + 1) (b := b + 1)
    have := Nat.mod_two_eq_zero_or_one ((a + 1) ^^^ (b + 1))
    show ((a + 1) ^^^ (b + 1)) % 2 = _
    split <;> simp_all
end Bits

/-- The bits an operation on words goes through are all of theirs. -/
private theorem all_bits {n : Nat} (small : n < 2 ^ w) : n < 2 ^ bitCount w := by
  refine Nat.lt_of_lt_of_le small (Nat.pow_le_pow_right (by decide) ?_)
  unfold bitCount; split
  · rename_i h; exact Nat.le_of_ble_eq_true h
  · exact Nat.le_refl _

private theorem unsigned_toInt (wide : 2 ≤ w) (x : BitVec w) : unsigned w x.toInt = (x.toNat : Int) := by
  rw [unsigned_word w wide, BitVec.ofInt_toInt]

/-- A bitwise operation reads each word's own bits, whichever way the word is written. -/
private theorem bitwise_words (wide : 2 ≤ w) (op : Nat → Nat → Nat) (x y : BitVec w) :
    bitwise w op x.toInt y.toInt = .ok (op x.toNat y.toNat : Nat) := by
  have own : ∀ (z : BitVec w) (n : Nat), z.toInt = .ofNat n → z.toNat = n := by
    intro z n same
    have := unsigned_toInt wide z
    rw [same, unsigned_word w wide] at this
    have small := z.toInt_lt
    rw [same] at small
    have h2 : (n : Int) < 2 ^ (w - 1) := small
    have : z = BitVec.ofInt w n := by rw [← BitVec.ofInt_toInt (x := z), same]; rfl
    rw [this, BitVec.toNat_ofInt]
    have h3 : n < 2 ^ (w - 1) := by exact_mod_cast h2
    have h4 : 2 ^ (w - 1) ≤ 2 ^ w := Nat.pow_le_pow_right (by decide) (by omega)
    rw [Int.emod_eq_of_lt (Int.natCast_nonneg n) (by exact_mod_cast Nat.lt_of_lt_of_le h3 h4)]; rfl
  unfold bitwise
  split
  · rename_i a b hx hy; rw [own x _ hx, own y _ hy]
  · rw [unsigned_toInt wide, unsigned_toInt wide]; rfl

private theorem word_ofNat (wide : 2 ≤ w) {n : Nat} {x : BitVec w} (same : n = x.toNat) : wrap w (n : Int) = x.toInt := by
  rw [wrap_word w wide, same, BitVec.ofInt_natCast, BitVec.ofNat_toNat, BitVec.setWidth_eq]

theorem and (wide : 2 ≤ w) (x y : BitVec w) : binary .and w (word x) (word y) = .ok (word (x &&& y)) := by
  show (bitwise w (natAnd (bitCount w)) x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  rw [bitwise_words wide]
  exact congrArg (fun v => Except.ok (Val.int v)) (word_ofNat wide (by rw [natAnd_eq _ _ _ (all_bits x.isLt)]; rfl))

theorem or (wide : 2 ≤ w) (x y : BitVec w) : binary .or w (word x) (word y) = .ok (word (x ||| y)) := by
  show (bitwise w (natOr (bitCount w)) x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  rw [bitwise_words wide]
  exact congrArg (fun v => Except.ok (Val.int v))
    (word_ofNat wide (by rw [natOr_eq _ _ _ (all_bits x.isLt) (all_bits y.isLt)]; rfl))

theorem xor (wide : 2 ≤ w) (x y : BitVec w) : binary .xor w (word x) (word y) = .ok (word (x ^^^ y)) := by
  show (bitwise w (natXor (bitCount w)) x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  rw [bitwise_words wide]
  exact congrArg (fun v => Except.ok (Val.int v))
    (word_ofNat wide (by rw [natXor_eq _ _ _ (all_bits x.isLt) (all_bits y.isLt)]; rfl))

theorem or_disjoint (wide : 2 ≤ w) (x y : BitVec w) :
    orDisjoint w (word x) (word y) = if x &&& y = 0#w then .ok (word (x + y)) else .error .poison := by
  show (bitwise w (natAnd (bitCount w)) x.toInt y.toInt >>= fun shared =>
    if intEq shared 0 then binary .or w (word x) (word y) else .error .poison) = _
  rw [bitwise_words wide, or wide, natAnd_eq _ _ _ (all_bits x.isLt)]
  show (if intEq ((x &&& y).toNat : Int) 0 then _ else _) = _
  rw [eqB]
  have same : (((x &&& y).toNat : Int) = 0) = (x &&& y = 0#w) := by
    rw [← BitVec.toNat_inj]; simp
  simp only [same, decide_eq_true_eq]
  split
  · rename_i apart; rw [BitVec.add_eq_or_of_and_eq_zero x y apart]
  · rfl

theorem flag_and (a b : Bool) : binary .and 1 (flag a) (flag b) = .ok (flag (a && b)) := and_flags a b
theorem flag_or (a b : Bool) : binary .or 1 (flag a) (flag b) = .ok (flag (a || b)) := or_flags a b
theorem flag_xor (a b : Bool) : binary .xor 1 (flag a) (flag b) = .ok (flag (a ^^ b)) := by
  cases a <;> cases b <;> kernel_rfl


/-! ### Division -/

private theorem minus_one (wide : 2 ≤ w) : (-1#w).toInt = -1 := by
  rw [BitVec.neg_one_eq_allOnes, BitVec.toInt_allOnes, if_pos (by omega)]

theorem sdiv (wide : 2 ≤ w) (x y : BitVec w) : binary .sdiv w (word x) (word y) =
    if y = 0#w ∨ (x = BitVec.intMin w ∧ y = -1#w) then .error .undefinedDivision else .ok (word (x.sdiv y)) := by
  have some' : Nat.beq w 0 = false := by cases w with | zero => omega | succ => rfl
  show (signedDivide w x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  unfold signedDivide
  rw [some']
  simp only [Bool.false_eq_true, if_false, forceInt_eq, signed_word w wide, BitVec.ofInt_toInt, eqB]
  have z : (y.toInt = 0) = (y = 0#w) := by rw [← BitVec.toInt_inj]; simp
  have l : (x.toInt = Int.negOfNat (2 ^ (w - 1))) = (x = BitVec.intMin w) := by
    rw [← BitVec.toInt_inj, BitVec.toInt_intMin_of_pos (by omega), Int.negOfNat_eq]; simp
  have m : (y.toInt = -1) = (y = -1#w) := by
    rw [← BitVec.toInt_inj, minus_one wide]
  simp only [z, l, m, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
  split
  · rfl
  · rename_i go
    have nz : y.toInt ≠ 0 := by rw [ne_eq, z]; exact fun e => go (.inl e)
    rw [truncatedQuotient_eq_tdiv w _ _ nz]
    show Except.ok (Val.int (wrap w _)) = _
    rw [wrap_word w wide, BitVec.toInt_ofInt, ← BitVec.toInt_sdiv]

theorem srem (wide : 2 ≤ w) (x y : BitVec w) : binary .srem w (word x) (word y) =
    if y = 0#w ∨ (x = BitVec.intMin w ∧ y = -1#w) then .error .undefinedDivision else .ok (word (x.srem y)) := by
  have some' : Nat.beq w 0 = false := by cases w with | zero => omega | succ => rfl
  show (signedRem w x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  unfold signedRem
  rw [some']
  simp only [Bool.false_eq_true, if_false, forceInt_eq, signed_word w wide, BitVec.ofInt_toInt, eqB]
  have z : (y.toInt = 0) = (y = 0#w) := by rw [← BitVec.toInt_inj]; simp
  have l : (x.toInt = Int.negOfNat (2 ^ (w - 1))) = (x = BitVec.intMin w) := by
    rw [← BitVec.toInt_inj, BitVec.toInt_intMin_of_pos (by omega), Int.negOfNat_eq]; simp
  have m : (y.toInt = -1) = (y = -1#w) := by
    rw [← BitVec.toInt_inj, minus_one wide]
  simp only [z, l, m, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
  split
  · rfl
  · rename_i go
    have nz : y.toInt ≠ 0 := by rw [ne_eq, z]; exact fun e => go (.inl e)
    rw [truncatedRem_eq_tmod w _ _ nz]
    show Except.ok (Val.int (wrap w _)) = _
    rw [wrap_word w wide, ← BitVec.toInt_srem, BitVec.ofInt_toInt]

theorem udiv (wide : 2 ≤ w) (x y : BitVec w) : binary .udiv w (word x) (word y) =
    if y = 0#w then .error .undefinedDivision else .ok (word (x / y)) := by
  have some' : Nat.beq w 0 = false := by cases w with | zero => omega | succ => rfl
  show (unsignedDivide w false x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  unfold unsignedDivide
  rw [some']
  have z : ((y.toNat : Int) = 0) = (y = 0#w) := by rw [← BitVec.toNat_inj]; simp
  simp only [Bool.false_eq_true, if_false, forceInt_eq, unsigned_toInt wide, eqB, z, decide_eq_true_eq]
  split
  · rfl
  · rename_i go
    rw [truncatedQuotient_eq_tdiv w _ _ (by rw [ne_eq, z]; exact go)]
    show Except.ok (Val.int (wrap w _)) = _
    rw [← Int.ofNat_tdiv, word_ofNat wide (BitVec.toNat_udiv).symm]

theorem urem (wide : 2 ≤ w) (x y : BitVec w) : binary .urem w (word x) (word y) =
    if y = 0#w then .error .undefinedDivision else .ok (word (x % y)) := by
  have some' : Nat.beq w 0 = false := by cases w with | zero => omega | succ => rfl
  show (unsignedDivide w true x.toInt y.toInt >>= fun e => Except.ok (Val.int (wrap w e))) = _
  unfold unsignedDivide
  rw [some']
  have z : ((y.toNat : Int) = 0) = (y = 0#w) := by rw [← BitVec.toNat_inj]; simp
  simp only [Bool.false_eq_true, if_false, forceInt_eq, unsigned_toInt wide, eqB, z, decide_eq_true_eq]
  split
  · rfl
  · rename_i go
    rw [truncatedQuotient_eq_tdiv w _ _ (by rw [ne_eq, z]; exact go)]
    show Except.ok (Val.int (wrap w _)) = _
    rw [signedSubFast_eq_sub, ← Int.ofNat_tdiv]
    have rest : (x.toNat : Int) - (x.toNat / y.toNat : Nat) * (y.toNat : Int) = (x.toNat % y.toNat : Nat) := by
      have := Nat.div_add_mod x.toNat y.toNat
      rw [Nat.mul_comm] at this
      omega
    rw [rest, word_ofNat wide (BitVec.toNat_umod).symm]

/-! ### Comparisons -/

section Compare
variable (wide : 2 ≤ w) (x y : BitVec w)
include wide

theorem icmp_eq : compare .eq w (word x) (word y) = .ok (flag (decide (x = y))) := by
  show Except.ok (flag (intEq (asSigned w x.toInt) (asSigned w y.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, eqB]
  simp only [BitVec.toInt_inj]
theorem icmp_ne : compare .ne w (word x) (word y) = .ok (flag (!decide (x = y))) := by
  show Except.ok (flag (!intEq (asSigned w x.toInt) (asSigned w y.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, eqB]
  simp only [BitVec.toInt_inj]
theorem icmp_slt : compare .slt w (word x) (word y) = .ok (flag (x.slt y)) := by
  show Except.ok (flag (intLt (asSigned w x.toInt) (asSigned w y.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, ltB]; rfl
theorem icmp_sle : compare .sle w (word x) (word y) = .ok (flag (x.sle y)) := by
  show Except.ok (flag (intLe (asSigned w x.toInt) (asSigned w y.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, leB]; rfl
theorem icmp_sgt : compare .sgt w (word x) (word y) = .ok (flag (y.slt x)) := by
  show Except.ok (flag (intLt (asSigned w y.toInt) (asSigned w x.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, ltB]; rfl
theorem icmp_sge : compare .sge w (word x) (word y) = .ok (flag (y.sle x)) := by
  show Except.ok (flag (intLe (asSigned w y.toInt) (asSigned w x.toInt))) = _
  rw [signed_word w wide, signed_word w wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt, leB]; rfl
theorem icmp_ult : compare .ult w (word x) (word y) = .ok (flag (x.ult y)) := by
  show Except.ok (flag (intLt (unsigned w x.toInt) (unsigned w y.toInt))) = _
  rw [unsigned_toInt wide, unsigned_toInt wide, ltB]; simp only [Int.ofNat_lt]; rfl
theorem icmp_ule : compare .ule w (word x) (word y) = .ok (flag (x.ule y)) := by
  show Except.ok (flag (intLe (unsigned w x.toInt) (unsigned w y.toInt))) = _
  rw [unsigned_toInt wide, unsigned_toInt wide, leB]; simp only [Int.ofNat_le]; rfl
theorem icmp_ugt : compare .ugt w (word x) (word y) = .ok (flag (y.ult x)) := by
  show Except.ok (flag (intLt (unsigned w y.toInt) (unsigned w x.toInt))) = _
  rw [unsigned_toInt wide, unsigned_toInt wide, ltB]; simp only [Int.ofNat_lt]; rfl
theorem icmp_uge : compare .uge w (word x) (word y) = .ok (flag (y.ule x)) := by
  show Except.ok (flag (intLe (unsigned w y.toInt) (unsigned w x.toInt))) = _
  rw [unsigned_toInt wide, unsigned_toInt wide, leB]; simp only [Int.ofNat_le]; rfl

theorem smax : binary .smax w (word x) (word y) = .ok (word (if x.slt y then y else x)) := by
  show ((forceInt (asSigned w x.toInt) fun a => forceInt (asSigned w y.toInt) fun b =>
    Except.ok (if intLt a b then b else a)) >>= fun e => Except.ok (Val.int (wrap w e))) = _
  simp only [forceInt_eq, signed_word w wide, BitVec.ofInt_toInt, ltB, BitVec.slt_eq_decide]
  show Except.ok (Val.int (wrap w _)) = _
  rw [wrap_word w wide]
  split <;> rw [BitVec.ofInt_toInt]
theorem smin : binary .smin w (word x) (word y) = .ok (word (if x.slt y then x else y)) := by
  show ((forceInt (asSigned w x.toInt) fun a => forceInt (asSigned w y.toInt) fun b =>
    Except.ok (if intLt a b then a else b)) >>= fun e => Except.ok (Val.int (wrap w e))) = _
  simp only [forceInt_eq, signed_word w wide, BitVec.ofInt_toInt, ltB, BitVec.slt_eq_decide]
  show Except.ok (Val.int (wrap w _)) = _
  rw [wrap_word w wide]
  split <;> rw [BitVec.ofInt_toInt]
end Compare
theorem same_flags (a b : Bool) : compare .eq 1 (flag a) (flag b) = .ok (flag (a == b)) := by cases a <;> cases b <;> kernel_rfl
theorem other_flags (a b : Bool) : compare .ne 1 (flag a) (flag b) = .ok (flag (a != b)) := by cases a <;> cases b <;> kernel_rfl


/-! ### Promises, overflow and conversions -/

/-- The word holds this number, read signed. -/
def Fits (w : Nat) (v : Int) : Prop := -(2 ^ (w - 1) : Nat) ≤ v ∧ v < (2 ^ (w - 1) : Nat)
/-- The word holds this number, read unsigned. -/
def FitsUnsigned (w : Nat) (v : Int) : Prop := 0 ≤ v ∧ v < (2 ^ w : Nat)
instance (v : Int) : Decidable (Fits w v) := inferInstanceAs (Decidable (_ ∧ _))
instance (v : Int) : Decidable (FitsUnsigned w v) := inferInstanceAs (Decidable (_ ∧ _))

private theorem fits_signed (v : Int) : fitsSigned w v = decide (Fits w v) := by
  unfold fitsSigned inSignedHalf
  rw [forceNat_eq, leB, ltB, Int.negOfNat_eq, ← Bool.decide_and]; rfl
private theorem fits_unsigned (v : Int) : fitsUnsigned w v = decide (FitsUnsigned w v) := by
  unfold fitsUnsigned
  rw [leB, ltB, ← Bool.decide_and]; rfl

/-- The number `add`, `sub` or `mul` stands for, before it is brought into a word. -/
def whole : BinOp → Int → Int → Int
  | .add, a, b => a + b | .sub, a, b => a - b | _, a, b => a * b

private theorem promised {op : BinOp} (known : op = .add ∨ op = .sub ∨ op = .mul) (wide : 2 ≤ w) (s u : Bool) (x y : BitVec w) :
    noWrap op s u w (word x) (word y) =
      if (s = true → Fits w (whole op x.toInt y.toInt)) ∧ (u = true → FitsUnsigned w (whole op x.toNat y.toNat))
      then binary op w (word x) (word y) else .error .poison := by
  unfold noWrap
  simp only [signed_word w wide, unsigned_toInt wide, BitVec.ofInt_toInt]
  rcases known with rfl | rfl | rfl <;>
    simp only [keeps, whole, signedAddFast_eq_add, signedSubFast_eq_sub, fits_signed, fits_unsigned] <;>
    cases s <;> cases u <;> simp

theorem add_kept (wide : 2 ≤ w) (s u : Bool) (x y : BitVec w) : noWrap .add s u w (word x) (word y) =
    if (s = true → Fits w (x.toInt + y.toInt)) ∧ (u = true → FitsUnsigned w (x.toNat + y.toNat))
    then .ok (word (x + y)) else .error .poison := by
  rw [promised (.inl rfl) wide, add wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt]; rfl
theorem sub_kept (wide : 2 ≤ w) (s u : Bool) (x y : BitVec w) : noWrap .sub s u w (word x) (word y) =
    if (s = true → Fits w (x.toInt - y.toInt)) ∧ (u = true → FitsUnsigned w ((x.toNat : Int) - y.toNat))
    then .ok (word (x - y)) else .error .poison := by
  rw [promised (.inr (.inl rfl)) wide, sub wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt]; rfl
theorem mul_kept (wide : 2 ≤ w) (s u : Bool) (x y : BitVec w) : noWrap .mul s u w (word x) (word y) =
    if (s = true → Fits w (x.toInt * y.toInt)) ∧ (u = true → FitsUnsigned w (x.toNat * y.toNat))
    then .ok (word (x * y)) else .error .poison := by
  rw [promised (.inr (.inr rfl)) wide, mul wide, BitVec.ofInt_toInt, BitVec.ofInt_toInt]; rfl

theorem in_range (wide : 2 ≤ w) (low high : Int) (x : BitVec w) : inRange w low high (word x) =
    if (if low < high then low ≤ x.toInt ∧ x.toInt < high else low ≤ x.toInt ∨ x.toInt < high)
    then .ok (word x) else .error .poison := by
  unfold inRange
  simp only [signed_word w wide, BitVec.ofInt_toInt, leB, ltB]
  by_cases up : low < high <;> simp [up]

/-- What an overflow-checked operation leaves: the wrapped word, and whether the number did not fit. -/
private theorem checked (wide : 2 ≤ w) (op : OvfOp) (x y : BitVec w) : evalOvf op w (word x) (word y) =
    .ok (.pair (BitVec.ofInt w (exact op x.toInt y.toInt)).toInt (!decide (Fits w (exact op x.toInt y.toInt)))) := by
  have two : Nat.ble w 1 = false := by
    cases h : Nat.ble w 1 with
    | false => rfl
    | true => exact absurd (Nat.le_of_ble_eq_true h) (by omega)
  unfold evalOvf
  simp only [two, Bool.false_eq_true, if_false, forceInt_eq, wrap_word w wide, BitVec.ofInt_toInt, fits_signed]
  cases op <;> simp only [exact, signedAddFast_eq_add, signedSubFast_eq_sub]

theorem sadd (wide : 2 ≤ w) (x y : BitVec w) : evalOvf .sadd w (word x) (word y) =
    .ok (.pair (x + y).toInt (!decide (Fits w (x.toInt + y.toInt)))) := by
  rw [checked wide]; simp only [exact, BitVec.ofInt_add, BitVec.ofInt_toInt]
theorem ssub (wide : 2 ≤ w) (x y : BitVec w) : evalOvf .ssub w (word x) (word y) =
    .ok (.pair (x - y).toInt (!decide (Fits w (x.toInt - y.toInt)))) := by
  rw [checked wide]
  simp only [exact, Int.sub_eq_add_neg, BitVec.ofInt_add, BitVec.ofInt_neg, BitVec.ofInt_toInt, BitVec.sub_eq_add_neg]
theorem smul (wide : 2 ≤ w) (x y : BitVec w) : evalOvf .smul w (word x) (word y) =
    .ok (.pair (x * y).toInt (!decide (Fits w (x.toInt * y.toInt)))) := by
  rw [checked wide]; simp only [exact, BitVec.ofInt_mul, BitVec.ofInt_toInt]
theorem extract_word (v : Int) (b : Bool) : extractVal 0 (.pair v b) = .ok (.int v) := rfl
theorem extract_flag (v : Int) (b : Bool) : extractVal 1 (.pair v b) = .ok (flag b) := rfl

theorem zext_flag {t : Nat} (wide : 2 ≤ t) (b : Bool) : cast .zext (.int 1) (.int t) (flag b) = .ok (word (BitVec.ofBool b |>.zeroExtend t)) := by
  show Except.ok (Val.int (unsigned 1 (if b then 1 else 0))) = _
  have one : (1#t).toInt = 1 := BitVec.toInt_one (by omega)
  cases b
  · simp [unsigned]; rfl
  · have : (BitVec.ofBool true).zeroExtend t = 1#t := by
      apply BitVec.eq_of_toNat_eq
      simp
    rw [this]; show _ = Except.ok (Val.int (1#t).toInt); rw [one]; rfl

/-! ### Running the code -/

/-- A register's flag is zero exactly when the flag is off. -/
theorem flag_is_zero (b : Bool) : isZeroVal (flag b) = !b := by cases b <;> rfl
theorem flag_true : flag true = .int 1 := rfl
theorem flag_false : flag false = .int 0 := rfl

/-- The rest of a body, once its next instruction has answered. A name of its own keeps the prover from
    looking into code that has not been reached. -/
def continued (callFn : CallFn) (fuel : Nat) (rest : List Instr) (st : St) : Except Fault Env → Except Fault (Env × St)
  | .ok env => execBody callFn fuel rest env st
  | .error e => .error e

/-- Where a block's last line leads, once it is known. -/
def led (callFn : CallFn) (fuel steps : Nat) (f : Func) (st : St) : Except Fault (Val ⊕ (Block × Env)) → Except Fault (Val × St)
  | .ok (.inl v) => .ok (v, st)
  | .ok (.inr (next, env)) => runBlocks callFn fuel f steps next env st
  | .error e => .error e

/-- A block's last line, once its body has run. -/
def ended (callFn : CallFn) (fuel steps : Nat) (f : Func) (last : Term) : Except Fault (Env × St) → Except Fault (Val × St)
  | .ok (env, st) => led callFn fuel steps f st (leave f env last)
  | .error e => .error e

section Run
variable {callFn : CallFn} {fuel steps : Nat} {f : Func} {st : St} {rest : List Instr} {env : Env} {last : Term} {e : Fault}

theorem body_more {i : Instr} (computes : i.changesState = false) :
    execBody callFn fuel (i :: rest) env st = continued callFn fuel rest st (execPure env i) := by
  show (settledWhen i.changesState (execInstr callFn fuel env i) >>= fun env =>
    forcePrefix 1 env fun env => execBody callFn fuel rest env) st = _
  rw [settledWhen_eq, execInstr_computes callFn fuel env i computes]
  simp only [forcePrefix_eq]
  cases execPure env i <;> rfl

theorem body_none : execBody callFn fuel [] env st = .ok (env, st) := rfl
theorem continued_ok : continued callFn fuel rest st (.ok env) = execBody callFn fuel rest env st := rfl
theorem continued_error : continued callFn fuel rest st (.error e) = .error e := rfl
theorem ended_ok : ended callFn fuel steps f last (.ok (env, st)) = led callFn fuel steps f st (leave f env last) := rfl
theorem ended_error : ended callFn fuel steps f last (.error e) = .error e := rfl
theorem led_back {v : Val} : led callFn fuel steps f st (.ok (.inl v)) = .ok (v, st) := rfl
theorem led_on {next : Block} : led callFn fuel steps f st (.ok (.inr (next, env))) = runBlocks callFn fuel f steps next env st := rfl
theorem led_error : led callFn fuel steps f st (.error e) = .error e := rfl

/-- A block runs its body and goes where its last line leads. -/
theorem blocks_step {block : Block} : runBlocks callFn fuel f (steps + 1) block env st =
    ended callFn fuel steps f block.term (execBody callFn fuel block.body env st) := by
  rw [runBlocks, forcePrefix_eq]
  cases ran : execBody callFn fuel block.body env st with
  | error e => simp only [bind, ran]; rfl
  | ok r =>
    obtain ⟨env', st'⟩ := r
    simp only [bind, ran]
    show _ = led callFn fuel steps f st' (leave f env' block.term)
    cases went : leave f env' block.term with
    | error e => rfl
    | ok n => rcases n with v | ⟨b, e⟩ <;> rfl

end Run

theorem bound_ok {env : Env} {dst : Nat} {v : Val} : bound env dst (.ok v) = .ok ((dst, v) :: env) := rfl
theorem bound_poison {env : Env} {dst : Nat} : bound env dst (.error .poison) = .ok ((dst, .poison) :: env) := rfl
theorem bound_undefined {env : Env} {dst : Nat} : bound env dst (.error .undefinedDivision) = .error .undefinedDivision := rfl
theorem decided_word {v : Int} : decided (.int v) = .ok (.int v) := rfl
theorem decided_flag {b : Bool} : decided (flag b) = .ok (flag b) := rfl
theorem decided_poison : decided .poison = .error .poison := rfl

theorem map_ok {α β : Type} {g : α → β} {x : α} : (g <$> (.ok x : Except Fault α)) = .ok (g x) := rfl
theorem map_error {α β : Type} {g : α → β} {e : Fault} : (g <$> (.error e : Except Fault α)) = .error e := rfl
theorem bind_ok {α β : Type} {g : α → Except Fault β} {x : α} : ((.ok x : Except Fault α) >>= g) = g x := rfl
theorem bind_error {α β : Type} {g : α → Except Fault β} {e : Fault} : ((.error e : Except Fault α) >>= g) = .error e := rfl

/-- What `select` answers, from its flag and its two operands. -/
def picked : Except Fault Val → Except Fault Val → Except Fault Val → Except Fault Val
  | .ok .poison, _, _ => .error .poison
  | .ok c, x, y => if isZeroVal c then y else x
  | .error e, _, _ => .error e
theorem selected_picks {env : Env} {c t f : Nat} : selected env c t f = picked (evalOp env c) (evalOp env t) (evalOp env f) := by
  unfold selected
  cases evalOp env c with
  | error e => rfl
  | ok v =>
    have other : ∀ v : Val, evalOp env (if isZeroVal v then f else t) = if isZeroVal v then evalOp env f else evalOp env t :=
      fun v => by split <;> rfl
    cases v <;> first | rfl | exact other _
theorem picked_flag {b : Bool} {x y : Except Fault Val} : picked (.ok (flag b)) x y = if b then x else y := by cases b <;> rfl
theorem picked_poison {x y : Except Fault Val} : picked (.ok .poison) x y = .error .poison := rfl

theorem compare_left {p : Pred} {w : Nat} {v : Val} : compare p w .poison v = .error .poison := by cases p <;> cases v <;> rfl
theorem compare_right {p : Pred} {w : Nat} {v : Val} : compare p w v .poison = .error .poison := by cases p <;> cases v <;> rfl
theorem noWrap_left {p : BinOp} {s u : Bool} {w : Nat} {v : Val} : noWrap p s u w .poison v = .error .poison := by cases v <;> rfl
theorem noWrap_right {p : BinOp} {s u : Bool} {w : Nat} {v : Val} : noWrap p s u w v .poison = .error .poison := by cases v <;> rfl
theorem disjoint_left {w : Nat} {v : Val} : orDisjoint w .poison v = .error .poison := by cases v <;> rfl
theorem disjoint_right {w : Nat} {v : Val} : orDisjoint w v .poison = .error .poison := by cases v <;> rfl
theorem ovf_left {p : OvfOp} {w : Nat} {v : Val} : evalOvf p w .poison v = .error .poison := by cases v <;> rfl
theorem ovf_right {p : OvfOp} {w : Nat} {v : Val} : evalOvf p w v .poison = .error .poison := by cases v <;> rfl
theorem extract_poison {i : Nat} : extractVal i .poison = .error .poison := rfl
theorem range_poison {w : Nat} {l h : Int} : inRange w l h .poison = .error .poison := rfl
theorem cast_poison {o : CastOp} {s t : Ty} : cast o s t .poison = .error .poison := rfl
/-- What an operation leaves when an operand is poison. A division by poison is not even defined. -/
def spoiled : BinOp → Fault
  | .sdiv | .srem | .udiv | .urem => .undefinedDivision
  | _ => .poison
theorem binary_left {p : BinOp} {w : Nat} {v : Val} : binary p w .poison v = .error (spoiled p) := by cases p <;> cases v <;> rfl
theorem binary_right {p : BinOp} {w : Nat} {v : Val} : binary p w v .poison = .error (spoiled p) := by cases p <;> cases v <;> rfl

/-- The value a finished run answers. -/
def valued : Except Fault (Val × St) → Except Fault Val
  | .ok (v, _) => .ok v
  | .error e => .error e
theorem valued_ok {v : Val} {st : St} : valued (.ok (v, st)) = .ok v := rfl
theorem valued_error {e : Fault} : valued (.error e) = .error e := rfl

theorem runLeaf_starts {m : Module} {index : Nat} {args : List Val} {entry : Block} {rest : List Block}
    (found : m.funcs[index]? = some ⟨entry :: rest⟩) :
    runLeaf m index args = valued (runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args) St.empty) := by
  unfold runLeaf; rw [found]
  show Except.map _ _ = _
  cases runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args) St.empty <;> rfl

open Lean Meta Simp in
/-- A number the code writes out, as the word or the flag that the operation around it reads. -/
def readLiteral (bits : Nat) (e : Expr) : MetaM (Option Expr) := do
  let e := e.consumeMData
  unless e.isAppOfArity ``Val.int 1 do return none
  let some k ← getIntValue? (e.getArg! 0) | return none
  if bits == 1 then return some (mkApp (mkConst ``flag) (toExpr (k != 0)))
  let word := toExpr (BitVec.ofInt bits k)
  return some (mkApp (mkConst ``Val.int) (mkApp2 (mkConst ``BitVec.toInt) (toExpr bits) word))

open Lean Meta Simp in
private def readLiterals (e : Expr) (bitsAt : Nat) : SimpM DStep := do
  let args := e.getAppArgs
  let some bits ← getNatValue? (← whnfR args[bitsAt]!) | return .continue
  let mut changed := false
  let mut new := args
  for i in [0:args.size] do
    if let some r ← readLiteral bits args[i]! then
      new := new.set! i r; changed := true
  if changed then return .visit (mkAppN e.getAppFn new) else return .continue

dsimproc_decl literalBinary (binary _ _ _ _) := fun e => readLiterals e 1
dsimproc_decl literalNoWrap (noWrap _ _ _ _ _ _) := fun e => readLiterals e 3
dsimproc_decl literalCompare (compare _ _ _ _) := fun e => readLiterals e 1
dsimproc_decl literalOvf (evalOvf _ _ _ _) := fun e => readLiterals e 1
dsimproc_decl literalDisjoint (orDisjoint _ _ _) := fun e => readLiterals e 0
dsimproc_decl literalRange (inRange _ _ _ _) := fun e => readLiterals e 0

/-! ### Comparing the code's answer with the definition's -/

section Answers
variable (x y : BitVec 64) (p q : Bool) (k : Int)
theorem ok_same (u v : Val) : ((.ok u : Except Fault Val) = .ok v) ↔ u = v := by simp
theorem words_same : (word x = word y) ↔ x = y := by simp [BitVec.toInt_inj]
theorem literal_word : (Val.int k = word y) ↔ k = y.toInt := by simp
theorem flags_same : (flag p = flag q) ↔ (p = true ↔ q = true) := by cases p <;> cases q <;> decide
theorem one_flag : (Val.int 1 = flag q) ↔ q = true := by cases q <;> decide
theorem zero_flag : (Val.int 0 = flag q) ↔ ¬q = true := by cases q <;> decide
theorem poison_word : (Val.poison = word y) ↔ False := by simp
theorem poison_flag : (Val.poison = flag q) ↔ False := by cases q <;> simp [flag]
theorem error_ok (e : Fault) (v : Val) : ((.error e : Except Fault Val) = .ok v) ↔ False := by simp
theorem choice {c : Prop} [Decidable c] {a b : Bool} : ((if c then a else b) = true) ↔ (c → a = true) ∧ (¬c → b = true) := by
  by_cases c <;> simp_all
theorem not_true : ((!p) = true) ↔ ¬p = true := by cases p <;> decide
theorem is_false : (p = false) ↔ ¬p = true := by cases p <;> decide
theorem xor_true : ((p ^^ q) = true) ↔ ¬(p = true ↔ q = true) := by cases p <;> cases q <;> decide
theorem beq_flags : ((p == q) = true) ↔ (p = true ↔ q = true) := by cases p <;> cases q <;> decide
end Answers

section Words
variable {x y : BitVec 64}

theorem int_same (a b : Int64) : a = b ↔ a.toInt = b.toInt := Int64.toInt_inj.symm
theorem word_numbers (x y : BitVec 64) : x = y ↔ x.toInt = y.toInt := BitVec.toInt_inj.symm
theorem zero_word : (BitVec.ofInt 64 0) = 0#64 := rfl
theorem nat_same (a b : UInt64) : a = b ↔ a.toNat = b.toNat := UInt64.toNat_inj.symm

/-- The top bit is clear exactly when the word is not negative. -/
theorem top_bit : (x &&& 9223372036854775808#64 = 0#64) ↔ 0 ≤ x.toInt := by
  rw [show (9223372036854775808#64) = BitVec.twoPow 64 63 by decide, BitVec.and_twoPow, ← BitVec.toInt_inj]
  rw [show x.getLsbD 63 = x.msb by rw [BitVec.msb_eq_getLsbD_last], BitVec.msb_eq_toInt]
  by_cases h : x.toInt < 0
  · simp only [h, decide_true, if_true]
    exact ⟨fun wrong => absurd wrong (by decide), fun wrong => by omega⟩
  · simp only [h, decide_false, Bool.false_eq_true, if_false]
    exact ⟨fun _ => by omega, fun _ => by decide⟩

/-- Dividing the wrapped product gives the other factor back exactly when the product fits, or for a factor
    `0` or `-1` as stated. LLVM knows this and asks for the overflow flag instead of dividing. -/
theorem product_idiom (a b : Int64) :
    (((a.toInt * b.toInt).bmod 18446744073709551616).tdiv a.toInt).bmod 18446744073709551616 = b.toInt ↔
      (a.toInt = 0 ∧ b.toInt = 0) ∨ a.toInt = -1 ∨
        (a.toInt ≠ 0 ∧ a.toInt ≠ -1 ∧ -9223372036854775808 ≤ a.toInt * b.toInt ∧ a.toInt * b.toInt < 9223372036854775808) := by
  have hb := Int64Facts.fits b
  by_cases zero : a.toInt = 0
  · simp [zero, eq_comm]
  by_cases minus : a.toInt = -1
  · simp only [minus, Int.tdiv_neg, Int.tdiv_one, true_or, or_true, iff_true]
    unfold Int64Facts.Fits at hb
    simp only [Int.bmod_def]; omega
  have := Int64Facts.product_check a b
  have nz : (a == 0) = false := by rw [beq_eq_false_iff_ne, ne_eq, int_same]; exact zero
  have nm : (a == -1) = false := by rw [beq_eq_false_iff_ne, ne_eq, int_same]; exact minus
  rw [nz, nm] at this
  simp only [Bool.false_eq_true, if_false, beq_iff_eq, int_same, Int64.toInt_div, Int64.toInt_mul, Int64Facts.Fits, Nat.reducePow] at this
  rw [this]; omega
theorem product_idiom' (a b : Int64) :
    (((b.toInt * a.toInt).bmod 18446744073709551616).tdiv a.toInt).bmod 18446744073709551616 = b.toInt ↔
      (a.toInt = 0 ∧ b.toInt = 0) ∨ a.toInt = -1 ∨
        (a.toInt ≠ 0 ∧ a.toInt ≠ -1 ∧ -9223372036854775808 ≤ a.toInt * b.toInt ∧ a.toInt * b.toInt < 9223372036854775808) := by
  rw [Int.mul_comm b.toInt]; exact product_idiom a b

/-- What is left of a truncated division, spelled as the code or as the definition spells it. -/
theorem rest_divides (a b : Int64) : a - a / b * b = a % b := by
  have ha := Int64Facts.fits a; have hb := Int64Facts.fits b
  rw [int_same, Int64.toInt_sub, Int64.toInt_mul, Int64.toInt_div, Int64.toInt_mod]
  have small : Int64Facts.Fits (a.toInt.tmod b.toInt) := by
    have size : (a.toInt.tmod b.toInt).natAbs ≤ a.toInt.natAbs := by rw [Int.natAbs_tmod]; exact Nat.mod_le _ _
    have above := Int.tmod_nonneg (a := a.toInt) b.toInt
    have below := Int.tmod_nonneg (a := -a.toInt) b.toInt
    rw [Int.neg_tmod] at below
    unfold Int64Facts.Fits at *; omega
  conv => rhs; rw [← Int64Facts.bmod_fits small, Int.tmod_def]
  rw [Int.sub_bmod_bmod, ← Int.sub_bmod_bmod, Int.bmod_mul_bmod, Int.sub_bmod_bmod, Int.mul_comm]
end Words

/-! ### The proof that one compiled function answers what its definition answers -/

/-- Runs the code as far as it goes without knowing the input. It stops where the code asks something about it. -/
macro "run_code" : tactic => `(tactic|
  simp only [List.zip, List.zipWith, List.append, blocks_step, body_more, body_none, Instr.changesState, execPure, bound_ok,
    bound_poison, bound_undefined, decided_word, decided_flag, decided_poison, continued_ok, continued_error, ended_ok, ended_error,
    led_back, led_on, led_error, ofTwo, evalOp, lookupReg, Nat.beq_eq, Nat.reduceBEq, Nat.reduceEqDiff, Nat.reduceLeDiff,
    map_ok, map_error, bind_ok, bind_error, valued_ok, valued_error, eqB, List.cons_append, List.nil_append, Ty.bits,
    literalBinary, literalNoWrap, literalCompare, literalOvf, literalDisjoint, literalRange, selected_picks, picked_flag,
    picked_poison, compare_left, compare_right, noWrap_left, noWrap_right, disjoint_left, disjoint_right, ovf_left,
    ovf_right, extract_poison, range_poison, cast_poison, binary_left, binary_right, spoiled, decide_eq_true_eq,
    flag_is_zero, SameAnswer.add, SameAnswer.sub, SameAnswer.mul, SameAnswer.and, SameAnswer.or, SameAnswer.xor,
    or_disjoint, flag_and, flag_or, flag_xor, SameAnswer.sdiv, SameAnswer.srem, SameAnswer.udiv, SameAnswer.urem,
    icmp_eq, icmp_ne, icmp_slt, icmp_sle, icmp_sgt, icmp_sge, icmp_ult, icmp_ule, icmp_ugt, icmp_uge, SameAnswer.smax,
    SameAnswer.smin, same_flags, other_flags, add_kept, sub_kept, mul_kept, in_range, sadd, ssub, smul, extract_word,
    extract_flag, BitVec.ofInt_toInt, leave, enter, leaveSwitch, evalAll, List.length, List.getElem?_cons_zero,
    List.getElem?_cons_succ, reduceIte, -BitVec.reduceToInt])

/-- The sign bit on its own says whether a word is negative. -/
theorem sign_bit (x : BitVec 64) : (x &&& 9223372036854775808#64).toInt = 0 ↔ 0 ≤ x.toInt := by
  have mask : (9223372036854775808#64) = BitVec.twoPow 64 63 := rfl
  have sign : x.getLsbD 63 = decide (x.toInt < 0) := by rw [← BitVec.msb_eq_toInt, BitVec.msb_eq_getLsbD_last]
  rw [mask, BitVec.and_twoPow, sign]
  by_cases negative : x.toInt < 0
  · simp only [negative, decide_true, if_true]
    have : (BitVec.twoPow 64 63).toInt = -9223372036854775808 := rfl
    omega
  · simp only [negative, decide_false, Bool.false_eq_true, if_false]
    have : (0#64).toInt = 0 := rfl
    omega

/-- Both answers as statements about plain whole numbers, for signed words. -/
macro "as_numbers" "[" defs:Lean.Parser.Tactic.simpLemma,* "]" : tactic => `(tactic|
  simp only [$defs,*, ok_same, words_same, literal_word, flags_same, one_flag, zero_flag, poison_word, poison_flag, error_ok,
    choice, decide_eq_true_eq, not_true, xor_true, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, bne_iff_ne, ne_eq,
    BitVec.slt_iff_toInt_lt, BitVec.sle_iff_toInt_le, BitVec.ult_iff_toNat_lt, BitVec.ule_iff_toNat_le, GE.ge, GT.gt,
    int_same,  Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, top_bit, Fits, FitsUnsigned, true_implies,
    Bool.false_eq_true, false_implies, and_true, true_and, Int64.toInt_toBitVec, rest_divides, apply_ite Int64.toInt, BitVec.toInt_intMin,
    BitVec.toInt_add, BitVec.toInt_sub, BitVec.toInt_mul, BitVec.toInt_srem, BitVec.toInt_sdiv, Int64.toInt_add,
    Int64.toInt_sub, Int64.toInt_mul, Int64.toInt_mod, Int64.toInt_div, BitVec.reduceToInt, BitVec.reduceToNat,
    Int64.toInt_neg, Int64.reduceToInt, Int.reduceBmod, Nat.reducePow, Nat.reduceSub, Int.reduceNeg, Int.reducePow, Int.cast_ofNat_Int,
    zero_word, word_numbers, product_idiom, product_idiom', sign_bit, implies_true,
    BitVec.reduceNeg, Nat.reduceMod] at *)

/-- What every word is known to be, for the arithmetic that ends a proof. -/
theorem known (x : Int64) : -9223372036854775808 ≤ x.toInt ∧ x.toInt < 9223372036854775808 ∧ x.toBitVec.toNat < 18446744073709551616 ∧
    (x.toInt = x.toBitVec.toNat ∨ x.toInt = x.toBitVec.toNat - 18446744073709551616) := by
  have := Int64Facts.fits x
  have small := x.toBitVec.isLt
  have := BitVec.toInt_eq_toNat_cond x.toBitVec
  rw [Int64.toInt_toBitVec] at this
  unfold Int64Facts.Fits at *
  split at this <;> omega

/-- A remainder is smaller than what was divided by. -/
theorem known_rest (x y : Int64) : y.toInt = 0 ∨
    (x.toInt.tmod y.toInt < y.toInt ∨ x.toInt.tmod y.toInt < -y.toInt) ∧
      (-y.toInt < x.toInt.tmod y.toInt ∨ y.toInt < x.toInt.tmod y.toInt) := by
  by_cases zero : y.toInt = 0
  · exact .inl zero
  have below := Int.natAbs_tmod x.toInt y.toInt
  have := Nat.mod_lt x.toInt.natAbs (Int.natAbs_pos.mpr zero)
  omega

/-- Every way through the code, down to what it answers there. -/
macro "every_path" : tactic => `(tactic| repeat' (first | (run_code; try split) | split))

end SameAnswer
