import interval_math
import sat_math
import cubical_math
import kernel_rules
import score_math

/-!
  Theorems about the `[MATH-CODE]` leaf functions (`CodeLinkedProofs.lean`).

  This file imports the same `.lean` sources `osprey` compiles into the
  executed modules:
    - `interval_math` (`proof.IntervalMath`) -> called by `proof::Hoare`
    - `sat_math`      (`proof.SatMath`)      -> called by `proof::Sat`
    - `cubical_math`  (`proof.CubicalMath`)  -> called by `proof::Cubical`
    - `kernel_rules`  (`proof.KernelRules`)  -> called by `proof::SpecAudit`,
                                                `proof::Overfit`, `overwatch::Salsa`
    - `score_math`    (`overwatch.ScoreMath`)-> called by `overwatch::Score`

  The functions are small (`a && b`, `lo <= x && x <= hi`, a clamp), and so
  are the theorems: they say each function is the Boolean or interval
  operation its name promises. They say nothing about the Osprey code that
  calls these functions. No `sorry`, no axioms beyond Lean's own.
-/

namespace KernelProofs.CodeLinked

open proof.IntervalMath
open proof.SatMath
open proof.CubicalMath
open proof.KernelRules
open overwatch.ScoreMath

-- ============================================================================
-- Helper lemmas bridging Lean 4.25.0 `Int64` operations to mathematical `Int`
-- ============================================================================

/-- Bounded-range predicate ensuring `Int64` addition and subtraction never wrap. -/
def SafeInt64 (x : Int64) : Prop :=
  -(2 ^ 62 : Int) ≤ x.toInt ∧ x.toInt ≤ (2 ^ 62 - 1 : Int)

theorem int64_toInt_add_of_safe {a b : Int64} (ha : SafeInt64 a) (hb : SafeInt64 b) :
    (a + b).toInt = a.toInt + b.toInt := by
  have hlo : -((2 ^ 64 : Nat) : Int) ≤ (a.toInt + b.toInt) * 2 := by
    have := ha.1; have := hb.1; omega
  have hhi : (a.toInt + b.toInt) * 2 < ((2 ^ 64 : Nat) : Int) := by
    have := ha.2; have := hb.2; omega
  rw [Int64.toInt_add]
  exact Int.bmod_eq_of_le_mul_two hlo hhi

theorem int64_toInt_sub_of_safe {a b : Int64} (ha : SafeInt64 a) (hb : SafeInt64 b) :
    (a - b).toInt = a.toInt - b.toInt := by
  have hlo : -((2 ^ 64 : Nat) : Int) ≤ (a.toInt - b.toInt) * 2 := by
    have := ha.1; have := hb.2; omega
  have hhi : (a.toInt - b.toInt) * 2 < ((2 ^ 64 : Nat) : Int) := by
    have := ha.2; have := hb.1; omega
  rw [Int64.toInt_sub]
  exact Int.bmod_eq_of_le_mul_two hlo hhi

theorem int64_toInt_min (a b : Int64) : (min a b).toInt = min a.toInt b.toInt := by
  show (if a ≤ b then a else b).toInt = if a.toInt ≤ b.toInt then a.toInt else b.toInt
  simp only [Int64.le_iff_toInt_le]
  split <;> rfl

theorem int64_toInt_max (a b : Int64) : (max a b).toInt = max a.toInt b.toInt := by
  show (if a ≤ b then b else a).toInt = if a.toInt ≤ b.toInt then b.toInt else a.toInt
  simp only [Int64.le_iff_toInt_le]
  split <;> rfl

-- ============================================================================
-- 1. `proof.IntervalMath` (Cousot & Cousot Interval Abstract Interpretation)
-- ============================================================================

theorem iContains_iff (lo hi x : Int64) :
    iContains lo hi x = true ↔ lo.toInt ≤ x.toInt ∧ x.toInt ≤ hi.toInt := by
  unfold iContains
  simp [Bool.and_eq_true, Int64.le_iff_toInt_le]

theorem iEmpty_implies_not_contains (lo hi x : Int64) (h : iEmpty lo hi = true) :
    iContains lo hi x = false := by
  unfold iEmpty at h
  simp only [decide_eq_true_eq, gt_iff_lt, Int64.lt_iff_toInt_lt] at h
  cases hc : iContains lo hi x
  · rfl
  · rw [iContains_iff] at hc
    omega

theorem iAdd_sound (la ha lb hb x y : Int64)
    (hla : SafeInt64 la) (hha : SafeInt64 ha) (hlb : SafeInt64 lb) (hhb : SafeInt64 hb)
    (hx : iContains la ha x = true) (hy : iContains lb hb y = true) :
    iContains (iAddLo la lb) (iAddHi ha hb) (x + y) = true := by
  rw [iContains_iff] at hx hy ⊢
  have hsx : SafeInt64 x := ⟨by have := hla.1; omega, by have := hha.2; omega⟩
  have hsy : SafeInt64 y := ⟨by have := hlb.1; omega, by have := hhb.2; omega⟩
  unfold iAddLo iAddHi
  rw [int64_toInt_add_of_safe hla hlb, int64_toInt_add_of_safe hha hhb, int64_toInt_add_of_safe hsx hsy]
  omega

theorem iSub_sound (la ha lb hb x y : Int64)
    (hla : SafeInt64 la) (hha : SafeInt64 ha) (hlb : SafeInt64 lb) (hhb : SafeInt64 hb)
    (hx : iContains la ha x = true) (hy : iContains lb hb y = true) :
    iContains (iSubLo la hb) (iSubHi ha lb) (x - y) = true := by
  rw [iContains_iff] at hx hy ⊢
  have hsx : SafeInt64 x := ⟨by have := hla.1; omega, by have := hha.2; omega⟩
  have hsy : SafeInt64 y := ⟨by have := hlb.1; omega, by have := hhb.2; omega⟩
  unfold iSubLo iSubHi
  rw [int64_toInt_sub_of_safe hla hhb, int64_toInt_sub_of_safe hha hlb, int64_toInt_sub_of_safe hsx hsy]
  omega

theorem iJoin_sound_left (la ha lb hb x : Int64) (hx : iContains la ha x = true) :
    iContains (iJoinLo la lb) (iJoinHi ha hb) x = true := by
  rw [iContains_iff] at hx ⊢
  unfold iJoinLo iJoinHi
  rw [int64_toInt_min, int64_toInt_max]
  omega

theorem iJoin_sound_right (la ha lb hb x : Int64) (hx : iContains lb hb x = true) :
    iContains (iJoinLo la lb) (iJoinHi ha hb) x = true := by
  rw [iContains_iff] at hx ⊢
  unfold iJoinLo iJoinHi
  rw [int64_toInt_min, int64_toInt_max]
  omega

theorem iMeet_sound_iff (la ha lb hb x : Int64) :
    iContains (iMeetLo la lb) (iMeetHi ha hb) x = true ↔
      (iContains la ha x = true ∧ iContains lb hb x = true) := by
  simp only [iContains_iff, iMeetLo, iMeetHi, int64_toInt_max, int64_toInt_min]
  omega

theorem iWiden_sound (loOld hiOld loCur hiCur limit x : Int64)
    (hloBound : (-limit).toInt ≤ loCur.toInt) (hhiBound : hiCur.toInt ≤ limit.toInt)
    (hx : iContains loOld hiOld x = true ∨ iContains loCur hiCur x = true) :
    iContains (iWidenLo loOld loCur limit) (iWidenHi hiOld hiCur limit) x = true := by
  rw [iContains_iff]
  unfold iWidenLo iWidenHi
  have hlo : (if loCur < loOld then -limit else loOld).toInt ≤ loOld.toInt ∧
             (if loCur < loOld then -limit else loOld).toInt ≤ loCur.toInt := by
    split
    · rename_i hlt
      rw [Int64.lt_iff_toInt_lt] at hlt
      exact ⟨by omega, hloBound⟩
    · rename_i hge
      rw [Int64.lt_iff_toInt_lt] at hge
      exact ⟨Int.le_refl _, by omega⟩
  have hhi : hiOld.toInt ≤ (if hiCur > hiOld then limit else hiOld).toInt ∧
             hiCur.toInt ≤ (if hiCur > hiOld then limit else hiOld).toInt := by
    split
    · rename_i hgt
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt] at hgt
      exact ⟨by omega, hhiBound⟩
    · rename_i hle
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt] at hle
      exact ⟨Int.le_refl _, by omega⟩
  rcases hx with hx1 | hx2
  · rw [iContains_iff] at hx1; exact ⟨by omega, by omega⟩
  · rw [iContains_iff] at hx2; exact ⟨by omega, by omega⟩

theorem iEqAlways_sound (la ha lb hb x y : Int64)
    (h : iEqAlways la ha lb hb = true)
    (hx : iContains la ha x = true) (hy : iContains lb hb y = true) :
    x = y := by
  unfold iEqAlways at h
  simp only [Bool.and_eq_true, beq_iff_eq] at h
  rcases h with ⟨⟨h1, h2⟩, h3⟩
  rw [iContains_iff] at hx hy
  apply Int64.toInt_inj.mp
  subst h1; subst h2; subst h3; omega

theorem iLtAlways_sound (la ha lb hb x y : Int64)
    (h : iLtAlways ha lb = true)
    (hx : iContains la ha x = true) (hy : iContains lb hb y = true) :
    x < y := by
  unfold iLtAlways at h
  simp only [decide_eq_true_eq, Int64.lt_iff_toInt_lt] at h
  rw [iContains_iff] at hx hy
  exact Int64.lt_iff_toInt_lt.mpr (by omega)

theorem iLeAlways_sound (la ha lb hb x y : Int64)
    (h : iLeAlways ha lb = true)
    (hx : iContains la ha x = true) (hy : iContains lb hb y = true) :
    x ≤ y := by
  unfold iLeAlways at h
  simp only [decide_eq_true_eq, Int64.le_iff_toInt_le] at h
  rw [iContains_iff] at hx hy
  exact Int64.le_iff_toInt_le.mpr (by omega)

theorem iDisjoint_sound (la ha lb hb x : Int64)
    (h : iDisjoint la ha lb hb = true) :
    ¬ (iContains la ha x = true ∧ iContains lb hb x = true) := by
  intro ⟨hx1, hx2⟩
  have hm := (iMeet_sound_iff la ha lb hb x).mpr ⟨hx1, hx2⟩
  have he := iEmpty_implies_not_contains (iMeetLo la lb) (iMeetHi ha hb) x h
  rw [he] at hm
  cases hm

-- ============================================================================
-- 2. `proof.SatMath` (Literal Evaluation, Unit Propagation, Resolution Check)
-- ============================================================================

theorem evalLitBool_negate (isNeg varVal : Bool) :
    evalLitBool (negateFlag isNeg) varVal = !(evalLitBool isNeg varVal) := by
  cases isNeg <;> cases varVal <;> rfl

theorem unitAssignVal_satisfies (isNeg : Bool) :
    evalLitBool isNeg (unitAssignVal isNeg) = true := by
  cases isNeg <;> rfl

theorem unitAssignVal_falsifies_negated (isNeg : Bool) :
    evalLitBool (negateFlag isNeg) (unitAssignVal isNeg) = false := by
  cases isNeg <;> rfl

theorem pivotSidesValid_sound (lp rn ln rp : Bool) :
    pivotSidesValid lp rn ln rp = true ↔ (lp = true ∧ rn = true) ∨ (ln = true ∧ rp = true) := by
  cases lp <;> cases rn <;> cases ln <;> cases rp <;> decide

theorem resolutionStepOk_requires_known_and_dir (lk rk d1 d2 : Bool) :
    resolutionStepOk lk rk d1 d2 = true ↔ lk = true ∧ rk = true ∧ (d1 = true ∨ d2 = true) := by
  cases lk <;> cases rk <;> cases d1 <;> cases d2 <;> decide

theorem clauseAccStep_eq_or (a b : Bool) :
    clauseAccStep a b = (a || b) := rfl

theorem cnfAccStep_eq_and (a b : Bool) :
    cnfAccStep a b = (a && b) := rfl

-- ============================================================================
-- 3. `proof.CubicalMath` (De Morgan Interval, Regularity, Controlled Unfolding, HLevel)
-- ============================================================================

theorem dimRev_involutive (d : Int64) :
    dimRev (dimRev d) = d := by
  unfold dimRev
  by_cases h0 : (d == 0) = true
  · have hd : d = 0 := beq_iff_eq.mp h0
    subst hd; decide
  · by_cases h1 : (d == 1) = true
    · have hd : d = 1 := beq_iff_eq.mp h1
      subst hd; decide
    · simp [h0, h1]

theorem dimMeet_zero_left (b : Int64) : dimMeet 0 b = 0 := by
  unfold dimMeet; simp

theorem dimMeet_one_left (b : Int64) : dimMeet 1 b = b := by
  unfold dimMeet
  by_cases hb0 : (b == 0) = true
  · have : b = 0 := beq_iff_eq.mp hb0
    subst this; decide
  · simp [hb0]

theorem dimJoin_one_left (b : Int64) : dimJoin 1 b = 1 := by
  unfold dimJoin; simp

theorem dimJoin_zero_left (b : Int64) : dimJoin 0 b = b := by
  unfold dimJoin
  by_cases hb1 : (b == 1) = true
  · have : b = 1 := beq_iff_eq.mp hb1
    subst this; decide
  · simp [hb1]

theorem dim_de_morgan_endpoints (a b : Int64)
    (ha : a = 0 ∨ a = 1) (hb : b = 0 ∨ b = 1) :
    dimRev (dimMeet a b) = dimJoin (dimRev a) (dimRev b) ∧
    dimRev (dimJoin a b) = dimMeet (dimRev a) (dimRev b) := by
  rcases ha with rfl | rfl <;> rcases hb with rfl | rfl <;> decide

theorem coeReduces_regularity (mentions : Bool) :
    coeReduces true mentions = true := by
  unfold coeReduces; rfl

theorem coeReduces_const_line (sameEnd : Bool) :
    coeReduces sameEnd false = true := by
  cases sameEnd <;> rfl

theorem canUnfoldDef_opaque_by_default (isUnfoldable : Bool) :
    canUnfoldDef false isUnfoldable = false := by
  cases isUnfoldable <;> rfl

theorem canUnfoldDef_respects_flag (inSet : Bool) :
    canUnfoldDef inSet false = false := by
  cases inSet <;> rfl

theorem hlevelPathRank_contr_fixed :
    hlevelPathRank (-2) = -2 := by decide

theorem hlevelPathRank_drops (r : Int64) (hlo : (-2 : Int) ≤ r.toInt) (hhi : r.toInt ≤ 1) :
    (hlevelPathRank r).toInt ≤ r.toInt ∧ (-2 : Int) ≤ (hlevelPathRank r).toInt := by
  unfold hlevelPathRank
  have hm2 : (-2 : Int64).toInt = -2 := by decide
  have h1 : (1 : Int64).toInt = 1 := by decide
  split
  · rename_i hle
    rw [Int64.le_iff_toInt_le, hm2] at hle
    rw [hm2]
    omega
  · rename_i hgt
    rw [Int64.le_iff_toInt_le, hm2] at hgt
    have hsafeR : SafeInt64 r := ⟨by omega, by omega⟩
    have hsafe1 : SafeInt64 1 := ⟨by omega, by omega⟩
    rw [int64_toInt_sub_of_safe hsafeR hsafe1, h1]
    omega

theorem hlevelCumulOk_refl (r : Int64) :
    hlevelCumulOk r r = true := by
  unfold hlevelCumulOk
  simp [Int64.le_iff_toInt_le]

theorem hlevelCumulOk_trans (a b c : Int64)
    (h1 : hlevelCumulOk a b = true) (h2 : hlevelCumulOk b c = true) :
    hlevelCumulOk a c = true := by
  unfold hlevelCumulOk at h1 h2 ⊢
  simp only [decide_eq_true_eq, Int64.le_iff_toInt_le] at h1 h2 ⊢
  exact Int.le_trans h1 h2

-- ============================================================================
-- 4. `proof.KernelRules` (Merkle Cache, Salsa Red-Green, SpecAudit, Overfit)
-- ============================================================================

theorem cacheEntryValid_rejects_axioms (ax : Int64) (tagEq stmtEq depsEq sealEq : Bool)
    (hax : ax.toInt > 0) :
    cacheEntryValid ax true tagEq stmtEq depsEq sealEq = false := by
  unfold cacheEntryValid
  have hgt : decide (ax > 0) = true := by
    simp only [decide_eq_true_eq, gt_iff_lt, Int64.lt_iff_toInt_lt]
    have h0 : (0 : Int64).toInt = 0 := by decide
    omega
  simp [hgt]

theorem cacheEntryValid_rejects_tag_drift (ax : Int64) (req stmtEq depsEq sealEq : Bool) :
    cacheEntryValid ax req false stmtEq depsEq sealEq = false := by
  unfold cacheEntryValid; simp

theorem cacheEntryValid_rejects_stmt_drift (ax : Int64) (req tagEq depsEq sealEq : Bool) :
    cacheEntryValid ax req tagEq false depsEq sealEq = false := by
  unfold cacheEntryValid; simp

theorem cacheEntryValid_rejects_deps_drift (ax : Int64) (req tagEq stmtEq sealEq : Bool) :
    cacheEntryValid ax req tagEq stmtEq false sealEq = false := by
  unfold cacheEntryValid; simp

theorem cacheEntryValid_rejects_seal_forgery (ax : Int64) (req tagEq stmtEq depsEq : Bool) :
    cacheEntryValid ax req tagEq stmtEq depsEq false = false := by
  unfold cacheEntryValid; simp

theorem salsaDepFresh_refl (rev : Int64) :
    salsaDepFresh rev rev = true := by
  unfold salsaDepFresh
  simp [Int64.le_iff_toInt_le]

theorem salsaCellGreen_requires_fresh (hasCell sameDeps : Bool) :
    salsaCellGreen hasCell sameDeps false = false := by
  cases hasCell <;> cases sameDeps <;> rfl

theorem salsaNextChangedAt_early_cutoff (prevChanged curRev : Int64) :
    salsaNextChangedAt true prevChanged curRev = prevChanged := rfl

theorem salsaNextChangedAt_advances_on_diff (prevChanged curRev : Int64) :
    salsaNextChangedAt false prevChanged curRev = curRev := rfl

theorem specAuditPasses_rejects_zero_probes (survived : Int64) :
    specAuditPasses 0 survived = false := by
  unfold specAuditPasses; simp

theorem specAuditPasses_rejects_surviving_mutant (probes survived : Int64) (hs : survived ≠ 0) :
    specAuditPasses probes survived = false := by
  unfold specAuditPasses
  have hneq : (survived == 0) = false := beq_false_of_ne hs
  simp [hneq]

theorem specProbeWeakened_iff (oldOk newOk : Bool) :
    specProbeWeakened oldOk newOk = true ↔ oldOk = false ∧ newOk = true := by
  cases oldOk <;> cases newOk <;> decide

theorem overfitWitnessValid_requires_divergence (fixtures : Int64) (b genRej thmOk : Bool) :
    overfitWitnessValid fixtures b b genRej thmOk = false := by
  unfold overfitWitnessValid
  cases b <;> simp

theorem overfitWitnessValid_requires_fixtures (implW specW genRej thmOk : Bool) :
    overfitWitnessValid 0 implW specW genRej thmOk = false := by
  unfold overfitWitnessValid; simp

theorem overfitWitnessValid_requires_kernel_rejection (fixtures : Int64) (implW specW thmOk : Bool) :
    overfitWitnessValid fixtures implW specW false thmOk = false := by
  unfold overfitWitnessValid; simp

-- ============================================================================
-- 5. `overwatch.ScoreMath` (Actual Executed Int64 Clamping Functions!)
-- ============================================================================

theorem clampAsideWidth_bounds (w : Int64) :
    (270 : Int) ≤ (clampAsideWidth w).toInt ∧ (clampAsideWidth w).toInt ≤ 460 := by
  unfold clampAsideWidth
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  split
  · rw [h270]; omega
  · rename_i h1
    rw [Int64.lt_iff_toInt_lt, h270] at h1
    split
    · rw [h460]; omega
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h460] at h2
      omega

theorem clampAsideWidth_idempotent (w : Int64) :
    clampAsideWidth (clampAsideWidth w) = clampAsideWidth w := by
  have hb := clampAsideWidth_bounds w
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  generalize clampAsideWidth w = c at hb ⊢
  unfold clampAsideWidth
  split
  · rename_i hlt; rw [Int64.lt_iff_toInt_lt, h270] at hlt; omega
  · split
    · rename_i hgt; simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h460] at hgt; omega
    · rfl

theorem clampWindowLines_bounds (span maxLines : Int64) :
    (4 : Int) ≤ (clampWindowLines span maxLines).toInt ∧
      (clampWindowLines span maxLines).toInt ≤ max maxLines.toInt 4 := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have h12 : (12 : Int64).toInt = 12 := by decide
  have hcap : (max maxLines 4).toInt = max maxLines.toInt 4 := by
    rw [int64_toInt_max, h4]
  split
  · rw [int64_toInt_min, hcap, h12]
    omega
  · rename_i h1
    rw [Int64.lt_iff_toInt_lt, h4] at h1
    split
    · rw [hcap]; omega
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at h2
      omega

end KernelProofs.CodeLinked
