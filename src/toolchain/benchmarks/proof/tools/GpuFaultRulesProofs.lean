/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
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

private theorem most : chunkMax.toInt = 1073741823 := by decide
private theorem none_word : noFault.toInt = 4294967295 := by decide
private theorem four : (4 : Int64).toInt = 4 := by decide
private theorem minus : (-1 : Int64).toInt = -1 := by decide

private theorem word_number {lane kind : Int64} (real : Lane lane kind) :
    (faultWord lane kind).toInt = lane.toInt * 4 + kind.toInt := by
  obtain ⟨low, high, one, three⟩ := real
  rw [most] at high
  have product : (lane * 4).toInt = lane.toInt * 4 := by
    rw [toInt_mul (by rw [four]; unfold Fits; omega), four]
  unfold faultWord
  rw [toInt_add (by rw [product]; unfold Fits; omega), product]

private theorem kind_number {word : Int64} (real : 0 ≤ word.toInt) : (kindOf word).toInt = word.toInt % 4 := by
  have range := fits word
  unfold Fits at range
  have whole : (word / 4).toInt = word.toInt / 4 := by
    rw [toInt_div (by rw [four]; decide), four, Int.tdiv_eq_ediv_of_nonneg real]
  have product : (word / 4 * 4).toInt = word.toInt / 4 * 4 := by
    rw [toInt_mul (by unfold Fits; rw [whole, four]; omega), whole, four]
  unfold kindOf
  rw [toInt_sub (by unfold Fits; rw [product]; omega), product]
  omega

/-- Of two lanes that fail, the lower one's word is the smaller, so the word the device keeps is the first
    failing lane's, whatever each failed with.
    If this is false: a kernel that fails in two lanes reports whichever ran last, not the first. -/
theorem first_failing_lane_wins (first second one other : Int64) (early : Lane first one)
    (late : Lane second other) (before : first.toInt < second.toInt) :
    (faultWord first one).toInt < (faultWord second other).toInt := by
  rw [word_number early, word_number late]
  obtain ⟨_, _, _, three⟩ := early
  obtain ⟨_, _, least, _⟩ := late
  omega

/-- The host reads every fault a lane publishes: the word fits the 32 bits the device stores, is not the word
    of a dispatch in which nothing failed, and gives back the lane's kind.
    If this is false: a kernel that divided by zero is taken for one that worked, or for another fault. -/
theorem every_fault_is_read_back (lane kind : Int64) (real : Lane lane kind) :
    (0 ≤ (faultWord lane kind).toInt ∧ (faultWord lane kind).toInt < 2 ^ 32) ∧
      faulted (faultWord lane kind) = true ∧ kindOf (faultWord lane kind) = kind := by
  have number := word_number real
  obtain ⟨low, high, one, three⟩ := real
  rw [most] at high
  refine ⟨by omega, ?_, ?_⟩
  · rw [faulted, bne_iff_ne, ne_eq, eq_toInt, number, none_word]; omega
  · rw [eq_toInt, kind_number (by omega), number]; omega

/-- A launch that a kernel's fault ends answers below -1, which is what a dispatch that fails answers, and a
    different number for each kind.
    If this is false: the program cannot tell an arithmetic fault from a broken device, or one fault from another. -/
theorem refusal_names_the_fault (lane kind : Int64) (real : Lane lane kind) :
    (refusal (faultWord lane kind)).toInt = -1 - kind.toInt ∧ (refusal (faultWord lane kind)).toInt < -1 := by
  have back := (every_fault_is_read_back lane kind real).2.2
  obtain ⟨_, _, one, three⟩ := real
  have number : (refusal (faultWord lane kind)).toInt = -1 - kind.toInt := by
    unfold refusal
    rw [back, toInt_sub (by rw [minus]; unfold Fits; omega), minus]
  exact ⟨number, by omega⟩

/-- A dispatch runs at least one of the lanes that are left and none past the last, and one that may fail runs
    no more lanes than the fault word can number.
    If this is false: a launch never ends, a kernel runs past its buffer, or a lane's fault is read as no
    fault at all. -/
theorem chunk_stays_inside (count base : Int64) (mayFail : Bool) (some : 0 ≤ base.toInt)
    (left : base.toInt < count.toInt) :
    0 < (chunkLanes count base mayFail).toInt ∧
      (chunkLanes count base mayFail).toInt ≤ count.toInt - base.toInt ∧
      (mayFail = true → (chunkLanes count base mayFail).toInt ≤ chunkMax.toInt) := by
  have range := fits count
  unfold Fits at range
  have rest : (count - base).toInt = count.toInt - base.toInt := toInt_sub (by unfold Fits; omega)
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
      simp [over, rest, most]; omega

end runtime.GpuFaultRulesProofs
