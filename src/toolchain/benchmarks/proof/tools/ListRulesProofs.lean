/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
import list_rules
import Int64Facts

/-!
  What the list runtime's pure decisions answer, for every input
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [MEM-OWNERSHIP-STATIC-SHARING]). This file imports
  `src/toolchain/compiler/runtime/list_rules.lean`, the one that the runtime's build writes
  `list_rules_gen.h` from, so a wrong rule there fails here. `make _test_list_rules_proofs` checks it.

  Proved, of the Lean definitions: what sharing takes away, what an append leaves its own list, that a
  flat list's next capacity is larger and fits 32 bits, that a slice bound lies inside the list, that
  an in-place join stays inside the buffer, that an append, a prepend and a drop in place happen to nobody else's list and
  inside its memory, and that a run of a chunk stays inside the chunk and the list.

  Not proved here:
  - `concatUsesAppend`, whose only claims would be its own conditions: nothing here says that a list of bytes is never
    joined by appending elements;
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

-- WEAK: stays true when `ownSpine` is 0, or when `ownTail` is 0.
-- WEAK: it only repeats the code.
private theorem tail_right : (ownTail == ownSpine) = false := by decide
-- WEAK: stays true when `ownShared` has a wrong value, or when `ownSpine` has a wrong value.
-- WEAK: it only repeats the code.
private theorem no_right : (ownShared == ownSpine) = false := by decide
-- WEAK: it only repeats the code.
private theorem shared_is : ownShared = 0 := rfl

-- WEAK: stays true when `ownSpine` has a wrong value.
/-- If false: an append changes a list that somebody else holds, writes elements into a list of bytes, or runs past the
    tail, or a loop that appends to its own list copies a leaf for every element.

    What the list that an append made may do in place. Its next append fills a slot of the tail while there is one, and
    hangs a full tail on the tree only when the append made the whole spine: it started the list, or it hung a tail
    itself. A tail is full at exactly 32 elements. Neither happens for a list of another maker or another kind, or for bytes, and neither once the list is shared:
    it then has the number 0, no right at all. -/
theorem append_rights (sameMade sameKind notBytes wasEmpty tailFull : Bool) (tailCount : Int64) :
    let own := ownAfterAppend wasEmpty tailFull
    (canFillTail sameMade sameKind notBytes own tailCount = true ↔
      (sameMade && sameKind && notBytes) = true ∧ tailCount.toInt < 32) ∧
    (canAppendChunk sameMade sameKind notBytes own tailCount = true ↔
      (sameMade && sameKind && notBytes) = true ∧ (wasEmpty || tailFull) = true ∧ tailCount.toInt = 32) ∧
    canAppendChunk sameMade sameKind notBytes own 32 = (sameMade && sameKind && notBytes && (wasEmpty || tailFull)) ∧
    ownAfterShare own = 0 ∧
    canFillTail sameMade sameKind notBytes (ownAfterShare own) tailCount = false ∧
    canAppendChunk sameMade sameKind notBytes (ownAfterShare own) tailCount = false := by
  have full : (tailCount == branch) = decide (tailCount.toInt = 32) := by
    rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_eq, eq_toInt]; exact Iff.rfl
  have free : decide (tailCount < branch) = decide (tailCount.toInt < 32) := by
    simp only [Int64.lt_iff_toInt_lt]; rfl
  have mine : decide (ownSpine ≥ ownTail) = true := by decide
  have none' : decide (ownShared ≥ ownTail) = false := by decide
  have hung : canAppendChunk sameMade sameKind notBytes (ownAfterAppend wasEmpty tailFull) 32 =
      (sameMade && sameKind && notBytes && (wasEmpty || tailFull)) := by
    revert sameMade sameKind notBytes wasEmpty tailFull; decide
  dsimp only
  rw [hung]
  unfold canFillTail canAppendChunk ownAfterShare ownAfterAppend
  rw [full, free]
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases wasEmpty <;> cases tailFull <;>
    simp [mine, tail_right, shared_is, show ¬(ownTail ≤ 0) by decide, show ¬((0 : Int64) = ownSpine) by decide]

private theorem quad : (4096 : Int64).toInt = 4096 := by decide
private theorem most : (1073741823 : Int64).toInt = 1073741823 := by decide
private theorem first : (64 : Int64).toInt = 64 := by decide
private theorem four : (4 : Int64).toInt = 4 := by decide

-- WEAK: it only repeats the code.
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

-- WEAK: stays true when `flatQuadLimit` has a wrong value.
/-- If false: a list "grows" to a buffer that is no bigger and the next append writes outside it, its size overflows 32
    bits, a list that still has room to grow is refused, or a short list asks for gigabytes.

    A capacity grows to at least twice and at most four times what it was, fourfold until it holds 8192 elements, so that a short
    list is copied seldom while it fills, and from nothing to at most 64, a count that fits 32
    signed bits, until doubling it no longer would; from there on, and only there, the answer is 0, "do not grow". -/
theorem next_cap_grows_and_fits (cap : Int64) :
    (max (max 1 (min 8192 (4 * cap.toInt))) (2 * cap.toInt) ≤ (flatNextCap cap).toInt ∧ (flatNextCap cap).toInt ≤ max 64 (4 * cap.toInt) ∧
        (flatNextCap cap).toInt < 2 ^ 31) ∨
      ((flatNextCap cap).toInt = 0 ∧ 2 ^ 31 ≤ 2 * cap.toInt) := by
  rw [next_cap_exact]
  split
  · omega
  split
  · omega
  split <;> omega

-- WEAK: it only repeats the code.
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

/-- The claim above leaves no other slice bound. -/
private theorem slice_bound_inside_only (bound : Int64 → Int64 → Int64)
    (claim : ∀ (index length : Int64) (n : Nat),
      (0 ≤ (bound index length).toInt ∧ (bound index length).toInt ≤ max 0 length.toInt) ∧
        min index.toInt (min n (max 0 length.toInt)) ≤ (bound index length).toInt ∧
        (bound index length).toInt ≤ max index.toInt (min n (max 0 length.toInt))) : bound = sliceBound := by
  funext index length
  have ⟨⟨lo, hi⟩, _, le0⟩ := claim index length 0
  have ⟨_, geMax, _⟩ := claim index length (max 0 length.toInt).toNat
  apply Int64.toInt_inj.mp
  rw [slice_bound_exact]
  by_cases neg : index.toInt < 0
  · rw [if_pos neg]; omega
  · rw [if_neg neg]
    by_cases inside : index.toInt ≤ length.toInt
    · rw [if_pos inside]
      have ⟨_, geI, leI⟩ := claim index length index.toInt.toNat
      omega
    · rw [if_neg inside]
      by_cases badLen : length.toInt < 0
      · rw [if_pos badLen]; omega
      · rw [if_neg badLen]; omega

private theorem concat_cases (sameMade isScalar isFlat : Bool)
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

/-- A length below 1000. -/
def below (n : Int64) : Int64 := Int64.ofInt (n.toInt % 1000)

private theorem below_range (n : Int64) : 0 ≤ (below n).toInt ∧ (below n).toInt < 1000 := by
  unfold below
  rw [Int64.toInt_ofInt_of_le (by omega) (by omega)]; omega

/-- If false: joining two lists in place writes past the end of the first list's memory, or a list that has the room and
    one owner is copied at every join.

    A flat list takes `bLen` more elements in place only for its owner, and then they fit:
    after the last element when the answer is 1, and after moving the elements to the
    start of the buffer when it is 2, which happens only when they don't fit after the last one. The answer is 0, which
    is "copy", for no other reason. The sums are exact integers, not wrapped words. The last two parts are the cases a loop
    of joins lives on: elements that fill the owner's buffer to its last slot go straight in place (1), and elements that fit
    only after shifting to index 0 ask to shift (2), whatever the short lengths are. -/
theorem concat_flat_stays_inside (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int64) :
    let answer := canConcatFlatInPlace sameMade isScalar isFlat own offset len cap bLen
    let free := sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
      0 < bLen.toInt ∧ 0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧
      offset.toInt + len.toInt ≤ cap.toInt ∧ len.toInt + bLen.toInt ≤ cap.toInt
    (answer = 0 ↔ ¬free) ∧ (answer = 1 ↔ free ∧ offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt) ∧
      (answer = 2 ↔ free ∧ cap.toInt < offset.toInt + len.toInt + bLen.toInt) ∧
      (canConcatFlatInPlace sameMade isScalar isFlat 3 (below offset) (below len)
          (below offset + below len + (below bLen + 1)) (below bLen + 1) = 1 ↔ (sameMade && isScalar && isFlat) = true) ∧
      (canConcatFlatInPlace sameMade isScalar isFlat 3 (below offset + 1) (below len)
          (below offset + below len + (below bLen + 1)) (below bLen + 1) = 2 ↔ (sameMade && isScalar && isFlat) = true) := by
  intro answer free
  have o := below_range offset; have l := below_range len; have b := below_range bLen
  have more : (below bLen + 1).toInt = (below bLen).toInt + 1 := by
    rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]
  have o1 : (below offset + 1).toInt = (below offset).toInt + 1 := by
    rw [toInt_add (by unfold Fits; rw [one_toInt]; omega), one_toInt]
  have held : (below offset + below len).toInt = (below offset).toInt + (below len).toInt :=
    toInt_add (by unfold Fits; omega)
  have all : (below offset + below len + (below bLen + 1)).toInt = (below offset).toInt + (below len).toInt + ((below bLen).toInt + 1) := by
    rw [toInt_add (by unfold Fits; omega), held, more]
  have snug : canConcatFlatInPlace sameMade isScalar isFlat 3 (below offset) (below len)
      (below offset + below len + (below bLen + 1)) (below bLen + 1) = 1 ↔ (sameMade && isScalar && isFlat) = true := by
    have ⟨_, taken, first⟩ := concat_cases sameMade isScalar isFlat 3 (below offset) (below len)
      (below offset + below len + (below bLen + 1)) (below bLen + 1)
    rw [all, more] at taken first
    simp only [Bool.and_eq_true]
    refine ⟨fun is => ?_, fun flags => ?_⟩
    · have := taken.1 (by rw [is]; decide); exact ⟨⟨this.1, this.2.1⟩, this.2.2.1⟩
    · exact (first (taken.2 ⟨flags.1.1, flags.1.2, flags.2, rfl, by omega, by omega, by omega, by omega, by omega⟩)).2 (by omega)
  have shift : canConcatFlatInPlace sameMade isScalar isFlat 3 (below offset + 1) (below len)
      (below offset + below len + (below bLen + 1)) (below bLen + 1) = 2 ↔ (sameMade && isScalar && isFlat) = true := by
    have ⟨three, taken, first⟩ := concat_cases sameMade isScalar isFlat 3 (below offset + 1) (below len)
      (below offset + below len + (below bLen + 1)) (below bLen + 1)
    rw [all, more, o1] at taken first
    simp only [Bool.and_eq_true]
    refine ⟨fun is => ?_, fun flags => ?_⟩
    · have := taken.1 (by rw [is]; decide); exact ⟨⟨this.1, this.2.1⟩, this.2.2.1⟩
    · have nz := taken.2 ⟨flags.1.1, flags.1.2, flags.2, rfl, by omega, by omega, by omega, by omega, by omega⟩
      have not1 : canConcatFlatInPlace sameMade isScalar isFlat 3 (below offset + 1) (below len)
          (below offset + below len + (below bLen + 1)) (below bLen + 1) ≠ 1 := fun is1 => by
        have := (first nz).1 is1; omega
      rcases three with h0 | h1 | h2
      · exact absurd h0 nz
      · exact absurd h1 not1
      · exact h2
  suffices (answer = 0 ↔ ¬free) ∧ (answer = 1 ↔ free ∧ offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt) ∧
      (answer = 2 ↔ free ∧ cap.toInt < offset.toInt + len.toInt + bLen.toInt) from ⟨this.1, this.2.1, this.2.2, snug, shift⟩
  have ⟨three, taken, first⟩ := concat_cases sameMade isScalar isFlat own offset len cap bLen
  have taken : answer ≠ 0 ↔ free := taken
  have first : answer ≠ 0 → (answer = 1 ↔ offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt) := first
  have three : answer = 0 ∨ answer = 1 ∨ answer = 2 := three
  rw [← taken]
  rcases three with is | is | is <;> rw [is] at first ⊢ <;> simp at first ⊢ <;> omega

/-- The claim above leaves no other flat-concat decision. -/
private theorem concat_flat_stays_inside_only
    (decideFn : Bool → Bool → Bool → Int64 → Int64 → Int64 → Int64 → Int64 → Int64)
    (claim : ∀ (sameMade isScalar isFlat : Bool) (own offset len cap bLen : Int64),
      let answer := decideFn sameMade isScalar isFlat own offset len cap bLen
      let free := sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
        0 < bLen.toInt ∧ 0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧
        offset.toInt + len.toInt ≤ cap.toInt ∧ len.toInt + bLen.toInt ≤ cap.toInt
      (answer = 0 ↔ ¬free) ∧ (answer = 1 ↔ free ∧ offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt) ∧
        (answer = 2 ↔ free ∧ cap.toInt < offset.toInt + len.toInt + bLen.toInt) ∧
        (decideFn sameMade isScalar isFlat 3 (below offset) (below len)
            (below offset + below len + (below bLen + 1)) (below bLen + 1) = 1 ↔ (sameMade && isScalar && isFlat) = true) ∧
        (decideFn sameMade isScalar isFlat 3 (below offset + 1) (below len)
            (below offset + below len + (below bLen + 1)) (below bLen + 1) = 2 ↔ (sameMade && isScalar && isFlat) = true)) :
    decideFn = canConcatFlatInPlace := by
  funext sameMade isScalar isFlat own offset len cap bLen
  have ⟨m0, m1, m2, _, _⟩ := claim sameMade isScalar isFlat own offset len cap bLen
  have ⟨c0, c1, c2, _, _⟩ := concat_flat_stays_inside sameMade isScalar isFlat own offset len cap bLen
  by_cases free : sameMade = true ∧ isScalar = true ∧ isFlat = true ∧ own = 3 ∧
      0 < bLen.toInt ∧ 0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧
      offset.toInt + len.toInt ≤ cap.toInt ∧ len.toInt + bLen.toInt ≤ cap.toInt
  · by_cases fits : offset.toInt + len.toInt + bLen.toInt ≤ cap.toInt
    · exact (m1.2 ⟨free, fits⟩).trans (c1.2 ⟨free, fits⟩).symm
    · have over : cap.toInt < offset.toInt + len.toInt + bLen.toInt := by omega
      exact (m2.2 ⟨free, over⟩).trans (c2.2 ⟨free, over⟩).symm
  · exact (m0.2 free).trans (c0.2 free).symm

/-- If false: an append in place writes past the end of a flat list's memory or into a list that somebody else holds,
    dropping elements in place leaves a list that starts outside its elements or changes what another holder reads, or a
    list with room and one owner is copied for every element.

    An element goes in place exactly when its slot, `len` places after the first of the list, is one of the `cap` slots of
    the buffer and the list is its owner's alone. Elements are dropped in place exactly when the owner keeps at least one.
    Once the list is shared it has the number 0, no right at all, and nothing is added or dropped in place; nor is anything joined,
    which concat_flat_stays_inside says of every list whose number is not 3. -/
theorem flat_rights (sameMade isScalar isFlat : Bool) (own offset len cap n : Int64) :
    (canFillFlat sameMade isScalar isFlat own len (cap - offset) = true ∧ 0 ≤ offset.toInt ∧ offset.toInt ≤ cap.toInt ↔
      ((sameMade && isScalar && isFlat) = true ∧ own.toInt = 3) ∧
        0 ≤ offset.toInt ∧ 0 ≤ len.toInt ∧ offset.toInt + len.toInt < cap.toInt) ∧
    (canDropFlatInPlace sameMade isScalar isFlat own n len = true ↔
      ((sameMade && isScalar && isFlat) = true ∧ own.toInt = 3) ∧ 0 ≤ n.toInt ∧ 0 < len.toInt - n.toInt) ∧
    ownAfterShare own = 0 ∧
    canFillFlat sameMade isScalar isFlat (ownAfterShare own) len cap = false ∧
    canDropFlatInPlace sameMade isScalar isFlat (ownAfterShare own) n len = false := by
  have mine : (own == ownSpine) = decide (own.toInt = 3) := by
    rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_eq, eq_toInt]; exact Iff.rfl
  have ho := fits offset; have hc := fits cap
  unfold Fits at ho hc
  refine ⟨?_, ?_, rfl, ?_, ?_⟩
  · simp only [canFillFlat, mine, Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le,
      Int64.lt_iff_toInt_lt, zero_toInt]
    by_cases inside : 0 ≤ offset.toInt ∧ offset.toInt ≤ cap.toInt
    · rw [toInt_sub (by unfold Fits; omega)]
      constructor
      · rintro ⟨⟨⟨⟨h, d⟩, _⟩, _⟩, _⟩; exact ⟨⟨h, d⟩, by omega⟩
      · rintro ⟨⟨h, d⟩, _⟩; exact ⟨⟨⟨⟨h, d⟩, by omega⟩, by omega⟩, inside⟩
    · exact ⟨fun h => absurd h.2 inside, fun h => by omega⟩
  · simp only [canDropFlatInPlace, mine, Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le,
      Int64.lt_iff_toInt_lt, zero_toInt]
    constructor
    · rintro ⟨⟨⟨h, d⟩, _⟩, _⟩; exact ⟨⟨h, d⟩, by omega⟩
    · rintro ⟨⟨h, d⟩, _⟩; exact ⟨⟨⟨h, d⟩, by omega⟩, by omega⟩
  · simp [canFillFlat, ownAfterShare, no_right]
  · simp [canDropFlatInPlace, ownAfterShare, no_right]

-- WEAK: stays true when `ownSpine` has a wrong value.
/-- If false: building a list from its front copies a leaf for every element, or a prepend writes into a leaf or a tree
    that an older list still reads, into a list that somebody else holds, or elements into a list of bytes.

    The list that a prepend makes may fill the leaf that the prepend made, front or tail, for as long as that has room, and appends fill it too when it is the tail.
    A prepend that started the list made its one leaf, the tail. It may not fill the other leaf, it may hang a full tail
    on the tree only when the prepend started the list, and it may do nothing in place once the list is shared, which has the number 0. -/
theorem prepend_rights (sameMade sameKind notBytes hasRoom wasEmpty intoTail : Bool) (tailCount : Int64) :
    let own := ownAfterPrepend wasEmpty intoTail
    let madeTail := wasEmpty || intoTail
    canFillFront sameMade sameKind notBytes own hasRoom madeTail = (sameMade && sameKind && notBytes && hasRoom) ∧
    canFillFront sameMade sameKind notBytes own hasRoom (!madeTail) = false ∧
    (canFillTail sameMade sameKind notBytes own tailCount = true ↔
      (sameMade && sameKind && notBytes) = true ∧ madeTail = true ∧ tailCount.toInt < 32) ∧
    (canAppendChunk sameMade sameKind notBytes own tailCount = true ↔
      (sameMade && sameKind && notBytes) = true ∧ wasEmpty = true ∧ tailCount.toInt = 32) ∧
    ownAfterShare own = 0 ∧
    canFillFront sameMade sameKind notBytes (ownAfterShare own) hasRoom intoTail = false := by
  have front : (ownFront == ownSpine) = false := by decide
  have full : (tailCount == branch) = decide (tailCount.toInt = 32) := by
    rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_eq, eq_toInt]; exact Iff.rfl
  have free : decide (tailCount < branch) = decide (tailCount.toInt < 32) := by
    simp only [Int64.lt_iff_toInt_lt]; rfl
  refine ⟨?_, ?_, ?_, ?_, rfl, ?_⟩
  · revert sameMade sameKind notBytes hasRoom wasEmpty intoTail; decide
  · revert sameMade sameKind notBytes hasRoom wasEmpty intoTail; decide
  · dsimp only
    have whole : decide (ownSpine ≥ ownTail) = true := by decide
    have none' : decide (ownFront ≥ ownTail) = false := by decide
    unfold canFillTail ownAfterPrepend
    rw [free]
    cases sameMade <;> cases sameKind <;> cases notBytes <;> cases wasEmpty <;> cases intoTail <;>
      simp [whole, none']
  · dsimp only
    unfold canAppendChunk ownAfterPrepend
    rw [full]
    cases sameMade <;> cases sameKind <;> cases notBytes <;> cases wasEmpty <;> cases intoTail <;>
      simp [front, tail_right]
  · revert sameMade sameKind notBytes hasRoom wasEmpty intoTail; decide

/-- If false: a program looping over a long list reads past the chunk it holds, and gets another object's bytes or
    crashes, or is told an element is there when it is not.

    A run is taken exactly when the element is one of the list's and the header's words are ones that a list can have.
    Nothing is assumed about the header: `tail` may be any word, as `chunk_of` may compute it from a damaged count. Not claimed: that the leaf the
    tree returns holds the list's elements.

    The run of a tree chunk that `osprey_list_read_chunk` hands a loop holds the element asked for, and lies inside
    both the list and the 32-slot chunk, and it is every slot that does. The chunk is the tail's when the element is one of the
    32 slots from `tail` on, and otherwise the tree's: it starts at the last multiple of 32.
    Given claim: src/toolchain/compiler/runtime/list_rebuild.c#osprey_list_read_chunk (it hands out no run when `chunkReadable` says no, and the first part says when that is) -/
theorem chunk_run_holds (i length offset tail : Int64) :
    let j := offset + i
    let stop := offset + length
    let first := chunkStart j tail
    (chunkReadable i length offset = true ↔
      0 ≤ i.toInt ∧ i.toInt < length.toInt ∧ length.toInt ≤ 2 ^ 61 ∧ 0 ≤ offset.toInt ∧ offset.toInt ≤ 2 ^ 61) ∧
    (i.toInt < 0 ∨ length.toInt ≤ i.toInt ∨ 2 ^ 61 < length.toInt ∨ offset.toInt < 0 ∨ 2 ^ 61 < offset.toInt ∨
    j.toInt = offset.toInt + i.toInt ∧ stop.toInt = offset.toInt + length.toInt ∧
    first.toInt = (if 0 ≤ tail.toInt ∧ tail.toInt ≤ j.toInt ∧ j.toInt < tail.toInt + 32 then tail.toInt else j.toInt / 32 * 32) ∧
    (chunkFrom first offset).toInt = max first.toInt offset.toInt ∧ (chunkTo first stop).toInt = min stop.toInt (first.toInt + 32) ∧
    0 ≤ (chunkFrom first offset).toInt ∧ offset.toInt ≤ (chunkFrom first offset).toInt ∧
    first.toInt ≤ (chunkFrom first offset).toInt ∧ (chunkFrom first offset).toInt ≤ j.toInt ∧
    j.toInt < (chunkTo first stop).toInt ∧ (chunkTo first stop).toInt ≤ stop.toInt ∧
    (chunkTo first stop).toInt ≤ first.toInt + 32) := by
  intro j stop first
  have lim : chunkLimit.toInt = 2305843009213693952 := by decide
  have words : chunkReadable i length offset = true ↔
      0 ≤ i.toInt ∧ i.toInt < length.toInt ∧ length.toInt ≤ 2 ^ 61 ∧ 0 ≤ offset.toInt ∧ offset.toInt ≤ 2 ^ 61 := by
    unfold chunkReadable
    simp only [Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt,
      zero_toInt, lim]
    omega
  refine ⟨words, ?_⟩
  by_cases can : 0 ≤ i.toInt ∧ i.toInt < length.toInt ∧ length.toInt ≤ 2 ^ 61 ∧ 0 ≤ offset.toInt ∧ offset.toInt ≤ 2 ^ 61
  case neg => omega
  refine .inr (.inr (.inr (.inr (.inr ?_))))
  obtain ⟨iLow, iHigh, lenHigh, offLow, offHigh⟩ := can
  have atj : j.toInt = offset.toInt + i.toInt := toInt_add (by unfold Fits; omega)
  have atStop : stop.toInt = offset.toInt + length.toInt := toInt_add (by unfold Fits; omega)
  have q : (j / 32).toInt = j.toInt / 32 := by
    rw [toInt_div (by rw [leaf]; decide), leaf, Int.tdiv_eq_ediv_of_nonneg (by omega)]
  have block : (j / 32 * 32).toInt = j.toInt / 32 * 32 := by
    rw [toInt_mul (by unfold Fits; rw [q, leaf]; omega), q, leaf]
  have begins : first.toInt =
      if 0 ≤ tail.toInt ∧ tail.toInt ≤ j.toInt ∧ j.toInt < tail.toInt + 32 then tail.toInt else j.toInt / 32 * 32 := by
    show (chunkStart j tail).toInt = _
    unfold chunkStart branch
    split
    · rename_i below; rw [Int64.lt_iff_toInt_lt, zero_toInt] at below; rw [block, if_neg (by omega)]
    rename_i tailLow
    rw [Int64.lt_iff_toInt_lt, zero_toInt] at tailLow
    split
    · rename_i before; rw [Int64.lt_iff_toInt_lt] at before; rw [block, if_neg (by omega)]
    rename_i past
    rw [Int64.lt_iff_toInt_lt] at past
    have gap : (j - tail).toInt = j.toInt - tail.toInt := toInt_sub (by unfold Fits; omega)
    split <;> rename_i near <;> rw [Int64.lt_iff_toInt_lt, gap, leaf] at near
    · rw [if_pos (by omega)]
    · rw [block, if_neg (by omega)]
  have ⟨firstLow, leafLow, leafHigh⟩ : 0 ≤ first.toInt ∧ first.toInt ≤ j.toInt ∧ j.toInt < first.toInt + 32 := by
    rw [begins]; split <;> omega
  have left : (stop - first).toInt = stop.toInt - first.toInt := toInt_sub (by unfold Fits; omega)
  have next : (first + 32).toInt = first.toInt + 32 := by
    rw [toInt_add (by unfold Fits; rw [leaf]; omega), leaf]
  have fromIs : (chunkFrom first offset).toInt = max first.toInt offset.toInt := by
    unfold chunkFrom
    split <;> rename_i h <;> rw [gt_iff_lt, Int64.lt_iff_toInt_lt] at h <;> omega
  have toIs : (chunkTo first stop).toInt = min stop.toInt (first.toInt + 32) := by
    unfold chunkTo branch
    split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, left, leaf] at h
    · omega
    · rw [next]; omega
  exact ⟨atj, atStop, begins, fromIs, toIs, by omega, by omega, by omega, by omega, by omega, by omega, by omega⟩

/-- If false: a loop reading a tree list picks a chunk that misses the requested element or misaligns the 32-slot
    tree leaf, reading wrong elements or past the leaf's end.

    The physical start of the chunk holding `j` is `tail` whenever `tail` is non-negative and `j` falls inside the 32-slot
    tail window `[tail, tail + 32)`; otherwise it is the unique multiple of 32 closest to `j` toward zero (`start ≤ j < start + 32`
    for non-negative `j`, `j ≤ start < j + 32` for negative `j`). Holds for every two 64-bit words, with no overflow in `j - tail`. -/
theorem chunk_start_is_its_block (j tail : Int64) :
    let s := (chunkStart j tail).toInt
    if 0 ≤ tail.toInt ∧ tail.toInt ≤ j.toInt ∧ j.toInt < tail.toInt + 32 then
      s = tail.toInt
    else
      s % 32 = 0 ∧
      ((0 ≤ j.toInt ∧ s ≤ j.toInt ∧ j.toInt < s + 32) ∨
        (j.toInt < 0 ∧ j.toInt ≤ s ∧ s < j.toInt + 32)) := by
  intro s
  have hj := fits j; have ht := fits tail
  unfold Fits at hj ht
  have block : (j / branch * branch).toInt = j.toInt.tdiv 32 * 32 := by
    unfold branch
    have q : (j / 32).toInt = j.toInt.tdiv 32 := by
      rw [toInt_div (by rw [leaf]; decide), leaf]
    have range : -2 ^ 58 ≤ j.toInt.tdiv 32 ∧ j.toInt.tdiv 32 ≤ 2 ^ 58 - 1 := by
      by_cases sign : 0 ≤ j.toInt
      · rw [Int.tdiv_eq_ediv_of_nonneg sign]; omega
      · have := Int.neg_tdiv j.toInt 32
        have pos : (-j.toInt).tdiv 32 = (-j.toInt) / 32 := Int.tdiv_eq_ediv_of_nonneg (by omega)
        omega
    rw [toInt_mul (by unfold Fits; rw [q, leaf]; omega), q, leaf]
  have aligned : (j.toInt.tdiv 32 * 32) % 32 = 0 ∧
      ((0 ≤ j.toInt ∧ j.toInt.tdiv 32 * 32 ≤ j.toInt ∧ j.toInt < j.toInt.tdiv 32 * 32 + 32) ∨
        (j.toInt < 0 ∧ j.toInt ≤ j.toInt.tdiv 32 * 32 ∧ j.toInt.tdiv 32 * 32 < j.toInt + 32)) := by
    refine ⟨Int.mul_emod_left _ 32, ?_⟩
    by_cases sign : 0 ≤ j.toInt
    · left; rw [Int.tdiv_eq_ediv_of_nonneg sign]; omega
    · right
      have := Int.neg_tdiv j.toInt 32
      have pos : (-j.toInt).tdiv 32 = (-j.toInt) / 32 := Int.tdiv_eq_ediv_of_nonneg (by omega)
      omega
  have val : (chunkStart j tail).toInt =
      if 0 ≤ tail.toInt ∧ tail.toInt ≤ j.toInt ∧ j.toInt < tail.toInt + 32 then tail.toInt else j.toInt.tdiv 32 * 32 := by
    unfold chunkStart
    split
    · rename_i below; rw [Int64.lt_iff_toInt_lt, zero_toInt] at below
      rw [block, if_neg (by omega)]
    rename_i tailNonneg
    rw [Int64.lt_iff_toInt_lt, zero_toInt] at tailNonneg
    split
    · rename_i before; rw [Int64.lt_iff_toInt_lt] at before
      rw [block, if_neg (by omega)]
    rename_i past
    rw [Int64.lt_iff_toInt_lt] at past
    have gap : (j - tail).toInt = j.toInt - tail.toInt := toInt_sub (by unfold Fits; omega)
    split <;> rename_i near <;> rw [Int64.lt_iff_toInt_lt, gap, show branch.toInt = 32 from leaf] at near
    · rw [if_pos (by omega)]
    · rw [block, if_neg (by omega)]
  dsimp only [s]
  rw [val]
  split
  · rfl
  · exact aligned

/-- The claim above leaves no other chunk start. -/
private theorem chunk_start_is_its_block_only (startFn : Int64 → Int64 → Int64)
    (claim : ∀ j tail : Int64,
      let s := (startFn j tail).toInt
      if 0 ≤ tail.toInt ∧ tail.toInt ≤ j.toInt ∧ j.toInt < tail.toInt + 32 then
        s = tail.toInt
      else
        s % 32 = 0 ∧
        ((0 ≤ j.toInt ∧ s ≤ j.toInt ∧ j.toInt < s + 32) ∨
          (j.toInt < 0 ∧ j.toInt ≤ s ∧ s < j.toInt + 32))) : startFn = chunkStart := by
  funext j tail
  have m := claim j tail
  have c := chunk_start_is_its_block j tail
  dsimp only at m c
  apply Int64.toInt_inj.mp
  split at m <;> split at c
  · exact m.trans c.symm
  · contradiction
  · contradiction
  · omega

end runtime.ListRulesProofs
