import process_table
import Int64Facts

/-!
  What every sequence of spawns, failed spawns and releases keeps true of the process
  table ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [BUILTIN-PROCESS-RECYCLE]).

  The steps are the shipped rules: `processSlot`, `handlesSpent`, `handleAfter`, `slotFree`
  and `processHandleLive` from `process_table.lean`, the file the runtime's C is written
  from. A wrong step there fails here. `make _test_process_table_proofs` checks it.

  What is NOT the shipped code: `claim`, `place`, `release` and `step` below. They say, in
  Lean, in which order `system_process_records.h` loads the table, calls a step and
  stores the answer. Nothing checks that the C does it in that order: that is read by
  eye, against `claim_process_id`, `process_at`, `release_slot` and the two lines that
  store a record.

  Not proved: the generator, the C compiler, the locking (every step runs under
  `process_mutex`), and the paragraph above.
  Trusted: Lean.
-/

namespace runtime.ProcessTableProofs

open runtime.ProcessTable
open Int64Facts

/-- The table: the next handle number, and the handle each slot holds (0 for none). -/
structure Table where
  next : Int64
  holds : Int64 → Int64

/-- `process_at`: the handle reaches a record when its slot holds that very handle. -/
def live (table : Table) (wanted : Int64) : Bool :=
  processHandleLive (table.holds (processSlot wanted)) wanted

/-- `claim_process_id`: spend numbers until one's slot is free; -2 when none is found in
    `tries` numbers or none is left. A number that is passed over is spent. -/
def claim : Nat → Table → Table × Int64
  | 0, table => (table, -2)
  | tries + 1, table =>
    if handlesSpent table.next then (table, -2)
    else
      let spent : Table := { table with next := handleAfter table.next }
      if slotFree (table.holds (processSlot table.next)) then (spent, table.next)
      else claim tries spent

/-- A spawned record is stored in its handle's slot. -/
def place (table : Table) (issued : Int64) : Table :=
  { table with holds := fun slot => if slot = processSlot issued then issued else table.holds slot }

/-- `release_slot`: a live handle's slot is emptied; anything else changes nothing. -/
def release (table : Table) (wanted : Int64) : Table :=
  if live table wanted then
    { table with holds := fun slot => if slot = processSlot wanted then 0 else table.holds slot }
  else table

/-- What a program can do to the table. A failed spawn spends its number and stores nothing. -/
inductive Event where
  | spawn (tries : Nat)
  | spawnFails (tries : Nat)
  | release (wanted : Int64)

def step (table : Table) : Event → Table
  | .spawn tries =>
    let claimed := claim tries table
    if claimed.2 < 1 then claimed.1 else place claimed.1 claimed.2
  | .spawnFails tries => (claim tries table).1
  | .release wanted => release table wanted

def run (table : Table) (events : List Event) : Table :=
  events.foldl step table

private theorem live_iff (table : Table) (wanted : Int64) :
    live table wanted = true ↔ 1 ≤ wanted.toInt ∧ table.holds (processSlot wanted) = wanted := by
  simp [live, processHandleLive, Int64.le_iff_toInt_le, one_toInt]

private theorem top : (9223372036854775807 : Int64).toInt = 2 ^ 63 - 1 := by decide

private theorem unspent {next : Int64} (some : handlesSpent next = false) :
    1 ≤ next.toInt ∧ (handleAfter next).toInt = next.toInt + 1 := by
  have range := fits next
  unfold Fits at range
  simp only [handlesSpent, Bool.or_eq_false_iff, decide_eq_false_iff_not, ge_iff_le,
    Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, one_toInt, top] at some
  refine ⟨by omega, ?_⟩
  unfold handleAfter
  rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]

private theorem claim_spent (tries : Nat) (table : Table) (none : handlesSpent table.next = true) :
    claim (tries + 1) table = (table, -2) := by
  simp [claim, none]

private theorem claim_free (tries : Nat) (table : Table) (some : handlesSpent table.next = false)
    (free : slotFree (table.holds (processSlot table.next)) = true) :
    claim (tries + 1) table = ({ table with next := handleAfter table.next }, table.next) := by
  simp [claim, some, free]

private theorem claim_taken (tries : Nat) (table : Table) (some : handlesSpent table.next = false)
    (taken : slotFree (table.holds (processSlot table.next)) = false) :
    claim (tries + 1) table = claim tries { table with next := handleAfter table.next } := by
  simp [claim, some, taken]

private theorem step_spawn (table : Table) (tries : Nat) :
    step table (.spawn tries) =
      if (claim tries table).2 < 1 then (claim tries table).1
      else place (claim tries table).1 (claim tries table).2 := rfl

private theorem release_live (table : Table) (wanted : Int64) (alive : live table wanted = true) :
    release table wanted =
      { table with holds := fun slot => if slot = processSlot wanted then 0 else table.holds slot } := by
  simp [release, alive]

private theorem release_dead (table : Table) (wanted : Int64) (gone : live table wanted = false) :
    release table wanted = table := by
  simp [release, gone]

/-- What a claim answers: no handle, or a number not issued before whose slot is free. -/
def Issues (table : Table) (answer : Table × Int64) : Prop :=
  answer.1.holds = table.holds ∧ table.next.toInt ≤ answer.1.next.toInt ∧
    (answer.2 = -2 ∨
      (table.next.toInt ≤ answer.2.toInt ∧ answer.2.toInt < answer.1.next.toInt ∧
        1 ≤ answer.2.toInt ∧ table.holds (processSlot answer.2) = 0))

/-- A claim never changes what the slots hold, never lowers the next number, and what it
    issues is a number that was not issued before and whose slot is free. -/
private theorem claim_issues (tries : Nat) (table : Table) : Issues table (claim tries table) := by
  induction tries generalizing table with
  | zero => exact ⟨rfl, Int.le_refl _, Or.inl rfl⟩
  | succ tries more =>
    cases spent : handlesSpent table.next with
    | true =>
      rw [claim_spent tries table spent]
      exact ⟨rfl, Int.le_refl _, Or.inl rfl⟩
    | false =>
      obtain ⟨first, after⟩ := unspent spent
      cases free : slotFree (table.holds (processSlot table.next)) with
      | true =>
        rw [claim_free tries table spent free]
        have empty : table.holds (processSlot table.next) = 0 := by simpa [slotFree] using free
        have below : table.next.toInt < (handleAfter table.next).toInt := by omega
        exact ⟨rfl, Int.le_of_lt below, Or.inr ⟨Int.le_refl _, below, first, empty⟩⟩
      | false =>
        rw [claim_taken tries table spent free]
        obtain ⟨same, grows, issued⟩ := more { table with next := handleAfter table.next }
        have grows' : (handleAfter table.next).toInt ≤ _ := grows
        refine ⟨same, by omega, ?_⟩
        rcases issued with none | ⟨low, high, real, empty⟩
        · exact Or.inl none
        · have low' : (handleAfter table.next).toInt ≤ _ := low
          exact Or.inr ⟨by omega, high, real, empty⟩

private theorem not_live {table : Table} {wanted : Int64}
    (no : ¬ (1 ≤ wanted.toInt ∧ table.holds (processSlot wanted) = wanted)) :
    live table wanted = false :=
  Bool.eq_false_iff.mpr fun alive => no ((live_iff _ _).mp alive)

private theorem holds_of_dead {table : Table} {wanted : Int64} (dead : live table wanted = false)
    (real : 1 ≤ wanted.toInt) : table.holds (processSlot wanted) ≠ wanted :=
  fun held => Bool.eq_false_iff.mp dead ((live_iff _ _).mpr ⟨real, held⟩)

/-- One event keeps an issued, dead handle issued and dead. -/
private theorem step_keeps_dead (table : Table) (event : Event) (wanted : Int64)
    (issued : wanted.toInt < table.next.toInt) (dead : live table wanted = false) :
    wanted.toInt < (step table event).next.toInt ∧ live (step table event) wanted = false := by
  cases event with
  | spawnFails tries =>
    obtain ⟨same, grows, _⟩ := claim_issues tries table
    show _ < (claim tries table).1.next.toInt ∧ live (claim tries table).1 wanted = false
    exact ⟨by omega, by simpa [live, same] using dead⟩
  | release other =>
    show _ < (release table other).next.toInt ∧ live (release table other) wanted = false
    cases alive : live table other with
    | false => rw [release_dead table other alive]; exact ⟨issued, dead⟩
    | true =>
      rw [release_live table other alive]
      refine ⟨issued, not_live ?_⟩
      rintro ⟨real, held⟩
      simp only at held
      split at held
      · have zero : wanted.toInt = 0 := by rw [← held]; exact zero_toInt
        omega
      · exact holds_of_dead dead real held
  | spawn tries =>
    obtain ⟨same, grows, answer⟩ := claim_issues tries table
    have still : live (claim tries table).1 wanted = false := by simpa [live, same] using dead
    rw [step_spawn]
    split
    · exact ⟨by omega, still⟩
    · rename_i real
      rcases answer with none | ⟨low, _, _, _⟩
      · rw [none] at real; exact absurd (by decide) real
      · refine ⟨by show _ < (claim tries table).1.next.toInt; omega, not_live ?_⟩
        rintro ⟨positive, held⟩
        simp only [place] at held
        split at held
        · have equal : wanted.toInt = (claim tries table).2.toInt := by rw [held]
          omega
        · exact holds_of_dead still positive held

/-- [BUILTIN-PROCESS-RECYCLE] A handle that was issued and no longer reaches a record never
    reaches one again: not after any number of spawns, failed spawns and releases, in any
    If this were false: `killProcess` or `awaitProcess` on an old handle would act on a
    stranger's process that happens to sit in the same slot.
    order, however often its slot is reused. -/
theorem dead_handle_stays_dead (events : List Event) (table : Table) (wanted : Int64)
    (issued : wanted.toInt < table.next.toInt) (dead : live table wanted = false) :
    live (run table events) wanted = false := by
  induction events generalizing table with
  | nil => exact dead
  | cons event rest more =>
    obtain ⟨still, gone⟩ := step_keeps_dead table event wanted issued dead
    exact more (step table event) still gone

/-- Releasing a handle kills it for good: after `release wanted`, whatever comes later, in
    If this were false: a program that keeps a handle after `cleanupProcess` could kill or
    read a process that somebody else spawned later.
    any order, an issued handle reaches no record. -/
theorem released_handle_never_returns (before after : List Event) (table : Table)
    (wanted : Int64) (issued : wanted.toInt < (run table before).next.toInt) :
    live (run (step (run table before) (.release wanted)) after) wanted = false := by
  have gone : live (release (run table before) wanted) wanted = false := by
    cases alive : live (run table before) wanted with
    | false => rw [release_dead _ _ alive]; exact alive
    | true =>
      rw [release_live _ _ alive]
      refine not_live ?_
      rintro ⟨real, held⟩
      simp only [if_true] at held
      have zero : wanted.toInt = 0 := by rw [← held]; exact zero_toInt
      omega
  have same : (release (run table before) wanted).next = (run table before).next := by
    cases alive : live (run table before) wanted with
    | false => rw [release_dead _ _ alive]
    | true => rw [release_live _ _ alive]
  have kept : wanted.toInt < (release (run table before) wanted).next.toInt := by
    rw [same]; exact issued
  exact dead_handle_stays_dead after (release (run table before) wanted) wanted kept gone

/-- A spawn never takes the slot of a handle that still reaches its record.
    If this were false: spawning would silently drop a running process's record, and its
    handle would stop working while the process runs on. -/
theorem spawn_keeps_live_handles (tries : Nat) (table : Table) (wanted : Int64)
    (alive : live table wanted = true) : live (step table (.spawn tries)) wanted = true := by
  obtain ⟨same, _, answer⟩ := claim_issues tries table
  obtain ⟨real, held⟩ := (live_iff _ _).mp alive
  have still : live (claim tries table).1 wanted = true := by simpa [live, same] using alive
  rw [step_spawn]
  split
  · exact still
  · rename_i issued
    rcases answer with none | ⟨_, _, _, empty⟩
    · rw [none] at issued; exact absurd (by decide) issued
    · apply (live_iff _ _).mpr
      refine ⟨real, ?_⟩
      simp only [place, same]
      split
      · rename_i clash
        rw [← clash, held] at empty
        have zero : wanted.toInt = 0 := by rw [empty]; exact zero_toInt
        omega
      · exact held

private theorem size : (1000 : Int64).toInt = 1000 := by decide

/-- The slot of a handle is an index of the table: `system_process_records.h` reads and
    writes `processes[slot]` with it, and never outside the array.
    If this were false: a spawn or a lookup would read or write memory past the table. -/
theorem slot_inside_table (wanted : Int64) (real : 1 ≤ wanted.toInt) :
    0 ≤ (processSlot wanted).toInt ∧ (processSlot wanted).toInt < tableSlots.toInt := by
  have range := fits wanted
  unfold Fits at range
  have whole : (wanted / 1000).toInt = wanted.toInt / 1000 := by
    rw [toInt_div (by rw [size]; decide), size, Int.tdiv_eq_ediv_of_nonneg (by omega)]
  have product : (wanted / 1000 * 1000).toInt = wanted.toInt / 1000 * 1000 := by
    rw [toInt_mul (by unfold Fits; rw [whole, size]; omega), whole, size]
  have slot : (processSlot wanted).toInt = wanted.toInt - wanted.toInt / 1000 * 1000 := by
    unfold processSlot tableSlots
    rw [toInt_sub (by unfold Fits; rw [product]; omega), product]
  show _ ∧ _ < (1000 : Int64).toInt
  rw [slot, size]
  omega

end runtime.ProcessTableProofs
