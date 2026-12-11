/- [IR-LEAN-FORCE] Arithmetic whose reduction would otherwise expand large
   literals or duplicate their computation in the Osprey proof kernel. -/
import LlvmSubset.Force

namespace LlvmSubset

/-- Choose quotient bits from high to low using only comparisons and
    products on large naturals. The interpreter's kernel can reduce those
    operations directly. -/
def quotientPrefix : Nat → Nat → Nat → Nat → Nat
  | 0, _, _, partialQuotient => partialQuotient
  | bit + 1, numerator, divisor, partialQuotient =>
    forceNat (partialQuotient * 2) fun even =>
      forceNat (even + 1) fun odd =>
        if Nat.ble (odd * 2 ^ bit * divisor) numerator then
          quotientPrefix bit numerator divisor odd
        else quotientPrefix bit numerator divisor even

theorem quotientPrefix_eq_div (bits numerator divisor partialQuotient : Nat) (positive : 0 < divisor)
    (low : partialQuotient * 2 ^ bits ≤ numerator / divisor)
    (high : numerator / divisor < (partialQuotient + 1) * 2 ^ bits) :
    quotientPrefix bits numerator divisor partialQuotient = numerator / divisor := by
  induction bits generalizing partialQuotient with
  | zero =>
    simp at low high
    exact Nat.le_antisymm low (Nat.le_of_lt_succ high)
  | succ bit ih =>
    have lowEven : (partialQuotient * 2) * 2 ^ bit ≤ numerator / divisor := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at low
      exact low
    have highOdd : numerator / divisor < (partialQuotient * 2 + 1 + 1) * 2 ^ bit := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at high
      have twice : (partialQuotient + 1) * 2 = partialQuotient * 2 + 1 + 1 := by
        rw [Nat.add_mul, Nat.one_mul, Nat.add_assoc]
      exact twice ▸ high
    unfold quotientPrefix
    simp only [forceNat_eq]
    split
    next fits =>
      exact ih _ ((Nat.le_div_iff_mul_le positive).2 (Nat.le_of_ble_eq_true fits)) highOdd
    next tooLarge =>
      exact ih _ lowEven (Nat.lt_of_not_ge fun h => tooLarge (Nat.ble_eq_true_of_le
        ((Nat.le_div_iff_mul_le positive).1 h)))

def quotientAt (bits numerator divisor : Nat) : Nat :=
  if Nat.ble numerator 64 || Nat.ble (2 ^ bits * divisor) numerator then numerator / divisor
  else quotientPrefix bits numerator divisor 0

theorem quotientAt_eq_div (bits numerator divisor : Nat) (positive : 0 < divisor) :
    quotientAt bits numerator divisor = numerator / divisor := by
  unfold quotientAt
  split
  next => rfl
  next tooLarge =>
    apply quotientPrefix_eq_div _ _ _ _ positive (by simp)
    rw [Nat.one_mul]
    apply Nat.lt_of_not_ge
    intro fits
    have weighted := Nat.ble_eq_true_of_le ((Nat.le_div_iff_mul_le positive).1 fits)
    exact tooLarge (by rw [weighted]; exact Bool.or_true _)


def truncatedQuotient (bits : Nat) : Int → Int → Int
  | .ofNat a, .ofNat b => .ofNat (quotientAt bits a b)
  | .ofNat a, .negSucc b => -Int.ofNat (quotientAt bits a (b + 1))
  | .negSucc a, .ofNat b => -Int.ofNat (quotientAt bits (a + 1) b)
  | .negSucc a, .negSucc b => .ofNat (quotientAt bits (a + 1) (b + 1))

theorem truncatedQuotient_eq_tdiv (bits : Nat) (a b : Int) (nonzero : b ≠ 0) :
    truncatedQuotient bits a b = a.tdiv b := by
  cases a <;> cases b with
  | ofNat b =>
    cases b with
    | zero => exact (nonzero rfl).elim
    | succ b => simp only [truncatedQuotient, Int.tdiv, quotientAt_eq_div _ _ _ (Nat.succ_pos b)]
  | negSucc b => simp only [truncatedQuotient, Int.tdiv, quotientAt_eq_div _ _ _ (Nat.succ_pos b)]


/-- Avoid reducing a long unary addition when an operand is zero. -/
def signedAdd : Int → Int → Int
  | .ofNat 0, b => b
  | a, .ofNat 0 => a
  | a, b => a + b

theorem signedAdd_eq_add (a b : Int) : signedAdd a b = a + b := by
  cases a <;> cases b <;> rename_i a b
  all_goals cases a <;> cases b <;> first | rfl | exact (Int.zero_add _).symm | exact (Int.add_zero _).symm

end LlvmSubset
