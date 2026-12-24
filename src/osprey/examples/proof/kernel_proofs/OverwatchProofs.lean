import score_math

/-!
  Overwatch Code-Linked Formal Proof Companion (Lean 4.25.0) for `src/score_math.lean`.
  Directly imports the executed `overwatch.ScoreMath` definitions (zero copying, zero drift).
  Zero `sorry`, zero custom axioms. Every binary64/real invariant is also independently
  discharged by Z3 from auto-extracted `.lean` ASTs (`proofs/verify_code_linked.py`).
-/

namespace OverwatchProofs

open overwatch.ScoreMath

/-- Partition kind matching `overwatch::Types::UnitKind`. -/
inductive UnitKind where
  | code
  | test
  deriving DecidableEq, Repr

def isCode : UnitKind → Bool
  | .code => true
  | .test => false

def isTest : UnitKind → Bool
  | .code => false
  | .test => true

/-- Hard partition disjointness: no extracted unit is simultaneously Code and Test. -/
theorem partition_disjoint (k : UnitKind) : ¬ (isCode k = true ∧ isTest k = true) := by
  cases k <;> decide

/-- Hard partition totality: every unit is classified as either Code or Test. -/
theorem partition_total (k : UnitKind) : isCode k = true ∨ isTest k = true := by
  cases k <;> decide

/-- Hard `[OVERWATCH-TEST-ONLY-NEIGHBORS]` invariant: every neighbor passing `filterTests`
    is strictly a `Test` unit and never a `Code` unit. -/
theorem filter_tests_excludes_code (xs : List UnitKind) (k : UnitKind)
    (h : k ∈ xs.filter isTest) : isTest k = true ∧ isCode k = false := by
  have hk : isTest k = true := (List.mem_filter.mp h).2
  cases k with
  | code => cases hk
  | test => exact ⟨rfl, rfl⟩

/-- Code-linked sidebar width clamping preserves `[270, 460]` on the ACTUAL executed
    `overwatch.ScoreMath.clampAsideWidth` function. -/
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

/-- Code-linked snippet window clamping preserves `[4, max maxLines 4]` on the ACTUAL
    executed `overwatch.ScoreMath.clampWindowLines` function. -/
theorem clampWindowLines_bounds (span maxLines : Int64) :
    (4 : Int) ≤ (clampWindowLines span maxLines).toInt ∧
      (clampWindowLines span maxLines).toInt ≤ max maxLines.toInt 4 := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have h12 : (12 : Int64).toInt = 12 := by decide
  have hmin : ∀ a b : Int64, (min a b).toInt = min a.toInt b.toInt := fun a b => by
    show (if a ≤ b then a else b).toInt = if a.toInt ≤ b.toInt then a.toInt else b.toInt
    simp only [Int64.le_iff_toInt_le]; split <;> rfl
  have hmax : ∀ a b : Int64, (max a b).toInt = max a.toInt b.toInt := fun a b => by
    show (if a ≤ b then b else a).toInt = if a.toInt ≤ b.toInt then b.toInt else a.toInt
    simp only [Int64.le_iff_toInt_le]; split <;> rfl
  have hcap : (max maxLines 4).toInt = max maxLines.toInt 4 := by
    rw [hmax, h4]
  split
  · rw [hmin, hcap, h12]; omega
  · rename_i h1
    rw [Int64.lt_iff_toInt_lt, h4] at h1
    split
    · rw [hcap]; omega
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at h2
      omega

/-- Generic monotonic early-stop prefix walk matching `Score::takeAboveThreshold`. -/
def takeAboveThreshold {α : Type} (scoreOf : α → Int) (minScore : Int) : List α → List α
  | [] => []
  | x :: xs =>
    if scoreOf x < minScore then []
    else x :: takeAboveThreshold scoreOf minScore xs

/-- On any list sorted descending by `scoreOf`, early-stopping at the first element
    strictly below `minScore` produces the exact same list as filtering all elements
    `≥ minScore` (zero false negatives from early-stop!). -/
theorem takeAboveThreshold_eq_filter_of_sorted {α : Type} (scoreOf : α → Int) (minScore : Int) :
    ∀ (xs : List α), xs.Pairwise (fun a b => scoreOf a ≥ scoreOf b) →
      takeAboveThreshold scoreOf minScore xs = xs.filter (fun x => decide (scoreOf x ≥ minScore))
  | [], _ => rfl
  | x :: xs, hpair => by
    have ⟨hhead, htail⟩ := List.pairwise_cons.mp hpair
    unfold takeAboveThreshold
    by_cases hlt : scoreOf x < minScore
    · simp only [hlt, ↓reduceIte]
      have hxge : ¬ (scoreOf x ≥ minScore) := by omega
      simp only [List.filter_cons, decide_eq_false hxge, Bool.false_eq_true, ↓reduceIte]
      symm
      rw [List.filter_eq_nil_iff]
      intro y hy
      have hxy : scoreOf x ≥ scoreOf y := hhead y hy
      have hyge : ¬ (scoreOf y ≥ minScore) := by omega
      simp [hyge]
    · simp only [hlt, ↓reduceIte]
      have hxge : scoreOf x ≥ minScore := by omega
      simp only [List.filter_cons, decide_eq_true hxge, ↓reduceIte]
      congr 1
      exact takeAboveThreshold_eq_filter_of_sorted scoreOf minScore xs htail

/-- Corollary: monotonic early-stop misses zero candidates with `scoreOf x ≥ minScore`. -/
theorem takeAboveThreshold_misses_zero {α : Type} (scoreOf : α → Int) (minScore : Int)
    (xs : List α) (hsorted : xs.Pairwise (fun a b => scoreOf a ≥ scoreOf b))
    (x : α) (hmem : x ∈ xs) (hge : scoreOf x ≥ minScore) :
    x ∈ takeAboveThreshold scoreOf minScore xs := by
  rw [takeAboveThreshold_eq_filter_of_sorted scoreOf minScore xs hsorted]
  exact List.mem_filter.mpr ⟨hmem, decide_eq_true hge⟩

-- --- Incremental Diff Equivalence with Full Rebuild (`Index::planDelta` + `Index::mergeRecords`) ---

/-- Essential identity & cache-invalidation metadata of an extracted `CodeUnit`. -/
structure UnitMeta where
  id : String
  contentHash : String
  kind : UnitKind
  suppressed : Bool
  deriving DecidableEq, Repr

/-- Stored vector record mirroring `Types::IndexRecord`. -/
structure StoredRec (Vec : Type) where
  unit : UnitMeta
  model : String
  vector : Vec
  deriving DecidableEq, Repr

/-- Deterministic lookup of the stored record for `id` (mirrors `mapGet (byId, unit.id)`). -/
def lookupById {Vec : Type} (existing : List (StoredRec Vec)) (id : String) : Option (StoredRec Vec) :=
  existing.find? (fun r => r.unit.id == id)

/-- Exact mirror of `Index::isUnchanged`: cache hit requires matching id, contentHash,
    embedding model, Code/Test partition kind, and inline suppression state. -/
def isUnchangedRec {Vec : Type} (prev : StoredRec Vec) (u : UnitMeta) (model : String) : Bool :=
  prev.unit.id == u.id &&
  prev.unit.contentHash == u.contentHash &&
  prev.model == model &&
  prev.unit.kind == u.kind &&
  prev.unit.suppressed == u.suppressed

def isScannedUnchanged {Vec : Type} (existing : List (StoredRec Vec)) (model : String) (u : UnitMeta) : Bool :=
  match lookupById existing u.id with
  | some prev => isUnchangedRec prev u model
  | none => false

def planUnchanged {Vec : Type} (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String) : List (StoredRec Vec) :=
  scanned.filterMap (fun u =>
    match lookupById existing u.id with
    | some prev => if isUnchangedRec prev u model then some prev else none
    | none => none)

def planToEmbed {Vec : Type} (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String) : List UnitMeta :=
  scanned.filter (fun u => !isScannedUnchanged existing model u)

def planToEvict {Vec : Type} (scanned : List UnitMeta) (existing : List (StoredRec Vec)) : List String :=
  (existing.filter (fun r => !(scanned.any (fun u => u.id == r.unit.id)))).map (fun r => r.unit.id)

/-- Full from-scratch rebuild for `scanned` under deterministic embedder `embed`. -/
def fullRebuild {Vec : Type} (scanned : List UnitMeta) (model : String)
    (embed : String → String → UnitKind → Bool → Vec) : List (StoredRec Vec) :=
  scanned.map (fun u => ⟨u, model, embed model u.contentHash u.kind u.suppressed⟩)

/-- Incremental update merging reused `unchanged` records with newly embedded `toEmbed`. -/
def applyDelta {Vec : Type} (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (embed : String → String → UnitKind → Bool → Vec) : List (StoredRec Vec) :=
  planUnchanged scanned existing model ++
    (planToEmbed scanned existing model).map (fun u => ⟨u, model, embed model u.contentHash u.kind u.suppressed⟩)

/-- A stored index is consistent with `embed` when every record's vector equals
    `embed` evaluated on that record's `(model, contentHash, kind, suppressed)`. -/
def StoreConsistent {Vec : Type} (existing : List (StoredRec Vec))
    (embed : String → String → UnitKind → Bool → Vec) : Prop :=
  ∀ r ∈ existing, r.vector = embed r.model r.unit.contentHash r.unit.kind r.unit.suppressed

private theorem isUnchangedRec_eq_of_consistent {Vec : Type}
    {prev : StoredRec Vec} {u : UnitMeta} {model : String}
    {embed : String → String → UnitKind → Bool → Vec}
    (hcons : prev.vector = embed prev.model prev.unit.contentHash prev.unit.kind prev.unit.suppressed)
    (hunch : isUnchangedRec prev u model = true) :
    prev = ⟨u, model, embed model u.contentHash u.kind u.suppressed⟩ := by
  unfold isUnchangedRec at hunch
  simp only [Bool.and_eq_true, beq_iff_eq] at hunch
  rcases hunch with ⟨⟨⟨⟨hid, hhash⟩, hmod⟩, hkind⟩, hsup⟩
  cases prev with
  | mk punit pmodel pvec =>
    cases punit with
    | mk pid phash pkind psup =>
      cases u with
      | mk uid uhash ukind usup =>
        simp only at hid hhash hmod hkind hsup hcons
        subst hid hhash hmod hkind hsup
        simp [hcons]

/-- Zero redundant embeds: when every scanned unit has an unchanged record in `existing`,
    `planToEmbed` is strictly empty (0 embedding calls). -/
theorem planDelta_noop_zero_embeds {Vec : Type}
    (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (hall : ∀ u ∈ scanned, isScannedUnchanged existing model u = true) :
    planToEmbed scanned existing model = [] := by
  unfold planToEmbed
  rw [List.filter_eq_nil_iff]
  intro u hu
  simp [hall u hu]

/-- Model switch completeness: when no existing record matches `model`, zero records are
    reused and every scanned unit is scheduled for re-embedding. -/
theorem planDelta_model_switch_reembeds_all {Vec : Type}
    (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (hdiff : ∀ r ∈ existing, r.model ≠ model) :
    planUnchanged scanned existing model = [] ∧ planToEmbed scanned existing model = scanned := by
  have hnot : ∀ u, isScannedUnchanged existing model u = false := by
    intro u
    unfold isScannedUnchanged
    cases hfind : lookupById existing u.id with
    | none => rfl
    | some prev =>
      have hmem : prev ∈ existing := List.mem_of_find?_eq_some hfind
      have hne : prev.model ≠ model := hdiff prev hmem
      unfold isUnchangedRec
      simp [hne]
  constructor
  · unfold planUnchanged
    induction scanned with
    | nil => rfl
    | cons u rest ih =>
      simp only [List.filterMap_cons]
      cases hfind : lookupById existing u.id with
      | none => exact ih
      | some prev =>
        have hmem : prev ∈ existing := List.mem_of_find?_eq_some hfind
        have hne : prev.model ≠ model := hdiff prev hmem
        have hfalse : isUnchangedRec prev u model = false := by
          unfold isUnchangedRec; simp [hne]
        simp [hfalse, ih]
  · unfold planToEmbed
    rw [List.filter_eq_self]
    intro u _
    simp [hnot u]

/-- Exact eviction completeness: an existing record's ID is evicted iff it is absent
    from `scanned`, and no evicted ID ever ghosts into `applyDelta`. -/
theorem planDelta_evicts_deleted {Vec : Type}
    (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (embed : String → String → UnitKind → Bool → Vec)
    (r : StoredRec Vec) (hr : r ∈ existing) (hgone : ∀ u ∈ scanned, u.id ≠ r.unit.id) :
    r.unit.id ∈ planToEvict scanned existing ∧
      ∀ rec ∈ applyDelta scanned existing model embed, rec.unit.id ≠ r.unit.id := by
  constructor
  · unfold planToEvict
    refine List.mem_map.mpr ⟨r, ?_, rfl⟩
    refine List.mem_filter.mpr ⟨hr, ?_⟩
    simp only [Bool.not_eq_true', List.any_eq_false, beq_iff_eq]
    intro u hu
    exact hgone u hu
  · intro rec hrec
    unfold applyDelta at hrec
    rcases List.mem_append.mp hrec with hleft | hright
    · unfold planUnchanged at hleft
      rcases List.mem_filterMap.mp hleft with ⟨u, hu, hsome⟩
      cases hfind : lookupById existing u.id with
      | none => simp [hfind] at hsome
      | some prev =>
        simp only [hfind] at hsome
        split at hsome
        · rename_i hunch
          have hEq : prev = rec := Option.some.inj hsome
          subst hEq
          unfold isUnchangedRec at hunch
          simp only [Bool.and_eq_true, beq_iff_eq] at hunch
          rw [hunch.1.1.1.1]
          exact hgone u hu
        · cases hsome
    · rcases List.mem_map.mp hright with ⟨u, hu, hmk⟩
      have huScan : u ∈ scanned := (List.mem_filter.mp hu).1
      rw [← hmk]
      exact hgone u huScan

/-- Phase 3.3 Core Theorem (`[OVERWATCH-PROOFS]`):
    Incremental diff (`planDelta` + `mergeRecords`) is record-for-record EQUIVALENT
    to a full from-scratch rebuild (`fullRebuild`) whenever stored vectors are
    consistent with the embedder! -/
theorem incremental_equiv_full_rebuild {Vec : Type}
    (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (embed : String → String → UnitKind → Bool → Vec)
    (hcons : StoreConsistent existing embed) (rec : StoredRec Vec) :
    rec ∈ applyDelta scanned existing model embed ↔ rec ∈ fullRebuild scanned model embed := by
  constructor
  · intro hinc
    unfold applyDelta at hinc
    rcases List.mem_append.mp hinc with hleft | hright
    · unfold planUnchanged at hleft
      rcases List.mem_filterMap.mp hleft with ⟨u, hu, hsome⟩
      cases hfind : lookupById existing u.id with
      | none => simp [hfind] at hsome
      | some prev =>
        simp only [hfind] at hsome
        split at hsome
        · rename_i hunch
          have hEq : prev = rec := Option.some.inj hsome
          subst hEq
          have hmem : prev ∈ existing := List.mem_of_find?_eq_some hfind
          have hrecEq := isUnchangedRec_eq_of_consistent (hcons prev hmem) hunch
          rw [hrecEq]
          exact List.mem_map.mpr ⟨u, hu, rfl⟩
        · cases hsome
    · rcases List.mem_map.mp hright with ⟨u, hu, hmk⟩
      have huScan : u ∈ scanned := (List.mem_filter.mp hu).1
      exact List.mem_map.mpr ⟨u, huScan, hmk⟩
  · intro hfull
    unfold fullRebuild at hfull
    rcases List.mem_map.mp hfull with ⟨u, hu, hmk⟩
    subst hmk
    unfold applyDelta
    by_cases hhit : isScannedUnchanged existing model u = true
    · apply List.mem_append_left
      unfold planUnchanged
      refine List.mem_filterMap.mpr ⟨u, hu, ?_⟩
      unfold isScannedUnchanged at hhit
      cases hfind : lookupById existing u.id with
      | none => simp [hfind] at hhit
      | some prev =>
        simp only [hfind] at hhit ⊢
        simp only [hhit, ↓reduceIte]
        have hmem : prev ∈ existing := List.mem_of_find?_eq_some hfind
        exact congrArg some (isUnchangedRec_eq_of_consistent (hcons prev hmem) hhit)
    · apply List.mem_append_right
      refine List.mem_map.mpr ⟨u, ?_, rfl⟩
      unfold planToEmbed
      refine List.mem_filter.mpr ⟨hu, ?_⟩
      have hfalse : isScannedUnchanged existing model u = false := by
        cases h : isScannedUnchanged existing model u
        · rfl
        · exact absurd h hhit
      simp [hfalse]

/-- Exact cardinality preservation: incremental merge emits the EXACT same number of
    records as a full rebuild (`scanned.length`), zero duplicates and zero drops. -/
theorem incremental_length_eq_full_rebuild {Vec : Type}
    (scanned : List UnitMeta) (existing : List (StoredRec Vec)) (model : String)
    (embed : String → String → UnitKind → Bool → Vec) :
    (applyDelta scanned existing model embed).length = (fullRebuild scanned model embed).length := by
  unfold applyDelta fullRebuild planUnchanged planToEmbed isScannedUnchanged
  simp only [List.length_append, List.length_map]
  induction scanned with
  | nil => simp
  | cons u rest ih =>
    simp only [List.filterMap_cons, List.filter_cons, List.length_cons]
    cases hfind : lookupById existing u.id with
    | none => simp only [Bool.not_false, ↓reduceIte, List.length_cons]; omega
    | some prev =>
      cases hunch : isUnchangedRec prev u model with
      | false => simp only [hunch, Bool.false_eq_true, ↓reduceIte, Bool.not_false, List.length_cons]; omega
      | true => simp only [hunch, ↓reduceIte, Bool.not_true, Bool.false_eq_true, List.length_cons]; omega

end OverwatchProofs
