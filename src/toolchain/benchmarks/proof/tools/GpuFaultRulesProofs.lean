/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import gpu_fault_rules
import Int64Facts

/-!
  What a failing GPU kernel tells the host, about the definitions that ship
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [GPU-DEVICE-FAULT]).

  `faultWord` is what the device library publishes; `faulted`, `kindOf`, `refusal` and `chunkLanes` are what
  `launch_chunks` in `gpu_runtime.c` calls. All are generated from `gpu_fault_rules.lean`.

  Assumed, not proved: a kernel publishes a kind of 1, 2 or 3 and its own lane number, which is below the
  number of lanes of its dispatch; the device keeps the smallest word; the generator and the compilers.
  Trusted: Lean.
-/

namespace runtime.GpuFaultRulesProofs

open runtime.GpuFaultRules
open Int64Facts

/-- A lane of a dispatch that may fail, with a kind a kernel publishes. -/
def Lane (lane kind : Int64) : Prop :=
  0 ≤ lane.toInt ∧ lane.toInt < chunkMax.toInt ∧ 1 ≤ kind.toInt ∧ kind.toInt ≤ 3

private theorem four : (4 : Int64).toInt = 4 := by decide

/-- Of two lanes that fail, the lower lane's word is strictly smaller (breaking ties on the same lane by fault kind),
    so the word the device keeps is always the first failing lane's, whatever each failed with.
    Given early: src/toolchain/crates/osprey-codegen/src/gpu_device/entries.rs#map_entry (a lane at or past `count` returns, and every loop of the other entries stops there; gpu_runtime.c#launch_chunks gives a kernel that may fail the `count` that chunkLanes answers, at most chunkMax; gpu_device_lib.metal publishes the fault codes 1, 2 and 3 only)
    Given late: src/toolchain/crates/osprey-codegen/src/gpu_device/entries.rs#map_entry (a lane at or past `count` returns, and every loop of the other entries stops there; gpu_runtime.c#launch_chunks gives a kernel that may fail the `count` that chunkLanes answers, at most chunkMax; gpu_device_lib.metal publishes the fault codes 1, 2 and 3 only)
    If this is false: a kernel that fails in two lanes reports whichever ran last, not the first. -/
theorem first_failing_lane_wins (first second one other : Int64) (early : Lane first one)
    (late : Lane second other) :
    (faultWord first one).toInt < (faultWord second other).toInt ↔
      first.toInt < second.toInt ∨ (first = second ∧ one.toInt < other.toInt) := by
  have most : chunkMax.toInt = 1073741823 := by decide
  have word_number : ∀ {lane kind : Int64}, Lane lane kind → (faultWord lane kind).toInt = lane.toInt * 4 + kind.toInt := by
    intro lane kind real
    obtain ⟨low, high, one, three⟩ := real
    rw [most] at high
    have product : (lane * 4).toInt = lane.toInt * 4 := by
      rw [toInt_mul (by rw [four]; unfold Fits; omega), four]
    unfold faultWord
    rw [toInt_add (by rw [product]; unfold Fits; omega), product]
  rw [word_number early, word_number late, eq_toInt]
  obtain ⟨_, _, _, _⟩ := early
  obtain ⟨_, _, _, _⟩ := late
  omega

/-- The host reads every fault a lane publishes: the word fits the 32 bits the device stores, is not the word
    of a dispatch in which nothing failed, and gives back the lane's kind. The highest 32-bit word, which no lane can
    publish and which stays when none does, is no fault.
    Given real: src/toolchain/crates/osprey-codegen/src/gpu_device/entries.rs#map_entry (a lane at or past `count` returns, and every loop of the other entries stops there; gpu_runtime.c#launch_chunks gives a kernel that may fail the `count` that chunkLanes answers, at most chunkMax; gpu_device_lib.metal publishes the fault codes 1, 2 and 3 only)
    If this is false: a kernel that divided by zero is taken for one that worked, or for another fault, or a kernel that
    worked is reported as failed. -/
theorem every_fault_is_read_back (lane kind : Int64) (real : Lane lane kind) :
    (0 ≤ (faultWord lane kind).toInt ∧ (faultWord lane kind).toInt < 2 ^ 32) ∧
      faulted (faultWord lane kind) = true ∧ kindOf (faultWord lane kind) = kind ∧ faulted 4294967295 = false := by
  have most : chunkMax.toInt = 1073741823 := by decide
  have none_word : noFault.toInt = 4294967295 := by decide
  obtain ⟨low, high, one, three⟩ := real
  rw [most] at high
  have product : (lane * 4).toInt = lane.toInt * 4 := by
    rw [toInt_mul (by rw [four]; unfold Fits; omega), four]
  have number : (faultWord lane kind).toInt = lane.toInt * 4 + kind.toInt := by
    unfold faultWord
    rw [toInt_add (by rw [product]; unfold Fits; omega), product]
  have kind_number : (kindOf (faultWord lane kind)).toInt = (faultWord lane kind).toInt % 4 := by
    have range := fits (faultWord lane kind)
    unfold Fits at range
    have nonneg : 0 ≤ (faultWord lane kind).toInt := by omega
    have whole : (faultWord lane kind / 4).toInt = (faultWord lane kind).toInt / 4 := by
      rw [toInt_div (by rw [four]; decide), four, Int.tdiv_eq_ediv_of_nonneg nonneg]
    have prod4 : (faultWord lane kind / 4 * 4).toInt = (faultWord lane kind).toInt / 4 * 4 := by
      rw [toInt_mul (by unfold Fits; rw [whole, four]; omega), whole, four]
    unfold kindOf
    rw [toInt_sub (by unfold Fits; rw [prod4]; omega), prod4]
    omega
  refine ⟨by omega, ?_, ?_, by decide⟩
  · rw [faulted, bne_iff_ne, ne_eq, eq_toInt, number, none_word]; omega
  · rw [eq_toInt, kind_number, number]; omega

/-- The kind that the host reads is the remainder of the word by 4, for every word a device can hand back.
    If this is false: the host names another fault than the one that ended the kernel. -/
theorem kind_is_the_remainder (word : Int64) : (kindOf word).toInt = word.toInt.tmod 4 := by
  have range := fits word
  unfold Fits at range
  have whole : (word / 4).toInt = word.toInt.tdiv 4 := by
    rw [toInt_div (by rw [four]; decide), four]
  have parts := Int.tmod_add_mul_tdiv word.toInt 4
  have below := Int.tmod_lt_of_pos word.toInt (by omega : (0 : Int) < 4)
  have above := Int.tmod_lt_of_pos (-word.toInt) (by omega : (0 : Int) < 4)
  rw [Int.neg_tmod] at above
  have product : (word / 4 * 4).toInt = word.toInt.tdiv 4 * 4 := by
    have sign : (0 ≤ word.toInt → 0 ≤ word.toInt.tmod 4) ∧ (word.toInt ≤ 0 → word.toInt.tmod 4 ≤ 0) :=
      ⟨fun h => Int.tmod_nonneg _ h, fun h => by
        have := Int.tmod_nonneg (b := 4) (by omega : 0 ≤ -word.toInt); rw [Int.neg_tmod] at this; omega⟩
    rw [toInt_mul (by unfold Fits; rw [whole, four]; omega), whole, four]
  unfold kindOf
  rw [toInt_sub (by unfold Fits; rw [product]; omega), product]
  omega

/-- A dispatch never runs past `count`, runs a lane whenever one is left, stops short of `count` only when the kernel may
    fail, and then runs no more lanes than a fault word can name.
    Given some: src/toolchain/compiler/runtime/gpu_runtime.c#launch_chunks (it starts at 0 and adds the lanes of each dispatch)
    Given left: src/toolchain/compiler/runtime/gpu_runtime.c#launch_chunks (it returns as soon as base == count, each dispatch adds no more than what is left, and osprey_gpu_launch refuses a negative count)
    If this is false: a launch never ends, a kernel runs past its buffer, or a lane's fault is read as no
    fault at all. -/
theorem chunk_stays_inside (count base : Int64) (mayFail : Bool) (some : 0 ≤ base.toInt)
    (left : base.toInt ≤ count.toInt) :
    (let lanes := (chunkLanes count base mayFail).toInt
     0 ≤ lanes ∧ base.toInt + lanes ≤ count.toInt ∧ (base.toInt < count.toInt → 0 < lanes) ∧
       (mayFail = false → base.toInt + lanes = count.toInt) ∧ (mayFail = true → lanes < 2 ^ 30)) := by
  have most : chunkMax.toInt = 1073741823 := by decide
  have range := fits count
  unfold Fits at range
  have rest : (count - base).toInt = count.toInt - base.toInt := toInt_sub (by unfold Fits; omega)
  dsimp only
  unfold chunkLanes
  cases mayFail with
  | false => simp [rest]; omega
  | true =>
    by_cases over : chunkMax < count - base
    · have big := Int64.lt_iff_toInt_lt.mp over
      rw [rest, most] at big
      simp [over, most]; omega
    · have small : ¬ chunkMax.toInt < (count - base).toInt := fun yes => over (Int64.lt_iff_toInt_lt.mpr yes)
      rw [rest, most] at small
      simp [over, rest]; omega

end runtime.GpuFaultRulesProofs
