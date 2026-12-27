/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [BUILTIN-FILE-MODE] [BUILTIN-FILE-REMOVE]
   Proves the compiled C of the file builtins' pure decisions (`host_rules.h`, generated into `host_rules_gen.h`
   from `host_rules.lean`):
   what mode a Windows path is given, which errors mean "not there", and which counts `secureRandomBytes` takes. Every
   theorem is about every input.

   `EmittedHostRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles them with the command that builds
   `bin/file_runtime.o`, nothing added. NOT COVERED: `bin/arc/file_runtime.o`, the other copies of the same
   header's rules, and the callers of the rules.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import LlvmSubset.Words
import EmittedHostRt

namespace EmittedHostRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedHostRt` on `args`; its return value. -/
def run := runLeaf EmittedHostRt.module

/-- The same for a function that calls another. -/
def call (index : Nat) (args : List Val) : Except Fault Val :=
  (runFn EmittedHostRt.module 4 index args St.empty).map (·.1)

/-! ### `osp_win_mode_bits`: the mode that Windows is said to give a path -/

/-- The right to read (4), to write (2) or to open (1) a path, for its owner, its group and everyone. -/
def toAll (right : Nat) : Nat := 64 * right + 8 * right + right

/-- If false: a program is told that it may write to a read-only path or not to another, that it may not read a path, or that a
    file can be run and a folder can't be opened. -/
theorem win_mode_every (readonly directory : Bool) :
    run EmittedHostRt.«osp_win_mode_bits» [flag readonly, flag directory]
      = .ok (.int (toAll 4 + (if readonly then 0 else toAll 2) + (if directory then toAll 1 else 0) : Nat)) := by
  cases readonly <;> cases directory <;> kernel_rfl

/-! ### `osp_path_absent` and `osp_path_absent_of` -/

/-- If false: a path that is there is reported missing, so a failure to read it passes for success, or a missing one is an error.
    The platform's two numbers for "not there" may be any two. -/
theorem absent_of_every {err noEntry notFolder : Int} (he : IsInt err) (hn : IsInt noEntry) (hf : IsInt notFolder) :
    run EmittedHostRt.«osp_path_absent_of» [.int err, .int noEntry, .int notFolder] =
      .ok (flag (decide (err = noEntry ∨ err = notFolder))) := by
  rw [Bool.decide_or, ← same_word he hn, ← same_word he hf]; run_leaf []

/-- If false: another failure than ENOENT (2) and ENOTDIR (20), say "permission denied", passes for "the path is not there". -/
theorem absent_every {err : Int} (he : IsInt err) :
    call EmittedHostRt.«osp_path_absent» [.int err] = .ok (flag (decide (err = 2 ∨ err = 20))) := by
  have answer (a b : Int) : runFn EmittedHostRt.module 3 0 [.int err, .int a, .int b] St.empty =
      .ok (flag (intEq (asSigned 64 err) (asSigned 64 a) || intEq (asSigned 64 err) (asSigned 64 b)), St.empty) := by
    refine runFn_returns (env := ?env) (st := St.empty) rfl rfl ?ran ?left
    case ran => step_all []
    case left => same_answer
  rw [Bool.decide_or, ← same_word he (by decide), ← same_word he (by decide)]
  have asks : runFn EmittedHostRt.module 4 3 [.int err] St.empty =
      .ok (flag (intEq (asSigned 64 err) (asSigned 64 2) || intEq (asSigned 64 err) (asSigned 64 20)), St.empty) := by
    refine runFn_returns (env := ?after) (st := St.empty) rfl rfl ?ran ?left
    case ran => refine step_const.trans (step_const.trans ((step_call rfl (answer _ _)).trans ?_)); step_all []
    case left => same_answer
  exact congrArg (Except.map (·.1)) asks

/-! ### `osp_random_count_ok` -/

/-- If false: `secureRandomBytes` is refused a count that it can draw, or draws a negative one or more than 65536 bytes. -/
theorem random_count_every {count : Int} (word : IsInt count) :
    run EmittedHostRt.«osp_random_count_ok» [.int count] = .ok (flag (decide (0 ≤ count ∧ count ≤ 65536))) := by
  rw [show (65536 : Int) = ((65536 : Nat) : Int) from rfl, ← says_within word (by decide)]; run_leaf []

end EmittedHostRules
