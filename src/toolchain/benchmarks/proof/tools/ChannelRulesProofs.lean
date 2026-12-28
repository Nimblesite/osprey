/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import channel_rules
import Int64Facts

/-!
  A channel's buffer answers as a first-in, first-out queue of at most `capacity` values does
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [CONCURRENCY-CHANNEL]).

  Everything the theorems speak of is shipped: `fresh`, `put`, `take`, `front`, `accepts` and
  `nonEmpty` of `channel_rules.lean`, the file the runtime's C is written from, with the read and
  the write of the buffer's cell. Nothing of the buffer is modelled here. The theorems hold for
  EVERY list of puts and takes, so they assume nothing about when the C puts or takes: a put into a
  full buffer and a take from an empty one are among the lists. A wrong rule fails here.
  `make _test_channel_rules_proofs` checks it.

  What is NOT generated, and why not yet: the three lines of `channel_put` and `channel_take` in
  `fiber_channels.h` that assign what `put` and `take` answer to the channel and hand back what
  `accepts`, `nonEmpty` and `front` answer, which `answers` below repeats; and `channel_new`, which
  asks the allocator for `bufferBytes` and makes the buffer with `fresh`. Waiting for room or for a
  value, waking, deadlines and `select` call these two steps and are not proved here.

  Not proved: the generator, the C compiler, and the channel's lock.
  Trusted: Lean.
-/

namespace runtime.ChannelRulesProofs

open runtime.ChannelRules
open Int64Facts

/-- What reaches a buffer. -/
inductive Event where
  | put (value : Int64)
  | take
  deriving DecidableEq

/-- What the runtime answers: whether the value went in, or the value that came out, if any. -/
inductive Answer where
  | put (stored : Bool)
  | took (value : Option Int64)
  deriving DecidableEq

/-- What `channel_put` and `channel_take` answer to each event of a list. -/
def answers (buffer : Buffer) : List Event → List Answer
  | [] => []
  | .put value :: rest => .put (accepts buffer) :: answers (put buffer value) rest
  | .take :: rest =>
    .took (if nonEmpty buffer then some (front buffer) else none) :: answers (take buffer) rest

/-- The buffer after a list of events. -/
def run (buffer : Buffer) : List Event → Buffer
  | [] => buffer
  | .put value :: rest => run (put buffer value) rest
  | .take :: rest => run (take buffer) rest

/-- A queue of at most `capacity` values, as a plain list: a put adds at the back when there is
    room, a take removes the front. This is what a channel is for. -/
def queueStep (capacity : Int) (queue : List Int64) : Event → List Int64 × Answer
  | .put value => if queue.length < capacity then (queue ++ [value], .put true) else (queue, .put false)
  | .take =>
    match queue with
    | [] => ([], .took none)
    | first :: rest => (rest, .took (some first))

/-- What the queue answers to each event of a list. -/
def queueAnswers (capacity : Int) (queue : List Int64) : List Event → List Answer
  | [] => []
  | event :: rest =>
    (queueStep capacity queue event).2 :: queueAnswers capacity (queueStep capacity queue event).1 rest

/-- What every buffer that a channel can reach looks like (`reachable_buffer_in_range`): a capacity that
    `channel_create` allows, a front cell inside the buffer, a count between nothing and the capacity, and the
    back cell `count` cells on from the front, round the end. -/
def InRange (buffer : Buffer) : Prop :=
  1 ≤ buffer.capacity.toInt ∧ buffer.capacity.toInt ≤ 2147483647 ∧
  0 ≤ buffer.head.toInt ∧ buffer.head.toInt < buffer.capacity.toInt ∧
  0 ≤ buffer.count.toInt ∧ buffer.count.toInt ≤ buffer.capacity.toInt ∧
  buffer.tail.toInt = (if buffer.capacity.toInt ≤ buffer.head.toInt + buffer.count.toInt
    then buffer.head.toInt + buffer.count.toInt - buffer.capacity.toInt else buffer.head.toInt + buffer.count.toInt)

/-- The values a buffer holds, the one that has waited longest first: `count` cells from the front, round the end. -/
def contents (buffer : Buffer) : List Int64 :=
  (List.range buffer.count.toInt.toNat).map fun (waited : Nat) =>
    buffer.cells (Int64.ofInt (if buffer.capacity.toInt ≤ buffer.head.toInt + (waited : Int)
      then buffer.head.toInt + (waited : Int) - buffer.capacity.toInt else buffer.head.toInt + (waited : Int)))

-- ============================================================================
-- What each rule answers, as numbers
-- ============================================================================

private theorem most : (2147483647 : Int64).toInt = 2147483647 := by decide
private theorem eight : (8 : Int64).toInt = 8 := by decide

/-- `n` cells on from the start of the buffer, round its end once. -/
def wrap (capacity n : Int) : Int := if capacity ≤ n then n - capacity else n

private theorem wrap_cases (capacity n : Int) :
    (capacity ≤ n ∧ wrap capacity n = n - capacity) ∨ (n < capacity ∧ wrap capacity n = n) := by
  unfold wrap
  by_cases past : capacity ≤ n
  · left; simp [past]
  · right; simp [past]; omega

private theorem capacity_iff (capacity : Int64) :
    capacityOk capacity = true ↔ 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647 := by
  simp [capacityOk, capacityMax, Int64.le_iff_toInt_le, one_toInt, most]

private theorem room_iff (buffer : Buffer) :
    accepts buffer = true ↔ buffer.count.toInt < buffer.capacity.toInt := by
  simp [accepts, hasRoom, Int64.lt_iff_toInt_lt]

private theorem value_iff (buffer : Buffer) : nonEmpty buffer = true ↔ 0 < buffer.count.toInt := by
  simp [nonEmpty, hasValue, Int64.lt_iff_toInt_lt, zero_toInt]

private theorem slot_after {slot capacity : Int64} (inside : slot.toInt < capacity.toInt) :
    (slotAfter slot capacity).toInt = wrap capacity.toInt (slot.toInt + 1) := by
  have range := fits capacity
  have low := fits slot
  unfold Fits at range low
  have sum : (slot + 1).toInt = slot.toInt + 1 := by
    rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]
  have cases := wrap_cases capacity.toInt (slot.toInt + 1)
  unfold slotAfter
  by_cases past : slot + 1 ≥ capacity
  · have over := past
    rw [ge_iff_le, Int64.le_iff_toInt_le, sum] at over
    simp [past, zero_toInt]; omega
  · have under := past
    rw [ge_iff_le, Int64.le_iff_toInt_le, sum] at under
    simp [past, sum]; omega

-- ============================================================================
-- The buffer holds a queue
-- ============================================================================

/-- The buffer holds exactly the values of `queue`, front first, from `head` on. -/
@[reducible] private def Holds (buffer : Buffer) (queue : List Int64) : Prop :=
  (1 ≤ buffer.capacity.toInt ∧ buffer.capacity.toInt ≤ 2147483647) ∧
  (0 ≤ buffer.head.toInt ∧ buffer.head.toInt < buffer.capacity.toInt) ∧
  buffer.count.toInt = queue.length ∧
  (queue.length : Int) ≤ buffer.capacity.toInt ∧
  buffer.tail.toInt = wrap buffer.capacity.toInt (buffer.head.toInt + queue.length) ∧
  ∀ (at_ : Nat) (slot : Int64), at_ < queue.length →
    slot.toInt = wrap buffer.capacity.toInt (buffer.head.toInt + at_) → queue[at_]? = some (buffer.cells slot)

private theorem holds_fresh {capacity : Int64} (range : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64) :
    Holds (fresh capacity cells) [] := by
  have cases := wrap_cases capacity.toInt 0
  refine ⟨range, ?_, ?_, ?_, ?_, ?_⟩ <;> simp [fresh, zero_toInt] <;> omega

private theorem put_keeps {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue) (value : Int64) :
    Holds (put buffer value) (queueStep buffer.capacity.toInt queue (.put value)).1 ∧
      Answer.put (accepts buffer) = (queueStep buffer.capacity.toInt queue (.put value)).2 := by
  obtain ⟨capacity, head, count, fits, tail, cells⟩ := inv
  have last := wrap_cases buffer.capacity.toInt (buffer.head.toInt + queue.length)
  by_cases room : (queue.length : Int) < buffer.capacity.toInt
  · have yes : accepts buffer = true := (room_iff _).mpr (by omega)
    have next := slot_after (slot := buffer.tail) (capacity := buffer.capacity) (by omega)
    have after := wrap_cases buffer.capacity.toInt (buffer.tail.toInt + 1)
    have newLast := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (queue.length + 1 : Nat))
    have more : (buffer.count + 1).toInt = buffer.count.toInt + 1 := by
      rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]
    refine ⟨⟨?_, ?_, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simpa [put, yes] using capacity
    · simpa [put, yes] using head
    · simp [put, yes, queueStep, room, more, count]
    · simp [put, yes, queueStep, room]; omega
    · simp only [put, yes, if_true, queueStep, room, List.length_append, List.length_singleton]
      rw [next]; omega
    · intro at_ slot inside names
      simp only [queueStep, room, if_true, List.length_append, List.length_singleton] at inside
      simp only [put, yes, if_true] at names
      have here := wrap_cases buffer.capacity.toInt (buffer.head.toInt + at_)
      simp only [put, yes, if_true, queueStep, room, stored]
      by_cases old : at_ < queue.length
      · have other : slot ≠ buffer.tail := fun same => by rw [same] at names; omega
        rw [List.getElem?_append_left old]
        simp [other, cells at_ slot old names]
      · have same : slot = buffer.tail := eq_toInt.mpr (by
          have : at_ = queue.length := by omega
          rw [this] at names; omega)
        have this : at_ = queue.length := by omega
        simp [same, this]
    · simp [queueStep, room, yes]
  · have no : accepts buffer = false :=
      Bool.eq_false_iff.mpr fun yes => by have := (room_iff _).mp yes; omega
    refine ⟨?_, ?_⟩
    · simpa [put, no, queueStep, room] using ⟨capacity, head, count, fits, tail, cells⟩
    · simp [queueStep, room, no]

private theorem take_keeps {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue) :
    Holds (take buffer) (queueStep buffer.capacity.toInt queue .take).1 ∧
      Answer.took (if nonEmpty buffer then some (front buffer) else none)
        = (queueStep buffer.capacity.toInt queue .take).2 := by
  cases queue with
  | nil =>
    have no : nonEmpty buffer = false :=
      Bool.eq_false_iff.mpr fun yes => by
        have := (value_iff _).mp yes; have count := inv.2.2.1; simp at count; omega
    refine ⟨?_, ?_⟩
    · simpa [take, no, queueStep] using inv
    · simp [queueStep, no]
  | cons first rest =>
    obtain ⟨capacity, head, count, fits, tail, cells⟩ := inv
    simp only [List.length_cons] at count fits tail
    have yes : nonEmpty buffer = true := (value_iff _).mpr (by omega)
    have next := slot_after (slot := buffer.head) (capacity := buffer.capacity) head.2
    have after := wrap_cases buffer.capacity.toInt (buffer.head.toInt + 1)
    have last := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (rest.length + 1 : Nat))
    have newLast := wrap_cases buffer.capacity.toInt
      ((slotAfter buffer.head buffer.capacity).toInt + (rest.length : Nat))
    have fewer : (buffer.count - 1).toInt = buffer.count.toInt - 1 := by
      rw [toInt_sub (by unfold Fits; rw [one_toInt]; omega), one_toInt]
    have front_ := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (0 : Nat))
    refine ⟨⟨?_, ?_, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simpa [take, yes] using capacity
    · simp only [take, yes, if_true]; omega
    · simp only [take, yes, if_true, queueStep, fewer]; omega
    · simp only [take, yes, if_true, queueStep]; omega
    · simp only [take, yes, if_true, queueStep]; omega
    · intro at_ slot inside names
      simp only [queueStep] at inside
      simp only [take, yes, if_true] at names
      have here := wrap_cases buffer.capacity.toInt ((slotAfter buffer.head buffer.capacity).toInt + at_)
      have there := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (at_ + 1 : Nat))
      have found := cells (at_ + 1) slot (by simp; omega) (by omega)
      simpa [take, yes, queueStep] using found
    · have found := cells 0 buffer.head (by simp) (by omega)
      simp at found
      simp [queueStep, yes, front, found]

private theorem put_capacity (buffer : Buffer) (value : Int64) : (put buffer value).capacity = buffer.capacity := by
  unfold put; split <;> rfl

private theorem take_capacity (buffer : Buffer) : (take buffer).capacity = buffer.capacity := by
  unfold take; split <;> rfl

private theorem answers_agree {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue)
    (events : List Event) : answers buffer events = queueAnswers buffer.capacity.toInt queue events := by
  induction events generalizing buffer queue with
  | nil => rfl
  | cons event rest more =>
    cases event with
    | put value =>
      obtain ⟨kept, same⟩ := put_keeps inv value
      simp only [answers, queueAnswers]
      rw [same, more kept, put_capacity]
    | take =>
      obtain ⟨kept, same⟩ := take_keeps inv
      simp only [answers, queueAnswers]
      rw [same, more kept, take_capacity]

private theorem run_holds {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue)
    (events : List Event) : ∃ after, Holds (run buffer events) after ∧ (run buffer events).capacity = buffer.capacity := by
  induction events generalizing buffer queue with
  | nil => exact ⟨queue, inv, rfl⟩
  | cons event rest more =>
    cases event with
    | put value =>
      obtain ⟨after, kept, same⟩ := more (put_keeps inv value).1
      exact ⟨after, kept, same.trans (put_capacity buffer value)⟩
    | take =>
      obtain ⟨after, kept, same⟩ := more (take_keeps inv).1
      exact ⟨after, kept, same.trans (take_capacity buffer)⟩

private theorem back (n : Int) (inside : -2 ^ 63 ≤ n ∧ n < 2 ^ 63) : (Int64.ofInt n).toInt = n := by
  rw [Int64.toInt_ofInt, bmod_fits (by unfold Fits; omega)]

private theorem contents_length (buffer : Buffer) : (contents buffer).length = buffer.count.toInt.toNat := by
  unfold contents; rw [List.length_map, List.length_range]

private theorem contents_at (buffer : Buffer) (at_ : Nat) (inside : at_ < buffer.count.toInt.toNat) :
    (contents buffer)[at_]? =
      some (buffer.cells (Int64.ofInt (wrap buffer.capacity.toInt (buffer.head.toInt + at_)))) := by
  unfold contents wrap; rw [List.getElem?_map, List.getElem?_range inside]; rfl

private theorem holds_contents {buffer : Buffer} (range : InRange buffer) : Holds buffer (contents buffer) := by
  obtain ⟨c1, c2, h1, h2, n1, n2, tail⟩ := range
  have size := contents_length buffer
  refine ⟨⟨c1, c2⟩, ⟨h1, h2⟩, by rw [size]; omega, by rw [size]; omega, ?_, ?_⟩
  · rw [size, tail, wrap]; simp only [Int.toNat_of_nonneg n1]
  · intro at_ slot inside names
    rw [size] at inside
    have same : slot = Int64.ofInt (wrap buffer.capacity.toInt (buffer.head.toInt + at_)) := by
      rw [← names]; exact (Int64.ofInt_toInt slot).symm
    rw [same]; exact contents_at buffer at_ inside

private theorem holds_unique {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue) :
    InRange buffer ∧ contents buffer = queue := by
  obtain ⟨capacity, head, count, fits, tail, cells⟩ := inv
  refine ⟨⟨capacity.1, capacity.2, head.1, head.2, by omega, by omega, by rw [tail, count, wrap]⟩, ?_⟩
  have size : (contents buffer).length = queue.length := by rw [contents_length, count]; omega
  apply List.ext_getElem? 
  intro at_
  by_cases inside : at_ < queue.length
  · have here := wrap_cases buffer.capacity.toInt (buffer.head.toInt + at_)
    have found := cells at_ (Int64.ofInt (wrap buffer.capacity.toInt (buffer.head.toInt + at_))) inside
      (back _ (by omega))
    rw [found]
    have mine : at_ < buffer.count.toInt.toNat := by omega
    exact contents_at buffer at_ mine
  · rw [List.getElem?_eq_none (by omega), List.getElem?_eq_none (by omega)]

-- ============================================================================
-- What a channel's buffer is for
-- ============================================================================

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create (it makes no channel when `capacityOk` says no, and buffer_holds_every_cell says when that is)
    A channel is a first-in, first-out queue of at most `capacity` values. Whatever puts and takes
    reach a new channel's buffer, in whatever order, it answers each one exactly as that queue
    does: a put goes in when fewer than `capacity` values wait and is refused otherwise, and a take
    gets the value that has waited longest, or nothing when none waits.
    If this is false: a channel loses a value, hands one out twice, hands values out in another
    order than they were sent, overwrites a value that was not received yet, hands out a value
    that was never sent, or refuses a value while it has room. -/
theorem channel_is_a_queue (capacity : Int64) (ok : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64)
    (events : List Event) :
    answers (fresh capacity cells) events = queueAnswers capacity.toInt [] events :=
  answers_agree (holds_fresh ok cells) events

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create (it makes no channel when `capacityOk` says no, and buffer_holds_every_cell says when that is)
    Whatever puts and takes reach a new channel's buffer, the cell the next value comes from, which
    `front` reads, and the cell the next value goes to, which `put` writes, are cells of the buffer,
    the count is between nothing and the capacity, and the capacity is the one it was made with.
    If this is false: a put writes outside the buffer's memory, a take reads outside it, or the
    buffer forgets how large it is. -/
theorem every_cell_inside_buffer (capacity : Int64) (ok : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64)
    (events : List Event) :
    (0 ≤ (run (fresh capacity cells) events).head.toInt
      ∧ (run (fresh capacity cells) events).head.toInt < capacity.toInt) ∧
    (0 ≤ (run (fresh capacity cells) events).tail.toInt
      ∧ (run (fresh capacity cells) events).tail.toInt < capacity.toInt) ∧
    (0 ≤ (run (fresh capacity cells) events).count.toInt
      ∧ (run (fresh capacity cells) events).count.toInt ≤ capacity.toInt) ∧
    (run (fresh capacity cells) events).capacity = capacity ∧ capacity.toInt ≤ 2147483647 := by
  obtain ⟨queue, ⟨size, head, count, fits, tail, _⟩, same⟩ := run_holds (holds_fresh ok cells) events
  have same : (run (fresh capacity cells) events).capacity = capacity := same
  rw [same] at size head fits tail
  have last := wrap_cases capacity.toInt ((run (fresh capacity cells) events).head.toInt + queue.length)
  refine ⟨head, ?_, ?_, same, size.2⟩ <;> omega

/-- A channel is made exactly when its capacity is at least 1 and fits the C `int` that the buffer counts in. The bytes that
    are then asked of the allocator are eight for each value, with no wrap. For any other capacity the number wraps, and no
    channel is made.
    If this is false: the buffer is smaller than the cells that puts write to, or a program can't make a channel of a size
    that it can use. -/
theorem buffer_holds_every_cell (capacity : Int64) :
    (capacityOk capacity = true ↔ 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) ∧
      (bufferBytes capacity).toInt =
        (if 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647 then 8 * capacity.toInt
          else (8 * capacity.toInt).bmod (2 ^ 64)) := by
  refine ⟨capacity_iff capacity, ?_⟩
  unfold bufferBytes
  split
  · rw [toInt_mul (by unfold Fits; rw [eight]; omega), eight]; omega
  · rw [Int64.toInt_mul, eight, Int.mul_comm]

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create (it makes no channel when `capacityOk` says no, and buffer_holds_every_cell says when that is)
    Whatever puts and takes reach a new channel's buffer, it stays in range: the back cell is `count` cells on from
    the front, round the end, and nothing else is ever stored in its numbers.
    If this is false: the buffer's numbers drift apart, and a later put overwrites a value that waits or a later
    take reads a cell that holds none. -/
theorem reachable_buffer_in_range (capacity : Int64) (ok : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64)
    (events : List Event) : InRange (run (fresh capacity cells) events) := by
  obtain ⟨queue, inv, _⟩ := run_holds (holds_fresh ok cells) events
  exact (holds_unique inv).1

/-- Given range: reachable_buffer_in_range
    One put, from any buffer a channel can reach: it is accepted exactly when fewer values wait than the capacity,
    it then adds its value behind every value that waits and changes none of them, and otherwise it changes nothing
    that waits. The buffer stays in range.
    If this is false: a put is refused while there is room or accepted when there is none, lands anywhere but at
    the back, or damages a value that waits. -/
theorem put_adds_at_the_back (buffer : Buffer) (value : Int64) (range : InRange buffer) :
    InRange (put buffer value) ∧
      accepts buffer = decide (buffer.count.toInt < buffer.capacity.toInt) ∧
      contents (put buffer value) =
        (if buffer.count.toInt < buffer.capacity.toInt then contents buffer ++ [value] else contents buffer) := by
  have inv := holds_contents range
  obtain ⟨kept, _⟩ := put_keeps inv value
  obtain ⟨after, same⟩ := holds_unique kept
  have size : ((contents buffer).length : Int) = buffer.count.toInt := by
    rw [contents_length]; exact Int.toNat_of_nonneg range.2.2.2.2.1
  refine ⟨after, ?_, ?_⟩
  · by_cases room : buffer.count.toInt < buffer.capacity.toInt
    · simp [room, (room_iff buffer).mpr room]
    · have no : accepts buffer = false := Bool.eq_false_iff.mpr fun yes => room ((room_iff buffer).mp yes)
      simp [room, no]
  · rw [same]; simp only [queueStep, size]
    split <;> rfl

/-- Given range: reachable_buffer_in_range
    One take, from any buffer a channel can reach: it gets a value exactly when one waits, that value is the one
    that has waited longest, and what is left is every other value in the same order. The buffer stays in range.
    If this is false: a take gets a value from an empty buffer or none from one that holds some, gets a value out
    of turn, or loses or reorders the values that stay. -/
theorem take_removes_the_front (buffer : Buffer) (range : InRange buffer) :
    InRange (take buffer) ∧
      nonEmpty buffer = decide (0 < buffer.count.toInt) ∧
      contents buffer = (if 0 < buffer.count.toInt then front buffer :: contents (take buffer) else []) ∧
      (buffer.count.toInt = 0 → contents (take buffer) = []) := by
  have inv := holds_contents range
  obtain ⟨kept, answer⟩ := take_keeps inv
  obtain ⟨after, same⟩ := holds_unique kept
  have size : ((contents buffer).length : Int) = buffer.count.toInt := by
    rw [contents_length]; exact Int.toNat_of_nonneg range.2.2.2.2.1
  refine ⟨after, ?_, ?_, ?_⟩
  · by_cases some : 0 < buffer.count.toInt
    · simp [some, (value_iff buffer).mpr some]
    · have no : nonEmpty buffer = false := Bool.eq_false_iff.mpr fun yes => some ((value_iff buffer).mp yes)
      simp [some, no]
  · cases held : contents buffer with
    | nil => rw [held] at size; simp at size; simp [← size]
    | cons first rest =>
      rw [held] at size answer same
      simp only [List.length_cons] at size
      have some : 0 < buffer.count.toInt := by omega
      simp only [queueStep, (value_iff buffer).mpr some, if_true] at answer same
      have got : front buffer = first := by injection answer with eq; injection eq
      simp [some, got, same]
  · intro none
    cases held : contents buffer with
    | nil => rw [held] at same; simpa [queueStep] using same
    | cons first rest => rw [held] at size; simp only [List.length_cons] at size; omega

end runtime.ChannelRulesProofs
