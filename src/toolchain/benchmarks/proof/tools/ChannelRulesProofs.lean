/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import channel_rules
import Int64Facts

/-!
  A channel's buffer answers as a first-in, first-out queue of at most `capacity` values does
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [CONCURRENCY-CHANNEL]).

  Every decision is a shipped rule of `channel_rules.lean`, the file the runtime's C is written
  from: whether a value may go in or come out, which cell it goes to or comes from, and the
  buffer's numbers afterwards. `step` below does nothing but that: it loads the numbers, calls the
  rules and stores every answer. The theorems hold for EVERY list of puts and takes, so they assume
  nothing about when the C puts or takes: a put into a full buffer and a take from an empty one are
  among the lists. A wrong rule fails here. `make _test_channel_rules_proofs` checks it.

  What is NOT generated, and why not yet: the lines of `channel_put` and `channel_take` in
  `fiber_channels.h` that load and store the buffer's numbers and its cells, and that a new channel
  starts as `start`. The generator writes no array access. A proof of those lines through the
  runtime's emitted IR would close it. Waiting for room or for a value, waking, deadlines and
  `select` call these two steps and are not proved here.

  Not proved: the generator, the C compiler, and the channel's lock.
  Trusted: Lean.
-/

namespace runtime.ChannelRulesProofs

open runtime.ChannelRules
open Int64Facts

/-- A channel's buffer: its capacity, the cell the next value comes from, the cell the next value
    goes to, how many values it holds, and the value in each cell. -/
structure Buffer where
  capacity : Int64
  head : Int64
  tail : Int64
  count : Int64
  cells : Int64 → Int64

/-- The buffer of a channel that was just made. -/
def start (capacity : Int64) : Buffer :=
  { capacity := capacity, head := 0, tail := 0, count := 0, cells := fun _ => 0 }

/-- One cell written. -/
def store (cells : Int64 → Int64) (slot value : Int64) : Int64 → Int64 :=
  fun other => if other = slot then value else cells other

/-- What the runtime does to a buffer. -/
inductive Event where
  | put (value : Int64)
  | take

/-- What the runtime answers: whether the value went in, or the value that came out, if any. -/
inductive Answer where
  | put (stored : Bool)
  | took (value : Option Int64)

/-- `channel_put` and `channel_take`: load the numbers, call the rules, store every answer. -/
def step (buffer : Buffer) : Event → Buffer × Answer
  | .put value =>
    ({ capacity := buffer.capacity
       head := buffer.head
       tail := tailAfterPut buffer.tail buffer.count buffer.capacity
       count := countAfterPut buffer.count buffer.capacity
       cells := if hasRoom buffer.count buffer.capacity then store buffer.cells buffer.tail value
                else buffer.cells },
     .put (hasRoom buffer.count buffer.capacity))
  | .take =>
    ({ capacity := buffer.capacity
       head := headAfterTake buffer.head buffer.count buffer.capacity
       tail := buffer.tail
       count := countAfterTake buffer.count
       cells := buffer.cells },
     .took (if hasValue buffer.count then some (buffer.cells buffer.head) else none))

/-- What the buffer answers to each event of a list. -/
def answers (buffer : Buffer) : List Event → List Answer
  | [] => []
  | event :: rest => (step buffer event).2 :: answers (step buffer event).1 rest

/-- The buffer after a list of events. -/
def run (buffer : Buffer) : List Event → Buffer
  | [] => buffer
  | event :: rest => run (step buffer event).1 rest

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

private theorem room_iff (count capacity : Int64) : hasRoom count capacity = true ↔ count.toInt < capacity.toInt := by
  simp [hasRoom, Int64.lt_iff_toInt_lt]

private theorem value_iff (count : Int64) : hasValue count = true ↔ 0 < count.toInt := by
  simp [hasValue, Int64.lt_iff_toInt_lt, zero_toInt]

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

private theorem holds_start {capacity : Int64} (ok : capacityOk capacity = true) : Holds (start capacity) [] := by
  have range := (capacity_iff capacity).mp ok
  have cases := wrap_cases capacity.toInt 0
  refine ⟨range, ?_, ?_, ?_, ?_, ?_⟩ <;> simp [start, zero_toInt] <;> omega

private theorem put_keeps {buffer : Buffer} {queue : List Int64} (holds : Holds buffer queue) (value : Int64) :
    Holds (step buffer (.put value)).1 (queueStep buffer.capacity.toInt queue (.put value)).1 ∧
      (step buffer (.put value)).2 = (queueStep buffer.capacity.toInt queue (.put value)).2 := by
  obtain ⟨capacity, head, count, fits, tail, cells⟩ := holds
  have last := wrap_cases buffer.capacity.toInt (buffer.head.toInt + queue.length)
  by_cases room : (queue.length : Int) < buffer.capacity.toInt
  · have yes : hasRoom buffer.count buffer.capacity = true := (room_iff _ _).mpr (by omega)
    have next := slot_after (slot := buffer.tail) (capacity := buffer.capacity) (by omega)
    have after := wrap_cases buffer.capacity.toInt (buffer.tail.toInt + 1)
    have newLast := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (queue.length + 1 : Nat))
    have more : (buffer.count + 1).toInt = buffer.count.toInt + 1 := by
      rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]
    refine ⟨⟨capacity, head, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simp [step, queueStep, room, countAfterPut, yes, more, count]
    · simp [step, queueStep, room]; omega
    · simp only [step, queueStep, room, if_true, tailAfterPut, yes, List.length_append, List.length_singleton]
      rw [next]; omega
    · intro at_ slot inside names
      simp only [queueStep, room, if_true, List.length_append, List.length_singleton] at inside
      simp only [step] at names
      have here := wrap_cases buffer.capacity.toInt (buffer.head.toInt + at_)
      simp only [step, queueStep, room, if_true, yes, store]
      by_cases old : at_ < queue.length
      · have other : slot ≠ buffer.tail := fun same => by rw [same] at names; omega
        rw [List.getElem?_append_left old]
        simp [other, cells at_ slot old names]
      · have same : slot = buffer.tail := eq_toInt.mpr (by
          have : at_ = queue.length := by omega
          rw [this] at names; omega)
        have this : at_ = queue.length := by omega
        simp [same, this]
    · simp [step, queueStep, room, yes]
  · have no : hasRoom buffer.count buffer.capacity = false :=
      Bool.eq_false_iff.mpr fun yes => by have := (room_iff _ _).mp yes; omega
    refine ⟨⟨capacity, head, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simp [step, queueStep, room, countAfterPut, no, count]
    · simp [step, queueStep, room]; exact fits
    · simp [step, queueStep, room, tailAfterPut, no, tail]
    · intro at_ slot inside names
      simp only [queueStep, room, if_false] at inside ⊢
      simp only [step, no] at names ⊢
      exact cells at_ slot inside names
    · simp [step, queueStep, room, no]

private theorem take_keeps {buffer : Buffer} {queue : List Int64} (holds : Holds buffer queue) :
    Holds (step buffer .take).1 (queueStep buffer.capacity.toInt queue .take).1 ∧
      (step buffer .take).2 = (queueStep buffer.capacity.toInt queue .take).2 := by
  obtain ⟨capacity, head, count, fits, tail, cells⟩ := holds
  cases queue with
  | nil =>
    have no : hasValue buffer.count = false :=
      Bool.eq_false_iff.mpr fun yes => by have := (value_iff _).mp yes; simp at count; omega
    refine ⟨⟨capacity, ?_, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simp [step, headAfterTake, no]; exact head
    · simp [step, queueStep, countAfterTake, no]; simpa using count
    · simp [step, queueStep]; omega
    · simp [step, queueStep, headAfterTake, no]; simpa using tail
    · intro at_ slot inside; simp [queueStep] at inside
    · simp [step, queueStep, no]
  | cons first rest =>
    simp only [List.length_cons] at count fits tail
    have yes : hasValue buffer.count = true := (value_iff _).mpr (by omega)
    have next := slot_after (slot := buffer.head) (capacity := buffer.capacity) head.2
    have after := wrap_cases buffer.capacity.toInt (buffer.head.toInt + 1)
    have last := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (rest.length + 1 : Nat))
    have newLast := wrap_cases buffer.capacity.toInt
      ((slotAfter buffer.head buffer.capacity).toInt + (rest.length : Nat))
    have fewer : (buffer.count - 1).toInt = buffer.count.toInt - 1 := by
      rw [toInt_sub (by unfold Fits; rw [one_toInt]; omega), one_toInt]
    have front := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (0 : Nat))
    refine ⟨⟨capacity, ?_, ?_, ?_, ?_, ?_⟩, ?_⟩
    · simp only [step, headAfterTake, yes, if_true]; omega
    · simp only [step, queueStep, countAfterTake, yes, if_true, fewer]; omega
    · simp only [step, queueStep]; omega
    · simp only [step, queueStep, headAfterTake, yes, if_true]; omega
    · intro at_ slot inside names
      simp only [queueStep] at inside
      simp only [step, headAfterTake, yes, if_true] at names
      have here := wrap_cases buffer.capacity.toInt ((slotAfter buffer.head buffer.capacity).toInt + at_)
      have there := wrap_cases buffer.capacity.toInt (buffer.head.toInt + (at_ + 1 : Nat))
      have found := cells (at_ + 1) slot (by simp; omega) (by omega)
      simpa [step, queueStep] using found
    · have found := cells 0 buffer.head (by simp) (by omega)
      simp at found
      simp [step, queueStep, yes, found]

private theorem step_keeps {buffer : Buffer} {queue : List Int64} (holds : Holds buffer queue) (event : Event) :
    Holds (step buffer event).1 (queueStep buffer.capacity.toInt queue event).1 ∧
      (step buffer event).2 = (queueStep buffer.capacity.toInt queue event).2 := by
  cases event with
  | put value => exact put_keeps holds value
  | take => exact take_keeps holds

private theorem capacity_kept (buffer : Buffer) (event : Event) : (step buffer event).1.capacity = buffer.capacity := by
  cases event <;> rfl

private theorem answers_agree {buffer : Buffer} {queue : List Int64} (holds : Holds buffer queue)
    (events : List Event) : answers buffer events = queueAnswers buffer.capacity.toInt queue events := by
  induction events generalizing buffer queue with
  | nil => rfl
  | cons event rest more =>
    obtain ⟨kept, same⟩ := step_keeps holds event
    simp only [answers, queueAnswers]
    rw [same, more kept, capacity_kept]

private theorem run_holds {buffer : Buffer} {queue : List Int64} (holds : Holds buffer queue)
    (events : List Event) : ∃ after, Holds (run buffer events) after ∧ (run buffer events).capacity = buffer.capacity := by
  induction events generalizing buffer queue with
  | nil => exact ⟨queue, holds, rfl⟩
  | cons event rest more =>
    obtain ⟨after, kept, same⟩ := more (step_keeps holds event).1
    exact ⟨after, kept, same.trans (capacity_kept buffer event)⟩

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
theorem channel_is_a_queue (capacity : Int64) (ok : capacityOk capacity = true) (events : List Event) :
    answers (start capacity) events = queueAnswers capacity.toInt [] events :=
  answers_agree (holds_start ok) events

/-- Given ok: src/toolchain/compiler/runtime/fiber_channels.h#channel_create
    Whatever puts and takes reach a new channel's buffer, the cell the next value comes from and
    the cell the next value goes to are cells of the buffer, the count is between nothing and the
    capacity, and all three fit the C `int`s that hold them.
    If this is false: a put writes outside the buffer's memory, a take reads outside it, or one of
    the buffer's numbers no longer fits its field. -/
theorem every_cell_inside_buffer (capacity : Int64) (ok : capacityOk capacity = true) (events : List Event) :
    (0 ≤ (run (start capacity) events).head.toInt ∧ (run (start capacity) events).head.toInt < capacity.toInt) ∧
    (0 ≤ (run (start capacity) events).tail.toInt ∧ (run (start capacity) events).tail.toInt < capacity.toInt) ∧
    (0 ≤ (run (start capacity) events).count.toInt ∧ (run (start capacity) events).count.toInt ≤ capacity.toInt) ∧
    capacity.toInt ≤ 2147483647 := by
  obtain ⟨queue, ⟨size, head, count, fits, tail, _⟩, same⟩ := run_holds (holds_start ok) events
  have same : (run (start capacity) events).capacity = capacity := same
  rw [same] at size head fits tail
  have last := wrap_cases capacity.toInt ((run (start capacity) events).head.toInt + queue.length)
  refine ⟨head, ?_, ?_, size.2⟩ <;> omega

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
