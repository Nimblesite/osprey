import list_rules
import Int64Facts

/-!
  What the list runtime's pure decisions answer, for every input
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [MEM-OWNERSHIP-STATIC-SHARING]). This file imports
  `src/toolchain/compiler/runtime/list_rules.lean`, the one that the runtime's build writes
  `list_rules_gen.h` from, so a wrong rule there fails here. `make _test_list_rules_proofs` checks it.

  Proved, of the Lean definitions: what sharing takes away, what an append leaves its own list, that a
  flat list's next capacity is larger and fits 32 bits, that a slice bound lies inside the list, that
  an in-place join stays inside the buffer, and that a run of a chunk stays inside the chunk and the list.

  Not proved here:
  - the generator. The C is written from these definitions by `osprey-lean`, which is not proved;
  - the C compiler, and that C's `int64_t` and `bool` behave as Lean's `Int64` and `Bool`;
  - that `list_runtime.c` calls each rule with the facts its parameters are named for, or does
    what the rule allows and nothing more.
  Trusted: Lean.
-/

namespace runtime.ListRulesProofs

open runtime.ListRules
open Int64Facts

private theorem two : (2 : Int64).toInt = 2 := by decide
private theorem leaf : (32 : Int64).toInt = 32 := by decide

/-- If false: after a list is shared, one holder's append changes what the other holder reads.

    After a share, no rule allows a write in place. -/
theorem share_revokes_every_write (own : Int64) (a b c d e : Bool) (m n k j : Int64) :
    canFillTail a b c (ownAfterShare own) m = false ∧
    canAppendChunk a b c (ownAfterShare own) m = false ∧
    canFillFront a b c (ownAfterShare own) d e = false ∧
    canFillFlat a b c (ownAfterShare own) m n = false ∧
    canDropFlatInPlace a b c (ownAfterShare own) m n = false ∧
    canConcatFlatInPlace a b c (ownAfterShare own) m n k j = 0 := by
  have none : (ownAfterShare own == ownSpine) = false := by
    show ((0 : Int64) == 3) = false; decide
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · simp [canFillTail, ownAfterShare, ownShared, ownTail]
  · simp [canAppendChunk, none]
  · cases e <;> simp [canFillFront, ownAfterShare, ownShared, ownTail, ownFront] <;> intros <;> decide
  · simp [canFillFlat, none]
  · simp [canDropFlatInPlace, none]
  · simp [canConcatFlatInPlace, none]

/-- If false: every append copies, so building a list in a loop gets slow, or a full leaf is written past its end.

    The fast path is reachable: the header an append makes may fill its own tail exactly
    while the tail has a free slot. A rule that always refused would fail this. -/
theorem append_then_fills_until_full (wasEmpty tailFull : Bool) (tailCount : Int64) :
    canFillTail true true true (ownAfterAppend wasEmpty tailFull) tailCount = true ↔
      tailCount.toInt < 32 := by
  cases wasEmpty <;> cases tailFull <;>
    simp [canFillTail, ownAfterAppend, ownSpine, ownTail, branch, Int64.lt_iff_toInt_lt, leaf] <;>
    decide

/-- If false: an append after a copy changes the tree the original list still reads.

    An append that did not start a list or fill its tail never earns the right to hang chunks. -/
theorem partial_append_never_hangs_chunks (a b c : Bool) (tailCount : Int64) :
    canAppendChunk a b c (ownAfterAppend false false) tailCount = false := by
  have none : (ownAfterAppend false false == ownSpine) = false := by decide
  simp [canAppendChunk, none]

private theorem quad : (4096 : Int64).toInt = 4096 := by decide
private theorem most : (1073741823 : Int64).toInt = 1073741823 := by decide
private theorem first : (64 : Int64).toInt = 64 := by decide
private theorem four : (4 : Int64).toInt = 4 := by decide

/-- If false: a growing list reserves the wrong amount of memory.

    The next capacity of a flat list: 64 for none, four times a small one, twice a large
    one, and 0, which is "do not grow", past the largest that may double. -/
private theorem next_cap_exact (cap : Int64) :
    (flatNextCap cap).toInt =
      if cap.toInt ≤ 0 then 64
      else if cap.toInt < 4096 then 4 * cap.toInt
      else if cap.toInt ≤ 1073741823 then 2 * cap.toInt
      else 0 := by
  have range := fits cap
  unfold Fits at range
  unfold flatNextCap flatInitCap flatQuadLimit flatMaxCap
  simp only [Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, zero_toInt, quad, most]
  split
  · exact first
  split
  · rw [toInt_mul (by unfold Fits; rw [four]; omega), four]; omega
  split
  · rw [toInt_mul (by unfold Fits; rw [two]; omega), two]; omega
  · exact zero_toInt

/-- If false: a list "grows" to a buffer that is no bigger and the next append writes outside it, its size overflows 32
    bits, or a list that still has room to grow is refused.

    A capacity grows, to a count that fits 32 signed bits, until doubling it no longer would; from there on, and only
    there, the answer is 0, which is "do not grow". -/
theorem next_cap_grows_and_fits (cap : Int64) :
    (max 0 cap.toInt < (flatNextCap cap).toInt ∧ (flatNextCap cap).toInt < 2 ^ 31) ∨
      ((flatNextCap cap).toInt = 0 ∧ 2 ^ 31 ≤ 2 * cap.toInt) := by
  rw [next_cap_exact]
  split
  · omega
  split
  · omega
  split <;> omega

/-- If false: taking a slice of a list gives the wrong elements.

    A slice bound is the index when it lies inside the list, and otherwise the nearer end. -/
private theorem slice_bound_exact (index length : Int64) :
    (sliceBound index length).toInt =
      if index.toInt < 0 then 0
      else if index.toInt ≤ length.toInt then index.toInt
      else if length.toInt < 0 then 0 else length.toInt := by
  unfold sliceBound
  simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt]
  split
  · exact zero_toInt
  split
  · rfl
  split
  · exact zero_toInt
  · rfl

/-- If false: taking a slice with a negative or huge bound reads outside the list, or a slice has other elements than the
    ones that were asked for.

    A slice bound is never negative and never past the list's end, whatever the two words are, and it is the nearest such
    place to the index: it lies between the index and the end of the first `n` elements, for every `n`. -/
theorem slice_bound_inside (index length : Int64) (n : Nat) :
    (0 ≤ (sliceBound index length).toInt ∧ (sliceBound index length).toInt ≤ max 0 length.toInt) ∧
      min index.toInt (min n (max 0 length.toInt)) ≤ (sliceBound index length).toInt ∧
      (sliceBound index length).toInt ≤ max index.toInt (min n (max 0 length.toInt)) := by
  rw [slice_bound_exact]
  split
  · omega
  split
  · omega
  split <;> omega

/-- If false: joining two lists in place writes past the end of the first list's memory, or a list that has the room and
    one owner is copied at every join.

    A flat list takes `bLen` more elements in place only for its owner, and then they fit:
    after the last element when the answer is 1, and after moving the elements to the
    start of the buffer when it is 2, which happens only when they don't fit after the last one. The answer is 0, which
    is "copy", for no other reason. The sums are exact integers, not wrapped words. -/
theorem concat_flat_stays_inside (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int64) :
    let answer := canConcatFlatInPlace sameMade isScalar isFlat own offset len cap bLen
    (answer = 0 ∨ answer = 1 ∨ answer = 2) ∧
    (answer ≠ 0 ↔ sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
      0 < bLen.toInt ∧ 0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧
      offset.toInt + len.toInt ≤ cap.toInt ∧ len.toInt + bLen.toInt ≤ cap.toInt) ∧
    (answer ≠ 0 → (answer = 1 ↔ offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt)) := by
  have ro := fits offset; have rl := fits len; have rc := fits cap; have rb := fits bLen
  unfold Fits at ro rl rc rb
  unfold canConcatFlatInPlace ownSpine
  simp only
  split
  next allowed =>
    simp only [Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq, Int64.le_iff_toInt_le,
      Int64.lt_iff_toInt_lt, zero_toInt, ge_iff_le, gt_iff_lt] at allowed
    obtain ⟨⟨⟨⟨⟨hm, hs⟩, hf⟩, ho⟩, hb⟩, ⟨⟨⟨⟨hc, hoff⟩, hle⟩, hlen⟩, hin⟩⟩ := allowed
    have span : (cap - offset).toInt = cap.toInt - offset.toInt := toInt_sub (by unfold Fits; omega)
    rw [span] at hin
    have room : (cap - len).toInt = cap.toInt - len.toInt := toInt_sub (by unfold Fits; omega)
    have spare : (cap - len - offset).toInt = cap.toInt - len.toInt - offset.toInt := by
      rw [toInt_sub (by unfold Fits; rw [room]; omega), room]
    simp only [Int64.le_iff_toInt_le, spare, room]
    split
    · exact ⟨by decide, ⟨fun _ => ⟨hm, hs, hf, ho, hb, hoff, hlen, by omega, by omega⟩, fun _ => by decide⟩,
        fun _ => ⟨fun _ => by omega, fun _ => rfl⟩⟩
    split
    · exact ⟨by decide, ⟨fun _ => ⟨hm, hs, hf, ho, hb, hoff, hlen, by omega, by omega⟩, fun _ => by decide⟩,
        fun _ => ⟨fun h => absurd h (by decide), fun _ => by omega⟩⟩
    · exact ⟨by decide, ⟨fun h => absurd rfl h, fun h => by omega⟩, fun h => absurd rfl h⟩
  next refused =>
    refine ⟨by decide, ⟨fun h => absurd rfl h, fun h => absurd ?_ refused⟩, fun h => absurd rfl h⟩
    obtain ⟨hm, hs, hf, ho, hb, hoff, hlen, hin, _⟩ := h
    have span : (cap - offset).toInt = cap.toInt - offset.toInt := toInt_sub (by unfold Fits; omega)
    simp only [Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt,
      zero_toInt, ge_iff_le, gt_iff_lt, span]
    exact ⟨⟨⟨⟨⟨hm, hs⟩, hf⟩, ho⟩, hb⟩, ⟨⟨⟨⟨by omega, hoff⟩, by omega⟩, hlen⟩, by omega⟩⟩

/-- If false: a program looping over a long list reads past the chunk it holds, and gets another object's bytes or
    crashes, or is told an element is there when it is not.

    Nothing is assumed about the header: `readable` is the test `osprey_list_read_chunk` makes before it takes a run,
    and `tail` may be any word, as `chunk_of` may compute it from a damaged count. Not claimed: that the leaf the
    tree returns holds the list's elements.

    The run of a tree chunk that `osprey_list_read_chunk` hands a loop holds the element asked for, and lies inside
    both the list and the 32-slot chunk. That chunk starts at the tail, or where the tree has one: at a multiple of 32. -/
theorem chunk_run_holds (i length offset tail : Int64) (readable : chunkReadable i length offset = true) :
    let j := offset + i
    let stop := offset + length
    let first := chunkStart j tail
    j.toInt = offset.toInt + i.toInt ∧ stop.toInt = offset.toInt + length.toInt ∧
    (first.toInt = tail.toInt ∨ first.toInt % 32 = 0) ∧
    0 ≤ (chunkFrom first offset).toInt ∧ offset.toInt ≤ (chunkFrom first offset).toInt ∧
    first.toInt ≤ (chunkFrom first offset).toInt ∧ (chunkFrom first offset).toInt ≤ j.toInt ∧
    j.toInt < (chunkTo first stop).toInt ∧ (chunkTo first stop).toInt ≤ stop.toInt ∧
    (chunkTo first stop).toInt ≤ first.toInt + 32 := by
  intro j stop first
  have lim : chunkLimit.toInt = 2305843009213693952 := by decide
  unfold chunkReadable at readable
  simp only [Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt,
    zero_toInt, lim] at readable
  obtain ⟨⟨⟨⟨iLow, iHigh⟩, lenHigh⟩, offLow⟩, offHigh⟩ := readable
  have atj : j.toInt = offset.toInt + i.toInt := toInt_add (by unfold Fits; omega)
  have atStop : stop.toInt = offset.toInt + length.toInt := toInt_add (by unfold Fits; omega)
  have q : (j / 32).toInt = j.toInt / 32 := by
    rw [toInt_div (by rw [leaf]; decide), leaf, Int.tdiv_eq_ediv_of_nonneg (by omega)]
  have block : (j / 32 * 32).toInt = j.toInt / 32 * 32 := by
    rw [toInt_mul (by unfold Fits; rw [q, leaf]; omega), q, leaf]
  have inChunk : (first.toInt = tail.toInt ∨ first.toInt % 32 = 0) ∧
      0 ≤ first.toInt ∧ first.toInt ≤ j.toInt ∧ j.toInt < first.toInt + 32 := by
    show ((chunkStart j tail).toInt = tail.toInt ∨ (chunkStart j tail).toInt % 32 = 0) ∧ 0 ≤ (chunkStart j tail).toInt ∧ (chunkStart j tail).toInt ≤ j.toInt ∧
      j.toInt < (chunkStart j tail).toInt + 32
    unfold chunkStart branch
    split
    · rw [block]; omega
    rename_i tailLow
    rw [Int64.lt_iff_toInt_lt, zero_toInt] at tailLow
    split
    · rw [block]; omega
    rename_i past
    rw [Int64.lt_iff_toInt_lt] at past
    have gap : (j - tail).toInt = j.toInt - tail.toInt := toInt_sub (by unfold Fits; omega)
    split <;> rename_i near <;> rw [Int64.lt_iff_toInt_lt, gap, leaf] at near
    · omega
    · rw [block]; omega
  obtain ⟨begins, firstLow, leafLow, leafHigh⟩ := inChunk
  have left : (stop - first).toInt = stop.toInt - first.toInt := toInt_sub (by unfold Fits; omega)
  have next : (first + 32).toInt = first.toInt + 32 := by
    rw [toInt_add (by unfold Fits; rw [leaf]; omega), leaf]
  have fromOk : offset.toInt ≤ (chunkFrom first offset).toInt ∧ first.toInt ≤ (chunkFrom first offset).toInt ∧
      (chunkFrom first offset).toInt ≤ j.toInt := by
    unfold chunkFrom
    split <;> rename_i h <;> rw [gt_iff_lt, Int64.lt_iff_toInt_lt] at h <;> omega
  have toOk : j.toInt < (chunkTo first stop).toInt ∧ (chunkTo first stop).toInt ≤ stop.toInt ∧
      (chunkTo first stop).toInt ≤ first.toInt + 32 := by
    unfold chunkTo branch
    split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, left, leaf] at h
    · omega
    · rw [next]; omega
  exact ⟨atj, atStop, begins, by omega, fromOk.1, fromOk.2.1, fromOk.2.2, toOk.1, toOk.2.1, toOk.2.2⟩

end runtime.ListRulesProofs
