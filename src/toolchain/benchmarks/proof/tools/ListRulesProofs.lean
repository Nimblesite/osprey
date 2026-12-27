import list_rules
import Int64Facts

/-!
  What the list runtime's pure decisions answer, for every input
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [MEM-OWNERSHIP-STATIC-SHARING]). This file imports
  `src/toolchain/compiler/runtime/list_rules.lean`, the one that the runtime's build writes
  `list_rules_gen.h` from, so a wrong rule there fails here. `make _test_list_rules_proofs` checks it.

  Proved, of the Lean definitions: when each rule allows a write in place, what sharing takes away,
  that a flat list's next capacity is larger and fits 32 bits, that a slice bound lies inside the
  list, and that an in-place join stays inside the buffer.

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

/-- If false: a list two parts of a program hold is still written in place, so one sees its list change under it.

    Sharing leaves no right to write, whatever was owned. -/
theorem share_owns_nothing (own : Int64) : ownAfterShare own = 0 := rfl

/-- If false: a later append writes into a leaf another list still uses, or copies a leaf it could have filled. -/
theorem append_owns (wasEmpty tailFull : Bool) :
    ownAfterAppend wasEmpty tailFull = if wasEmpty || tailFull then 3 else 2 := rfl

/-- If false: a later prepend writes into a leaf another list still uses, or copies a leaf it could have filled. -/
theorem prepend_owns (wasEmpty intoTail : Bool) :
    ownAfterPrepend wasEmpty intoTail = if wasEmpty then 3 else if intoTail then 2 else 1 := rfl

/-- If false: appending changes a list somebody else still holds, or writes past the end of its last leaf.

    The tail is written in place only by the list's maker, on the same kind of non-byte
    list, when the tail is owned and has a free slot. -/
theorem fill_tail_iff (sameMade sameKind notBytes : Bool) (own tailCount : Int64) :
    canFillTail sameMade sameKind notBytes own tailCount = true ↔
      sameMade = true ∧ sameKind = true ∧ notBytes = true ∧ 2 ≤ own.toInt ∧ tailCount.toInt < 32 := by
  simp [canFillTail, ownTail, branch, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, two, leaf, and_assoc]

/-- If false: appending changes the tree of a list somebody else still holds.

    A full tail is hung on the tree only when the whole right spine is owned. -/
theorem append_chunk_iff (sameMade sameKind notBytes : Bool) (own tailCount : Int64) :
    canAppendChunk sameMade sameKind notBytes own tailCount = true ↔
      sameMade = true ∧ sameKind = true ∧ notBytes = true ∧ own = 3 ∧ tailCount = 32 := by
  simp [canAppendChunk, ownSpine, branch, and_assoc]

/-- If false: prepending changes a list somebody else still holds, or writes where there is no room.

    The front leaf is written in place only when it is owned: as the tail when it is the
    tail, as the front otherwise. -/
theorem fill_front_iff (sameMade sameKind notBytes : Bool) (own : Int64)
    (hasFrontRoom frontIsTail : Bool) :
    canFillFront sameMade sameKind notBytes own hasFrontRoom frontIsTail = true ↔
      sameMade = true ∧ sameKind = true ∧ notBytes = true ∧ hasFrontRoom = true ∧
        (if frontIsTail then 2 ≤ own.toInt else own = 1) := by
  cases frontIsTail <;>
    simp [canFillFront, ownTail, ownFront, Int64.le_iff_toInt_le, two, and_assoc]

/-- If false: appending writes past the end of the list's memory, or changes a list somebody else holds.

    A flat list's slot `len` is written in place only by the owner of the whole list, and
    only inside its capacity. -/
theorem fill_flat_iff (sameMade isScalar isFlat : Bool) (own len cap : Int64) :
    canFillFlat sameMade isScalar isFlat own len cap = true ↔
      sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
        0 ≤ len.toInt ∧ len.toInt < cap.toInt := by
  simp [canFillFlat, ownSpine, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, zero_toInt, and_assoc]

/-- If false: dropping elements moves the start of a list past its end, or changes a list somebody else holds.

    The start of a flat list moves in place only for its owner, and stays inside it. -/
theorem drop_flat_iff (sameMade isScalar isFlat : Bool) (own n len : Int64) :
    canDropFlatInPlace sameMade isScalar isFlat own n len = true ↔
      sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
        0 ≤ n.toInt ∧ n.toInt < len.toInt := by
  simp [canDropFlatInPlace, ownSpine, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, zero_toInt,
    and_assoc]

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

/-- If false: a function that was only lent a list changes its caller's list.

    A list that this owner did not make is never written in place: every rule refuses
    when `sameMade` is false, whatever else it is told. This is what keeps a list that
    somebody else still holds unchanged. -/
theorem stranger_never_writes (b c d e : Bool) (own m n k j : Int64) :
    canFillTail false b c own m = false ∧
    canAppendChunk false b c own m = false ∧
    canFillFront false b c own d e = false ∧
    canFillFlat false b c own m n = false ∧
    canDropFlatInPlace false b c own m n = false ∧
    canConcatFlatInPlace false b c own m n k j = 0 := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · simp [canFillTail]
  · simp [canAppendChunk]
  · simp [canFillFront]
  · simp [canFillFlat]
  · simp [canDropFlatInPlace]
  · simp [canConcatFlatInPlace]

/-- If false: a byte list gets eight-byte writes, which run over its neighbouring bytes and memory.

    A byte list's leaves are never written as element leaves, whoever owns it. -/
theorem bytes_never_written_as_elements (a b d e : Bool) (own m : Int64) :
    canFillTail a b false own m = false ∧
    canAppendChunk a b false own m = false ∧
    canFillFront a b false own d e = false := by
  refine ⟨?_, ?_, ?_⟩
  · simp [canFillTail]
  · simp [canAppendChunk]
  · simp [canFillFront]

/-- If false: every append after the first copies again, so building a list in a loop gets slow.

    The header an append or a prepend makes is never shared: it owns at least one leaf. -/
theorem fresh_header_owns_a_leaf (a b : Bool) :
    1 ≤ (ownAfterAppend a b).toInt ∧ (ownAfterAppend a b).toInt ≤ 3 ∧
    1 ≤ (ownAfterPrepend a b).toInt ∧ (ownAfterPrepend a b).toInt ≤ 3 := by
  cases a <;> cases b <;> decide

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

/-- If false: joining lists takes the wrong path: it appends to a list it may not, or is far slower than needed.

    Two lists are joined by appending only when the left one is longer than a leaf and is
    not a byte list, its start lies inside it, and the right one is at most a leaf or at
    most a thirty-second of the left. -/
theorem concat_uses_append_iff (aLen bLen aOffset : Int64) (aNotBytes : Bool) :
    concatUsesAppend aLen bLen aOffset aNotBytes = true ↔
      (bLen.toInt ≤ 32 ∨ bLen.toInt ≤ aLen.toInt.tdiv 32) ∧ 32 < aLen.toInt ∧
        aOffset.toInt ≤ aLen.toInt ∧ aNotBytes = true := by
  have quotient : (aLen / 32).toInt = aLen.toInt.tdiv 32 := by
    have h := toInt_div (a := aLen) (b := 32) (by decide)
    rwa [leaf] at h
  simp [concatUsesAppend, branch, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, leaf, quotient,
    and_assoc]

/-- If false: joining onto a byte list writes eight-byte elements into it and corrupts memory.

    A byte list is never joined by appending. -/
theorem bytes_never_append (aLen bLen aOffset : Int64) :
    concatUsesAppend aLen bLen aOffset false = false := by
  simp [concatUsesAppend]

private theorem quad : (4096 : Int64).toInt = 4096 := by decide
private theorem most : (1073741823 : Int64).toInt = 1073741823 := by decide
private theorem first : (64 : Int64).toInt = 64 := by decide
private theorem four : (4 : Int64).toInt = 4 := by decide

/-- If false: a growing list reserves the wrong amount of memory.

    The next capacity of a flat list: 64 for none, four times a small one, twice a large
    one, and 0, which is "do not grow", past the largest that may double. -/
theorem next_cap_exact (cap : Int64) :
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

/-- If false: a large list's size overflows 32 bits, and later writes go outside its memory.

    The capacities a flat list grows through: the first holds an element, and the largest
    one that may double, and the largest below the limit that may grow four times, still
    give a count that fits 32 signed bits. -/
theorem flat_capacities_fit :
    0 < flatInitCap.toInt ∧ flatInitCap.toInt ≤ flatQuadLimit.toInt ∧
    flatQuadLimit.toInt ≤ flatMaxCap.toInt ∧ 4 * (flatQuadLimit.toInt - 1) < 2 ^ 31 ∧
    2 * flatMaxCap.toInt < 2 ^ 31 := by decide

/-- If false: a list "grows" to a smaller buffer and the next append writes outside it.

    A capacity that grows gets larger, and every answer fits a signed 32-bit count. -/
theorem next_cap_grows_and_fits (cap : Int64) :
    ((flatNextCap cap).toInt = 0 ∨ cap.toInt < (flatNextCap cap).toInt) ∧
      0 ≤ (flatNextCap cap).toInt ∧ (flatNextCap cap).toInt < 2 ^ 31 := by
  rw [next_cap_exact]
  split
  · omega
  split
  · omega
  split <;> omega

/-- If false: taking a slice of a list gives the wrong elements.

    A slice bound is the index when it lies inside the list, and otherwise the nearer end. -/
theorem slice_bound_exact (index length : Int64) :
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

/-- If false: taking a slice with a negative or huge bound reads outside the list.

    A slice bound is never negative and never past the list's end, whatever the two words are. -/
theorem slice_bound_inside (index length : Int64) :
    0 ≤ (sliceBound index length).toInt ∧ (sliceBound index length).toInt ≤ max 0 length.toInt := by
  rw [slice_bound_exact]
  split
  · omega
  split
  · omega
  split <;> omega

/-- If false: joining two lists in place writes past the end of the first list's memory.

    A flat list takes `bLen` more elements in place only for its owner, and then they fit:
    after the last element when the answer is 1, and after moving the elements to the
    start of the buffer when it is 2. The sums are exact integers, not wrapped words. -/
theorem concat_flat_stays_inside (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int64) :
    let answer := canConcatFlatInPlace sameMade isScalar isFlat own offset len cap bLen
    (answer = 0 ∨ answer = 1 ∨ answer = 2) ∧
    (answer ≠ 0 → sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
      0 < bLen.toInt ∧ 0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧
      offset.toInt + len.toInt ≤ cap.toInt) ∧
    (answer = 1 → offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt) ∧
    (answer = 2 → len.toInt + bLen.toInt ≤ cap.toInt) := by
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
    · refine ⟨by decide, fun _ => ⟨hm, hs, hf, ho, hb, hoff, hlen, by omega⟩, fun _ => by omega,
        fun h => absurd h (by decide)⟩
    split
    · refine ⟨by decide, fun _ => ⟨hm, hs, hf, ho, hb, hoff, hlen, by omega⟩,
        fun h => absurd h (by decide), fun _ => by omega⟩
    · exact ⟨by decide, fun h => absurd rfl h, fun h => absurd h (by decide),
        fun h => absurd h (by decide)⟩
  · exact ⟨by decide, fun h => absurd rfl h, fun h => absurd h (by decide),
      fun h => absurd h (by decide)⟩

/-- If false: a program looping over a long list reads past the chunk it holds, and gets another object's bytes or
    crashes, or is told an element is there when it is not.

    Nothing is assumed about the header: `readable` is the test `osprey_list_read_chunk` makes before it takes a run,
    and `tail` may be any word, as `chunk_of` may compute it from a damaged count. Not claimed: that the leaf the
    tree returns holds the list's elements.

    The run of a tree chunk that `osprey_list_read_chunk` hands a loop holds the element asked for, and lies inside
    both the list and the 32-slot chunk. -/
theorem chunk_run_holds (i length offset tail : Int64) (readable : chunkReadable i length offset = true) :
    let j := offset + i
    let stop := offset + length
    let first := chunkStart j tail
    j.toInt = offset.toInt + i.toInt ∧ stop.toInt = offset.toInt + length.toInt ∧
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
  have inChunk : 0 ≤ first.toInt ∧ first.toInt ≤ j.toInt ∧ j.toInt < first.toInt + 32 := by
    show 0 ≤ (chunkStart j tail).toInt ∧ (chunkStart j tail).toInt ≤ j.toInt ∧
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
  obtain ⟨firstLow, leafLow, leafHigh⟩ := inChunk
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
  exact ⟨atj, atStop, by omega, fromOk.1, fromOk.2.1, fromOk.2.2, toOk.1, toOk.2.1, toOk.2.2⟩

end runtime.ListRulesProofs
