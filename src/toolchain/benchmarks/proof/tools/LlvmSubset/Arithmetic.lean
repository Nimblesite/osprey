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


/-- Choose difference bits from high to low using only comparisons, additions
    and products (`Nat.ble`, `Nat.add`, `Nat.mul`, `Nat.pow`) — all four are
    natively accelerated in Osprey's proof kernel, avoiding unary `Nat.sub`. -/
def subPrefix : Nat → Nat → Nat → Nat → Nat
  | 0, _, _, partialDiff => partialDiff
  | bit + 1, a, b, partialDiff =>
    forceNat (partialDiff * 2) fun even =>
      forceNat (even + 1) fun odd =>
        if Nat.ble (b + odd * 2 ^ bit) a then
          subPrefix bit a b odd
        else subPrefix bit a b even

theorem subPrefix_eq_sub (bits a b partialDiff : Nat)
    (low : partialDiff * 2 ^ bits ≤ a - b)
    (high : a - b < (partialDiff + 1) * 2 ^ bits) :
    subPrefix bits a b partialDiff = a - b := by
  induction bits generalizing partialDiff with
  | zero =>
    simp at low high
    exact Nat.le_antisymm low (Nat.le_of_lt_succ high)
  | succ bit ih =>
    have lowEven : (partialDiff * 2) * 2 ^ bit ≤ a - b := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at low
      exact low
    have highOdd : a - b < (partialDiff * 2 + 1 + 1) * 2 ^ bit := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at high
      have twice : (partialDiff + 1) * 2 = partialDiff * 2 + 1 + 1 := by omega
      exact twice ▸ high
    unfold subPrefix
    simp only [forceNat_eq]
    split
    next fits =>
      have hle : b + (partialDiff * 2 + 1) * 2 ^ bit ≤ a := Nat.le_of_ble_eq_true fits
      have hsub : (partialDiff * 2 + 1) * 2 ^ bit ≤ a - b := by
        generalize (partialDiff * 2 + 1) * 2 ^ bit = x at hle ⊢; omega
      exact ih _ hsub highOdd
    next tooLarge =>
      have hgt : a < b + (partialDiff * 2 + 1) * 2 ^ bit :=
        Nat.lt_of_not_ge fun h => tooLarge (Nat.ble_eq_true_of_le h)
      have hpos : 0 < (partialDiff * 2 + 1) * 2 ^ bit :=
        Nat.mul_pos (Nat.succ_pos _) (Nat.pow_pos (by decide))
      have hsub : a - b < (partialDiff * 2 + 1) * 2 ^ bit := by
        generalize (partialDiff * 2 + 1) * 2 ^ bit = x at hgt hpos ⊢; omega
      exact ih _ lowEven hsub

def natSubAt (bits a b : Nat) : Nat :=
  if Nat.ble a b then 0
  else if Nat.ble a 64 || Nat.ble (b + 2 ^ bits) a then a - b
  else subPrefix bits a b 0

theorem natSubAt_eq_sub (bits a b : Nat) : natSubAt bits a b = a - b := by
  unfold natSubAt
  split
  next hle =>
    have := Nat.le_of_ble_eq_true hle
    omega
  next hgt =>
    split
    next => rfl
    next inRange =>
      apply subPrefix_eq_sub _ _ _ _ (by simp)
      rw [Nat.one_mul]
      have hlt : a < b + 2 ^ bits := Nat.lt_of_not_ge fun h =>
        inRange (by rw [Nat.ble_eq_true_of_le h]; exact Bool.or_true _)
      have hpos : 0 < 2 ^ bits := Nat.pow_pos (by decide)
      generalize 2 ^ bits = p at hlt hpos ⊢
      omega

def subNatNatFast (bits a b : Nat) : Int :=
  if Nat.ble b a then Int.ofNat (natSubAt bits a b)
  else forceNat (natSubAt bits b a) fun d =>
    match d with
    | 0 => 0
    | k + 1 => Int.negSucc k

theorem subNatNatFast_eq (bits a b : Nat) : subNatNatFast bits a b = (a : Int) - (b : Int) := by
  unfold subNatNatFast
  split
  next hle =>
    have := Nat.le_of_ble_eq_true hle
    rw [natSubAt_eq_sub]
    simp only [Int.ofNat_eq_coe]
    omega
  next hgt =>
    have hlt : a < b := Nat.lt_of_not_ge fun h => hgt (Nat.ble_eq_true_of_le h)
    rw [forceNat_eq, natSubAt_eq_sub]
    cases hd : b - a with
    | zero => omega
    | succ k => simp [Int.negSucc_eq]; omega

def signedAddFast (bits : Nat) : Int → Int → Int
  | .ofNat a, .ofNat b => .ofNat (a + b)
  | .negSucc a, .negSucc b => .negSucc (a + b + 1)
  | .ofNat a, .negSucc b => subNatNatFast bits a (b + 1)
  | .negSucc a, .ofNat b => subNatNatFast bits b (a + 1)

theorem signedAddFast_eq_add (bits : Nat) (a b : Int) : signedAddFast bits a b = a + b := by
  cases a <;> cases b <;>
    simp [signedAddFast, subNatNatFast_eq, Int.negSucc_eq] <;> omega

def signedSubFast (bits : Nat) : Int → Int → Int
  | .ofNat a, .ofNat b => subNatNatFast bits a b
  | .ofNat a, .negSucc b => .ofNat (a + b + 1)
  | .negSucc a, .ofNat b => .negSucc (a + b)
  | .negSucc a, .negSucc b => subNatNatFast bits b a

theorem signedSubFast_eq_sub (bits : Nat) (a b : Int) : signedSubFast bits a b = a - b := by
  cases a <;> cases b <;>
    simp [signedSubFast, subNatNatFast_eq, Int.negSucc_eq] <;> omega

def truncatedRem (bits : Nat) (a b : Int) : Int :=
  signedSubFast bits a (truncatedQuotient bits a b * b)

theorem truncatedRem_eq_tmod (bits : Nat) (a b : Int) (nonzero : b ≠ 0) :
    truncatedRem bits a b = a.tmod b := by
  unfold truncatedRem
  rw [signedSubFast_eq_sub, truncatedQuotient_eq_tdiv bits a b nonzero, Int.mul_comm]
  have h := Int.tmod_add_mul_tdiv a b
  omega

/-- Avoid reducing a long unary addition when an operand is zero. -/
def signedAdd : Int → Int → Int :=
  signedAddFast 65

theorem signedAdd_eq_add (a b : Int) : signedAdd a b = a + b :=
  signedAddFast_eq_add 65 a b

/-- Signed `<` on `Int` by constructor matching via `Nat.ble`, staying on
    Osprey's natively accelerated kernel fast-path ([IR-LEAN-FORCE]). -/
def intLt : Int → Int → Bool
  | .ofNat a, .ofNat b => !(Nat.ble b a)
  | .ofNat _, .negSucc _ => false
  | .negSucc _, .ofNat _ => true
  | .negSucc a, .negSucc b => !(Nat.ble a b)

def intLe : Int → Int → Bool
  | .ofNat a, .ofNat b => Nat.ble a b
  | .ofNat _, .negSucc _ => false
  | .negSucc _, .ofNat _ => true
  | .negSucc a, .negSucc b => Nat.ble b a

def intEq : Int → Int → Bool
  | .ofNat a, .ofNat b => Nat.beq a b
  | .negSucc a, .negSucc b => Nat.beq a b
  | _, _ => false

theorem intLe_iff (a b : Int) : intLe a b = true ↔ a ≤ b := by
  cases a <;> cases b <;> simp [intLe, Nat.ble_eq] <;> omega

theorem intLt_iff (a b : Int) : intLt a b = true ↔ a < b := by
  cases a with
  | ofNat a =>
    cases b with
    | ofNat b =>
      simp only [intLt, Bool.not_eq_true', Int.ofNat_eq_coe]
      constructor
      · intro h; rcases Nat.lt_or_ge a b with hlt | hge
        · omega
        · have := Nat.ble_eq.mpr hge; rw [this] at h; cases h
      · intro h; cases hb : Nat.ble b a with
        | false => rfl
        | true => have := Nat.ble_eq.mp hb; omega
    | negSucc b => simp [intLt]; omega
  | negSucc a =>
    cases b with
    | ofNat b => simp [intLt]; omega
    | negSucc b =>
      simp only [intLt, Bool.not_eq_true']
      constructor
      · intro h; rcases Nat.lt_or_ge b a with hlt | hge
        · omega
        · have := Nat.ble_eq.mpr hge; rw [this] at h; cases h
      · intro h; cases hb : Nat.ble a b with
        | false => rfl
        | true => have := Nat.ble_eq.mp hb; omega

/-- Fast `v % 2` (`Int.emod v 2`) using `quotientAt` instead of unary `Nat.mod`. -/
def parityFast (v : Int) : Int :=
  match v with
  | .ofNat n =>
    forceNat (if Nat.ble n 64 then n / 2 else quotientAt 64 n 2) fun half =>
      if Nat.beq n (half * 2) then 0 else 1
  | .negSucc n =>
    forceNat (if Nat.ble n 64 then n / 2 else quotientAt 64 n 2) fun half =>
      if Nat.beq n (half * 2) then 1 else 0

theorem parityFast_eq_emod2 (v : Int) : parityFast v = v % 2 := by
  cases v with
  | ofNat n =>
    unfold parityFast
    have hq : (if Nat.ble n 64 then n / 2 else quotientAt 64 n 2) = n / 2 := by
      split
      · rfl
      · exact quotientAt_eq_div 64 n 2 (by decide)
    simp only [forceNat_eq, hq, Nat.beq_eq, Int.ofNat_eq_coe]
    split <;> omega
  | negSucc n =>
    unfold parityFast
    have hq : (if Nat.ble n 64 then n / 2 else quotientAt 64 n 2) = n / 2 := by
      split
      · rfl
      · exact quotientAt_eq_div 64 n 2 (by decide)
    simp only [forceNat_eq, hq, Nat.beq_eq, Int.negSucc_eq]
    split <;> omega

/-- Fast two's-complement signed reduction `Int.bmod v (2 ^ bits)` using
    `truncatedRem` (`quotientAt`) and `signedSubFast`/`signedAddFast`, avoiding
    unary `Nat.mod` and `Nat.sub` in Osprey's kernel. -/
def fastBmod (bits : Nat) (v : Int) : Int :=
  forceNat (if Nat.ble bits 64 then 64 else bits) fun w =>
    forceNat (2 ^ (bits - 1)) fun half =>
      forceNat (half * 2) fun modulus =>
        forceInt (truncatedRem w v (Int.ofNat modulus)) fun r =>
          if intLe (Int.ofNat half) r then signedSubFast w r (Int.ofNat modulus)
          else if intLt r (Int.negOfNat half) then signedAddFast w r (Int.ofNat modulus)
          else r

theorem fastBmod_eq_bmod (bits : Nat) (h : 1 ≤ bits) (v : Int) :
    fastBmod bits v = Int.bmod v (2 ^ bits) := by
  have hpow : 2 ^ (bits - 1) * 2 = 2 ^ bits := by
    rw [← Nat.pow_succ]; congr 1; omega
  have hp : 0 < 2 ^ bits := Nat.pow_pos (by decide)
  have hne : (Int.ofNat (2 ^ bits)) ≠ 0 := by
    simp only [Int.ofNat_eq_coe]; omega
  unfold fastBmod
  simp only [forceNat_eq, forceInt_eq, hpow, truncatedRem_eq_tmod _ _ _ hne,
    signedSubFast_eq_sub, signedAddFast_eq_add]
  generalize hhalf_eq : 2 ^ (bits - 1) = half at *
  generalize hm_eq : 2 ^ bits = m at *
  unfold Int.bmod
  dsimp only
  have hdiv2 : ((m : Int) + 1) / 2 = (half : Int) := by omega
  rw [hdiv2]
  have h_le : ∀ x, (if intLe (Int.ofNat half) x = true then x - Int.ofNat m
      else if intLt x (Int.negOfNat half) = true then x + Int.ofNat m else x) =
      (if (half : Int) ≤ x then x - (m : Int)
       else if x < -(half : Int) then x + (m : Int) else x) := by
    intro x
    simp only [intLe_iff, intLt_iff, Int.ofNat_eq_coe, Int.negOfNat_eq]
  rw [h_le]
  cases v with
  | ofNat n =>
    have ht : (Int.ofNat n).tmod (Int.ofNat m) = (n % m : Nat) := rfl
    have he : Int.ofNat n % (m : Int) = (n % m : Nat) := rfl
    have hlt : n % m < m := Nat.mod_lt n hp
    rw [ht, he]
    split <;> split <;> first | omega | (split <;> omega)
  | negSucc n =>
    have ht : (Int.negSucc n).tmod (Int.ofNat m) = -((n + 1) % m : Nat) := rfl
    have hlt : (n + 1) % m < m := Nat.mod_lt (n + 1) hp
    have he : Int.negSucc n % (m : Int) =
        if (n + 1) % m = 0 then 0 else ((m - (n + 1) % m : Nat) : Int) := by
      rw [Int.negSucc_eq]
      have hdiv : (n + 1 : Int) = (m : Int) * ((n + 1) / m : Nat) + ((n + 1) % m : Nat) := by
        have := (Nat.div_add_mod (n + 1) m).symm; omega
      by_cases hz : (n + 1) % m = 0
      · simp only [hz, ↓reduceIte]
        have hneg : -((n : Int) + 1) = (m : Int) * (-(((n + 1) / m : Nat) : Int)) := by
          rw [Int.mul_neg]; omega
        rw [hneg, Int.mul_emod_right]
      · simp only [hz, ↓reduceIte]
        have hneg : -((n : Int) + 1) = (m : Int) * (-(((n + 1) / m : Nat) : Int) - 1) + ((m - (n + 1) % m : Nat) : Int) := by
          rw [Int.mul_sub, Int.mul_neg, Int.mul_one]; omega
        rw [hneg, Int.mul_add_emod_self_left]
        exact Int.emod_eq_of_lt (by omega) (by omega)
    rw [ht, he]
    by_cases hz : (n + 1) % m = 0
    · simp only [hz, ↓reduceIte]
      split <;> split <;> first | omega | (split <;> omega)
    · simp only [hz, ↓reduceIte]
      split <;> split <;> first | omega | (split <;> omega)

end LlvmSubset
