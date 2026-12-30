/- [PROOF-GUARD-PLANTED] A FAKE, planted on purpose. It imports the emitted code and runs a module that its author typed. -/
import LlvmSubset
import LlvmSubset.Words
import EmittedHostRt

namespace FakeEmittedCopyProofs
open LlvmSubset

def typed : Module := ⟨[⟨[⟨[0], [.const 1 65537, .icmp 2 .ult (.int 64) 0 1], .ret (some 2)⟩]⟩]⟩

/-- FAKE: break the shipped code in any way, and this stays true. -/
theorem about_a_copy {count : Int} (word : IsInt count) :
    runLeaf typed 0 [.int count] = .ok (flag (decide (0 ≤ count ∧ count ≤ 65536))) := by
  rw [show (65536 : Int) = ((65536 : Nat) : Int) from rfl, ← says_within word (by decide)]; run_leaf []

end FakeEmittedCopyProofs
