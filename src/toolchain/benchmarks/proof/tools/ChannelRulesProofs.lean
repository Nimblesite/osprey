/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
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

/-- What the runtime answers: whether the value went in, or the value that came out, if any. -/
inductive Answer where
  | put (stored : Bool)
  | took (value : Option Int64)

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

-- ============================================================================
-- What each rule answers, as numbers
-- ============================================================================

private theorem most : (2147483647 : Int64).toInt = 2147483647 := by decide
private theorem eight : (8 : Int64).toInt = 8 := by decide

/-- `n` cells on from the start of the buffer, round its end once. -/
private def wrap (capacity n : Int) : Int := if capacity ≤ n then n - capacity else n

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

private theorem holds_fresh {capacity : Int64} (ok : capacityOk capacity = true) (cells : Int64 → Int64) :
    Holds (fresh capacity cells) [] := by
  have range := (capacity_iff capacity).mp ok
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

-- ============================================================================
-- What a channel's buffer is for
-- ============================================================================

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create
    A channel is a first-in, first-out queue of at most `capacity` values. Whatever puts and takes
    reach a new channel's buffer, in whatever order, it answers each one exactly as that queue
    does: a put goes in when fewer than `capacity` values wait and is refused otherwise, and a take
    gets the value that has waited longest, or nothing when none waits.
    If this is false: a channel loses a value, hands one out twice, hands values out in another
    order than they were sent, overwrites a value that was not received yet, hands out a value
    that was never sent, or refuses a value while it has room. -/
theorem channel_is_a_queue (capacity : Int64) (ok : capacityOk capacity = true) (cells : Int64 → Int64)
    (events : List Event) :
    answers (fresh capacity cells) events = queueAnswers capacity.toInt [] events :=
  answers_agree (holds_fresh ok cells) events

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create
    Whatever puts and takes reach a new channel's buffer, the cell the next value comes from, which
    `front` reads, and the cell the next value goes to, which `put` writes, are cells of the buffer,
    the count is between nothing and the capacity, and the capacity is the one it was made with.
    If this is false: a put writes outside the buffer's memory, a take reads outside it, or the
    buffer forgets how large it is. -/
theorem every_cell_inside_buffer (capacity : Int64) (ok : capacityOk capacity = true) (cells : Int64 → Int64)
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

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create
    The bytes asked of the allocator for a channel's buffer are exactly eight for each value of its
    capacity, with no wrap.
    If this is false: the buffer is smaller than the cells that puts write to. -/
theorem buffer_holds_every_cell (capacity : Int64) (ok : capacityOk capacity = true) :
    (bufferBytes capacity).toInt = 8 * capacity.toInt := by
  have range := (capacity_iff capacity).mp ok
  unfold bufferBytes
  rw [toInt_mul (by unfold Fits; rw [eight]; omega), eight]; omega

end runtime.ChannelRulesProofs
