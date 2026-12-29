/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [MEM-OWNERSHIP-STATIC-HANDLES] What any calls of the shipped ownership runtime on one block, in any
   order, make of it. `EmittedOwnershipRuntime.lean` says what each call does, and what is not covered there is not covered here. -/
import EmittedOwnershipRuntime
namespace EmittedOwnershipLives
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Steps EmittedOwnershipHeap EmittedOwnershipSteps EmittedOwnershipRuntime

variable {h : Heap} {p : Nat}

/-- Whatever is called, the block stays where it is, the registry's answer stays, and the count fits its word. -/
private theorem still_ours (fits : Fits h p) (what : Call) : ∃ count mark handed, what.leaves h = { h with count, mark, handed } ∧
    -2147483648 ≤ count ∧ count < 2147483648 := by
  have same : ∃ count mark handed, h = { h with count, mark, handed } ∧ -2147483648 ≤ count ∧ count < 2147483648 :=
    ⟨_, _, _, rfl, fits.count_low, fits.count_high⟩
  have good : ∃ count mark handed, keptForGood h = { h with count, mark, handed } ∧ -2147483648 ≤ count ∧ count < 2147483648 :=
    ⟨3, _, _, rfl, by decide⟩
  have more : ¬h.count < 1 → ∃ count mark handed, { h with count := moreSharers h.count } = { h with count, mark, handed } ∧ -2147483648 ≤ count ∧ count < 2147483648 :=
    fun nobody => ⟨_, _, _, rfl, moreSharers_fits fits (Int.not_lt.mp nobody)⟩
  cases what <;> dsimp only [Call.leaves]
  · unfold taken
    split
    · exact same
    · split
      · exact more ‹_›
      · split
        · exact ⟨2, _, _, rfl, by decide⟩
        · split
          · exact good
          · exact same
  · unfold freed
    split
    · exact ⟨_, _, _, rfl, fits.count_low, fits.count_high⟩
    · split
      · exact ⟨1, _, _, rfl, by decide⟩
      · split
        · rename_i sharers
          exact ⟨_, _, _, rfl, Int.le_trans (by decide) (Int.sub_le_sub_right (Int.le_of_lt sharers) 1), Int.lt_trans (Int.sub_lt_self _ (by decide)) fits.count_high⟩
        · exact same
  · unfold shared
    split
    · exact same
    · split
      · exact more ‹_›
      · split
        · exact same
        · exact good
  · unfold held
    split
    · exact ⟨17, _, _, rfl, by decide⟩
    · split
      · rename_i one sharers
        have grown := moreSharers_fits fits (Int.lt_trans (by decide) sharers)
        rw [moreSharers, if_neg one] at grown
        exact ⟨_, _, _, rfl, grown⟩
      · split
        · exact same
        · exact good

private theorem one_call (what : Call) (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (what.leaves h) p (alone h) (.int 0) (run what.function [.int p] h p log) := by
  cases what with
  | take => exact retain_takes fits some' known body log
  | free => exact free_lets_go fits some' known body log
  | share => exact share_adds_sharer fits some' known body log
  | hold => exact hold_adds_sharer fits some' known body log

/-- Calls on one block, any number in any order: each finds what the one before it left. -/
theorem calls_in_turn (trace : List Call) : ∀ {h : Heap}, Fits h p → 0 < p → knows h p = true → p = h.base + 16 → ∀ log,
    ∃ log', calls h.far p trace (state .ownership h p (alone h) log) = .ok ((), state .ownership (after trace h) p (alone h) log') := by
  induction trace with
  | nil => exact fun _ _ _ _ log => ⟨log, rfl⟩
  | cons what rest next =>
    intro h fits some' known body log
    obtain ⟨left, ran⟩ := one_call what fits some' known body log
    obtain ⟨count, mark, handed, is, word⟩ := still_ours fits what
    have on := next (h := { h with count, mark, handed }) { fits.counts word with } some' known body left
    obtain ⟨last, on⟩ := on
    refine ⟨last, ?_⟩
    show (do let _ ← call noMemory h.far p what.function [.int p]; calls h.far p rest : M Unit) _ = _
    dsimp only [Bind.bind]
    rw [show call noMemory h.far p what.function [.int p] (state .ownership h p (alone h) log) = _ from ran]
    show calls h.far p rest (state .ownership (what.leaves h) p (alone h) left) = .ok ((), state .ownership (after rest (what.leaves h)) p (alone h) last)
    rw [is]
    exact on

/-- A block that is parked (0) or pinned (negative) stays so whatever is called on it, and its reclaim isn't asked for.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `free_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given nobody: src/toolchain/compiler/runtime/memory_ownership.c#own_share_handle (it asks; for an owned block see `handover`, for a handle `freed_by_the_last`)
    If false: a value that lives as long as the program is reclaimed. -/
theorem nobody_frees_it (trace : List Call) (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16)
    (nobody : h.count ≤ 0) (log : Trace) :
    ∃ log', calls h.far p trace (state .ownership h p (alone h) log) = .ok ((), state .ownership h p (alone h) log') := by
  have none' : h.count < 1 := Int.lt_add_one_of_le nobody
  have no : ∀ {c : Int}, 0 < c → h.count ≠ c := fun some' is => Int.not_lt.mpr nobody (is ▸ some')
  have low : ¬16 < h.count := fun sharers => Int.not_lt.mpr nobody (Int.lt_trans (by decide) sharers)
  have stays : ∀ what : Call, what.leaves h = h := by
    intro what
    cases what <;> dsimp only [Call.leaves]
    · rw [taken, if_pos none']
    · rw [freed, if_neg (no (by decide)), if_neg fun either => either.elim (no (by decide)) (no (by decide)), if_neg low]
    · rw [shared, if_pos none']
    · rw [held, if_neg (no (by decide)), if_neg low, if_pos (.inl none')]
  have all : after trace h = h := by
    induction trace with
    | nil => rfl
    | cons what rest next => rw [after, stays, next]
  have ran := calls_in_turn trace fits some' known body log
  rwa [all] at ran

/-- The handover: a new version takes a block from its one owner, the owner's free follows, and the block has one owner again. Its reclaim
    isn't asked for.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `free_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given owned: src/toolchain/compiler/runtime/memory_ownership.c#own_take (it asks; for a block that already moves see `taken_twice_is_kept`)
    Given plain: src/toolchain/compiler/runtime/memory_ownership.c#own_share_handle (it asks; for a handle see `freed_by_the_last`)
    If false: the new version of a list holds a node that is gone, or one that nobody frees. -/
theorem handover (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (owned : h.count = 1)
    (plain : isHandle h.layout = false) (log : Trace) :
    ∃ log', calls h.far p [.take, .free] (state .ownership h p (alone h) log) = .ok ((), state .ownership h p (alone h) log') := by
  have back : after [.take, .free] h = h := by
    show freed (taken h) = h
    rw [taken, owned, if_neg (by decide), plain, if_neg Bool.false_ne_true, if_pos rfl]
    show ({ h with count := 1 } : Heap) = h
    rw [← owned]
  have ran := calls_in_turn [.take, .free] fits some' known body log
  rwa [back] at ran

/-- A block that is taken twice before the handover has two owners, which the compiler should have refused: it is kept to the end of the run,
    counted once in the exit report, and no later call asks for its reclaim.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `free_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given owned: src/toolchain/compiler/runtime/memory_ownership.c#own_take (it asks)
    Given plain: src/toolchain/compiler/runtime/memory_ownership.c#own_share_handle (it asks; for a handle see `freed_by_the_last`)
    If false: one of two owners reads memory that the other one freed. -/
theorem taken_twice_is_kept (more : List Call) (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16)
    (owned : h.count = 1) (plain : isHandle h.layout = false) (log : Trace) :
    ∃ log', calls h.far p (.take :: .take :: more) (state .ownership h p (alone h) log) =
      .ok ((), state .ownership (keptForGood h) p (alone h) log') := by
  have twice : taken (taken h) = keptForGood h := by
    rw [show taken h = { h with count := 2 } by rw [taken, owned, if_neg (by decide), plain, if_neg Bool.false_ne_true, if_pos rfl]]
    show (if isHandle h.layout then _ else keptForGood h) = _
    rw [plain]; rfl
  have stays : ∀ what : Call, what.leaves (keptForGood h) = keptForGood h := by
    intro what
    cases what
    · show (if isHandle h.layout then _ else keptForGood h) = _
      rw [plain]; rfl
    · rfl
    · show (if isHandle h.layout then _ else keptForGood h) = _
      rw [plain]; rfl
    · rfl
  have all : after (.take :: .take :: more) h = keptForGood h := by
    show after more (taken (taken h)) = _
    rw [twice]
    induction more with
    | nil => rfl
    | cons what rest next => rw [after, stays, next]
  have ran := calls_in_turn (.take :: .take :: more) fits some' known body log
  rwa [all] at ran

/-- `ByOwners k trace j`: from `k` owners of a handle, only an owner calls, every call but a free adds an owner, each free is by one that is
    left, and `j` remain. So many own it at once that the count fits its word: one more pins it. -/
inductive ByOwners : Nat → List Call → Nat → Prop
  | done (k : Nat) : ByOwners k [] k
  | adds {k j : Nat} {what : Call} {rest : List Call} (another : what ≠ .free) (fits : k + 17 < 2 ^ 31) :
      ByOwners (k + 2) rest j → ByOwners (k + 1) (what :: rest) j
  | frees {k j : Nat} {rest : List Call} : ByOwners k rest j → ByOwners (k + 1) (.free :: rest) j

/-- The count of a handle with that many owners. -/
def countOf : Nat → Int
  | 0 => 1
  | 1 => 1
  | k + 2 => (17 + k : Nat)

/-- The heap with `left` of the handle's owners left. The last one to go hands it to the reclaim. -/
def owned (h : Heap) (left : Nat) : Heap := { h with count := countOf left, handed := if left = 0 then h.handed + 1 else h.handed }

private theorem one_owner_more (handle : isHandle h.layout = true) {k : Nat} (fits : k + 17 < 2 ^ 31) {what : Call} (another : what ≠ .free) :
    what.leaves (owned h (k + 1)) = owned h (k + 2) := by
  have number : moreSharers (countOf (k + 1)) = countOf (k + 2) ∧ ¬countOf (k + 1) < 1 := by
    cases k with
    | zero => exact ⟨rfl, by decide⟩
    | succ k =>
      have plenty : ((17 + k : Nat) : Int) ≠ 1 := fun one => absurd (Int.natCast_inj.mp one) (Nat.ne_of_gt (Nat.lt_of_lt_of_le (by decide) (Nat.le_add_right 17 k)))
      have short : ((17 + k : Nat) : Int) ≠ 2147483647 := fun top =>
        absurd (Int.natCast_inj.mp top) (Nat.ne_of_lt (Nat.lt_of_succ_lt_succ (by rw [Nat.add_comm 17 k, ← Nat.succ_add]; exact fits)))
      refine ⟨?_, Int.not_lt.mpr (Int.ofNat_le.mpr (Nat.le_trans (by decide) (Nat.le_add_right 17 k)))⟩
      show moreSharers (17 + k : Nat) = _
      rw [moreSharers, if_neg plenty, oneMore, if_neg short]; rfl
  have adds : ({ owned h (k + 1) with count := moreSharers (countOf (k + 1)) } : Heap) = owned h (k + 2) := by rw [number.1]; rfl
  have is : isHandle (owned h (k + 1)).layout = true := handle
  have some' : ¬(owned h (k + 1)).count < 1 := number.2
  cases what with
  | free => exact absurd rfl another
  | take => exact (show taken _ = _ by rw [taken, if_neg some', if_pos is]; exact adds)
  | share => exact (show shared _ = _ by rw [shared, if_neg some', if_pos is]; exact adds)
  | hold =>
    cases k with
    | zero => rfl
    | succ k =>
      have sharers : 16 < (owned h (k + 1 + 1)).count := Int.ofNat_lt.mpr (Nat.lt_of_lt_of_le (by decide) (Nat.le_add_right 17 k))
      have one : (owned h (k + 1 + 1)).count ≠ 1 := fun one => absurd (one ▸ sharers) (by decide)
      show held _ = _
      rw [held, if_neg one, if_pos sharers]
      exact (congrArg (fun count => ({ owned h (k + 1 + 1) with count } : Heap)) (by rw [moreSharers]; exact (if_neg one).symm)).trans adds

private theorem one_owner_less (k : Nat) : freed (owned h (k + 1)) = owned h k := by
  match k with
  | 0 => rfl
  | 1 => rfl
  | k + 2 =>
    have is : (owned h (k + 2 + 1)).count = (17 + (k + 1) : Nat) := rfl
    have sharers : 17 < (owned h (k + 2 + 1)).count := Int.ofNat_lt.mpr (Nat.lt_add_of_pos_right (Nat.succ_pos k))
    have not' : ∀ {c : Int}, c ≤ 17 → (owned h (k + 2 + 1)).count ≠ c := fun low same => Int.not_lt.mpr low (same ▸ sharers)
    rw [freed, if_neg (not' (by decide)), if_neg fun either => either.elim (not' (by decide)) (not' (by decide)), if_pos (Int.lt_trans (by decide) sharers), is]
    exact congrArg (fun count => ({ h with count, handed := h.handed } : Heap)) (Int.add_sub_cancel ((17 + k : Nat) : Int) 1)

private theorem owners_left {k j : Nat} {trace : List Call} (byOwners : ByOwners k trace j) : ∀ {h : Heap}, isHandle h.layout = true →
    after trace (owned h k) = owned h j := by
  induction byOwners with
  | done k => exact fun _ => rfl
  | adds another fits _ next => exact fun handle => (congrArg (after _) (one_owner_more handle fits another)).trans (next handle)
  | frees _ next => exact fun handle => (congrArg (after _) (one_owner_less _)).trans (next handle)

/-- Whatever a handle's owners do and in whatever order, its reclaim is asked for when the last one frees it, once, and not before.
    Given byOwners: src/toolchain/crates/osprey-codegen/src/arc.rs#release_operand (the calls that the compiler emits; that they are one for each owner is not proved here)
    Given shared': src/toolchain/compiler/runtime/memory_arc_alloc.h#arc_init_body (a new block has one owner)
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `free_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given handle: src/toolchain/compiler/runtime/memory_ownership.c#own_share_handle (it asks; for any other block see `handover`)
    Given count: src/toolchain/compiler/runtime/memory_arc_alloc.h#arc_init_body (it starts at 1)
    If false: a fiber or a channel is freed while somebody can still await it, or it leaks. -/
theorem freed_by_the_last {k j : Nat} {trace : List Call} (byOwners : ByOwners k trace j) (shared' : 0 < k) (fits : Fits h p) (some' : 0 < p)
    (known : knows h p = true) (body : p = h.base + 16) (handle : isHandle h.layout = true) (count : h.count = countOf k) (log : Trace) :
    ∃ log', calls h.far p trace (state .ownership h p (alone h) log) = .ok ((), state .ownership (owned h j) p (alone h) log') := by
  have ran := calls_in_turn trace fits some' known body log
  have same : h = owned h k := by rw [owned, if_neg (Nat.ne_of_gt shared'), ← count]
  have left : after trace h = owned h j := (congrArg (after trace) same).trans (owners_left byOwners handle)
  rwa [left] at ran

end EmittedOwnershipLives
