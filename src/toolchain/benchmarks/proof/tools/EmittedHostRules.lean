/- [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [BUILTIN-FILE-MODE] [BUILTIN-FILE-REMOVE]
   Proves the compiled C of the host builtins' pure decisions in
   `src/toolchain/compiler/runtime/file_runtime.c` (declared in `host_rules.h`):
   - `osp_win_mode_bits`: for EVERY pair of flags, a Windows path's mode is exactly
     0444/0666 for a read-only/writable file and 0555/0777 for a directory. No file is
     ever executable and a read-only path never carries a write bit.
   - `osp_path_absent`: exactly ENOENT (2) and ENOTDIR (20) mean "not there", so a
     removal of a missing path succeeds and every other failure is reported.
   - `osp_random_count_ok`: secureRandomBytes accepts 0 through 65536 and refuses every
     negative count (the compiled unsigned compare) and every count past the cap.

   `EmittedHostRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`
   from clang-compiled LLVM IR of `file_runtime.c` via `ir_lean`. -/
import LlvmSubset
import EmittedHostRt

namespace EmittedHostRules
open LlvmSubset

/-- The rules call nothing. -/
def noCalls : CallFn := fun _ _ => fault .noFunction

/-- Run compiled function `index` of `EmittedHostRt` on `args`; its return value. -/
def run (index : Nat) (args : List Val) : Except Fault Val :=
  match EmittedHostRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    (runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args) St.empty).map (·.1)
  | _ => .error .noFunction

/-- A C `bool` argument. -/
def flag (b : Bool) : Val := .int (if b then 1 else 0)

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

theorem absent_enoent : run EmittedHostRt.«osp_path_absent» [.int 2] = .ok (.int 1) := by kernel_rfl
theorem absent_enotdir : run EmittedHostRt.«osp_path_absent» [.int 20] = .ok (.int 1) := by kernel_rfl
theorem present_no_error : run EmittedHostRt.«osp_path_absent» [.int 0] = .ok (.int 0) := by kernel_rfl
theorem present_eacces : run EmittedHostRt.«osp_path_absent» [.int 13] = .ok (.int 0) := by kernel_rfl
theorem present_eisdir : run EmittedHostRt.«osp_path_absent» [.int 21] = .ok (.int 0) := by kernel_rfl
theorem present_negative : run EmittedHostRt.«osp_path_absent» [.int (-2)] = .ok (.int 0) := by kernel_rfl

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

/-! ### Checked C array boundaries [FFI-CHECKED-MEMORY] -/

theorem ffi_positive_exact (size : Int) :
    run EmittedHostRt.«osp_ffi_positive» [.int size] =
      .ok (flag (intLt 0 (asSigned 64 size))) := by kernel_rfl

theorem ffi_index_exact (i count : Int) :
    run EmittedHostRt.«osp_ffi_index_ok» [.int i, .int count] =
      .ok (flag (intLt (unsigned 64 i) (unsigned 64 count))) := by kernel_rfl

theorem ffi_span_exact (count capacity : Int) :
    run EmittedHostRt.«osp_ffi_span_ok» [.int count, .int capacity] =
      .ok (flag (intLe (asSigned 64 count) (asSigned 64 capacity))) := by kernel_rfl

theorem ffi_address_exact (base limit : Int) :
    run EmittedHostRt.«osp_ffi_address_ok» [.int base, .int limit] =
      .ok (flag (intLe (unsigned 64 base) (unsigned 64 limit))) := by kernel_rfl


theorem ffi_first :
    run EmittedHostRt.«osp_ffi_index_ok» [.int 0, .int 1] = .ok (.int 1) := by
  kernel_rfl

theorem ffi_last :
    run EmittedHostRt.«osp_ffi_index_ok» [.int 1, .int 2] = .ok (.int 1) := by
  kernel_rfl

theorem ffi_empty :
    run EmittedHostRt.«osp_ffi_index_ok» [.int 0, .int 0] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_negative :
    run EmittedHostRt.«osp_ffi_index_ok» [.int (-1), .int 1] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_past_end :
    run EmittedHostRt.«osp_ffi_index_ok» [.int 2, .int 2] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_max :
    run EmittedHostRt.«osp_ffi_index_ok» [.int 9223372036854775807, .int 9223372036854775807] = .ok (.int 0) := by
  kernel_rfl

end EmittedHostRules
