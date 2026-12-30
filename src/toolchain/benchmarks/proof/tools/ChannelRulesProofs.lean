/- A theorem here counts once MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A theorem that does not count yet says so in its own comment ([PROOF-GUARD-KIND]). -/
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

/-- The buffer after one event. -/
def after (buffer : Buffer) : Event → Buffer
  | .put value => put buffer value
  | .take => take buffer

/-- What `channel_put` and `channel_take` answer to one event: a take has a value only when `nonEmpty` says so. -/
def answer (buffer : Buffer) : Event → Answer
  | .put _ => .put (accepts buffer)
  | .take => .took ((some (front buffer)).filter fun _ => nonEmpty buffer)

/-- The buffer after a list of events. -/
def run (buffer : Buffer) (events : List Event) : Buffer := events.foldl after buffer

/-- What is answered to each event of a list, in order. -/
def answers (buffer : Buffer) (events : List Event) : List Answer :=
  (events.foldl (fun so_far event => (after so_far.1 event, so_far.2 ++ [answer so_far.1 event])) (buffer, [])).2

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

/-- What every buffer that a channel can reach looks like (`channel_is_a_queue`): a capacity that
    `channel_create` allows, a front cell inside the buffer, a count between nothing and the capacity, and the
    back cell `count` cells on from the front, round the end. -/
def InRange (buffer : Buffer) : Prop :=
  1 ≤ buffer.capacity.toInt ∧ buffer.capacity.toInt ≤ 2147483647 ∧
  0 ≤ buffer.head.toInt ∧ buffer.head.toInt < buffer.capacity.toInt ∧
  0 ≤ buffer.count.toInt ∧ buffer.count.toInt ≤ buffer.capacity.toInt ∧
  buffer.tail.toInt = (buffer.head.toInt + buffer.count.toInt) % buffer.capacity.toInt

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

/-- Less than twice the capacity on, going round once is the remainder. -/
private theorem wrap_mod {capacity n : Int} (low : 0 ≤ n) (high : n < 2 * capacity) : n % capacity = wrap capacity n := by
  rcases wrap_cases capacity n with ⟨past, same⟩ | ⟨under, same⟩
  · rw [same, ← Int.sub_emod_right, Int.emod_eq_of_lt (by omega) (by omega)]
  · rw [same, Int.emod_eq_of_lt low under]

-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem capacity_iff (capacity : Int64) :
    capacityOk capacity = true ↔ 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647 := by
  simp [capacityOk, capacityMax, Int64.le_iff_toInt_le, one_toInt, most]

-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem room_iff (buffer : Buffer) :
    accepts buffer = true ↔ buffer.count.toInt < buffer.capacity.toInt := by
  simp [accepts, hasRoom, Int64.lt_iff_toInt_lt]

-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem value_iff (buffer : Buffer) : nonEmpty buffer = true ↔ 0 < buffer.count.toInt := by
  simp [nonEmpty, hasValue, Int64.lt_iff_toInt_lt, zero_toInt]

/-- CONSTRUCTED, NOT YET PROVEN. -/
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

-- WEAK: stays true when `fresh` always answers 2147483647 as its `capacity`.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem holds_fresh {capacity : Int64} (range : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64) :
    Holds (fresh capacity cells) [] := by
  have cases := wrap_cases capacity.toInt 0
  refine ⟨range, ?_, ?_, ?_, ?_, ?_⟩ <;> simp [fresh, zero_toInt] <;> omega

/-- CONSTRUCTED, NOT YET PROVEN. -/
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

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem take_keeps {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue) :
    Holds (take buffer) (queueStep buffer.capacity.toInt queue .take).1 ∧
      answer buffer .take = (queueStep buffer.capacity.toInt queue .take).2 := by
  cases queue with
  | nil =>
    have no : nonEmpty buffer = false :=
      Bool.eq_false_iff.mpr fun yes => by
        have := (value_iff _).mp yes; have count := inv.2.2.1; simp at count; omega
    refine ⟨?_, ?_⟩
    · simpa [take, no, queueStep] using inv
    · simp [queueStep, answer, no]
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
      simp [queueStep, answer, yes, front, found]

-- WEAK: stays true when `slotAfter` always answers 0, or when `stored` always answers 0, and when 3 other functions it speaks of are broken.
-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem put_capacity (buffer : Buffer) (value : Int64) : (put buffer value).capacity = buffer.capacity := by
  unfold put; split <;> rfl

-- WEAK: stays true when `slotAfter` always answers 0, or when `take` always answers 0 as its `count`, and when 2 other functions it speaks of are broken.
-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem take_capacity (buffer : Buffer) : (take buffer).capacity = buffer.capacity := by
  unfold take; split <;> rfl

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem answers_from (buffer : Buffer) (events : List Event) (said : List Answer) :
    (events.foldl (fun so_far event => (after so_far.1 event, so_far.2 ++ [answer so_far.1 event])) (buffer, said)).2
      = said ++ answers buffer events := by
  induction events generalizing buffer said with
  | nil => simp [answers]
  | cons event rest more =>
    unfold answers
    rw [List.foldl_cons, List.foldl_cons, more, more, List.nil_append, List.append_assoc]

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem answers_cons (buffer : Buffer) (event : Event) (rest : List Event) :
    answers buffer (event :: rest) = answer buffer event :: answers (after buffer event) rest :=
  answers_from (after buffer event) rest [answer buffer event]

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem answers_agree {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue)
    (events : List Event) : answers buffer events = queueAnswers buffer.capacity.toInt queue events := by
  induction events generalizing buffer queue with
  | nil => rfl
  | cons event rest more =>
    cases event with
    | put value =>
      obtain ⟨kept, same⟩ := put_keeps inv value
      rw [answers_cons, queueAnswers, ← same, show after buffer (.put value) = put buffer value from rfl, more kept, put_capacity]
      rfl
    | take =>
      obtain ⟨kept, same⟩ := take_keeps inv
      rw [answers_cons, queueAnswers, ← same, show after buffer .take = take buffer from rfl, more kept, take_capacity]

/-- CONSTRUCTED, NOT YET PROVEN. -/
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

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem holds_range {buffer : Buffer} {queue : List Int64} (inv : Holds buffer queue) : InRange buffer := by
  obtain ⟨capacity, head, count, fits, tail, _⟩ := inv
  exact ⟨capacity.1, capacity.2, head.1, head.2, by omega, by omega, by rw [tail, count, wrap_mod (by omega) (by omega)]⟩

-- ============================================================================
-- What a channel's buffer is for
-- ============================================================================

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create (it makes no channel when `capacityOk` says no, and buffer_holds_every_cell says when that is)
    A channel is a first-in, first-out queue of at most `capacity` values. Whatever puts and takes
    reach a new channel's buffer, in whatever order, it answers each one exactly as that queue
    does: a put goes in when fewer than `capacity` values wait and is refused otherwise, and a take
    gets the value that has waited longest, or nothing when none waits. The buffer keeps the capacity it was made with and stays
    in range: the cell that the next value comes from is one of its cells, the cell that the next one goes to is `count` cells on
    from there, round the end, and so one of them too.
    If this is false: a put writes or a take reads outside the buffer's memory, a channel loses a value, hands one out twice, hands values out in another
    order than they were sent, overwrites a value that was not received yet, hands out a value
    that was never sent, or refuses a value while it has room.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem channel_is_a_queue (capacity : Int64) (ok : 1 ≤ capacity.toInt ∧ capacity.toInt ≤ 2147483647) (cells : Int64 → Int64)
    (events : List Event) :
    answers (fresh capacity cells) events = queueAnswers capacity.toInt [] events ∧
      InRange (run (fresh capacity cells) events) ∧ (run (fresh capacity cells) events).capacity = capacity := by
  obtain ⟨_, inv, same⟩ := run_holds (holds_fresh ok cells) events
  exact ⟨answers_agree (holds_fresh ok cells) events, holds_range inv, same⟩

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

end runtime.ChannelRulesProofs
