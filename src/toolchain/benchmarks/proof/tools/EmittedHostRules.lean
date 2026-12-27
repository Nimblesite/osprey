/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [BUILTIN-FILE-MODE] [BUILTIN-FILE-REMOVE]
   Proves the compiled C of the file builtins' pure decisions (`host_rules.h`, generated into `host_rules_gen.h`
   from `host_rules.lean`):
   - `osp_win_mode_bits`: for EVERY pair of flags, a Windows path's mode is exactly
     0444/0666 for a read-only/writable file and 0555/0777 for a directory. No file is
     ever executable and a read-only path never carries a write bit.
   - `osp_path_absent`: exactly ENOENT (2) and ENOTDIR (20) mean "not there", so a
     removal of a missing path succeeds and every other failure is reported.
   - `osp_random_count_ok`: SIX CHOSEN COUNTS ONLY. `0` and `65536` are accepted, and `-1`, the
     least `int`, `65537` and the largest `int` are refused. No theorem covers every count.

   `EmittedHostRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles them with the command that builds
   `bin/file_runtime.o`, nothing added. NOT COVERED: `bin/arc/file_runtime.o`, the other copies of the same
   header's rules, and the callers of the rules.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedHostRt

namespace EmittedHostRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedHostRt` on `args`; its return value. -/
def run := runLeaf EmittedHostRt.module

/-- The same for a function that calls another. -/
def call (index : Nat) (args : List Val) : Except Fault Val :=
  (runFn EmittedHostRt.module 4 index args St.empty).map (·.1)

/-! ### `osp_win_mode_bits` -/

/-- The exact mode for every one of the four flag combinations. -/
theorem win_mode_exact (readonly directory : Bool) :
    run EmittedHostRt.«osp_win_mode_bits» [flag readonly, flag directory]
      = .ok (.int (if directory then (if readonly then 365 else 511)
                   else (if readonly then 292 else 438))) := by
  cases readonly <;> cases directory <;> kernel_rfl

theorem win_mode_file_writable :
    run EmittedHostRt.«osp_win_mode_bits» [flag false, flag false] = .ok (.int 438) := by kernel_rfl

theorem win_mode_file_readonly :
    run EmittedHostRt.«osp_win_mode_bits» [flag true, flag false] = .ok (.int 292) := by kernel_rfl

theorem win_mode_dir_writable :
    run EmittedHostRt.«osp_win_mode_bits» [flag false, flag true] = .ok (.int 511) := by kernel_rfl

theorem win_mode_dir_readonly :
    run EmittedHostRt.«osp_win_mode_bits» [flag true, flag true] = .ok (.int 365) := by kernel_rfl

/-! ### `osp_path_absent` -/

theorem absent_enoent : call EmittedHostRt.«osp_path_absent» [.int 2] = .ok (.int 1) := by kernel_rfl
theorem absent_enotdir : call EmittedHostRt.«osp_path_absent» [.int 20] = .ok (.int 1) := by kernel_rfl
theorem present_no_error : call EmittedHostRt.«osp_path_absent» [.int 0] = .ok (.int 0) := by kernel_rfl
theorem present_eacces : call EmittedHostRt.«osp_path_absent» [.int 13] = .ok (.int 0) := by kernel_rfl
theorem present_eisdir : call EmittedHostRt.«osp_path_absent» [.int 21] = .ok (.int 0) := by kernel_rfl
theorem present_negative : call EmittedHostRt.«osp_path_absent» [.int (-2)] = .ok (.int 0) := by kernel_rfl

/-! ### `osp_random_count_ok` -/

theorem random_zero_ok : run EmittedHostRt.«osp_random_count_ok» [.int 0] = .ok (.int 1) := by kernel_rfl
theorem random_cap_ok :
    run EmittedHostRt.«osp_random_count_ok» [.int 65536] = .ok (.int 1) := by kernel_rfl
theorem random_past_cap_refused :
    run EmittedHostRt.«osp_random_count_ok» [.int 65537] = .ok (.int 0) := by kernel_rfl
theorem random_negative_refused :
    run EmittedHostRt.«osp_random_count_ok» [.int (-1)] = .ok (.int 0) := by kernel_rfl
theorem random_min_refused :
    run EmittedHostRt.«osp_random_count_ok» [.int (-9223372036854775808)] = .ok (.int 0) := by
  kernel_rfl
theorem random_max_refused :
    run EmittedHostRt.«osp_random_count_ok» [.int 9223372036854775807] = .ok (.int 0) := by
  kernel_rfl

end EmittedHostRules
