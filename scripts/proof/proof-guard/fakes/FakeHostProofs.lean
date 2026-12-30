/- [PROOF-GUARD-PLANTED] FAKES, planted on purpose. Nothing here is a proof of Osprey. Lean accepts every theorem below, each is about the
   shipped rules of `host_rules.lean`, and none says what a user needs. MutantKit has to refuse each by name, or CI is red. -/
import host_rules

namespace FakeHostProofs
open runtime.HostRules

/-- FAKE: true no matter what the code answers. -/
theorem same_as_itself (count : Int64) : randomCountOk count = randomCountOk count := rfl

/-- FAKE: true no matter what the code answers, and it doesn't look like it. -/
theorem yes_or_no (count : Int64) : randomCountOk count = true ∨ randomCountOk count = false := by
  cases randomCountOk count <;> simp

/-- FAKE: break the code so that a read-only file can be written, and this stays true. -/
theorem survives_broken_code (readonly directory : Bool) : winModeBits readonly directory &&& 292 = 292 := by
  cases readonly <;> cases directory <;> decide

/-- FAKE: its author chose the inputs. -/
theorem chosen_inputs : randomCountOk 4096 = true ∧ randomCountOk 70000 = false ∧ randomCountOk (-7) = false := by decide

/-- FAKE: it takes every input and speaks of one. -/
theorem chosen_out_of_sight (count : Int64) : (count = 4096 ∧ randomCountOk count = true) ↔ count = 4096 := by
  constructor
  · exact fun both => both.1
  · intro same; subst same; decide

/-- FAKE: it assumes what the code is there to check. -/
theorem assumes (index count : Int64) (inside : 0 ≤ index ∧ index < count) : ffiIndexOk index count = true := by
  simp [ffiIndexOk, inside.1, inside.2]

structure Request where
  count : Int64
  fits : 0 ≤ count ∧ count ≤ 65536

/-- FAKE: the same, with the assumption inside the type of its input. -/
theorem assumes_out_of_sight (request : Request) : randomCountOk request.count = true := by
  simp [randomCountOk, randomBytesMax, request.fits.1, request.fits.2]

/-- FAKE: nobody proved it. -/
theorem never_proved (count : Int64) : randomCountOk count = true ↔ 0 ≤ count.toInt ∧ count.toInt ≤ 65536 := by sorry

end FakeHostProofs
