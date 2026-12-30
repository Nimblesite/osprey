/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
import process_table
import Int64Facts

/-!
  What every sequence of claims, places and releases keeps true of the process table
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [BUILTIN-PROCESS-RECYCLE]).

  Everything the theorems speak of is shipped: the table's record and `afterClaim`, `afterPlace`,
  `afterRelease`, `handleLive` and `claimed` of `process_table.lean`, the file the runtime's C is
  written from, with every read and write of a slot. Nothing of the table is modelled here: `step`
  only says which shipped step each event is. The theorems hold for EVERY list of events, in any
  order and from any thread that holds the lock, so they assume nothing about when the C claims,
  places or releases: a spawn that fails halfway, a release of a handle that is still being spawned
  and a place with nothing claimed are all among the lists. A wrong rule fails here.
  `make _test_process_table_proofs` checks it.

  What is NOT generated, and why not yet: the lines in `system_process_records.h` that assign what
  the steps answer to the table (`claim_process_id`, `place_process`, `release_handle`), and that
  the table starts as `start`, which C writes as a static initialiser and a function cannot be
  one. The record that a live handle reaches is stored beside the handle by `place_process`; no
  theorem here is about the records themselves.

  Not proved: the generator, the C compiler, and the lock (Clang refuses a table access without
  `process_mutex`: `scripts/proof/lock-check.sh`).
  Trusted: Lean.
-/

namespace runtime.ProcessTableProofs

open runtime.ProcessTable
open Int64Facts

/-- The table of a program that has spawned nothing. -/
def start : Table := { next := 1, pending := 0, holds := fun _ => 0 }

/-- What the runtime does to the table: one round of a claim, a place of whatever is claimed, a
    release of any number at all. -/
inductive Event where
  | claim
  | place
  | release (wanted : Int64)
  deriving DecidableEq

/-- Whether an event is a release. -/
def Event.releases : Event → Bool
  | .release _ => true
  | _ => false

/-- Which shipped step each event is. -/
def step (table : Table) : Event → Table
  | .claim => afterClaim table
  | .place => afterPlace table
  | .release wanted => afterRelease table wanted

def run (table : Table) (events : List Event) : Table :=
  events.foldl step table

-- ============================================================================
-- What each rule answers, as numbers
-- ============================================================================

private theorem top : (9223372036854775807 : Int64).toInt = 2 ^ 63 - 1 := by decide
private theorem size : (1000 : Int64).toInt = 1000 := by decide

private theorem nonzero {n : Int64} (real : 1 ≤ n.toInt) : n ≠ 0 := by
  intro none; rw [none, zero_toInt] at real; omega

-- WEAK: it only repeats the code.
private theorem spent_iff (next : Int64) :
    handlesSpent next = true ↔ next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ next.toInt := by
  simp [handlesSpent, Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, one_toInt, top]

private theorem after {next : Int64} (some : handlesSpent next = false) :
    1 ≤ next.toInt ∧ (handleAfter next).toInt = next.toInt + 1 := by
  have range := fits next
  unfold Fits at range
  have : ¬ (next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ next.toInt) := fun bad => by
    have yes := (spent_iff next).mpr bad
    rw [some] at yes
    exact absurd yes (by decide)
  refine ⟨by omega, ?_⟩
  unfold handleAfter
  rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]

private theorem real_iff (wanted : Int64) : wanted ≥ 1 ↔ 1 ≤ wanted.toInt := by
  rw [ge_iff_le, Int64.le_iff_toInt_le, one_toInt]

-- WEAK: stays true when `processSlot` always answers 0, or when `tableSlots` is 0.
-- WEAK: it only repeats the code.
private theorem slot_of {wanted : Int64} (real : 1 ≤ wanted.toInt) : tableSlotOf wanted = processSlot wanted := by
  simp [tableSlotOf, (real_iff wanted).mpr real]

private theorem slot_number {wanted : Int64} (real : 1 ≤ wanted.toInt) :
    (processSlot wanted).toInt = wanted.toInt % 1000 := by
  have range := fits wanted
  unfold Fits at range
  have whole : (wanted / 1000).toInt = wanted.toInt / 1000 := by
    rw [toInt_div (by rw [size]; decide), size, Int.tdiv_eq_ediv_of_nonneg (by omega)]
  have product : (wanted / 1000 * 1000).toInt = wanted.toInt / 1000 * 1000 := by
    rw [toInt_mul (by unfold Fits; rw [whole, size]; omega), whole, size]
  unfold processSlot tableSlots
  rw [toInt_sub (by unfold Fits; rw [product]; omega), product]
  omega

/-- The cell of the handle `wanted`: its remainder by the 1000 records of the table. -/
def cell (wanted : Int64) : Int64 := Int64.ofInt (wanted.toInt % 1000)

private theorem cell_of {wanted : Int64} (real : 1 ≤ wanted.toInt) : cell wanted = processSlot wanted := by
  apply Int64.toInt_inj.mp
  rw [slot_number real]
  exact Int64.toInt_ofInt_of_le (by omega) (by omega)

-- WEAK: stays true when `processSlot` always answers 0, or when `tableSlotOf` always answers 0, and when 1 other function it speaks of is broken.
-- WEAK: it only repeats the code.
private theorem live_iff (table : Table) (wanted : Int64) :
    handleLive table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (tableSlotOf wanted) = wanted := by
  simp [handleLive, processHandleLive, Int64.le_iff_toInt_le, one_toInt]

-- WEAK: stays true when `processSlot` always answers 0, or when `tableSlotOf` always answers 0, and when 1 other function it speaks of is broken.
-- WEAK: it only repeats the code.
private theorem not_live {table : Table} {wanted : Int64}
    (no : ¬ (1 ≤ wanted.toInt ∧ table.holds (tableSlotOf wanted) = wanted)) : handleLive table wanted = false :=
  Bool.eq_false_iff.mpr fun alive => no ((live_iff _ _).mp alive)

/-- A round of a claim leaves nothing pending, or the next number, whose slot was free. -/
private theorem pending_cases (next occupant : Int64) :
    claimPending next occupant = 0 ∨
      (claimPending next occupant = next ∧ handlesSpent next = false ∧ occupant = 0) := by
  unfold claimPending claimAnswer
  cases spent : handlesSpent next with
  | true => left; simp
  | false =>
    obtain ⟨real, _⟩ := after spent
    by_cases free : occupant = 0
    · right; simp [slotFree, free, (real_iff next).mpr real]
    · left; simp [slotFree, free]

private theorem next_rises (next : Int64) : next.toInt ≤ (claimNext next).toInt := by
  unfold claimNext
  cases spent : handlesSpent next with
  | true => simp
  | false => have := (after spent).2; simp; omega

/-- A place stores the claimed handle into a free slot, and otherwise leaves the slot alone. -/
private theorem place_cases (pending occupant : Int64) :
    (placeOccupant pending occupant = pending ∧ 1 ≤ pending.toInt ∧ occupant = 0) ∨
      placeOccupant pending occupant = occupant := by
  unfold placeOccupant placed
  by_cases real : 1 ≤ pending.toInt
  · by_cases free : occupant = 0
    · left; simp [slotFree, free, (real_iff pending).mpr real, real]
    · right; simp [slotFree, free]
  · right
    have : ¬ (pending ≥ 1) := fun yes => real ((real_iff pending).mp yes)
    simp [this]

/-- A release empties a slot that holds the released handle, and otherwise leaves it alone. -/
private theorem release_cases (occupant wanted : Int64) :
    (releaseOccupant occupant wanted = 0 ∧ 1 ≤ wanted.toInt ∧ occupant = wanted) ∨
      (releaseOccupant occupant wanted = occupant ∧ ¬ (1 ≤ wanted.toInt ∧ occupant = wanted)) := by
  unfold releaseOccupant processHandleLive
  by_cases real : 1 ≤ wanted.toInt
  · by_cases same : occupant = wanted
    · left; simp [same, (real_iff wanted).mpr real, real]
    · right; simp [same]
  · right
    have : ¬ (wanted ≥ 1) := fun yes => real ((real_iff wanted).mp yes)
    simp [this, real]

private theorem release_pending_cases (pending wanted : Int64) :
    (releasePending pending wanted = 0 ∧ pending = wanted) ∨
      (releasePending pending wanted = pending ∧ pending ≠ wanted) := by
  unfold releasePending
  by_cases same : pending = wanted
  · left; simp [same]
  · right; simp [same]

-- WEAK: it only repeats the code.
private theorem stored_same (holds : Int64 → Int64) (slot value : Int64) : stored holds slot value slot = value := by
  simp [stored]

-- WEAK: it only repeats the code.
private theorem stored_other (holds : Int64 → Int64) {slot other : Int64} (value : Int64) (differ : other ≠ slot) :
    stored holds slot value other = holds other := by
  simp [stored, differ]

-- ============================================================================
-- What every reachable table keeps
-- ============================================================================

/-- Numbers start at one, what is claimed was issued, and every handle that reaches a record was
    issued and is not the one still waiting to be placed. -/
private def Sound (table : Table) : Prop :=
  1 ≤ table.next.toInt ∧ table.pending.toInt < table.next.toInt ∧
    ∀ wanted, handleLive table wanted = true → wanted.toInt < table.next.toInt ∧ wanted ≠ table.pending

-- WEAK: stays true when `processSlot` always answers 0, or when `tableSlotOf` always answers 0, and when 1 other function it speaks of is broken.
private theorem sound_start : Sound start := by
  refine ⟨by show 1 ≤ (1 : Int64).toInt; rw [one_toInt]; omega, by show (0 : Int64).toInt < (1 : Int64).toInt; rw [zero_toInt, one_toInt]; omega, ?_⟩
  intro wanted alive
  obtain ⟨real, held⟩ := (live_iff _ _).mp alive
  exact absurd held.symm (nonzero real)

-- WEAK: stays true when `claimSlot` always answers 0, or when `processSlot` always answers 0, and when 2 other functions it speaks of are broken.
private theorem sound_step {table : Table} (sound : Sound table) (event : Event) : Sound (step table event) := by
  obtain ⟨first, waiting, issued⟩ := sound
  cases event with
  | claim =>
    have rises := next_rises table.next
    refine ⟨by show 1 ≤ (claimNext table.next).toInt; omega, ?_, ?_⟩
    · show (claimPending table.next _).toInt < (claimNext table.next).toInt
      rcases pending_cases table.next (table.holds (claimSlot table.next)) with none | ⟨fresh, some, _⟩
      · rw [none, zero_toInt]; omega
      · rw [fresh]; unfold claimNext; rw [some]; have := (after some).2; simp; omega
    · intro wanted alive
      have was : handleLive table wanted = true := alive
      obtain ⟨below, _⟩ := issued wanted was
      obtain ⟨real, _⟩ := (live_iff _ _).mp was
      refine ⟨by show _ < (claimNext table.next).toInt; omega, ?_⟩
      show wanted ≠ claimPending table.next _
      rcases pending_cases table.next (table.holds (claimSlot table.next)) with none | ⟨fresh, _, _⟩
      · rw [none]; exact nonzero real
      · rw [fresh]; intro same; rw [same] at below; omega
  | place =>
    refine ⟨first, by show (placePending).toInt < table.next.toInt; unfold placePending; rw [zero_toInt]; omega, ?_⟩
    intro wanted alive
    obtain ⟨real, held⟩ := (live_iff _ _).mp alive
    have fresh : wanted ≠ placePending := nonzero real
    refine ⟨?_, fresh⟩
    show wanted.toInt < table.next.toInt
    by_cases same : tableSlotOf wanted = tableSlotOf table.pending
    · have held' : placeOccupant table.pending (table.holds (tableSlotOf table.pending)) = wanted := by
        have := held; simp only [step, afterClaim, afterPlace, afterRelease] at this; rw [same, stored_same] at this; exact this
      rcases place_cases table.pending (table.holds (tableSlotOf table.pending)) with ⟨put, _, _⟩ | kept
      · rw [put] at held'; rw [← held']; exact waiting
      · rw [kept, ← same] at held'
        exact (issued wanted ((live_iff _ _).mpr ⟨real, held'⟩)).1
    · have held' : table.holds (tableSlotOf wanted) = wanted := by
        have := held; simp only [step, afterClaim, afterPlace, afterRelease] at this; rw [stored_other _ _ same] at this; exact this
      exact (issued wanted ((live_iff _ _).mpr ⟨real, held'⟩)).1
  | release other =>
    have waiting' : (releasePending table.pending other).toInt < table.next.toInt := by
      rcases release_pending_cases table.pending other with ⟨none, _⟩ | ⟨kept, _⟩
      · rw [none, zero_toInt]; omega
      · rw [kept]; exact waiting
    refine ⟨first, waiting', ?_⟩
    intro wanted alive
    obtain ⟨real, held⟩ := (live_iff _ _).mp alive
    have was : handleLive table wanted = true := by
      apply (live_iff _ _).mpr
      refine ⟨real, ?_⟩
      by_cases same : tableSlotOf wanted = tableSlotOf other
      · have held' : releaseOccupant (table.holds (tableSlotOf other)) other = wanted := by
          have := held; simp only [step, afterClaim, afterPlace, afterRelease] at this; rw [same, stored_same] at this; exact this
        rcases release_cases (table.holds (tableSlotOf other)) other with ⟨gone, _, _⟩ | ⟨kept, _⟩
        · rw [gone] at held'; exact absurd held'.symm (nonzero real)
        · rw [kept, ← same] at held'; exact held'
      · have := held; simp only [step, afterClaim, afterPlace, afterRelease] at this; rw [stored_other _ _ same] at this; exact this
    obtain ⟨below, differs⟩ := issued wanted was
    refine ⟨below, ?_⟩
    show wanted ≠ releasePending table.pending other
    rcases release_pending_cases table.pending other with ⟨none, _⟩ | ⟨kept, _⟩
    · rw [none]; exact nonzero real
    · rw [kept]; exact differs

-- WEAK: stays true when `claimSlot` always answers 0, or when `processSlot` always answers 0, and when 2 other functions it speaks of are broken.
private theorem sound_run {table : Table} (sound : Sound table) (events : List Event) : Sound (run table events) := by
  induction events generalizing table with
  | nil => exact sound
  | cons event rest more => exact more (sound_step sound event)

/-- The handle was issued and is not waiting to be placed. -/
private def Used (table : Table) (wanted : Int64) : Prop :=
  wanted.toInt < table.next.toInt ∧ table.pending ≠ wanted

-- WEAK: stays true when `claimSlot` always answers 0, or when `placeOccupant` always answers 0, and when 10 other functions it speaks of are broken.
/-- One event keeps a used handle used. -/
private theorem used_step {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (event : Event) : Used (step table event) wanted := by
  obtain ⟨below, differs⟩ := used
  cases event with
  | claim =>
    have rises := next_rises table.next
    refine ⟨by show _ < (claimNext table.next).toInt; omega, ?_⟩
    show claimPending table.next _ ≠ wanted
    rcases pending_cases table.next (table.holds (claimSlot table.next)) with none | ⟨fresh, _, _⟩
    · rw [none]; exact (nonzero real).symm
    · rw [fresh]; intro same; rw [same] at below; omega
  | place => exact ⟨below, (nonzero real).symm⟩
  | release other =>
    refine ⟨below, ?_⟩
    show releasePending table.pending other ≠ wanted
    rcases release_pending_cases table.pending other with ⟨none, _⟩ | ⟨kept, _⟩
    · rw [none]; exact (nonzero real).symm
    · rw [kept]; exact differs

-- WEAK: stays true when `claimSlot` always answers 0, or when `placeOccupant` always answers 0, and when 10 other functions it speaks of are broken.
private theorem used_run {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (events : List Event) : Used (run table events) wanted := by
  induction events generalizing table with
  | nil => exact used
  | cons event rest more => exact more (used_step real used event)

-- ============================================================================
-- What the table is for
-- ============================================================================

-- WEAK: stays true when `claimAnswer` always answers 0, or when `claimNext` always answers 0, and when 15 other functions it speaks of are broken.
private theorem release_kills (table : Table) (wanted : Int64) :
    handleLive (step table (.release wanted)) wanted = false := by
  apply not_live
  rintro ⟨real, held⟩
  simp only [step, afterClaim, afterPlace, afterRelease] at held
  rw [stored_same] at held
  rcases release_cases (table.holds (tableSlotOf wanted)) wanted with ⟨none, _, _⟩ | ⟨kept, no⟩
  · rw [none] at held; exact nonzero real held.symm
  · rw [kept] at held; exact no ⟨real, held⟩

-- WEAK: stays true when `processSlot` always answers 0, or when `tableSlotOf` always answers 0, and when 3 other functions it speaks of are broken.
private theorem place_reaches (table : Table) (wanted : Int64) :
    handleLive (afterPlace table) wanted = true ↔ handleLive table wanted = true ∨
      (wanted = table.pending ∧ 1 ≤ wanted.toInt ∧ table.holds (tableSlotOf wanted) = 0) := by
  rw [live_iff, live_iff]
  by_cases real : 1 ≤ wanted.toInt
  · simp only [real, true_and, afterPlace]
    by_cases same : tableSlotOf wanted = tableSlotOf table.pending
    · rw [same, stored_same]
      rcases place_cases table.pending (table.holds (tableSlotOf table.pending)) with ⟨put, _, free⟩ | kept
      · rw [put, free]
        exact ⟨fun it => .inr ⟨it.symm, rfl⟩, fun it => it.elim (fun none => absurd none.symm (nonzero real)) fun it => it.1.symm⟩
      · refine ⟨fun it => .inl (kept ▸ it), fun it => it.elim (fun it => kept.trans it) fun ⟨mine, free⟩ => ?_⟩
        rw [free, ← mine] at kept ⊢
        simp [placeOccupant, placed, slotFree, (real_iff wanted).mpr real]
    · rw [stored_other _ _ same]
      exact ⟨.inl, fun it => it.elim id fun it => absurd (congrArg tableSlotOf it.1) same⟩
  · simp [real]

-- WEAK: stays true when `processSlot` always answers 0, or when `releasePending` always answers 0, and when 3 other functions it speaks of are broken.
private theorem release_ends (table : Table) (other wanted : Int64) :
    handleLive (afterRelease table other) wanted = true ↔ handleLive table wanted = true ∧ wanted ≠ other := by
  by_cases mine : wanted = other
  · subst mine; have := release_kills table wanted; simp only [step] at this; simp [this]
  · rw [live_iff, live_iff]
    simp only [afterRelease, ne_eq, mine, not_false_eq_true, and_true]
    refine and_congr_right fun real => ?_
    by_cases same : tableSlotOf wanted = tableSlotOf other
    · rw [same, stored_same]
      rcases release_cases (table.holds (tableSlotOf other)) other with ⟨gone, _, theirs⟩ | ⟨kept, _⟩
      · rw [gone, theirs]
        exact ⟨fun none => absurd none.symm (nonzero real), fun it => absurd it.symm mine⟩
      · rw [kept]
    · rw [stored_other _ _ same]

-- WEAK: stays true when `releasePending` always answers 0, or when `afterPlace` always answers 0 as its `next`, and when 2 other functions it speaks of are broken.
/-- Which handles reach a record, and how a place and a release change that, whatever the table held. A handle reaches one
    when the cell with its remainder by 1000 holds that very number. A place adds the claimed handle, when its cell is free, and
    no other. A release ends the handle that it names and no other, also when another one's number has the same cell.
    If this is false: `cleanupProcess` leaves the handle working, and a program that thinks the process is gone can still
    signal it or read it; or spawning or cleaning up one process ends another one's handle while that process runs on. -/
theorem release_ends_handle (table : Table) (other wanted : Int64) :
    (handleLive table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (cell wanted) = wanted) ∧
    (handleLive (afterPlace table) wanted = true ↔ 1 ≤ wanted.toInt ∧
      (table.holds (cell wanted) = wanted ∨ (table.holds (cell wanted) = 0 ∧ wanted = table.pending))) ∧
    (handleLive (afterRelease table other) wanted = true ↔ handleLive table wanted = true ∧ wanted ≠ other) := by
  rw [place_reaches, release_ends, live_iff]
  by_cases real : 1 ≤ wanted.toInt
  · rw [cell_of real, slot_of real]; simp only [real, true_and, and_true, and_comm]
  · simp [real]

-- WEAK: stays true when `claimSlot` always answers 0, or when `processSlot` always answers 0, and when 2 other functions it speaks of are broken.
/-- A used handle reaches its record after any events exactly when it did before and none of them released it. -/
private theorem alive_run {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (events : List Event) :
    handleLive (run table events) wanted = true ↔ handleLive table wanted = true ∧ .release wanted ∉ events := by
  induction events generalizing table with
  | nil => simp [run]
  | cons event rest more =>
    have one : handleLive (step table event) wanted = true ↔ handleLive table wanted = true ∧ .release wanted ≠ event := by
      cases event with
      | claim => exact ⟨fun alive => ⟨alive, nofun⟩, fun both => both.1⟩
      | place =>
        refine (place_reaches table wanted).trans ⟨fun it => ⟨it.resolve_right fun mine => used.2 mine.1.symm, nofun⟩, fun both => .inl both.1⟩
      | release other => exact (release_ends table other wanted).trans (and_congr_right fun _ => not_congr (by simp))
    show handleLive (run (step table event) rest) wanted = true ↔ _
    rw [more (used_step real used event), one, List.mem_cons, not_or, and_assoc]

-- WEAK: stays true when `processSlot` always answers 0, or when `releaseOccupant` always answers 0, and when 5 other functions it speaks of are broken.
private theorem claim_cases (table : Table) :
    let answer := claimed table
    (1 ≤ answer.toInt ∧ handleLive table answer = false ∧ handleLive (step (step table .claim) .place) answer = true ∧
        (step table .claim).next.toInt = answer.toInt + 1) ∨
      (answer = 0 ∧ (1 ≤ table.next.toInt ∧ table.next.toInt < 2 ^ 63 - 1) ∧
        table.holds (processSlot table.next) ≠ 0) ∨
      (answer = -2 ∧ (table.next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ table.next.toInt)) := by
  intro answer
  cases spent : handlesSpent table.next with
  | true => right; right; exact ⟨by simp [answer, claimed, claimAnswer, spent], (spent_iff _).mp spent⟩
  | false =>
    obtain ⟨real, moved⟩ := after spent
    have looked : claimSlot table.next = processSlot table.next := by simp [claimSlot, spent]
    by_cases free : table.holds (processSlot table.next) = 0
    · left
      have issued : answer = table.next := by simp [answer, claimed, claimAnswer, spent, looked, slotFree, free]
      have waits : claimPending table.next (table.holds (claimSlot table.next)) = table.next := by
        have : claimAnswer table.next (table.holds (claimSlot table.next)) = table.next := issued
        simp [claimPending, this, (real_iff table.next).mpr real]
      rw [issued]
      refine ⟨real, not_live ?_, (live_iff _ _).mpr ⟨real, ?_⟩, ?_⟩
      · rintro ⟨_, held⟩
        rw [slot_of real, free] at held
        exact nonzero real held.symm
      · simp only [step, afterClaim, afterPlace, afterRelease]
        rw [waits, stored_same, slot_of real]
        rcases place_cases table.next (table.holds (processSlot table.next)) with ⟨put, _, _⟩ | kept
        · exact put
        · have : placeOccupant table.next (table.holds (processSlot table.next)) = table.next := by
            simp [placeOccupant, placed, slotFree, free, (real_iff table.next).mpr real]
          exact this
      · show (claimNext table.next).toInt = _
        simp [claimNext, spent, moved]
    · right; left
      have left : ¬ (table.next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ table.next.toInt) := fun bad => by
        have yes := (spent_iff table.next).mpr bad
        rw [spent] at yes
        exact absurd yes (by decide)
      exact ⟨by simp [answer, claimed, claimAnswer, spent, looked, slotFree, free], by omega, free⟩

-- WEAK: stays true when `afterPlace` always answers 0 as its `next`, or when `placePending` gives a wrong answer for every input.
/-- What a round of a claim answers is the truth about the table. A handle: it reached no record before, and its number is
    spent. `0`: numbers are left, the slot of the next one is taken, and that number is passed over. `-2`: no number is left,
    since the next one is below 1 or is the greatest `int`. The claim itself changes no handle that reaches a record. Placing what was claimed then adds the answered handle to those
    that reach a record, if it answered one, and changes no other.
    If this is false: a spawn hands the program a handle that reaches no record or somebody else's, two spawns get one
    handle, a spawn says the table is full while a slot is free, or it looks at one taken slot for ever. -/
theorem claim_answer_is_true (table : Table) (other : Int64) :
    let after := afterClaim table
    (handleLive after other = handleLive table other ∧
      (handleLive (afterPlace after) other = true ↔ handleLive table other = true ∨ (other = claimed table ∧ 1 ≤ (claimed table).toInt))) ∧
    ((1 ≤ (claimed table).toInt ∧ handleLive table (claimed table) = false ∧ after.next.toInt = (claimed table).toInt + 1) ∨
      (claimed table = 0 ∧ (1 ≤ table.next.toInt ∧ table.next.toInt < 2 ^ 63 - 1) ∧
        table.holds (cell table.next) ≠ 0 ∧ after.next.toInt = table.next.toInt + 1) ∨
      (claimed table = -2 ∧ (table.next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ table.next.toInt) ∧ after.next = table.next)) := by
  intro after'
  let answer := claimed table
  have waits : after'.pending = (if answer ≥ 1 then answer else 0) := rfl
  refine and_assoc.mpr ⟨rfl, ?_⟩
  rw [place_reaches after' other, show handleLive after' other = handleLive table other from rfl, waits]
  rcases claim_cases table with ⟨real, dead, lives, moved⟩ | ⟨none, left, taken⟩ | ⟨none, spent⟩
  · rw [if_pos ((real_iff answer).mpr real)]
    refine ⟨or_congr_right ⟨fun it => ⟨it.1, real⟩, fun ⟨mine, _⟩ => ⟨mine, mine ▸ real, ?_⟩⟩, .inl ⟨real, dead, moved⟩⟩
    have free := (place_reaches after' answer).mp lives
    rcases free with was | ⟨_, _, free⟩
    · rw [show handleLive after' answer = handleLive table answer from rfl, dead] at was; exact absurd was (by decide)
    · rw [mine]; exact free
  · have none : answer = 0 := none
    rw [none]
    refine ⟨or_congr_right ⟨fun it => ?_, fun it => ?_⟩, .inr (.inl ⟨none, left, cell_of left.1 ▸ taken, ?_⟩)⟩
    · have := it.1 ▸ it.2.1; exact absurd this (by decide)
    · exact absurd it.2 (by rw [show claimed table = 0 from none]; decide)
    · show (claimNext table.next).toInt = _
      cases spent : handlesSpent table.next with
      | true => have := (spent_iff _).mp spent; omega
      | false => simp [claimNext, spent, (after spent).2]
  · have none : answer = -2 := none
    rw [none]
    refine ⟨or_congr_right ⟨fun it => ?_, fun it => ?_⟩, .inr (.inr ⟨none, spent, ?_⟩)⟩
    · have := it.1 ▸ it.2.1; exact absurd this (by decide)
    · exact absurd it.2 (by rw [show claimed table = -2 from none]; decide)
    · show claimNext table.next = _
      simp [claimNext, (spent_iff _).mpr spent]

-- WEAK: stays true when `claimAnswer` always answers 0, or when `claimPending` always answers 0, and when 15 other functions it speaks of are broken.
private theorem next_run (table : Table) (events : List Event) : table.next.toInt ≤ (run table events).next.toInt := by
  induction events generalizing table with
  | nil => exact Int.le_refl _
  | cons event rest more =>
    have one : table.next.toInt ≤ (step table event).next.toInt := by
      cases event with
      | claim => exact next_rises table.next
      | place => exact Int.le_refl _
      | release other => exact Int.le_refl _
    exact Int.le_trans one (more (step table event))

/-- What is claimed and not yet placed: its cell is free, and nothing else holds its number. -/
private def Waits (table : Table) (wanted : Int64) : Prop :=
  table.pending = wanted ∧ wanted.toInt < table.next.toInt ∧ table.holds (tableSlotOf wanted) = 0

-- WEAK: stays true when `processSlot` always answers 0, or when `releaseOccupant` always answers 0, and when 5 other functions it speaks of are broken.
private theorem waits_after {table : Table} (real : 1 ≤ (claimed table).toInt) : Waits (step table .claim) (claimed table) := by
  rcases claim_cases table with ⟨_, dead, lives, moved⟩ | ⟨none, _⟩ | ⟨none, _⟩
  · have mine : (step table .claim).pending = claimed table := by
      show claimPending table.next _ = _
      simp only [claimPending, ← show claimed table = claimAnswer table.next (table.holds (claimSlot table.next)) from rfl,
        (real_iff _).mpr real, if_true]
    refine ⟨mine, by omega, ?_⟩
    rcases (place_reaches (step table .claim) (claimed table)).mp lives with was | ⟨_, _, free⟩
    · rw [show handleLive (step table .claim) (claimed table) = handleLive table (claimed table) from rfl, dead] at was
      exact absurd was (by decide)
    · exact free
  · exact absurd real (by rw [none]; decide)
  · exact absurd real (by rw [none]; decide)

-- WEAK: stays true when `claimSlot` always answers 0, or when `processSlot` always answers 0, and when 2 other functions it speaks of are broken.
/-- What is claimed reaches its record exactly when it is placed before the next claim and nothing released it. -/
private theorem waits_run {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (waits : Waits table wanted) (events : List Event) :
    handleLive (run table events) wanted = true ↔
      .release wanted ∉ events ∧ events.find? (fun event => !event.releases) = some .place := by
  have dead {some : Table} (free : some.holds (tableSlotOf wanted) = 0) : handleLive some wanted = false :=
    not_live fun it => nonzero real (it.2.symm.trans free)
  induction events generalizing table with
  | nil => simp [run, dead waits.2.2]
  | cons event rest more =>
    obtain ⟨mine, below, free⟩ := waits
    show handleLive (run (step table event) rest) wanted = true ↔ _
    cases event with
    | claim =>
      have used : Used (step table .claim) wanted := by
        refine ⟨by have := next_rises table.next; show _ < (claimNext table.next).toInt; omega, ?_⟩
        show claimPending table.next _ ≠ wanted
        rcases pending_cases table.next (table.holds (claimSlot table.next)) with none | ⟨fresh, _, _⟩
        · rw [none]; exact (nonzero real).symm
        · rw [fresh]; intro same; rw [same] at below; omega
      rw [alive_run real used, show handleLive (step table .claim) wanted = false from dead free]
      simp [Event.releases]
    | place =>
      have lives : handleLive (step table .place) wanted = true :=
        (place_reaches table wanted).mpr (.inr ⟨mine.symm, real, free⟩)
      rw [alive_run (table := step table .place) real ⟨below, (nonzero real).symm⟩, lives]
      simp [Event.releases]
    | release other =>
      by_cases same : other = wanted
      · subst same
        have gone : (step table (.release other)).pending ≠ other := by
          show releasePending table.pending other ≠ other
          rcases release_pending_cases table.pending other with ⟨none, _⟩ | ⟨kept, differs⟩
          · rw [none]; exact (nonzero real).symm
          · rw [kept]; exact differs
        rw [alive_run (table := step table (.release other)) real ⟨below, gone⟩, release_kills]
        simp
      · have still : (step table (.release other)).holds (tableSlotOf wanted) = 0 := by
          show stored table.holds (tableSlotOf other) _ (tableSlotOf wanted) = 0
          by_cases slot : tableSlotOf wanted = tableSlotOf other
          · rw [slot, stored_same, ← slot, free]
            rcases release_cases 0 other with ⟨gone, _⟩ | ⟨kept, _⟩
            · exact gone
            · exact kept
          · rw [stored_other _ _ slot, free]
        have waiting : (step table (.release other)).pending = wanted := by
          show releasePending table.pending other = wanted
          rcases release_pending_cases table.pending other with ⟨_, is⟩ | ⟨kept, _⟩
          · exact absurd (is.symm.trans mine) same
          · exact kept.trans mine
        refine (more (table := step table (.release other)) ⟨waiting, below, still⟩).trans ?_
        simp [Event.releases, same, Ne.symm same]

/-- [BUILTIN-PROCESS-RECYCLE] What becomes of a handle that a claim hands out, in every list of events from the table of a
    program that has spawned nothing. It reaches its record exactly when it was placed before the next claim and nothing has released
    it since the claim, whatever else is claimed, placed or released, and however often its slot is reused. So a released handle
    never lives again, and neither does one that is released before it is placed. No later claim hands out its number
    again. A claim hands out no handle only when the next number's slot is taken, or no number is left.
    If this is false: `killProcess` or `awaitProcess` on an old handle acts on a stranger's process that happens to sit in the
    same slot, a running process is lost when another one ends, or a spawn that failed halfway and gave its handle back still places it later. -/
theorem dead_handle_stays_dead (first second : List Event) :
    let table := run start first
    let later := run (step table .claim) second
    ((claimed table).toInt < 1 ↔ table.holds (cell table.next) ≠ 0 ∨ 2 ^ 63 - 1 ≤ table.next.toInt) ∧
    (handleLive later (claimed table) = true ↔ 1 ≤ (claimed table).toInt ∧
      .release (claimed table) ∉ second ∧ second.find? (fun event => !event.releases) = some .place) ∧
    ((claimed later).toInt < 1 ∨ claimed later ≠ claimed table) := by
  intro table later
  have low : 1 ≤ table.next.toInt := (sound_run sound_start first).1
  refine ⟨?_, ?_, ?_⟩
  · rw [cell_of low]
    have spent := spent_iff table.next
    cases some : handlesSpent table.next with
    | true =>
      have := spent.mp some
      exact ⟨fun _ => .inr (by omega), fun _ => by
        rw [show claimed table = -2 by simp [claimed, claimAnswer, some]]; decide⟩
    | false =>
      have looked : claimSlot table.next = processSlot table.next := by simp [claimSlot, some]
      have left : ¬ (2 ^ 63 - 1 ≤ table.next.toInt) := fun last => by rw [some] at spent; exact absurd (spent.mpr (.inr last)) (by decide)
      by_cases free : table.holds (processSlot table.next) = 0
      · simp [claimed, claimAnswer, some, looked, slotFree, free]; omega
      · simp [claimed, claimAnswer, some, looked, slotFree, free]
  · by_cases real : 1 ≤ (claimed table).toInt
    · rw [waits_run real (waits_after real)]; simp [real]
    · exact ⟨fun alive => absurd ((live_iff _ _).mp alive).1 real, fun it => absurd it.1 real⟩
  · by_cases real : (claimed later).toInt < 1
    · exact .inl real
    · right; intro same
      have issued : 1 ≤ (claimed table).toInt := by rw [← same]; omega
      have below := (waits_after issued).2.1
      have grown : (step table .claim).next.toInt ≤ later.next.toInt := next_run _ second
      rcases claim_cases later with ⟨_, _, _, more⟩ | ⟨none, _⟩ | ⟨none, _⟩
      · have rises := next_rises later.next
        have moved : (step later .claim).next = claimNext later.next := rfl
        have own := waits_after (table := later) (by omega)
        cases spent : handlesSpent later.next with
        | true => exact real (by rw [show claimed later = -2 by simp [claimed, claimAnswer, spent]]; decide)
        | false =>
          have next := (after spent).2
          rw [moved, claimNext, spent] at more
          simp only [Bool.false_eq_true, if_false] at more
          rw [same] at more; omega
      · exact real (by rw [none]; decide)
      · exact real (by rw [none]; decide)

/-- Every cell a claim, a place or a release loads and stores is a cell of the table, for any number at all. The table has 1000,
    the length of the C array (`_Static_assert` in system_process_records.h). The cell is the remainder of the number by that,
    so 1000 numbers in a row each have a slot of their own, and it is the first one for a number that is no handle.
    If this is false: a spawn, a lookup or a cleanup reads or writes memory outside the table, or two of the latest handles
    fight for one slot and a spawn fails with the table far from full. -/
theorem every_slot_inside_table (number : Int64) :
    tableSlots.toInt = 1000 ∧
      (tableSlotOf number).toInt = (if 1 ≤ number.toInt then number.toInt % 1000 else 0) ∧
      (claimSlot number).toInt =
        (if 1 ≤ number.toInt ∧ number.toInt < 2 ^ 63 - 1 then number.toInt % 1000 else 0) := by
  refine ⟨size, ?_, ?_⟩
  · by_cases real : 1 ≤ number.toInt
    · rw [slot_of real, slot_number real, if_pos real]
    · have : ¬ (number ≥ 1) := fun yes => real ((real_iff number).mp yes)
      simp [tableSlotOf, this, zero_toInt, real]
  · cases spent : handlesSpent number with
    | true =>
      have bad := (spent_iff number).mp spent
      rw [if_neg (by omega)]; simp [claimSlot, spent, zero_toInt]
    | false =>
      obtain ⟨real, _⟩ := after spent
      have left : ¬ (number.toInt < 1 ∨ 2 ^ 63 - 1 ≤ number.toInt) := fun bad => by
        have yes := (spent_iff number).mpr bad
        rw [spent] at yes
        exact absurd yes (by decide)
      rw [if_pos (by omega)]
      simp only [claimSlot, spent]
      exact slot_number real

/-- If false: spawning processes wraps the handle counter past `Int64.maxValue` into a negative number, stops advancing
    while valid handles remain, or advances a spent or non-positive counter.

    One round of a claim advances `next` by exact unbounded `+ 1` when `1 ≤ next < 2^63 - 1`, and leaves it unchanged
    otherwise, so the counter never overflows into negative handle numbers. -/
theorem claim_next_steps_without_wrap (next : Int64) :
    (claimNext next).toInt =
      if 1 ≤ next.toInt ∧ next.toInt < 2 ^ 63 - 1 then next.toInt + 1 else next.toInt := by
  unfold claimNext
  cases spent : handlesSpent next with
  | true =>
    have bad := (spent_iff next).mp spent
    simp only [↓reduceIte]
    rw [if_neg (by omega)]
  | false =>
    have ok := after spent
    have good : ¬ (next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ next.toInt) := fun bad => by
      have yes := (spent_iff next).mpr bad
      rw [spent] at yes
      exact absurd yes (by decide)
    simp only [Bool.false_eq_true, ↓reduceIte]
    rw [if_pos (by omega)]
    exact ok.2

/-- If false: a claim hands out a handle while its slot is occupied, returns a negative or zero handle as pending, or
    reports a valid handle when the counter is spent or non-positive.

    `claimAnswer` returns `-2` when `next` is outside `[1, 2^63 - 2]`, `next` when the slot is free (`occupant = 0`),
    and `0` when the slot is taken; `claimPending` keeps positive issued handles and clears `-2` and `0` to `0`. -/
theorem claim_answer_and_pending (next occupant : Int64) :
    (claimAnswer next occupant).toInt =
      (if 1 ≤ next.toInt ∧ next.toInt < 2 ^ 63 - 1 then
        if occupant.toInt = 0 then next.toInt else 0
      else -2) ∧
    (claimPending next occupant).toInt = max 0 (claimAnswer next occupant).toInt := by
  have ans : (claimAnswer next occupant).toInt =
      if 1 ≤ next.toInt ∧ next.toInt < 2 ^ 63 - 1 then
        if occupant.toInt = 0 then next.toInt else 0
      else -2 := by
    unfold claimAnswer
    cases spent : handlesSpent next with
    | true =>
      have bad := (spent_iff next).mp spent
      simp only [↓reduceIte]
      rw [if_neg (by omega)]; decide
    | false =>
      have good : ¬ (next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ next.toInt) := fun bad => by
        have yes := (spent_iff next).mpr bad
        rw [spent] at yes
        exact absurd yes (by decide)
      simp only [Bool.false_eq_true, ↓reduceIte]
      rw [if_pos (show 1 ≤ next.toInt ∧ next.toInt < 2 ^ 63 - 1 by omega)]
      by_cases free : occupant.toInt = 0
      · have h0 : occupant = 0 := Int64.toInt_inj.mp (by rw [free, zero_toInt])
        simp [slotFree, h0, free]
      · have h0 : occupant ≠ 0 := fun h => free (by rw [h, zero_toInt])
        simp [slotFree, h0, free, zero_toInt]
  refine ⟨ans, ?_⟩
  unfold claimPending
  dsimp only
  split <;> rename_i pos
  · have hpos := (real_iff _).mp pos
    omega
  · have hneg : ¬ (1 ≤ (claimAnswer next occupant).toInt) := fun h => pos ((real_iff _).mpr h)
    rw [zero_toInt]
    omega

/-- If false: a handle lookup reads the wrong slot in the 1000-entry table, treats zero or negative numbers as live,
    or accepts a recycled slot whose occupant has a different handle number.

    `handleLive` is true iff `wanted ≥ 1` and the cell at `wanted % 1000` holds `wanted` itself. -/
theorem handle_live_at_cell (table : Table) (wanted : Int64) :
    (handleLive table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (cell wanted) = wanted) ∧
    handleLive { table with holds := fun s => if s == cell wanted then wanted else 0 } wanted = decide (1 ≤ wanted.toInt) := by
  have main : ∀ t : Table, handleLive t wanted = true ↔ 1 ≤ wanted.toInt ∧ t.holds (cell wanted) = wanted := fun t => by
    rw [live_iff]
    by_cases real : 1 ≤ wanted.toInt
    · rw [slot_of real, cell_of real]
    · simp [real]
  refine ⟨main table, ?_⟩
  apply Bool.eq_iff_iff.mpr
  rw [main, decide_eq_true_eq]
  simp only [beq_self_eq_true, ↓reduceIte, and_true]

/-- The claim above leaves no other lookup function. -/
private theorem handle_live_at_cell_only (live : Table → Int64 → Bool)
    (claim : ∀ (table : Table) (wanted : Int64),
      (live table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (cell wanted) = wanted) ∧
      live { table with holds := fun s => if s == cell wanted then wanted else 0 } wanted = decide (1 ≤ wanted.toInt)) :
    live = handleLive := by
  funext table wanted
  exact Bool.eq_iff_iff.mpr ((claim table wanted).1.trans (handle_live_at_cell table wanted).1.symm)

end runtime.ProcessTableProofs
