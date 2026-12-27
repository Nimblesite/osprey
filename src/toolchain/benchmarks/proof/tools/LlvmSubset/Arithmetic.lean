/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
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

private theorem nat_sub_lt_of_lt_add_left {a b x : Nat} (hgt : a < b + x) (hpos : 0 < x) :
    a - b < x := by
  rcases Nat.lt_or_ge a b with hab | hba
  · rw [Nat.sub_eq_zero_of_le (Nat.le_of_lt hab)]; exact hpos
  · exact Nat.sub_lt_left_of_lt_add hba (Nat.add_comm b x ▸ hgt)

theorem subPrefix_eq_sub (bits a b partialDiff : Nat)
    (low : partialDiff * 2 ^ bits ≤ a - b)
    (high : a - b < (partialDiff + 1) * 2 ^ bits) :
    subPrefix bits a b partialDiff = a - b := by
  induction bits generalizing partialDiff with
  | zero =>
    rw [Nat.pow_zero, Nat.mul_one] at low high
    exact Nat.le_antisymm low (Nat.le_of_lt_succ high)
  | succ bit ih =>
    have lowEven : (partialDiff * 2) * 2 ^ bit ≤ a - b := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at low
      exact low
    have highOdd : a - b < (partialDiff * 2 + 1 + 1) * 2 ^ bit := by
      rw [Nat.pow_succ, Nat.mul_comm (2 ^ bit) 2, ← Nat.mul_assoc] at high
      have twice : (partialDiff + 1) * 2 = partialDiff * 2 + 1 + 1 := by
        rw [Nat.add_mul, Nat.one_mul, Nat.add_assoc]
      exact twice ▸ high
    unfold subPrefix
    rw [forceNat_eq, forceNat_eq]
    split
    next fits =>
      have hle : b + (partialDiff * 2 + 1) * 2 ^ bit ≤ a := Nat.le_of_ble_eq_true fits
      have hsub : (partialDiff * 2 + 1) * 2 ^ bit ≤ a - b := Nat.le_sub_of_add_le' hle
      exact ih _ hsub highOdd
    next tooLarge =>
      have hgt : a < b + (partialDiff * 2 + 1) * 2 ^ bit :=
        Nat.lt_of_not_ge fun h => tooLarge (Nat.ble_eq_true_of_le h)
      have hpos : 0 < (partialDiff * 2 + 1) * 2 ^ bit :=
        Nat.mul_pos (Nat.succ_pos _) (Nat.pow_pos (by decide))
      exact ih _ lowEven (nat_sub_lt_of_lt_add_left hgt hpos)

def natSubAt (bits a b : Nat) : Nat :=
  if Nat.ble a b then 0
  else if Nat.ble a 64 || Nat.ble (b + 2 ^ bits) a then a - b
  else subPrefix bits a b 0

theorem natSubAt_eq_sub (bits a b : Nat) : natSubAt bits a b = a - b := by
  unfold natSubAt
  split
  next hle =>
    exact (Nat.sub_eq_zero_of_le (Nat.le_of_ble_eq_true hle)).symm
  next hgt =>
    split
    next => rfl
    next inRange =>
      apply subPrefix_eq_sub _ _ _ _ (by simp)
      rw [Nat.one_mul]
      have hlt : a < b + 2 ^ bits := Nat.lt_of_not_ge fun h =>
        inRange (by rw [Nat.ble_eq_true_of_le h]; exact Bool.or_true _)
      exact nat_sub_lt_of_lt_add_left hlt (Nat.pow_pos (by decide))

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
    have hba : b ≤ a := Nat.le_of_ble_eq_true hle
    rw [natSubAt_eq_sub]
    exact Int.ofNat_sub hba
  next hgt =>
    have hlt : a < b := Nat.lt_of_not_ge fun h => hgt (Nat.ble_eq_true_of_le h)
    rw [forceNat_eq, natSubAt_eq_sub]
    have hpos : 0 < b - a := Nat.sub_pos_of_lt hlt
    cases hd : b - a with
    | zero => rw [hd] at hpos; exact absurd hpos (Nat.lt_irrefl 0)
    | succ k =>
      dsimp only
      rw [Int.negSucc_eq]
      have hcoe : ((k + 1 : Nat) : Int) = (b : Int) - (a : Int) := by
        rw [← hd]; exact Int.ofNat_sub (Nat.le_of_lt hlt)
      rw [Int.natCast_add, Int.natCast_one] at hcoe
      rw [hcoe, Int.neg_sub]

def signedAddFast (bits : Nat) : Int → Int → Int
  | .ofNat a, .ofNat b => .ofNat (a + b)
  | .negSucc a, .negSucc b => .negSucc (a + b + 1)
  | .ofNat a, .negSucc b => subNatNatFast bits a (b + 1)
  | .negSucc a, .ofNat b => subNatNatFast bits b (a + 1)

theorem signedAddFast_eq_add (bits : Nat) (a b : Int) : signedAddFast bits a b = a + b := by
  cases a with
  | ofNat a =>
    cases b with
    | ofNat b => rfl
    | negSucc b =>
      simp only [signedAddFast, subNatNatFast_eq, Int.negSucc_eq, Int.ofNat_eq_coe,
        Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg]
  | negSucc a =>
    cases b with
    | ofNat b =>
      simp only [signedAddFast, subNatNatFast_eq, Int.negSucc_eq, Int.ofNat_eq_coe,
        Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg]
      exact Int.add_comm _ _
    | negSucc b => rfl

def signedSubFast (bits : Nat) : Int → Int → Int
  | .ofNat a, .ofNat b => subNatNatFast bits a b
  | .ofNat a, .negSucc b => .ofNat (a + b + 1)
  | .negSucc a, .ofNat b => .negSucc (a + b)
  | .negSucc a, .negSucc b => subNatNatFast bits b a

theorem signedSubFast_eq_sub (bits : Nat) (a b : Int) : signedSubFast bits a b = a - b := by
  cases a with
  | ofNat a =>
    cases b with
    | ofNat b => exact subNatNatFast_eq bits a b
    | negSucc b =>
      simp only [signedSubFast, Int.negSucc_eq, Int.ofNat_eq_coe, Int.sub_neg,
        Int.natCast_add, Int.natCast_one, Int.add_assoc]
  | negSucc a =>
    cases b with
    | ofNat b =>
      simp only [signedSubFast, Int.negSucc_eq, Int.ofNat_eq_coe, Int.natCast_add,
        Int.sub_eq_add_neg, Int.neg_add, Int.add_assoc]
      rw [Int.add_comm (-(b : Int)) (-1 : Int)]
    | negSucc b =>
      simp only [signedSubFast, subNatNatFast_eq, Int.negSucc_eq, Int.sub_eq_add_neg,
        Int.neg_add, Int.neg_neg]
      rw [Int.add_assoc (-(a : Int)), Int.add_left_comm (-1 : Int), Int.add_comm (-1 : Int) 1,
        Int.add_right_neg, Int.add_zero, Int.add_comm]

def truncatedRem (bits : Nat) (a b : Int) : Int :=
  signedSubFast bits a (truncatedQuotient bits a b * b)

theorem truncatedRem_eq_tmod (bits : Nat) (a b : Int) (nonzero : b ≠ 0) :
    truncatedRem bits a b = a.tmod b := by
  unfold truncatedRem
  rw [signedSubFast_eq_sub, truncatedQuotient_eq_tdiv bits a b nonzero, Int.mul_comm]
  conv => lhs; arg 1; rw [← Int.tmod_add_mul_tdiv a b]
  exact Int.add_sub_cancel _ _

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

private theorem negSucc_lt_ofNat (a b : Nat) : Int.negSucc a < Int.ofNat b :=
  Int.lt_of_lt_of_le (Int.negSucc_lt_zero a) (Int.natCast_nonneg b)

private theorem negSucc_le_iff (a b : Nat) : Int.negSucc a ≤ Int.negSucc b ↔ b ≤ a := by
  rw [Int.negSucc_eq, Int.negSucc_eq, Int.neg_le_neg_iff, Int.add_le_add_iff_right]; exact Int.ofNat_le

private theorem negSucc_lt_iff (a b : Nat) : Int.negSucc a < Int.negSucc b ↔ b < a := by
  rw [Int.negSucc_eq, Int.negSucc_eq, Int.neg_lt_neg_iff, Int.add_lt_add_iff_right]; exact Int.ofNat_lt

theorem intLe_iff (a b : Int) : intLe a b = true ↔ a ≤ b := by
  cases a with
  | ofNat a => cases b with
    | ofNat b => exact ⟨fun h => Int.ofNat_le.mpr (Nat.le_of_ble_eq_true h),
                        fun h => Nat.ble_eq_true_of_le (Int.ofNat_le.mp h)⟩
    | negSucc b => exact ⟨fun h => (nomatch h), fun h => absurd h (Int.not_le.mpr (negSucc_lt_ofNat b a))⟩
  | negSucc a => cases b with
    | ofNat b => exact ⟨fun _ => Int.le_of_lt (negSucc_lt_ofNat a b), fun _ => rfl⟩
    | negSucc b => exact ⟨fun h => (negSucc_le_iff a b).mpr (Nat.le_of_ble_eq_true h),
                          fun h => Nat.ble_eq_true_of_le ((negSucc_le_iff a b).mp h)⟩

theorem intEq_iff (a b : Int) : intEq a b = true ↔ a = b := by
  cases a with
  | ofNat a => cases b with
    | ofNat b => exact ⟨fun h => congrArg Int.ofNat (Nat.eq_of_beq_eq_true h), fun h => Int.ofNat.inj h ▸ Nat.beq_refl a⟩
    | negSucc b => exact ⟨(nomatch ·), (nomatch ·)⟩
  | negSucc a => cases b with
    | ofNat b => exact ⟨(nomatch ·), (nomatch ·)⟩
    | negSucc b => exact ⟨fun h => congrArg Int.negSucc (Nat.eq_of_beq_eq_true h), fun h => Int.negSucc.inj h ▸ Nat.beq_refl a⟩

theorem intLt_iff (a b : Int) : intLt a b = true ↔ a < b := by
  cases a with
  | ofNat a => cases b with
    | ofNat b =>
      simp only [intLt, Bool.not_eq_true']
      exact ⟨fun h => Int.ofNat_lt.mpr (Nat.lt_of_not_ge fun hge => by rw [Nat.ble_eq.mpr hge] at h; cases h),
        fun h => by cases hb : Nat.ble b a with
          | false => rfl
          | true => exact absurd (Int.ofNat_lt.mp h) (Nat.not_lt.mpr (Nat.ble_eq.mp hb))⟩
    | negSucc b =>
      exact ⟨fun h => (nomatch h),
             fun h => absurd (Int.lt_trans (negSucc_lt_ofNat b a) h) (Int.lt_irrefl _)⟩
  | negSucc a => cases b with
    | ofNat b => exact ⟨fun _ => negSucc_lt_ofNat a b, fun _ => rfl⟩
    | negSucc b =>
      simp only [intLt, Bool.not_eq_true']
      exact ⟨fun h => (negSucc_lt_iff a b).mpr (Nat.lt_of_not_ge fun hge => by rw [Nat.ble_eq.mpr hge] at h; cases h),
        fun h => by cases hb : Nat.ble a b with
          | false => rfl
          | true => exact absurd ((negSucc_lt_iff a b).mp h) (Nat.not_lt.mpr (Nat.ble_eq.mp hb))⟩

private theorem nat_mod2_cases (n : Nat) : n % 2 = 0 ∨ n % 2 = 1 := by
  have hlt : n % 2 < 2 := Nat.mod_lt n (by decide)
  cases hm : n % 2 with
  | zero => exact .inl rfl
  | succ k =>
    cases k with
    | zero => exact .inr rfl
    | succ j =>
      rw [hm] at hlt
      exact absurd (Nat.le_of_succ_le_succ (Nat.le_of_succ_le_succ hlt)) (Nat.not_succ_le_zero j)

private theorem nat_eq_half_mul2_iff (n : Nat) : n = n / 2 * 2 ↔ n % 2 = 0 := by
  have hdiv : 2 * (n / 2) + n % 2 = n := Nat.div_add_mod n 2
  rw [Nat.mul_comm] at hdiv
  constructor
  · intro heq
    have h0 : n / 2 * 2 + n % 2 = n / 2 * 2 + 0 := by rw [hdiv, Nat.add_zero]; exact heq
    exact Nat.add_left_cancel h0
  · intro h0; rw [h0, Nat.add_zero] at hdiv; exact hdiv.symm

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
    simp only [forceNat_eq, hq, Nat.beq_eq]
    have hmod : Int.ofNat n % (2 : Int) = Int.ofNat (n % 2) := rfl
    rw [hmod]
    split
    next heq => rw [(nat_eq_half_mul2_iff n).mp heq]; rfl
    next hne =>
      rcases nat_mod2_cases n with h0 | h1
      · exact absurd ((nat_eq_half_mul2_iff n).mpr h0) hne
      · rw [h1]; rfl
  | negSucc n =>
    unfold parityFast
    have hq : (if Nat.ble n 64 then n / 2 else quotientAt 64 n 2) = n / 2 := by
      split
      · rfl
      · exact quotientAt_eq_div 64 n 2 (by decide)
    simp only [forceNat_eq, hq, Nat.beq_eq]
    have hdiv : (n : Int) = 2 * (n / 2 : Nat) + (n % 2 : Nat) := by
      exact_mod_cast (Nat.div_add_mod n 2).symm
    have hns : Int.negSucc n % (2 : Int) = Int.ofNat (1 - n % 2) := by
      rw [Int.negSucc_eq, hdiv]
      rcases nat_mod2_cases n with h0 | h1
      · rw [h0, Int.ofNat_zero, Int.add_zero]
        have heq : -(2 * ((n / 2 : Nat) : Int) + 1) = 2 * (-((n / 2 : Nat) : Int) - 1) + 1 := by
          rw [Int.mul_sub, Int.mul_neg, Int.mul_one, Int.neg_add, Int.sub_eq_add_neg, Int.add_assoc]
          rfl
        rw [heq, Int.mul_add_emod_self_left]; rfl
      · rw [h1, Int.natCast_one]
        have heq : -(2 * ((n / 2 : Nat) : Int) + 1 + 1) = 2 * (-((n / 2 : Nat) : Int) - 1) := by
          rw [Int.mul_sub, Int.mul_neg, Int.mul_one, Int.neg_add, Int.neg_add, Int.sub_eq_add_neg, Int.add_assoc]
          rfl
        rw [heq, Int.mul_emod_right]; rfl
    rw [hns]
    split
    next heq => rw [(nat_eq_half_mul2_iff n).mp heq]; rfl
    next hne =>
      rcases nat_mod2_cases n with h0 | h1
      · exact absurd ((nat_eq_half_mul2_iff n).mpr h0) hne
      · rw [h1]; rfl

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

private theorem two_mul_half_add1_ediv2 (half : Nat) :
    (((half * 2 : Nat) : Int) + 1) / 2 = (half : Int) := by
  have h1 : (((half * 2 : Nat) : Int) + 1) = (1 : Int) + (2 : Int) * (half : Int) := by
    rw [Int.natCast_mul, Int.mul_comm, Int.add_comm]; rfl
  rw [h1, Int.add_mul_ediv_left _ _ (by decide)]
  exact Int.zero_add _

theorem fastBmod_eq_bmod (bits : Nat) (h : 1 ≤ bits) (v : Int) :
    fastBmod bits v = Int.bmod v (2 ^ bits) := by
  have hpow : 2 ^ (bits - 1) * 2 = 2 ^ bits := by
    rw [← Nat.pow_succ]; exact congrArg (2 ^ ·) (Nat.sub_add_cancel h)
  have hp : 0 < 2 ^ bits := Nat.pow_pos (by decide)
  have hne : (Int.ofNat (2 ^ bits)) ≠ 0 := fun hz =>
    Nat.ne_of_gt hp (Int.ofNat.inj hz)
  unfold fastBmod
  simp only [forceNat_eq, forceInt_eq, hpow, truncatedRem_eq_tmod _ _ _ hne,
    signedSubFast_eq_sub, signedAddFast_eq_add]
  have hdiv2 : (((2 ^ bits : Nat) : Int) + 1) / 2 = ((2 ^ (bits - 1) : Nat) : Int) := by
    rw [← hpow]; exact two_mul_half_add1_ediv2 (2 ^ (bits - 1))
  have hm_eq : ((2 ^ bits : Nat) : Int) = ((2 ^ (bits - 1) : Nat) : Int) * 2 := by
    rw [← hpow, Int.natCast_mul]; rfl
  generalize hhalf : 2 ^ (bits - 1) = half at *
  generalize hm : 2 ^ bits = m at *
  unfold Int.bmod
  dsimp only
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
    rw [ht, he]
    by_cases hge : (half : Int) ≤ (n % m : Nat)
    · have hnlt : ¬ ((n % m : Nat) : Int) < (half : Int) := Int.not_lt.mpr hge
      simp only [hge, ↓reduceIte, hnlt]
    · have hlt : ((n % m : Nat) : Int) < (half : Int) := Int.lt_of_not_ge hge
      have hnn : ¬ ((n % m : Nat) : Int) < -(half : Int) :=
        Int.not_lt.mpr (Int.le_trans (Int.neg_nonpos_of_nonneg (Int.natCast_nonneg half))
          (Int.natCast_nonneg (n % m)))
      simp only [hge, hlt, hnn, ↓reduceIte]
  | negSucc n =>
    have ht : (Int.negSucc n).tmod (Int.ofNat m) = -((n + 1) % m : Nat) := rfl
    have hltm : (n + 1) % m < m := Nat.mod_lt (n + 1) hp
    have he : Int.negSucc n % (m : Int) =
        if (n + 1) % m = 0 then 0 else ((m - (n + 1) % m : Nat) : Int) := by
      rw [Int.negSucc_eq]
      have hdiv : ((n + 1 : Nat) : Int) = (m : Int) * ((n + 1) / m : Nat) + ((n + 1) % m : Nat) := by
        have hnat := (Nat.div_add_mod (n + 1) m).symm
        exact_mod_cast hnat
      rw [Int.natCast_add, Int.natCast_one] at hdiv
      by_cases hz : (n + 1) % m = 0
      · simp only [hz, ↓reduceIte]
        rw [hz, Int.ofNat_zero, Int.add_zero] at hdiv
        rw [hdiv, ← Int.mul_neg, Int.mul_emod_right]
      · simp only [hz, ↓reduceIte]
        have hpos : 0 < (n + 1) % m := Nat.pos_of_ne_zero hz
        have hneg : -((n : Int) + 1) =
            (m : Int) * (-(((n + 1) / m : Nat) : Int) - 1) + ((m - (n + 1) % m : Nat) : Int) := by
          rw [hdiv, Int.ofNat_sub (Nat.le_of_lt hltm), Int.mul_sub, Int.mul_neg, Int.mul_one,
            Int.neg_add, Int.sub_eq_add_neg, Int.sub_eq_add_neg, Int.add_assoc,
            Int.add_left_comm (-(m : Int)), ← Int.add_assoc (m : Int), Int.add_right_neg, Int.zero_add]
        rw [hneg, Int.mul_add_emod_self_left]
        exact Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr (Nat.sub_lt hp hpos))
    rw [ht, he]
    have hhalf_nn : (0 : Int) ≤ (half : Int) := Int.natCast_nonneg half
    by_cases hz : (n + 1) % m = 0
    · simp only [hz, ↓reduceIte, Int.ofNat_zero, Int.neg_zero]
      by_cases hh0 : half = 0
      · rw [hh0] at hpow; simp at hpow; rw [← hpow] at hp; exact absurd hp (Nat.lt_irrefl 0)
      · have hpos : (0 : Int) < (half : Int) := Int.natCast_pos.mpr (Nat.pos_of_ne_zero hh0)
        have h1 : ¬ (half : Int) ≤ 0 := Int.not_le.mpr hpos
        have h2 : ¬ (0 : Int) < -(half : Int) := Int.not_lt.mpr (Int.neg_nonpos_of_nonneg hhalf_nn)
        simp only [h1, h2, hpos, ↓reduceIte]
    · simp only [hz, ↓reduceIte]
      have hpos : 0 < (n + 1) % m := Nat.pos_of_ne_zero hz
      have hnot_ge : ¬ (half : Int) ≤ -(((n + 1) % m : Nat) : Int) := fun hle =>
        Int.not_lt.mpr (Int.le_trans hhalf_nn hle) (Int.neg_neg_of_pos (Int.natCast_pos.mpr hpos))
      simp only [hnot_ge, ↓reduceIte]
      have hsub_eq : ((m - (n + 1) % m : Nat) : Int) = -(((n + 1) % m : Nat) : Int) + (m : Int) := by
        rw [Int.ofNat_sub (Nat.le_of_lt hltm), Int.sub_eq_add_neg, Int.add_comm]
      have hsub_sub : ((m - (n + 1) % m : Nat) : Int) - (m : Int) = -(((n + 1) % m : Nat) : Int) := by
        rw [hsub_eq, Int.add_sub_cancel]
      have h2 : (half : Int) * 2 = (half : Int) + (half : Int) := by
        have h11 : (2 : Int) = 1 + 1 := rfl
        rw [h11, Int.mul_add, Int.mul_one]
      by_cases hlt_neg : -(((n + 1) % m : Nat) : Int) < -(half : Int)
      · have hrem_lt : ((m - (n + 1) % m : Nat) : Int) < (half : Int) := by
          rw [hsub_eq, hm_eq, h2]
          have h3 := Int.add_lt_add_right hlt_neg ((half : Int) + (half : Int))
          rw [← Int.add_assoc (-(half : Int)), Int.add_left_neg, Int.zero_add] at h3
          exact h3
        simp only [hlt_neg, hrem_lt, ↓reduceIte]; exact hsub_eq.symm
      · have hrem_ge : ¬ ((m - (n + 1) % m : Nat) : Int) < (half : Int) := by
          rw [hsub_eq, hm_eq, h2]
          have h3 := Int.add_le_add_right (Int.not_lt.mp hlt_neg) ((half : Int) + (half : Int))
          rw [← Int.add_assoc (-(half : Int)), Int.add_left_neg, Int.zero_add] at h3
          exact Int.not_lt.mpr h3
        simp only [hlt_neg, hrem_ge, ↓reduceIte]; exact hsub_sub.symm

end LlvmSubset
