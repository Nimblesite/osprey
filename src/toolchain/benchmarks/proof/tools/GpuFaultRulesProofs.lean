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
private theorem minus : (-1 : Int64).toInt = -1 := by decide

/-- Of two lanes that fail, the lower lane's word is strictly smaller (breaking ties on the same lane by fault kind),
    so the word the device keeps is always the first failing lane's, whatever each failed with.
    Given early: src/toolchain/crates/osprey-codegen/src/gpu_device/emit.rs#checked (each failing lane publishes its lane below chunkMax and kind 1, 2, or 3)
    Given late: src/toolchain/crates/osprey-codegen/src/gpu_device/emit.rs#checked (each failing lane publishes its lane below chunkMax and kind 1, 2, or 3)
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
    of a dispatch in which nothing failed, and gives back the lane's kind.
    Given real: src/toolchain/crates/osprey-codegen/src/gpu_device/emit.rs#checked (each failing lane publishes its lane below chunkMax and kind 1, 2, or 3)
    If this is false: a kernel that divided by zero is taken for one that worked, or for another fault. -/
theorem every_fault_is_read_back (lane kind : Int64) (real : Lane lane kind) :
    (0 ≤ (faultWord lane kind).toInt ∧ (faultWord lane kind).toInt < 2 ^ 32) ∧
      faulted (faultWord lane kind) = true ∧ kindOf (faultWord lane kind) = kind := by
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
  refine ⟨by omega, ?_, ?_⟩
  · rw [faulted, bne_iff_ne, ne_eq, eq_toInt, number, none_word]; omega
  · rw [eq_toInt, kind_number, number]; omega

/-- A launch that a kernel's fault ends answers strictly below -1 (never colliding with a -1 dispatch failure
    or non-negative success), and two failing lanes produce the same refusal if and only if they failed with
    the same fault kind.
    Given real: src/toolchain/crates/osprey-codegen/src/gpu_device/emit.rs#checked (each failing lane publishes its lane below chunkMax and kind 1, 2, or 3)
    Given other: src/toolchain/crates/osprey-codegen/src/gpu_device/emit.rs#checked (each failing lane publishes its lane below chunkMax and kind 1, 2, or 3)
    If this is false: the program cannot tell an arithmetic fault from a broken device, or one fault from another. -/
theorem refusal_names_the_fault (lane kind otherLane otherKind : Int64) (real : Lane lane kind)
    (other : Lane otherLane otherKind) :
    (let word := faultWord lane kind
     (refusal word).toInt < -1) ∧
      (refusal (faultWord lane kind) = refusal (faultWord otherLane otherKind) ↔ kind = otherKind) := by
  have back1 := (every_fault_is_read_back lane kind real).2.2
  have back2 := (every_fault_is_read_back otherLane otherKind other).2.2
  obtain ⟨_, _, _, _⟩ := real
  obtain ⟨_, _, _, _⟩ := other
  have num1 : (refusal (faultWord lane kind)).toInt = -1 - kind.toInt := by
    unfold refusal
    rw [back1, toInt_sub (by rw [minus]; unfold Fits; omega), minus]
  have num2 : (refusal (faultWord otherLane otherKind)).toInt = -1 - otherKind.toInt := by
    unfold refusal
    rw [back2, toInt_sub (by rw [minus]; unfold Fits; omega), minus]
  dsimp only
  refine ⟨by omega, ?_⟩
  rw [eq_toInt, eq_toInt, num1, num2]
  omega

/-- For any 64-bit word read back from the device, `faulted` flags every word other than the 32-bit all-ones
    sentinel (`noFault`), `kindOf` extracts its truncated remainder modulo 4, and `refusal` maps that remainder
    so `refusal word + kindOf word = -1`.
    If this is false: the host misreads the no-fault sentinel, decodes the wrong fault kind, or returns a refusal
    code that does not correspond to the fault kind. -/
theorem host_decodes_every_word (word : Int64) :
    (faulted word = true ↔ word.toInt ≠ 2 ^ 32 - 1) ∧
      (faulted noFault = false ∧ 0 ≤ noFault.toInt ∧ noFault.toInt < 2 ^ 32) ∧
      (kindOf word).toInt = word.toInt.tmod 4 ∧
      (refusal word).toInt + (kindOf word).toInt = -1 := by
  have none_word : noFault.toInt = 4294967295 := by decide
  have range := fits word
  unfold Fits at range
  have whole : (word / 4).toInt = word.toInt.tdiv 4 := by
    rw [toInt_div (by rw [four]; decide), four]
  have mod_rel : word.toInt - word.toInt.tdiv 4 * 4 = word.toInt.tmod 4 := by
    have h := Int.tmod_add_mul_tdiv word.toInt 4
    omega
  have mod_bounds : -3 ≤ word.toInt.tmod 4 ∧ word.toInt.tmod 4 ≤ 3 := by
    have hlt := Int.tmod_lt_of_pos word.toInt (by omega : (0 : Int) < 4)
    have hgt : -(4 : Int) < word.toInt.tmod 4 := by
      have := Int.tmod_lt_of_pos (-word.toInt) (by omega : (0 : Int) < 4)
      rw [Int.neg_tmod] at this
      omega
    omega
  have mod_sign : (0 ≤ word.toInt → 0 ≤ word.toInt.tmod 4) ∧ (word.toInt ≤ 0 → word.toInt.tmod 4 ≤ 0) :=
    ⟨fun h => Int.tmod_nonneg _ h, fun h => by have := Int.tmod_nonneg (b := 4) (by omega : 0 ≤ -word.toInt); rw [Int.neg_tmod] at this; omega⟩
  have prod4 : (word / 4 * 4).toInt = word.toInt.tdiv 4 * 4 := by
    rw [toInt_mul (by unfold Fits; rw [whole, four]; omega), whole, four]
  have kind_val : (kindOf word).toInt = word.toInt.tmod 4 := by
    unfold kindOf
    rw [toInt_sub (by unfold Fits; rw [prod4]; omega), prod4]
    exact mod_rel
  have ref_val : (refusal word).toInt = -1 - word.toInt.tmod 4 := by
    unfold refusal
    rw [toInt_sub (by unfold Fits; rw [minus, kind_val]; omega), minus, kind_val]
  refine ⟨?_, ?_, kind_val, by omega⟩
  · rw [faulted, bne_iff_ne, ne_eq, eq_toInt, none_word]; omega
  · refine ⟨by decide, by omega, by omega⟩

/-- A dispatch runs all remaining lanes when it cannot fail, and caps them at `chunkMax` (the 30-bit lane limit
    `2^30 - 1`) when it may fail, always making positive progress without running past `count`.
    Given some: src/toolchain/compiler/runtime/gpu_runtime.c#launch_chunks (launch_chunks starts at base = 0 and advances by positive chunk sizes)
    Given left: src/toolchain/compiler/runtime/gpu_runtime.c#launch_chunks (launch_chunks loops only while base < count)
    If this is false: a launch never ends, a kernel runs past its buffer, or a lane's fault is read as no
    fault at all. -/
theorem chunk_stays_inside (count base : Int64) (mayFail : Bool) (some : 0 ≤ base.toInt)
    (left : base.toInt < count.toInt) :
    (chunkLanes count base mayFail).toInt =
        (if mayFail then min (count.toInt - base.toInt) (2 ^ 30 - 1) else count.toInt - base.toInt) ∧
      0 < chunkMax.toInt ∧ chunkMax.toInt < 2 ^ 30 := by
  have most : chunkMax.toInt = 1073741823 := by decide
  have range := fits count
  unfold Fits at range
  have rest : (count - base).toInt = count.toInt - base.toInt := toInt_sub (by unfold Fits; omega)
  refine ⟨?_, by omega, by omega⟩
  unfold chunkLanes
  cases mayFail with
  | false => simp [rest]
  | true =>
    by_cases over : chunkMax < count - base
    · have big := Int64.lt_iff_toInt_lt.mp over
      rw [rest, most] at big
      simp [over, most]; omega
    · have small : ¬ chunkMax.toInt < (count - base).toInt := fun yes => over (Int64.lt_iff_toInt_lt.mpr yes)
      rw [rest, most] at small
      simp [over, rest]; omega

end runtime.GpuFaultRulesProofs
