/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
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

private theorem slot_of {wanted : Int64} (real : 1 ≤ wanted.toInt) : tableSlotOf wanted = processSlot wanted := by
  simp [tableSlotOf, (real_iff wanted).mpr real]

private theorem live_iff (table : Table) (wanted : Int64) :
    handleLive table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (tableSlotOf wanted) = wanted := by
  simp [handleLive, processHandleLive, Int64.le_iff_toInt_le, one_toInt]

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

private theorem stored_same (holds : Int64 → Int64) (slot value : Int64) : stored holds slot value slot = value := by
  simp [stored]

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

private theorem sound_start : Sound start := by
  refine ⟨by show 1 ≤ (1 : Int64).toInt; rw [one_toInt]; omega, by show (0 : Int64).toInt < (1 : Int64).toInt; rw [zero_toInt, one_toInt]; omega, ?_⟩
  intro wanted alive
  obtain ⟨real, held⟩ := (live_iff _ _).mp alive
  exact absurd held.symm (nonzero real)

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

private theorem sound_run {table : Table} (sound : Sound table) (events : List Event) : Sound (run table events) := by
  induction events generalizing table with
  | nil => exact sound
  | cons event rest more => exact more (sound_step sound event)

/-- The handle was issued and is not waiting to be placed. -/
private def Used (table : Table) (wanted : Int64) : Prop :=
  wanted.toInt < table.next.toInt ∧ table.pending ≠ wanted

/-- One event keeps a used handle used, and keeps it dead if it is dead. -/
private theorem used_step {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (event : Event) :
    Used (step table event) wanted ∧ (handleLive table wanted = false → handleLive (step table event) wanted = false) := by
  obtain ⟨below, differs⟩ := used
  cases event with
  | claim =>
    have rises := next_rises table.next
    refine ⟨⟨by show _ < (claimNext table.next).toInt; omega, ?_⟩, fun dead => dead⟩
    show claimPending table.next _ ≠ wanted
    rcases pending_cases table.next (table.holds (claimSlot table.next)) with none | ⟨fresh, _, _⟩
    · rw [none]; exact (nonzero real).symm
    · rw [fresh]; intro same; rw [same] at below; omega
  | place =>
    refine ⟨⟨below, (nonzero real).symm⟩, fun dead => not_live ?_⟩
    rintro ⟨_, held⟩
    have gone : table.holds (tableSlotOf wanted) ≠ wanted := fun was =>
      Bool.eq_false_iff.mp dead ((live_iff _ _).mpr ⟨real, was⟩)
    by_cases same : tableSlotOf wanted = tableSlotOf table.pending
    · simp only [step, afterClaim, afterPlace, afterRelease] at held; rw [same, stored_same] at held
      rcases place_cases table.pending (table.holds (tableSlotOf table.pending)) with ⟨put, _, _⟩ | kept
      · rw [put] at held; exact differs held
      · rw [kept, ← same] at held; exact gone held
    · simp only [step, afterClaim, afterPlace, afterRelease] at held; rw [stored_other _ _ same] at held; exact gone held
  | release other =>
    refine ⟨⟨below, ?_⟩, fun dead => not_live ?_⟩
    · show releasePending table.pending other ≠ wanted
      rcases release_pending_cases table.pending other with ⟨none, _⟩ | ⟨kept, _⟩
      · rw [none]; exact (nonzero real).symm
      · rw [kept]; exact differs
    · rintro ⟨_, held⟩
      have gone : table.holds (tableSlotOf wanted) ≠ wanted := fun was =>
        Bool.eq_false_iff.mp dead ((live_iff _ _).mpr ⟨real, was⟩)
      by_cases same : tableSlotOf wanted = tableSlotOf other
      · simp only [step, afterClaim, afterPlace, afterRelease] at held; rw [same, stored_same] at held
        rcases release_cases (table.holds (tableSlotOf other)) other with ⟨none, _, _⟩ | ⟨kept, _⟩
        · rw [none] at held; exact nonzero real held.symm
        · rw [kept, ← same] at held; exact gone held
      · simp only [step, afterClaim, afterPlace, afterRelease] at held; rw [stored_other _ _ same] at held; exact gone held

private theorem used_run {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (events : List Event) : Used (run table events) wanted := by
  induction events generalizing table with
  | nil => exact used
  | cons event rest more => exact more (used_step real used event).1

private theorem dead_run {table : Table} {wanted : Int64} (real : 1 ≤ wanted.toInt) (used : Used table wanted)
    (dead : handleLive table wanted = false) (events : List Event) : handleLive (run table events) wanted = false := by
  induction events generalizing table with
  | nil => exact dead
  | cons event rest more =>
    obtain ⟨still, gone⟩ := used_step real used event
    exact more still (gone dead)

-- ============================================================================
-- What the table is for
-- ============================================================================

/-- A release ends its handle, whatever the table held.
    If this is false: `cleanupProcess` leaves the handle working, and a program that thinks the process is gone can
    still signal it or read it. -/
theorem release_ends_handle (table : Table) (wanted : Int64) :
    handleLive (step table (.release wanted)) wanted = false := by
  apply not_live
  rintro ⟨real, held⟩
  simp only [step, afterClaim, afterPlace, afterRelease] at held
  rw [stored_same] at held
  rcases release_cases (table.holds (tableSlotOf wanted)) wanted with ⟨none, _, _⟩ | ⟨kept, no⟩
  · rw [none] at held; exact nonzero real held.symm
  · rw [kept] at held; exact no ⟨real, held⟩

/-- [BUILTIN-PROCESS-RECYCLE] A handle that reached a record and then stopped reaching one never reaches one again:
    not after any claims, places and releases, in any order, however often its slot is reused. It holds for every
    list of events from the table of a program that has spawned nothing.
    If this is false: `killProcess` or `awaitProcess` on an old handle acts on a stranger's process that happens to
    sit in the same slot. -/
theorem dead_handle_stays_dead (first second third : List Event) (wanted : Int64) :
    ¬ (handleLive (run start first) wanted = true ∧ handleLive (run (run start first) second) wanted = false ∧
        handleLive (run (run (run start first) second) third) wanted = true) := by
  rintro ⟨alive, dead, again⟩
  obtain ⟨real, _⟩ := (live_iff _ _).mp alive
  obtain ⟨below, differs⟩ := (sound_run sound_start first).2.2 wanted alive
  have used : Used (run start first) wanted := ⟨below, fun same => differs same.symm⟩
  have gone := dead_run real (used_run real used second) dead third
  rw [gone] at again
  exact absurd again (by decide)

/-- A number that was issued and is then released never reaches a record again, whether it had been placed, was
    still waiting to be placed, or had been released before.
    If this is false: a spawn that failed halfway and gave its handle back still places it later, and a handle the
    program was told is dead comes alive. -/
theorem released_handle_never_returns (before after : List Event) (wanted : Int64) :
    (run start before).next.toInt ≤ wanted.toInt ∨
      handleLive (run (step (run start before) (.release wanted)) after) wanted = false := by
  by_cases issued : (run start before).next.toInt ≤ wanted.toInt
  · exact Or.inl issued
  right
  by_cases real : 1 ≤ wanted.toInt
  · have dead := release_ends_handle (run start before) wanted
    have used : Used (step (run start before) (.release wanted)) wanted := by
      refine ⟨by show wanted.toInt < (run start before).next.toInt; omega, ?_⟩
      show releasePending (run start before).pending wanted ≠ wanted
      rcases release_pending_cases (run start before).pending wanted with ⟨none, _⟩ | ⟨kept, differs⟩
      · rw [none]; exact (nonzero real).symm
      · rw [kept]; exact differs
    exact dead_run real used dead after
  · exact not_live fun ⟨yes, _⟩ => real yes

/-- Nothing but a release of that very handle ends a handle that reaches its record: not a claim, not a place, not
    a release of another handle in the same slot.
    If this is false: spawning or cleaning up one process drops another running process's record, and its handle
    stops working while the process runs on. -/
theorem only_its_release_ends_a_handle (table : Table) (event : Event) (wanted : Int64) :
    handleLive table wanted = false ∨ event = .release wanted ∨ handleLive (step table event) wanted = true := by
  cases alive : handleLive table wanted with
  | false => exact Or.inl rfl
  | true =>
    right
    obtain ⟨real, held⟩ := (live_iff _ _).mp alive
    cases event with
    | claim => exact Or.inr alive
    | place =>
      right
      apply (live_iff _ _).mpr
      refine ⟨real, ?_⟩
      by_cases same : tableSlotOf wanted = tableSlotOf table.pending
      · simp only [step, afterClaim, afterPlace, afterRelease]; rw [same, stored_same]
        rcases place_cases table.pending (table.holds (tableSlotOf table.pending)) with ⟨_, _, free⟩ | kept
        · rw [← same, held] at free; exact absurd free (nonzero real)
        · rw [kept, ← same]; exact held
      · simp only [step, afterClaim, afterPlace, afterRelease]; rw [stored_other _ _ same]; exact held
    | release other =>
      by_cases mine : other = wanted
      · left; rw [mine]
      · right
        apply (live_iff _ _).mpr
        refine ⟨real, ?_⟩
        by_cases same : tableSlotOf wanted = tableSlotOf other
        · simp only [step, afterClaim, afterPlace, afterRelease]; rw [same, stored_same]
          rcases release_cases (table.holds (tableSlotOf other)) other with ⟨_, _, theirs⟩ | ⟨kept, _⟩
          · rw [← same, held] at theirs; exact absurd theirs.symm mine
          · rw [kept, ← same]; exact held
        · simp only [step, afterClaim, afterPlace, afterRelease]; rw [stored_other _ _ same]; exact held

/-- What a round of a claim answers is the truth about the table: a handle that reached no record before and
    reaches one once it is placed, `0` only when numbers are left and the slot of the next one is taken, and `-2`
    only when no number is left: the next one is below 1 or is the greatest `int`.
    If this is false: a spawn hands the program a handle that reaches no record or somebody else's, or says the
    table is full while a slot is free. -/
theorem claim_answer_is_true (table : Table) :
    let answer := claimed table
    (1 ≤ answer.toInt ∧ handleLive table answer = false ∧ handleLive (step (step table .claim) .place) answer = true) ∨
      (answer = 0 ∧ (1 ≤ table.next.toInt ∧ table.next.toInt < 2 ^ 63 - 1) ∧
        table.holds (processSlot table.next) ≠ 0) ∨
      (answer = -2 ∧ (table.next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ table.next.toInt)) := by
  intro answer
  cases spent : handlesSpent table.next with
  | true => right; right; exact ⟨by simp [answer, claimed, claimAnswer, spent], (spent_iff _).mp spent⟩
  | false =>
    obtain ⟨real, _⟩ := after spent
    have looked : claimSlot table.next = processSlot table.next := by simp [claimSlot, spent]
    by_cases free : table.holds (processSlot table.next) = 0
    · left
      have issued : answer = table.next := by simp [answer, claimed, claimAnswer, spent, looked, slotFree, free]
      have waits : claimPending table.next (table.holds (claimSlot table.next)) = table.next := by
        have : claimAnswer table.next (table.holds (claimSlot table.next)) = table.next := issued
        simp [claimPending, this, (real_iff table.next).mpr real]
      rw [issued]
      refine ⟨real, not_live ?_, (live_iff _ _).mpr ⟨real, ?_⟩⟩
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
    · right; left
      have left : ¬ (table.next.toInt < 1 ∨ 2 ^ 63 - 1 ≤ table.next.toInt) := fun bad => by
        have yes := (spent_iff table.next).mpr bad
        rw [spent] at yes
        exact absurd yes (by decide)
      exact ⟨by simp [answer, claimed, claimAnswer, spent, looked, slotFree, free], by omega, free⟩

/-- Handle numbers never go down, whatever happens to the table, and none wraps around. With
    `issued_number_is_spent` no handle is issued twice.
    If this is false: a new process gets the number of an old one, and the old handle a program still holds reaches
    the new process. -/
theorem numbers_never_go_back (table : Table) (events : List Event) :
    table.next.toInt ≤ (run table events).next.toInt := by
  induction events generalizing table with
  | nil => exact Int.le_refl _
  | cons event rest more =>
    have one : table.next.toInt ≤ (step table event).next.toInt := by
      cases event with
      | claim => exact next_rises table.next
      | place => exact Int.le_refl _
      | release other => exact Int.le_refl _
    exact Int.le_trans one (more (step table event))

/-- A claim that issues a handle spends its number: the next number is the one after it, so no later claim
    issues that handle again.
    If this is false: two spawns get one handle, and killing or awaiting one of the two processes acts on the other. -/
theorem issued_number_is_spent (table : Table) :
    (claimed table).toInt < 1 ∨ (afterClaim table).next.toInt = (claimed table).toInt + 1 := by
  cases spent : handlesSpent table.next with
  | true => left; simp [claimed, claimAnswer, spent]
  | false =>
    obtain ⟨_, moved⟩ := after spent
    by_cases free : slotFree (table.holds (claimSlot table.next)) = true
    · right
      have issued : claimed table = table.next := by simp [claimed, claimAnswer, spent, free]
      rw [issued]
      show (claimNext table.next).toInt = _
      simp [claimNext, spent, moved]
    · left; simp [claimed, claimAnswer, spent, free, zero_toInt]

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

/-- Every cell a claim, a place or a release loads and stores is a cell of the table, for any number at all.
    If this is false: a spawn, a lookup or a cleanup reads or writes memory outside the table. -/
theorem every_slot_inside_table (number : Int64) :
    (0 ≤ (tableSlotOf number).toInt ∧ (tableSlotOf number).toInt < tableSlots.toInt) ∧
      (0 ≤ (claimSlot number).toInt ∧ (claimSlot number).toInt < tableSlots.toInt) := by
  have table : tableSlots.toInt = 1000 := size
  rw [table]
  constructor
  · by_cases real : 1 ≤ number.toInt
    · rw [slot_of real, slot_number real]; omega
    · have : ¬ (number ≥ 1) := fun yes => real ((real_iff number).mp yes)
      simp [tableSlotOf, this, zero_toInt]
  · cases spent : handlesSpent number with
    | true => simp [claimSlot, spent, zero_toInt]
    | false =>
      obtain ⟨real, _⟩ := after spent
      simp only [claimSlot, spent]
      rw [show (if false = true then (0 : Int64) else processSlot number) = processSlot number from rfl, slot_number real]
      omega

/-- Two handles share a slot only when they are the same or at least a whole table apart, so the table holds as
    many processes at once as it has slots.
    If this is false: two of the latest handles fight for one slot, and a spawn fails with the table far from full. -/
theorem near_handles_have_their_own_slots (one other : Int64) :
    processSlot one ≠ processSlot other ∨ one = other ∨ one.toInt < 1 ∨ other.toInt < 1 ∨
      tableSlots.toInt ≤ one.toInt - other.toInt ∨ tableSlots.toInt ≤ other.toInt - one.toInt := by
  have table : tableSlots.toInt = 1000 := size
  rw [table]
  by_cases first : 1 ≤ one.toInt
  · by_cases second : 1 ≤ other.toInt
    · by_cases same : processSlot one = processSlot other
      · right
        have numbers : (processSlot one).toInt = (processSlot other).toInt := by rw [same]
        rw [slot_number first, slot_number second] at numbers
        by_cases equal : one.toInt = other.toInt
        · left; exact eq_toInt.mpr equal
        · right; right; right; omega
      · exact Or.inl same
    · right; right; right; left; omega
  · right; right; left; omega

end runtime.ProcessTableProofs
