/-!
  Overwatch Formal Proof Companion (Lean 4) for `src/score_math.lean`.
  Zero `sorry`, zero user axioms. Every algebraic theorem over real/integer abstractions
  is also independently machine-discharged by Z3 in `proofs/overwatch_invariants.smt2`.
-/

namespace OverwatchProofs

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

/-- Sidebar width clamping preserves `[270, 460]` for all integers. -/
def clampAside (w : Int) : Int :=
  if w < 270 then 270 else if w > 460 then 460 else w

theorem clampAside_bounds (w : Int) : 270 ≤ clampAside w ∧ clampAside w ≤ 460 := by
  unfold clampAside
  split
  · omega
  · split <;> omega

theorem clampAside_idempotent (w : Int) : clampAside (clampAside w) = clampAside w := by
  have h := clampAside_bounds w
  unfold clampAside
  split
  · omega
  · split <;> omega

/-- Snippet window clamping preserves `[4, max maxLines 4]` for all integers. -/
def clampWindow (span maxLines : Int) : Int :=
  let cap := if maxLines < 4 then 4 else maxLines
  if span < 4 then (if cap < 12 then cap else 12) else if span > cap then cap else span

theorem clampWindow_bounds (span maxLines : Int) :
    4 ≤ clampWindow span maxLines ∧ clampWindow span maxLines ≤ (if maxLines < 4 then 4 else maxLines) := by
  unfold clampWindow
  split <;> split <;> omega

end OverwatchProofs
