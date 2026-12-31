/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-STEPS] What the integer instructions answer for every pair of `int` operands, where LlvmTable.lean
   compares chosen pairs with LLVM. `tdiv` and `tmod` are the quotient and remainder of a division that rounds
   toward zero, and `IsInt` says which numbers a 64-bit word holds. -/
import LlvmSubset.Steps
import LlvmSubset.Leaf
namespace LlvmSubset

/-- The numbers an `int` can hold. -/
def IsInt (v : Int) : Prop := Int.negOfNat (2 ^ 63) ≤ v ∧ v < Int.ofNat (2 ^ 63)

instance (v : Int) : Decidable (IsInt v) := inferInstanceAs (Decidable (_ ∧ _))

/-- Every 64-bit word read as signed is a number an `int` can hold. -/
theorem int64_is_int (a : Int64) : IsInt a.toInt := by
  have hlt : a.toBitVec.toFin.val < 2 ^ 64 := a.toBitVec.toFin.isLt
  show IsInt (if 2 * a.toBitVec.toFin.val < 2 ^ 64 then (a.toBitVec.toFin.val : Int) else (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat))
  split
  case isTrue h =>
    have hlt63 : a.toBitVec.toFin.val < 2 ^ 63 := by
      cases Nat.lt_or_ge a.toBitVec.toFin.val (2 ^ 63) with
      | inl hsmall => exact hsmall
      | inr hbig => exact absurd h (Nat.not_lt.mpr (Nat.mul_le_mul_left 2 hbig))
    exact ⟨Int.le_trans (by decide) (Int.natCast_nonneg _), Int.ofNat_lt.mpr hlt63⟩
  case isFalse h =>
    have hge : 2 ^ 63 ≤ a.toBitVec.toFin.val := by
      cases Nat.lt_or_ge a.toBitVec.toFin.val (2 ^ 63) with
      | inl hsmall => exact absurd (Nat.mul_lt_mul_of_pos_left hsmall (by decide : 0 < 2)) h
      | inr hbig => exact hbig
    have sub_lt : (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat) < 0 := by
      have h1 : (a.toBitVec.toFin.val : Int) < (2 ^ 64 : Nat) := Int.ofNat_lt.mpr hlt
      rw [← Int.sub_self (2 ^ 64 : Int)]
      exact Int.sub_lt_sub_right h1 _
    have sub_ge : Int.negOfNat (2 ^ 63) ≤ (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat) := by
      have h1 : (2 ^ 63 : Int) ≤ (a.toBitVec.toFin.val : Int) := Int.ofNat_le.mpr hge
      have h2 : Int.negOfNat (2 ^ 63) = (2 ^ 63 : Int) - (2 ^ 64 : Nat) := by decide
      rw [h2]
      exact Int.sub_le_sub_right h1 _
    exact ⟨sub_ge, Int.lt_trans sub_lt (by decide)⟩

/-- Two words that read as the same number are the same word. `Int64.toInt_inj` says it through `omega`, whose proofs
    Osprey's kernel does not replay. -/
theorem int64_inj {a b : Int64} (same : a.toInt = b.toInt) : a = b := by
  have low (x : Int64) : (x.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat) < 0 := by
    rw [← Int.sub_self ((2 ^ 64 : Nat) : Int)]
    exact Int.sub_lt_sub_right (Int.ofNat_lt.mpr x.toBitVec.toFin.isLt) _
  have mixed {x y : Int64} (h : (x.toBitVec.toFin.val : Int) = (y.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat)) : False :=
    absurd (h ▸ low y) (Int.not_lt.mpr (Int.natCast_nonneg _))
  have bits : a.toBitVec.toFin.val = b.toBitVec.toFin.val := by
    change (if 2 * a.toBitVec.toFin.val < 2 ^ 64 then (a.toBitVec.toFin.val : Int) else (a.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat)) =
      (if 2 * b.toBitVec.toFin.val < 2 ^ 64 then (b.toBitVec.toFin.val : Int) else (b.toBitVec.toFin.val : Int) - (2 ^ 64 : Nat)) at same
    split at same <;> split at same
    · exact Int.ofNat.inj same
    · exact (mixed same).elim
    · exact (mixed same.symm).elim
    · have back := congrArg (· + ((2 ^ 64 : Nat) : Int)) same
      simp only [Int.sub_add_cancel] at back
      exact Int.ofNat.inj back
  exact Int64.toBitVec_inj.mp (BitVec.eq_of_toNat_eq bits)

theorem kept {v : Int} (h : IsInt v) : wrap 64 v = v := wrap_64_kept v h.1 h.2

theorem fits_iff (v : Int) : fitsSigned 64 v = decide (IsInt v) := by
  have same : fitsSigned 64 v = (intLe (Int.negOfNat (2 ^ 63)) v && intLt v (Int.ofNat (2 ^ 63))) := by
    show forceNat (2 ^ 63) (fun half => inSignedHalf half v) = _
    rw [forceNat_eq]; rfl
  rw [same, Bool.eq_iff_iff, Bool.and_eq_true, intLe_iff, intLt_iff, decide_eq_true_iff]; rfl

/-- The number an overflow-checked instruction is asked for. -/
def exact (op : OvfOp) (a b : Int) : Int :=
  match op with | .sadd => a + b | .ssub => a - b | .smul => a * b

theorem ovf_answers (op : OvfOp) {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    evalOvf op 64 (.int a) (.int b) = .ok (.pair (wrap 64 (exact op a b)) [!decide (IsInt (exact op a b))]) := by
  cases op
  · show (forceInt (wrap 64 a) fun a => forceInt (wrap 64 b) fun b => forceInt (signedAddFast 65 a b) fun sum =>
      Except.ok (Val.pair (wrap 64 sum) [!fitsSigned 64 sum])) = _
    simp only [forceInt_eq, kept ha, kept hb, signedAddFast_eq_add, fits_iff]; rfl
  · show (forceInt (wrap 64 a) fun a => forceInt (wrap 64 b) fun b => forceInt (signedSubFast 65 a b) fun rest =>
      Except.ok (Val.pair (wrap 64 rest) [!fitsSigned 64 rest])) = _
    simp only [forceInt_eq, kept ha, kept hb, signedSubFast_eq_sub, fits_iff]; rfl
  · show (forceInt (wrap 64 a) fun a => forceInt (wrap 64 b) fun b => forceInt (a * b) fun product =>
      Except.ok (Val.pair (wrap 64 product) [!fitsSigned 64 product])) = _
    simp only [forceInt_eq, kept ha, kept hb, fits_iff]; rfl

def least : Int := -9223372036854775808

theorem least_is_int : IsInt least := by decide
theorem zero_is_int : IsInt 0 := by decide
theorem minus_one_is_int : IsInt (-1) := by decide

def bit (b : Bool) : Val := .int (if b then 1 else 0)

theorem equal_answers {a k : Int} (ha : IsInt a) (hk : IsInt k) :
    compare .eq 64 (.int a) (.int k) = .ok (bit (decide (a = k))) := by
  show Except.ok (bit (intEq (wrap 64 a) (wrap 64 k))) = _
  rw [kept ha, kept hk]
  congr 2
  rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intEq_iff _ _

/-! What each signed comparison of the emitted code says of two `int`s: the words read as signed are the numbers. -/

theorem says_equal {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    flag (intEq (asSigned 64 a) (asSigned 64 b)) = flag (decide (a = b)) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb]
  congr 1; rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intEq_iff _ _

theorem says_other {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    flag (!intEq (asSigned 64 a) (asSigned 64 b)) = flag (decide (a ≠ b)) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb, decide_not]
  congr 2; rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intEq_iff _ _

theorem says_less {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    flag (intLt (asSigned 64 a) (asSigned 64 b)) = flag (decide (a < b)) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb]
  congr 1; rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intLt_iff _ _

theorem says_at_most {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    flag (intLe (asSigned 64 a) (asSigned 64 b)) = flag (decide (a ≤ b)) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb]
  congr 1; rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intLe_iff _ _

/- The kernel in Osprey cannot replay `omega` yet, because it does not compute `Nat.gcd`, so the bounds below are
   shown from the two ways an integer is made. -/

theorem below_zero {n m : Nat} (small : n < m) : Int.negOfNat m ≤ Int.negSucc n :=
  Int.neg_le_neg (Int.ofNat_le.mpr small)

/-- An integer whose size is less than half the range is a word, on either side of zero. -/
theorem small_is_int {v : Int} (small : v.natAbs < 2 ^ 63) : IsInt v := by
  cases v with
  | ofNat n =>
    exact ⟨Int.le_trans (show Int.negOfNat (2 ^ 63) ≤ 0 by decide) (Int.natCast_nonneg n), Int.ofNat_lt.mpr small⟩
  | negSucc n =>
    exact ⟨below_zero (Nat.lt_of_succ_lt small),
      Int.lt_trans (Int.negSucc_lt_zero n) (show (0 : Int) < Int.ofNat (2 ^ 63) by decide)⟩

theorem size_of_int : ∀ {a : Int}, IsInt a → a.natAbs ≤ 2 ^ 63
  | .ofNat _, word => Nat.le_of_lt (Int.ofNat_lt.mp word.2)
  | .negSucc _, word => Int.ofNat_le.mp (Int.le_of_neg_le_neg word.1)

theorem two_or_more : ∀ {b : Int}, b ≠ 0 → b ≠ 1 → b ≠ -1 → 2 ≤ b.natAbs
  | .ofNat 0, zero, _, _ => absurd rfl zero
  | .ofNat 1, _, one, _ => absurd rfl one
  | .ofNat (n + 2), _, _, _ => Nat.le_add_left 2 n
  | .negSucc 0, _, _, minus => absurd rfl minus
  | .negSucc (n + 1), _, _, _ => Nat.le_add_left 2 n

theorem least_by_size : ∀ {a : Int}, IsInt a → a.natAbs = 2 ^ 63 → a = least
  | .ofNat _, word, size => absurd (Int.ofNat_lt.mp word.2) (Nat.not_lt.mpr (Nat.le_of_eq size.symm))
  | .negSucc _, _, size => congrArg Int.negSucc (Nat.succ.inj size)

theorem negated_is_int {a : Int} (word : IsInt a) (other : a ≠ least) : IsInt (-a) :=
  small_is_int (by
    rw [Int.natAbs_neg]
    exact Nat.lt_of_le_of_ne (size_of_int word) fun size => other (least_by_size word size))

/-- The quotient that does not fit is the one the emitted code looks for. -/
theorem quotient_fits {a b : Int} (ha : IsInt a) (nonzero : b ≠ 0) :
    IsInt (a.tdiv b) ↔ ¬(a = least ∧ b = -1) := by
  constructor
  · rintro inside ⟨rfl, rfl⟩
    rw [Int.tdiv_neg, Int.tdiv_one] at inside
    exact absurd inside.2 (Int.lt_irrefl _)
  · intro fits
    by_cases minus : b = -1
    · subst minus
      rw [Int.tdiv_neg, Int.tdiv_one]
      exact negated_is_int ha fun edge => fits ⟨edge, rfl⟩
    · by_cases one : b = 1
      · subst one; rw [Int.tdiv_one]; exact ha
      · refine small_is_int ?_
        rw [Int.natAbs_tdiv]
        exact Nat.lt_of_le_of_lt (Nat.div_le_div (size_of_int ha) (two_or_more nonzero one minus) (by decide))
          (Nat.div_lt_self (by decide) (by decide))

theorem division_defined {a b : Int} (ha : IsInt a) (hb : IsInt b) (nonzero : b ≠ 0)
    (fits : ¬(a = least ∧ b = -1)) :
    (intEq (wrap 64 b) 0 || (intEq (wrap 64 a) least && intEq (wrap 64 b) (-1))) = false := by
  rw [kept ha, kept hb]
  cases h : (intEq b 0 || (intEq a least && intEq b (-1))) with
  | false => rfl
  | true =>
    rw [Bool.or_eq_true, Bool.and_eq_true, intEq_iff, intEq_iff, intEq_iff] at h
    exact absurd h fun h => h.elim nonzero fits

theorem quotient_answers {a b : Int} (ha : IsInt a) (hb : IsInt b) (nonzero : b ≠ 0)
    (fits : ¬(a = least ∧ b = -1)) :
    binary .sdiv 64 (.int a) (.int b) = .ok (.int (a.tdiv b)) := by
  have made : signedDivide 64 a b = .ok (a.tdiv b) := by
    show (forceInt (wrap 64 a) fun a => forceInt (wrap 64 b) fun b =>
      if intEq b 0 || (intEq a least && intEq b (-1)) then Except.error Fault.undefinedDivision
      else .ok (truncatedQuotient 64 a b)) = _
    rw [forceInt_eq, forceInt_eq, division_defined ha hb nonzero fits, kept ha, kept hb]
    rw [truncatedQuotient_eq_tdiv 64 a b nonzero]; rfl
  show (signedDivide 64 a b >>= fun exact => Except.ok (Val.int (wrap 64 exact))) = _
  rw [made]
  show Except.ok (Val.int (wrap 64 (a.tdiv b))) = _
  rw [kept ((quotient_fits ha nonzero).mpr fits)]

theorem remainder_size (a b : Int) : (a.tmod b).natAbs = a.natAbs % b.natAbs := by
  cases a <;> cases b <;> first | rfl | exact Int.natAbs_neg _

/-- A remainder is smaller than the number divided by, so it is a word. -/
theorem remainder_is_int (a : Int) {b : Int} (hb : IsInt b) (nonzero : b ≠ 0) : IsInt (a.tmod b) :=
  small_is_int (by
    rw [remainder_size]
    exact Nat.lt_of_lt_of_le (Nat.mod_lt _ (Int.natAbs_pos.mpr nonzero)) (size_of_int hb))

theorem remainder_answers {a b : Int} (ha : IsInt a) (hb : IsInt b) (nonzero : b ≠ 0)
    (fits : ¬(a = least ∧ b = -1)) :
    binary .srem 64 (.int a) (.int b) = .ok (.int (a.tmod b)) := by
  have made : signedRem 64 a b = .ok (a.tmod b) := by
    show (forceInt (wrap 64 a) fun a => forceInt (wrap 64 b) fun b =>
      if intEq b 0 || (intEq a least && intEq b (-1)) then Except.error Fault.undefinedDivision
      else .ok (truncatedRem 64 a b)) = _
    rw [forceInt_eq, forceInt_eq, division_defined ha hb nonzero fits, kept ha, kept hb]
    rw [truncatedRem_eq_tmod 64 a b nonzero]; rfl
  show (signedRem 64 a b >>= fun exact => Except.ok (Val.int (wrap 64 exact))) = _
  rw [made]
  show Except.ok (Val.int (wrap 64 (a.tmod b))) = _
  rw [kept (remainder_is_int a hb nonzero)]

end LlvmSubset
