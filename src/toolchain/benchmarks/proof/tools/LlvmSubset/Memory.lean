/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-MEMORY] The memory model. Memory is a list of allocations that
   only grows: a `Val.ptr block off` names allocation `block` for ever, so a
   freed allocation stays recognisable and any later use of it is a fault.

   Every change to memory is one of three primitives (`alloc`, `access`,
   `kill`), and each one is built from a step the ownership ledger accepts.
   Each primitive preserves `Good`. Ledger.lean composes these proofs for
   every successful interpreter run from a ledger-valid initial state. -/
import OwnershipLedger
import LlvmSubset.Syntax
namespace LlvmSubset
open OwnershipLedger (Action Run owned dead step)

/-- What the runtime keeps behind an allocation it manages itself. A list block's
    `layout` says how its elements are stored: 0 for the runtime's trie, else the
    capacity of the one run of slots a loop's own list of numbers grows in. -/
inductive Obj where
  /-- Plain words, read and written by the emitted code. -/
  | raw
  /-- A persistent list: its elements, whether they are managed pointers, and
      whether a derived version has taken the elements over. -/
  | list (elems : List Val) (managed : Bool) (handedOver : Bool)
  /-- A list builder before `osprey_list_builder_seal` consumes it. -/
  | builder (elems : List Val) (managed : Bool)
  /-- A heap-allocated byte string (NUL-terminated in C, exact byte span here). -/
  | str (bytes : List Nat)
  /-- [IR-LEAN-GLOBALS] The words of a module global, read and written like `raw` ones. It is the one kind of
      allocation that the number `ir_lean` gives a global is an address of. -/
  | global
  deriving DecidableEq, Repr

structure Blk where
  live : Bool
  heap : Bool
  size : Nat
  layout : Nat
  cells : List (Nat × Val)
  obj : Obj
  rc : Nat := 1
  immortal : Bool := false
  widths : List (Nat × Nat) := []
  deriving DecidableEq, Repr

abbrev Mem := List Blk
abbrev Log := OwnershipLedger.Log

/-- The ledger's view: allocation `b`, while live, is owned by slot `b`. -/
def view (m : Mem) : OwnershipLedger.Heap := fun b =>
  match m[b]? with
  | some blk => if blk.live then owned b else dead
  | none => dead

theorem view_alloc (m : Mem) (blk : Blk) (alive : blk.live = true) :
    view (m ++ [blk]) =
      fun atAddr => if atAddr = m.length then owned m.length else view m atAddr := by
  funext a
  unfold view
  by_cases same : a = m.length
  · subst same; simp [alive]
  · by_cases inside : a < m.length
    · simp [same, List.getElem?_append_left inside]
    · have past : m.length ≤ a := Nat.le_of_not_lt inside
      have beyond : m.length < a := Nat.lt_of_le_of_ne past (Ne.symm same)
      have none₁ : (m ++ [blk])[a]? = none := by
        apply List.getElem?_eq_none
        simp only [List.length_append, List.length_singleton]
        exact Nat.succ_le_of_lt beyond
      have none₂ : m[a]? = none := List.getElem?_eq_none past
      simp [same, none₁, none₂]

theorem view_set (m : Mem) (b : Nat) (old next : Blk) (found : m[b]? = some old) :
    view (m.set b next) =
      fun atAddr => if atAddr = b then (if next.live then owned b else dead)
        else view m atAddr := by
  funext a
  unfold view
  have inside : b < m.length := by
    rcases Nat.lt_or_ge b m.length with h | h
    · exact h
    · rw [List.getElem?_eq_none h] at found; cases found
  by_cases same : a = b
  · subst same; simp [List.getElem?_set_self inside]
  · simp [same, List.getElem?_set_ne (Ne.symm same)]

/-- The interpreter's state: memory, ledger log, the block of the immortal
    empty list once something asked for it, and constant rodata byte strings
    keyed by their module global address. -/
structure St where
  mem : Mem
  log : Log
  emptyList : Option Nat := none
  rodata : List (Int × List Nat) := []
  /-- How many more blocks the runtime's allocators can still hand out. At `0`
      they answer NULL, as the real ones do when memory runs out. A state says
      this number: nothing assumes that an allocation succeeds. -/
  room : Nat := 0

/-- A state reached only through steps the ownership ledger accepts. -/
def Good (s : St) : Prop := Run (fun _ => dead) s.log (view s.mem)

/-- A computation over the state that may fault. Memory changes only through
    the four primitives below, so what holds of them holds of every run. -/
def M (α : Type) := St → Except Fault (α × St)

instance : Monad M where
  pure a := fun s => .ok (a, s)
  bind m f := fun s =>
    match m s with
    | .ok (a, next) => f a next
    | .error e => .error e

def fault {α : Type} (e : Fault) : M α := fun _ => .error e

instance : MonadLift (Except Fault) M where
  monadLift
    | .ok a => pure a
    | .error e => fault e

def St.allocated (s : St) (heap : Bool) (size layout : Nat) (cells : List (Nat × Val)) (obj : Obj)
    (immortal : Bool := false) : St :=
  { s with
    mem := s.mem ++ [⟨true, heap, size, layout, cells, obj, 1, immortal, []⟩]
    log := (s.mem.length, .alloc s.mem.length) :: s.log }

/-- A fresh allocation: the ledger's `alloc` on a cell that never existed. -/
def allocBlk (heap : Bool) (size layout : Nat) (cells : List (Nat × Val)) (obj : Obj) : M Nat :=
  fun s => .ok (s.mem.length, s.allocated heap size layout cells obj)

/-- The immortal `osprey_list_empty()` singleton: allocated once, reused on
    every subsequent call, never freed and excluded from live heap counts. -/
def emptyListSingleton : M Nat := fun s =>
  match s.emptyList with
  | some b => .ok (b, s)
  | none =>
    let b := s.mem.length
    let next := s.allocated false 56 0 [(0, .int 0)] (.list [] false false) true
    .ok (b, { next with emptyList := some b })

/-- Direct structural block lookup (avoids `GetElem?` typeclass reduction in
    Osprey's proof kernel, [IR-LEAN-FORCE]). -/
def getBlk : Mem → Nat → Option Blk
  | [], _ => none
  | h :: _, 0 => some h
  | _ :: t, n + 1 => getBlk t n

theorem getBlk_eq (m : Mem) (b : Nat) : getBlk m b = m[b]? := by
  induction m generalizing b with
  | nil => cases b <;> rfl
  | cons h t ih => cases b with
    | zero => rfl
    | succ n => exact ih n

/-- Direct structural block update. -/
def setBlk : Mem → Nat → Blk → Mem
  | [], _, _ => []
  | _ :: t, 0, x => x :: t
  | h :: t, n + 1, x => h :: setBlk t n x

theorem setBlk_eq (m : Mem) (b : Nat) (x : Blk) : setBlk m b x = m.set b x := by
  induction m generalizing b with
  | nil => cases b <;> rfl
  | cons h t ih => cases b with
    | zero => rfl
    | succ n => simp [setBlk, List.set, ih n]

/-- The live allocation `b`; `dead` is the fault using a freed one is. -/
def liveBlk (dead : Fault) (b : Nat) : M Blk := fun s =>
  match getBlk s.mem b with
  | none => .error .badPointer
  | some blk => if blk.live then .ok (blk, s) else .error dead

/-- Read the immutable rodata table carried by the state. -/
def currentRodata : M (List (Int × List Nat)) := fun s => .ok (s.rodata, s)

/-- Read the current memory snapshot without mutating the ledger. -/
def currentMem : M Mem := fun s => .ok (s.mem, s)

/-- Read or write through a live allocation: the ledger's `read` by its owner. -/
def touch (b : Nat) (cells : List (Nat × Val)) (obj : Obj) : M Unit :=
  fun ⟨mem, log, emptyList, rodata, room⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, _, _, rc, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, emptyList, rodata, room⟩)
      else .error .useAfterFree

/-- Write cells and their byte widths through a live allocation. -/
def touchWithWidths (b : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat))
    (obj : Obj) : M Unit :=
  fun ⟨mem, log, emptyList, rodata, room⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, _, _, rc, immortal, _⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, emptyList, rodata, room⟩)
      else .error .useAfterFree

/-- Update the ARC reference count of a live allocation: records a ledger read. -/
def setRc (b : Nat) (rc : Nat) : M Unit :=
  fun ⟨mem, log, emptyList, rodata, room⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, cells, obj, _, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, emptyList, rodata, room⟩)
      else .error .useAfterFree

/-- Free a live allocation: the ledger's `free` by its owner. -/
def killBlk (b : Nat) : M Unit :=
  fun ⟨mem, log, emptyList, rodata, room⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨false, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .free b) :: log, emptyList, rodata, room⟩)
      else .error .doubleFree

/-- Whatever `m` answers, it answers from a good state with a good state. -/
def Follows {α : Type} (m : M α) : Prop :=
  ∀ s a next, m s = .ok (a, next) → Good s → Good next

/-- `s` on a heap that can still hand out `blocks` more blocks. -/
def St.withRoom (s : St) (blocks : Nat) : St := { s with room := blocks }

theorem St.withRoom_withRoom (s : St) (a b : Nat) : (s.withRoom a).withRoom b = s.withRoom b := rfl
theorem St.withRoom_room (s : St) : s.withRoom s.room = s := rfl
theorem St.room_withRoom (s : St) (a : Nat) : (s.withRoom a).room = a := rfl

/-- Room for one block, or the run ends with `e`: `.memoryStop` where the
    runtime ends the process for a refused block (`osp_alloc_checked`,
    `memory_refused.h`), `.memoryNull` where it answers NULL and this
    description follows the run no further. -/
def roomOr (e : Fault) : M Unit := fun s =>
  if Nat.beq s.room 0 then .error e else .ok ((), s.withRoom (s.room - 1))

/-- The run ended because the heap had no room for a block. -/
def OutOfRoom {α : Type} (r : Except Fault α) : Prop :=
  r = .error .memoryStop ∨ r = .error .memoryNull

/-- How `m` depends on the heap's room. Where it answers after taking `k`
    blocks, it gives the same answer from every heap with room for `k`, and
    from every heap with less it ends out of room. Nothing else about a run
    depends on the room. -/
def Metered {α : Type} (m : M α) : Prop :=
  ∀ (s : St) n a t, m (s.withRoom n) = .ok (a, t) →
    ∃ k, n = t.room + k ∧
      (∀ extra, m (s.withRoom (extra + k)) = .ok (a, t.withRoom extra)) ∧
      (∀ j, j < k → OutOfRoom (m (s.withRoom j)))

/-- A computation that neither reads nor changes the room. -/
theorem Metered.blind {α : Type} {m : M α}
    (h : ∀ (s : St) n n', match m (s.withRoom n) with
      | .ok (a, t) => t.room = n ∧ m (s.withRoom n') = .ok (a, t.withRoom n')
      | .error _ => True) : Metered m := by
  intro s n a t ran
  refine ⟨0, ?_, ?_, fun j hj => absurd hj (Nat.not_lt_zero _)⟩
  · have at_n := h s n n; rw [ran] at at_n; exact at_n.1.symm
  · intro extra
    have at_n := h s n extra; rw [ran] at at_n; exact at_n.2

theorem Metered.pure {α : Type} (a : α) : Metered (Pure.pure a : M α) :=
  Metered.blind fun _ _ _ => ⟨rfl, rfl⟩

theorem Metered.fault {α : Type} (e : Fault) : Metered (fault e : M α) :=
  Metered.blind fun _ _ _ => trivial

theorem Metered.bind {α β : Type} {m : M α} {f : α → M β}
    (first : Metered m) (rest : ∀ a, Metered (f a)) : Metered (m >>= f) := by
  intro s n b t ran
  have ran' : (match m (s.withRoom n) with
      | .ok (a, mid) => f a mid
      | .error e => .error e) = .ok (b, t) := ran
  split at ran'
  · rename_i a mid found
    obtain ⟨k1, n_eq, up1, down1⟩ := first s n a mid found
    obtain ⟨k2, mid_eq, up2, down2⟩ := rest a mid mid.room b t ran'
    refine ⟨k2 + k1, ?_, ?_, ?_⟩
    · rw [n_eq, mid_eq, Nat.add_assoc]
    · intro extra
      show (match m (s.withRoom (extra + (k2 + k1))) with
        | .ok (a, mid) => f a mid
        | .error e => .error e) = _
      rw [← Nat.add_assoc, up1 (extra + k2)]
      exact up2 extra
    · intro j short
      show OutOfRoom (match m (s.withRoom j) with
        | .ok (a, mid) => f a mid
        | .error e => .error e)
      cases Nat.lt_or_ge j k1 with
      | inl early =>
        cases down1 j early with
        | inl stop => rw [stop]; exact .inl rfl
        | inr null => rw [null]; exact .inr rfl
      | inr late =>
        have split_j : j = (j - k1) + k1 := (Nat.sub_add_cancel late).symm
        have inner : j - k1 < k2 := by
          apply Nat.lt_of_add_lt_add_right (n := k1)
          rw [← split_j]; exact short
        rw [split_j, up1 (j - k1)]
        exact down2 (j - k1) inner
  · cases ran'

theorem roomOr_metered (e : Fault) (out : e = .memoryStop ∨ e = .memoryNull) : Metered (roomOr e) := by
  intro s n a t ran
  unfold roomOr at ran
  cases n with
  | zero => cases ran
  | succ n =>
    cases ran
    refine ⟨1, rfl, fun _ => rfl, ?_⟩
    intro j short
    cases j with
    | zero =>
      cases out with
      | inl h => subst h; exact .inl rfl
      | inr h => subst h; exact .inr rfl
    | succ j => exact absurd (Nat.lt_of_succ_lt_succ short) (Nat.not_lt_zero _)

/-- What every modeled operation keeps: the ownership ledger, and the same
    answer whatever room the heap has beyond what it takes. -/
def Preserves {α : Type} (m : M α) : Prop := Follows m ∧ Metered m

theorem Preserves.follows {α : Type} {m : M α} (kept : Preserves m) : Follows m := kept.1
theorem Preserves.metered {α : Type} {m : M α} (kept : Preserves m) : Metered m := kept.2

theorem Follows.pure {α : Type} (a : α) : Follows (Pure.pure a : M α) := by
  intro s b next h good
  cases h
  exact good

theorem Follows.fault {α : Type} (e : Fault) : Follows (fault e : M α) := by
  intro s b next h
  cases h

theorem Follows.bind {α β : Type} {m : M α} {f : α → M β}
    (first : Follows m) (rest : ∀ a, Follows (f a)) : Follows (m >>= f) := by
  intro s b next h good
  show Good next
  have h' : (match m s with
      | .ok (a, mid) => f a mid
      | .error e => .error e) = .ok (b, next) := h
  split at h'
  · rename_i a mid found
    exact rest a mid b next h' (first s a mid found good)
  · cases h'

theorem Preserves.pure {α : Type} (a : α) : Preserves (Pure.pure a : M α) :=
  ⟨Follows.pure a, Metered.pure a⟩

theorem Preserves.fault {α : Type} (e : Fault) : Preserves (fault e : M α) :=
  ⟨Follows.fault e, Metered.fault e⟩

theorem Preserves.bind {α β : Type} {m : M α} {f : α → M β}
    (first : Preserves m) (rest : ∀ a, Preserves (f a)) : Preserves (m >>= f) :=
  ⟨Follows.bind first.1 fun a => (rest a).1, Metered.bind first.2 fun a => (rest a).2⟩

theorem Preserves.lift {α : Type} (e : Except Fault α) : Preserves (liftM e : M α) := by
  cases e with
  | ok a => exact Preserves.pure a
  | error e => exact Preserves.fault e

/-- Taking a block from the heap's room touches neither memory nor the ledger. -/
theorem roomOr_preserves (e : Fault) (out : e = .memoryStop ∨ e = .memoryNull) : Preserves (roomOr e) := by
  refine ⟨?_, roomOr_metered e out⟩
  intro s a next h good
  unfold roomOr at h
  split at h
  · cases h
  · cases h; exact good

/-- Room for one block, or the runtime ends the run ([MEM-REFUSED-STOP]). -/
def roomOrStop : M Unit := roomOr .memoryStop

/-- Room for one block, or the runtime answers NULL and the description stops. -/
def roomOrNull : M Unit := roomOr .memoryNull

theorem roomOrStop_preserves : Preserves roomOrStop := roomOr_preserves _ (.inl rfl)
theorem roomOrNull_preserves : Preserves roomOrNull := roomOr_preserves _ (.inr rfl)

/-- The room half of `Preserves` for a primitive that answers at once. -/
macro "room_blind_now" : tactic => `(tactic| (
  apply Metered.blind
  intro s n n'
  cases s
  exact ⟨rfl, rfl⟩))

/-- The room half of `Preserves` for a primitive that looks one block up
    and writes it back only while it is live. -/
macro "room_blind_at" defn:ident : tactic => `(tactic| (
  apply Metered.blind
  intro s n n'
  obtain ⟨mem, log, emptyList, rodata, room⟩ := s
  simp only [St.withRoom, $defn:ident]
  cases getBlk mem _ with
  | none => trivial
  | some blk =>
    obtain ⟨live, _, _, _, _, _, _, _, _⟩ := blk
    cases live <;> simp))

theorem allocBlk_preserves (heap : Bool) (size layout : Nat) (cells : List (Nat × Val))
    (obj : Obj) : Preserves (allocBlk heap size layout cells obj) := by
  refine ⟨?_, by room_blind_now⟩
  intro s a next h good
  cases h
  show Run _ _ (view (s.mem ++ [_]))
  rw [view_alloc s.mem _ rfl]
  refine .edge good ?_
  have fresh : view s.mem s.mem.length = dead := by simp [view]
  simp [fresh, step]

theorem emptyListSingleton_preserves : Preserves emptyListSingleton := by
  refine ⟨?_, by
    apply Metered.blind
    intro s n n'
    obtain ⟨mem, log, emptyList, rodata, room⟩ := s
    cases emptyList <;> exact ⟨rfl, rfl⟩⟩
  intro s a next h good
  unfold emptyListSingleton at h
  cases hEmpty : s.emptyList with
  | some b =>
    rw [hEmpty] at h
    cases h
    exact good
  | none =>
    rw [hEmpty] at h
    cases h
    show Run _ _ (view (s.mem ++ [_]))
    rw [view_alloc s.mem _ rfl]
    refine .edge good ?_
    have fresh : view s.mem s.mem.length = dead := by simp [view]
    simp [fresh, step]

theorem liveBlk_preserves (dead : Fault) (b : Nat) : Preserves (liveBlk dead b) := by
  refine ⟨?_, by
    apply Metered.blind
    intro s n n'
    obtain ⟨mem, log, emptyList, rodata, room⟩ := s
    simp only [St.withRoom, liveBlk]
    cases getBlk mem b with
    | none => trivial
    | some blk => cases alive : blk.live <;> simp [alive]⟩
  intro s a next h good
  unfold liveBlk at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · split at h
    · cases h; exact good
    · cases h

theorem currentRodata_preserves : Preserves currentRodata := by
  refine ⟨?_, by room_blind_now⟩
  intro s a next h good
  cases h; exact good

theorem currentMem_preserves : Preserves currentMem := by
  refine ⟨?_, by room_blind_now⟩
  intro s a next h good
  cases h; exact good

theorem touch_preserves (b : Nat) (cells : List (Nat × Val)) (obj : Obj) :
    Preserves (touch b cells obj) := by
  refine ⟨?_, by room_blind_at touch⟩
  intro ⟨mem, log, emptyList, rodata, room⟩ a next h good
  unfold touch at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout c0 o0 rc immortal w0 found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, c0, o0, rc, immortal, w0⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem touchWithWidths_preserves (b : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat))
    (obj : Obj) : Preserves (touchWithWidths b cells widths obj) := by
  refine ⟨?_, by room_blind_at touchWithWidths⟩
  intro ⟨mem, log, emptyList, rodata, room⟩ a next h good
  unfold touchWithWidths at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout c0 o0 rc immortal w0 found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, c0, o0, rc, immortal, w0⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem setRc_preserves (b : Nat) (rc : Nat) : Preserves (setRc b rc) := by
  refine ⟨?_, by room_blind_at setRc⟩
  intro ⟨mem, log, emptyList, rodata, room⟩ a next h good
  unfold setRc at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout cells obj rc0 immortal widths found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, cells, obj, rc0, immortal, widths⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem killBlk_preserves (b : Nat) : Preserves (killBlk b) := by
  refine ⟨?_, by room_blind_at killBlk⟩
  intro ⟨mem, log, emptyList, rodata, room⟩ a next h good
  unfold killBlk at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout cells obj rc immortal widths found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.free b) = some dead := by
        simp [before, step, owned, dead]
      simpa using Run.edge good accepted
    · cases h

/-- The room the start states below have. It is no assumption about a
    program's heap: `every_heap` (`LlvmSubset/Ledger.lean`) carries whatever a
    theorem shows from here to every heap, where the run either gives the same
    answer or ends out of room. A function that takes more blocks than this
    ends out of room here, so no theorem about it can be stated from here. -/
def St.plenty : Nat := 1048576

/-- Memory before anything is allocated, with room for `St.plenty` blocks. -/
def St.empty : St := ⟨[], [], none, [], St.plenty⟩

/-- Memory before anything is allocated, loaded with constant module rodata. -/
def St.withRodata (ro : List (Int × List Nat)) : St := ⟨[], [], none, ro, St.plenty⟩

theorem St.empty_good : Good St.empty := .here _

/-- A fresh allocation keeps a good state good, so a proof may start from memory that already holds something. -/
theorem St.allocated_good {s : St} (good : Good s) (heap : Bool) (size layout : Nat) (cells : List (Nat × Val))
    (obj : Obj) : Good (s.allocated heap size layout cells obj) :=
  (allocBlk_preserves heap size layout cells obj).1 s _ _ rfl good

end LlvmSubset
