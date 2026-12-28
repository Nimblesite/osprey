/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-LIST-RULES] [BUILTIN-LIST-APPEND] (#619)
   What the compiled C of `osp_list_flat_next_cap` (`list_rules_gen.h`), the next capacity of a
   flat list, answers for every 64-bit `cap`: a larger one that fits an `int32_t`, or `0` once there
   is none.

   WHAT THIS IS ABOUT: the rule as the gate's clang compiles it with the command that builds
   `bin/list_runtime.o`, nothing added. NOT COVERED: `flat_grow`, which calls it (`list_flat.h`). The Linux and
   Windows archives are built with GCC.

   The C checks `cap <= 0` before it multiplies, so the compiled code branches
   first and no product is computed for a capacity that is not positive. On the
   last path clang still shifts before it selects `0`, with a promise (`nuw nsw`)
   that a large capacity breaks; the proof takes both outcomes and shows the
   answer depends on neither ([IR-LEAN-POISON]). -/
import LlvmSubset.Counts
import EmittedFlatListRules

namespace EmittedFlatListGrowth
open LlvmSubset EmittedFlatListRules

/-- A capacity that is not below `1` is not negative. -/
private theorem not_negative (cap : Int) (h : intLt (asSigned 64 cap) 1 = false) :
    intLt (asSigned 64 cap) 0 = false ∧ 0 ≤ asSigned 64 cap := by
  have h0 : intLt (asSigned 64 cap) 0 = false := by
    cases low : intLt (asSigned 64 cap) 0 with
    | false => rfl
    | true =>
      rw [(intLt_iff _ _).mpr (Int.lt_trans ((intLt_iff _ _).mp low) (by decide))] at h
      cases h
  refine ⟨h0, Int.not_lt.mp fun low => ?_⟩
  rw [(intLt_iff _ _).mpr low] at h0
  cases h0

/-- A capacity below `2^30`, doubled or quadrupled, is far from the end of its word. -/
private theorem product_fits (cap factor : Int) (positive : 0 ≤ asSigned 64 cap) (small : asSigned 64 cap < 1073741824)
    (pos : 0 < factor) (few : factor ≤ 4) :
    0 ≤ asSigned 64 cap * factor ∧ asSigned 64 cap * factor < Int.ofNat (2 ^ 63) := by
  refine ⟨Int.mul_nonneg positive (Int.le_of_lt pos), ?_⟩
  have step : asSigned 64 cap * factor ≤ asSigned 64 cap * 4 := Int.mul_le_mul_of_nonneg_left few positive
  have top : asSigned 64 cap * 4 < 1073741824 * 4 := Int.mul_lt_mul_of_pos_right small (by decide)
  exact Int.lt_of_le_of_lt step (Int.lt_trans top (by decide))

/-- So neither shift breaks its promise, read signed or unsigned. -/
private theorem shift_keeps (cap : Int) (positive : 0 ≤ asSigned 64 cap) (small : asSigned 64 cap < 1073741824) :
    (keeps .shl 64 fitsSigned (asSigned 64 cap) (asSigned 64 2) = true ∧
     keeps .shl 64 fitsUnsigned (asSigned 64 cap) (unsigned 64 2) = true) ∧
    (keeps .shl 64 fitsSigned (asSigned 64 cap) (asSigned 64 1) = true ∧
     keeps .shl 64 fitsUnsigned (asSigned 64 cap) (unsigned 64 1) = true) := by
  have fits : ∀ factor : Int, 0 < factor → factor ≤ 4 →
      inSignedHalf (2 ^ 63) (asSigned 64 cap * factor) = true ∧
      (intLe 0 (asSigned 64 cap * factor) && intLt (asSigned 64 cap * factor) (Int.ofNat (2 ^ 64))) = true := by
    intro factor pos few
    obtain ⟨low, high⟩ := product_fits cap factor positive small pos few
    have low' : Int.negOfNat (2 ^ 63) ≤ asSigned 64 cap * factor := Int.le_trans (by decide) low
    have high' : asSigned 64 cap * factor < Int.ofNat (2 ^ 64) := Int.lt_trans high (by decide)
    rw [inSignedHalf, (intLe_iff _ _).mpr low', (intLt_iff _ _).mpr high, (intLe_iff _ _).mpr low,
      (intLt_iff _ _).mpr high']
    exact ⟨rfl, rfl⟩
  refine ⟨⟨?_, ?_⟩, ?_, ?_⟩
  · refine Eq.trans ?_ (fits 4 (by decide) (by decide)).1; kernel_rfl
  · refine Eq.trans ?_ (fits 4 (by decide) (by decide)).2; kernel_rfl
  · refine Eq.trans ?_ (fits 2 (by decide) (by decide)).1; kernel_rfl
  · refine Eq.trans ?_ (fits 2 (by decide) (by decide)).2; kernel_rfl

/-- The word each shift leaves is the plain product, and reads back as itself. -/
private theorem shifted (cap : Int) (positive : 0 ≤ asSigned 64 cap) (small : asSigned 64 cap < 1073741824) :
    (wrap 64 (wrap 64 cap * ((2 ^ (unsigned 64 2).toNat : Nat) : Int)) = asSigned 64 cap * 4 ∧
     asSigned 64 (asSigned 64 cap * 4) = asSigned 64 cap * 4) ∧
    (wrap 64 (wrap 64 cap * ((2 ^ (unsigned 64 1).toNat : Nat) : Int)) = asSigned 64 cap * 2 ∧
     asSigned 64 (asSigned 64 cap * 2) = asSigned 64 cap * 2) := by
  have kept : ∀ factor : Int, 0 < factor → factor ≤ 4 → wrap 64 (asSigned 64 cap * factor) = asSigned 64 cap * factor := by
    intro factor pos few
    obtain ⟨low, high⟩ := product_fits cap factor positive small pos few
    exact wrap_64_kept _ (Int.le_trans (by decide) low) high
  exact ⟨⟨kept 4 (by decide) (by decide), kept 4 (by decide) (by decide)⟩,
    kept 2 (by decide) (by decide), kept 2 (by decide) (by decide)⟩

/-- Each answer lies in the range the function promises its caller: under `2^31 - 1`. -/
private theorem answer_in_range (cap : Int) (positive : 0 ≤ asSigned 64 cap) :
    (asSigned 64 cap < 4096 →
      intLe 0 (asSigned 64 cap * 4) = true ∧ intLt (asSigned 64 cap * 4) 2147483647 = true) ∧
    (asSigned 64 cap < 1073741824 →
      intLe 0 (asSigned 64 cap * 2) = true ∧ intLt (asSigned 64 cap * 2) 2147483647 = true) := by
  constructor
  · intro small
    refine ⟨(intLe_iff _ _).mpr (Int.mul_nonneg positive (by decide)), (intLt_iff _ _).mpr ?_⟩
    exact Int.lt_trans (Int.mul_lt_mul_of_pos_right small (by decide)) (by decide)
  · intro small
    refine ⟨(intLe_iff _ _).mpr (Int.mul_nonneg positive (by decide)), (intLt_iff _ _).mpr ?_⟩
    have most : asSigned 64 cap * 2 ≤ 1073741823 * 2 :=
      Int.mul_le_mul_of_nonneg_right (Int.le_of_lt_add_one small) (by decide)
    exact Int.lt_of_le_of_lt most (by decide)

section Run
-- A run stops at each of these where it depends on a word that the theorem leaves open.
attribute [local irreducible] asSigned unsigned keeps wrap signedAddFast signedSubFast intLt intLe
/-- Rewrite the word the run waits for, then run on. -/
local macro "word " h:term : tactic =>
  `(tactic| (rw (config := { transparency := .default }) [$h:term]; run_to_word))
/-- Nothing or less: 64, and nothing is multiplied. -/
private theorem nothing_yet (cap : Int) (h : intLt (asSigned 64 cap) 1 = true)
    : run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 64) := by
  run_to_word
  rw (config := { transparency := .default }) [show asSigned (Ty.int 64).bits 1 = 1 from by kernel_rfl]
  word h
  word (show intLt 0 2147483647 = true from by kernel_rfl)
  rw (config := { transparency := .default }) [show asSigned (Ty.int 64).bits 64 = 64 from by kernel_rfl]
  word (show intLe 0 64 = true from by kernel_rfl)
  word (show intLt 64 2147483647 = true from by kernel_rfl)
  rfl
/-- Under 4096: four times the capacity. -/
private theorem quadruples (cap : Int) (h : intLt (asSigned 64 cap) 1 = false) (h2 : intLt (asSigned 64 cap) 4096 = true)
    : run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int (asSigned 64 cap * 4)) := by
  run_to_word
  rw (config := { transparency := .default }) [show asSigned (Ty.int 64).bits 1 = 1 from by kernel_rfl]
  word h
  obtain ⟨h0, nonneg⟩ := not_negative cap h
  word h0
  word (show intLt (asSigned (Ty.int 64).bits 4096) 0 = false from by kernel_rfl)
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg]
  rw (config := { transparency := .default }) [show unsigned (Ty.int 64).bits 4096 = 4096 from by kernel_rfl]
  word h2
  have small : asSigned 64 cap < 1073741824 := Int.lt_trans ((intLt_iff _ _).mp h2) (by decide)
  have kept := (shift_keeps cap nonneg small).1
  word kept.1
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg]
  word kept.2
  word (show intLt (unsigned (Ty.int 64).bits 2) 0 = false from by kernel_rfl)
  word (show intLe (Int.ofNat (Ty.int 64).bits) (unsigned (Ty.int 64).bits 2) = false from by kernel_rfl)
  have word4 := (shifted cap nonneg small).1
  rw (config := { transparency := .default }) [word4.1]
  run_to_word
  word (show intLt 0 2147483647 = true from by kernel_rfl)
  rw (config := { transparency := .default }) [word4.2]
  have ranged := (answer_in_range cap nonneg).1 ((intLt_iff _ _).mp h2)
  word ranged.1
  word ranged.2
  rfl
/-- From 4096 to under `2^30`: twice the capacity. -/
private theorem doubles (cap : Int) (h : intLt (asSigned 64 cap) 1 = false) (h2 : intLt (asSigned 64 cap) 4096 = false) (h3 : intLt (asSigned 64 cap) 1073741824 = true)
    : run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int (asSigned 64 cap * 2)) := by
  run_to_word
  rw (config := { transparency := .default }) [show asSigned (Ty.int 64).bits 1 = 1 from by kernel_rfl]
  word h
  obtain ⟨h0, nonneg⟩ := not_negative cap h
  word h0
  word (show intLt (asSigned (Ty.int 64).bits 4096) 0 = false from by kernel_rfl)
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg]
  rw (config := { transparency := .default }) [show unsigned (Ty.int 64).bits 4096 = 4096 from by kernel_rfl]
  word h2
  word h0
  word (show intLt (asSigned (Ty.int 64).bits 1073741824) 0 = false from by kernel_rfl)
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg]
  rw (config := { transparency := .default }) [show unsigned (Ty.int 64).bits 1073741824 = 1073741824 from by kernel_rfl]
  word h3
  have small := (intLt_iff _ _).mp h3
  have kept := (shift_keeps cap nonneg small).2
  word kept.1
  word kept.2
  word (show intLt (unsigned (Ty.int 64).bits 1) 0 = false from by kernel_rfl)
  word (show intLe (Int.ofNat (Ty.int 64).bits) (unsigned (Ty.int 64).bits 1) = false from by kernel_rfl)
  have word2 := (shifted cap nonneg small).2
  rw (config := { transparency := .default }) [word2.1]
  run_to_word
  word (show intLt 0 2147483647 = true from by kernel_rfl)
  rw (config := { transparency := .default }) [word2.2]
  have ranged := (answer_in_range cap nonneg).2 small
  word ranged.1
  word ranged.2
  rfl
/-- From `2^30` on: `0`. The compiled code still shifts here, and for a large capacity the shift breaks its
    promise; whether it does or not, the answer does not depend on it. -/
private theorem refuses (cap : Int) (h : intLt (asSigned 64 cap) 1 = false) (h2 : intLt (asSigned 64 cap) 4096 = false) (h3 : intLt (asSigned 64 cap) 1073741824 = false)
    : run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 0) := by
  run_to_word
  rw (config := { transparency := .default }) [show asSigned (Ty.int 64).bits 1 = 1 from by kernel_rfl]
  word h
  obtain ⟨h0, nonneg⟩ := not_negative cap h
  word h0
  word (show intLt (asSigned (Ty.int 64).bits 4096) 0 = false from by kernel_rfl)
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg]
  rw (config := { transparency := .default }) [show unsigned (Ty.int 64).bits 4096 = 4096 from by kernel_rfl]
  word h2
  word h0
  word (show intLt (asSigned (Ty.int 64).bits 1073741824) 0 = false from by kernel_rfl)
  rw (config := { transparency := .default }) [show unsigned (Ty.int 64).bits 1073741824 = 1073741824 from by kernel_rfl]
  rw (config := { transparency := .default }) [unsigned_of_signed cap nonneg, h3]
  generalize keeps BinOp.shl (Ty.int 64).bits fitsSigned (asSigned (Ty.int 64).bits cap) (asSigned (Ty.int 64).bits 1)
    = signedKept
  generalize keeps BinOp.shl (Ty.int 64).bits fitsUnsigned (asSigned 64 cap) (unsigned (Ty.int 64).bits 1)
    = unsignedKept
  cases signedKept <;> cases unsignedKept <;> (
    run_to_word
    repeat (first
      | word (show intLt (unsigned (Ty.int 64).bits 1) 0 = false from by kernel_rfl)
      | word (show intLe (Int.ofNat (Ty.int 64).bits) (unsigned (Ty.int 64).bits 1) = false from by kernel_rfl)
      | word (show intLt 0 2147483647 = true from by kernel_rfl)
      | word (show asSigned (Ty.int 64).bits 0 = 0 from by kernel_rfl)
      | word (show intLe 0 0 = true from by kernel_rfl))
    rfl)

end Run

/-- Exact characterization of `osp_list_flat_next_cap` for EVERY 64-bit `cap`
    (#619): four times the capacity while it is small, then twice, and `0` once
    doubling could pass `INT32_MAX`. Neither product ever wraps. -/
private theorem flat_next_cap_exact (cap : Int) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap]
      = .ok (.int (if intLt (asSigned 64 cap) 1 then 64
                   else if intLt (asSigned 64 cap) 4096 then asSigned 64 cap * 4
                   else if intLt (asSigned 64 cap) 1073741824 then asSigned 64 cap * 2
                   else 0)) := by
  cases least : intLt (asSigned 64 cap) 1 with
  | true => exact nothing_yet cap least
  | false =>
    cases few : intLt (asSigned 64 cap) 4096 with
    | true => exact quadruples cap least few
    | false =>
      cases some' : intLt (asSigned 64 cap) 1073741824 with
      | true => exact doubles cap least few some'
      | false => exact refuses cap least few some'

-- WEAK: it only checks picked inputs.
/-- Not a claim: answers for given capacities. It counts for nothing. A wrong program makes one of these answers wrong, so the gate can show that
    Lean's kernel itself refuses it. -/
private theorem flat_next_cap_schedule :
    run EmittedListRt.«osp_list_flat_next_cap» [.int 0] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int (-5)] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 64] = .ok (.int 256) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 256] = .ok (.int 1024) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1024] = .ok (.int 4096) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 4096] = .ok (.int 8192) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741823] = .ok (.int 2147483646) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741824] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 9223372036854775807] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- A full buffer gets one at least twice and at most four times its size, and an empty one gets at most 64 slots, always a
    size that fits an `int32_t`; or, from 2^30 elements up and only there, the append is refused.
    If false: an append copies a full list into a buffer that is no bigger and writes past its end, a list that still has
    room to grow is refused, or a short list asks for gigabytes. -/
theorem flat_next_cap_grows (cap : Int) :
    ∃ next : Int, run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int next) ∧
      ((1 ≤ next ∧ asSigned 64 cap * 2 ≤ next ∧ next ≤ max 64 (asSigned 64 cap * 4) ∧ next < 2147483648) ∨
        (next = 0 ∧ 1073741824 ≤ asSigned 64 cap)) := by
  refine ⟨_, flat_next_cap_exact cap, ?_⟩
  have least_of : ∀ {a b : Int}, intLt a b = false → b ≤ a := fun no =>
    Int.not_lt.mp fun h => Bool.noConfusion (no.symm.trans ((intLt_iff _ _).mpr h))
  cases least : intLt (asSigned 64 cap) 1
  · have positive : 0 < asSigned 64 cap := Int.lt_of_lt_of_le (by decide) (least_of least)
    have some' : ∀ k : Int, 0 < k → 1 ≤ asSigned 64 cap * k := fun k more => Int.mul_pos positive more
    have twice : asSigned 64 cap * 2 ≤ asSigned 64 cap * 4 :=
      Int.mul_le_mul_of_nonneg_left (by decide) (Int.le_of_lt positive)
    cases few : intLt (asSigned 64 cap) 4096
    · cases room : intLt (asSigned 64 cap) 1073741824
      · exact Or.inr ⟨rfl, least_of room⟩
      · exact Or.inl ⟨some' 2 (by decide), Int.le_refl _, Int.le_trans twice (Int.le_max_right _ _),
          Int.mul_lt_mul_of_pos_right ((intLt_iff _ _).mp room) (by decide)⟩
    · exact Or.inl ⟨some' 4 (by decide), twice, Int.le_max_right _ _,
        Int.lt_trans (Int.mul_lt_mul_of_pos_right ((intLt_iff _ _).mp few) (by decide)) (by decide)⟩
  · have none' : asSigned 64 cap ≤ 0 := Int.le_of_lt_add_one ((intLt_iff _ _).mp least)
    exact Or.inl ⟨show (1 : Int) ≤ 64 by decide,
      Int.le_trans (Int.mul_le_mul_of_nonneg_right none' (by decide)) (show (0 : Int) * 2 ≤ 64 by decide),
      Int.le_max_left _ _, show (64 : Int) < 2147483648 by decide⟩

end EmittedFlatListGrowth
