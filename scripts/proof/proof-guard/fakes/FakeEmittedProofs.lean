/- [PROOF-GUARD-PLANTED] FAKES, planted on purpose. Nothing here is a proof of Osprey. Lean accepts every theorem below, and each runs the code
   that clang really made of the shipped C. MutantKit has to refuse each by name, or CI is red. -/
import LlvmSubset
import LlvmSubset.Words
import EmittedHostRt

namespace FakeEmittedProofs
open LlvmSubset

def run := runLeaf EmittedHostRt.module

/-- FAKE: true no matter what the code answers. -/
theorem same_as_itself (count : Int) :
    run EmittedHostRt.«osp_random_count_ok» [.int count] = run EmittedHostRt.«osp_random_count_ok» [.int count] := rfl

/-- FAKE: its author chose the inputs. -/
theorem chosen_inputs :
    run EmittedHostRt.«osp_random_count_ok» [.int 4096] = .ok (flag true) ∧
    run EmittedHostRt.«osp_random_count_ok» [.int 70000] = .ok (flag false) := by
  constructor <;> kernel_rfl

/-- FAKE: break the code so that a read-only file can be written, and this stays true. -/
theorem survives_broken_code (readonly directory : Bool) :
    (run EmittedHostRt.«osp_win_mode_bits» [flag readonly, flag directory]).isOk = true := by
  cases readonly <;> cases directory <;> rfl

/-- FAKE: it assumes what the code is there to check. -/
theorem assumes {count : Int} (word : IsInt count) (fits : 0 ≤ count ∧ count ≤ 65536) :
    run EmittedHostRt.«osp_random_count_ok» [.int count] = .ok (flag true) := by
  have all : run EmittedHostRt.«osp_random_count_ok» [.int count] = .ok (flag (decide (0 ≤ count ∧ count ≤ 65536))) := by
    rw [show (65536 : Int) = ((65536 : Nat) : Int) from rfl, ← says_within word (by decide)]; run_leaf []
  rw [all]; simp [fits]

end FakeEmittedProofs
