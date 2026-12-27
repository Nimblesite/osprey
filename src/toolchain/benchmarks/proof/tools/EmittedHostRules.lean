/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-HOST-RULES] [BUILTIN-FILE-RULES] [BUILTIN-FILE-MODE] [BUILTIN-FILE-REMOVE]
   Proves the compiled C of the host builtins' pure decisions in
   `src/toolchain/compiler/runtime/file_runtime.c` (declared in `host_rules.h`):
   - `osp_win_mode_bits`: for EVERY pair of flags, a Windows path's mode is exactly
     0444/0666 for a read-only/writable file and 0555/0777 for a directory. No file is
     ever executable and a read-only path never carries a write bit.
   - `osp_path_absent`: exactly ENOENT (2) and ENOTDIR (20) mean "not there", so a
     removal of a missing path succeeds and every other failure is reported.
   - `osp_random_count_ok`: SIX CHOSEN COUNTS ONLY. `0` and `65536` are accepted, and `-1`, the
     least `int`, `65537` and the largest `int` are refused. No theorem covers every count.

   `EmittedHostRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`
   from clang-compiled LLVM IR of `file_runtime.c` via `ir_lean`.

   WHAT THIS IS ABOUT: the six rules as the gate's clang compiles `file_runtime.c` with the command that builds
   `bin/file_runtime.o`, nothing added. NOT COVERED: `bin/arc/file_runtime.o`, which is built from the same file
   behind a shim, and the callers of the rules.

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
/-- Continue from the two emitted comparisons, splitting their results only. -/
private def indexTail (i n : Int) (lower upper : Bool) :=
  (runBlocks noCalls 4 EmittedHostRt.fn0 16
    ⟨[], [.bin 5 .and (.int 1) 3 4], .ret (some 5)⟩
    [(4, flag upper), (3, flag lower), (2, .int (-1)), (0, .int i), (1, .int n)]
    St.empty).map (·.1)

theorem ffi_index_exact (i count : Int) :
    run EmittedHostRt.«osp_ffi_index_ok» [.int i, .int count] =
      .ok (flag (intLt (-1) (asSigned 64 i) && intLt (asSigned 64 i) (asSigned 64 count))) := by
  have indexChecks : run EmittedHostRt.«osp_ffi_index_ok» [.int i, .int count] =
      indexTail i count (intLt (-1) (asSigned 64 i))
        (intLt (asSigned 64 i) (asSigned 64 count)) := by kernel_rfl
  refine Eq.trans indexChecks ?_
  cases intLt (-1) (asSigned 64 i) <;> cases intLt (asSigned 64 i) (asSigned 64 count) <;> kernel_rfl

theorem ffi_index_safe (i count : Int)
    (ok : run EmittedHostRt.«osp_ffi_index_ok» [.int i, .int count] = .ok (.int 1)) :
    0 ≤ asSigned 64 i ∧ asSigned 64 i < asSigned 64 count := by
  rw [ffi_index_exact] at ok
  have both : (intLt (-1) (asSigned 64 i) && intLt (asSigned 64 i) (asSigned 64 count)) = true := by
    unfold flag at ok; split at ok <;> simp_all
  rw [Bool.and_eq_true, intLt_iff, intLt_iff] at both
  exact ⟨Int.add_one_le_of_lt both.1, both.2⟩

private def spanTail (n s cap : Int) (countOk strideOk : Bool) :=
  (runBlocks noCalls 4 EmittedHostRt.fn1 16
    ⟨[], [.bin 7 .and (.int 1) 5 6], .condBr 7 1 [] 2 [4]⟩
    [(6, flag strideOk), (5, flag countOk), (4, .int 0), (3, .int 0),
     (0, .int n), (1, .int s), (2, .int cap)] St.empty).map (·.1)

theorem ffi_span_exact (n s cap : Int) :
    run EmittedHostRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
      spanTail n s cap (intLt 0 (asSigned 64 n)) (intLt 0 (asSigned 64 s)) := by kernel_rfl


/-- Track the actual division result through the comparison and return block. -/
private def afterDivision (n s cap : Int) (result : Except Fault Val) :=
  let env : Env := [(7, .int 1), (6, .int 1), (5, .int 1), (4, .int 0), (3, .int 0),
                    (0, .int n), (1, .int s), (2, .int cap)]
  let body : M Env := do
    let regs ← liftM (bound env 8 result)
    forcePrefix 1 regs fun regs => execBody noCalls 4 [.icmp 9 .sle (.int 64) 0 8] regs
  let finish : M Val := do
    let regs ← body
    let next ← liftM (leave EmittedHostRt.fn1 regs (.br 2 [9]))
    match next with
    | .inl v => pure v
    | .inr (block, regs) => runBlocks noCalls 4 EmittedHostRt.fn1 14 block regs
  (finish St.empty).map (·.1)

theorem divBranch (n s cap q : Int)
    (div : signedDivide 64 cap s = .ok q) :
    spanTail n s cap true true =
      .ok (flag (intLe (asSigned 64 n) (asSigned 64 (wrap 64 q)))) := by
  have value : binary .sdiv 64 (.int cap) (.int s) = .ok (.int (wrap 64 q)) := by
    simp only [binary, div]
    kernel_rfl
  exact Eq.trans (show spanTail n s cap true true =
    afterDivision n s cap (binary .sdiv 64 (.int cap) (.int s)) by kernel_rfl)
    (Eq.trans (congrArg (afterDivision n s cap) value) (by kernel_rfl))

private theorem ffi_div_pos (cap s : Int) (k d : Nat)
    (hc : asSigned 64 cap = .ofNat k) (hs : asSigned 64 s = .ofNat (d+1)) :
    signedDivide 64 cap s = .ok (.ofNat (k / (d+1))) := by
  simp only [signedDivide, forceInt_eq, hc, hs]
  change Except.ok (Int.ofNat (quotientAt 64 k (d+1))) = _
  rw [quotientAt_eq_div _ _ _ (Nat.succ_pos d)]

private theorem wrapNat (bits k : Nat) (h : Nat.beq bits 1 = false)
    (hk : k < 2 ^ (bits - 1)) :
    asSigned bits (wrap bits (.ofNat k)) = .ofNat k := by
  have w : wrap bits (.ofNat k) = .ofNat k := by
    unfold wrap
    rw [if_neg (by simp [h]), forceNat_eq, if_pos]
    refine Bool.and_eq_true_iff.mpr ⟨(intLe_iff _ _).mpr ?_, (intLt_iff _ _).mpr (Int.ofNat_lt.mpr hk)⟩
    exact Int.le_trans (Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)) (Int.natCast_nonneg _)
  simp only [asSigned, h, w, Bool.false_eq_true, ↓reduceIte]

private theorem ffi_wrap_nat (k : Nat) (hk : k < 9223372036854775808) :
    asSigned 64 (wrap 64 (.ofNat k)) = .ofNat k :=
  wrapNat 64 k rfl hk

/-- Every accepted span fits the nonnegative signed capacity supplied by the caller. -/
theorem ffi_span_safe (n s cap : Int) (k : Nat)
    (hc : asSigned 64 cap = .ofNat k) (hk : k < 9223372036854775808)
    (ok : run EmittedHostRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] = .ok (.int 1)) :
    0 < asSigned 64 n ∧ 0 < asSigned 64 s ∧
      (asSigned 64 n).toNat * (asSigned 64 s).toNat ≤ k := by
  rw [ffi_span_exact] at ok
  cases hn : intLt 0 (asSigned 64 n) <;> cases hs : intLt 0 (asSigned 64 s) <;>
    rw [hn, hs] at ok
  · exact absurd ok (by intro bad; cases bad)
  · exact absurd ok (by intro bad; cases bad)
  · exact absurd ok (by intro bad; cases bad)
  have pos := (intLt_iff _ _).mp hs
  refine ⟨(intLt_iff _ _).mp hn, pos, ?_⟩
  obtain ⟨d, hd⟩ : ∃ d : Nat, asSigned 64 s = .ofNat (d+1) := by
    have hp : 0 < (asSigned 64 s).toNat := by exact (Int.ofNat_lt.mp ((Int.toNat_of_nonneg (Int.le_of_lt pos)).symm ▸ pos : (0 : Int) < ↑(asSigned 64 s).toNat))
    exact ⟨(asSigned 64 s).toNat - 1, by rw [Nat.sub_add_cancel hp]; exact (Int.toNat_of_nonneg (Int.le_of_lt pos)).symm⟩
  rw [divBranch _ _ _ _ (ffi_div_pos cap s k d hc hd),
    ffi_wrap_nat _ (Nat.lt_of_le_of_lt (Nat.div_le_self k (d+1)) hk)] at ok
  have le : intLe (asSigned 64 n) (.ofNat (k / (d+1))) = true := by
    unfold flag at ok
    split at ok <;> simp_all
  rw [intLe_iff] at le
  rw [hd]
  apply (Nat.le_div_iff_mul_le (Nat.succ_pos d)).mp
  apply Int.ofNat_le.mp
  rw [Int.toNat_of_nonneg (Int.le_of_lt ((intLt_iff _ _).mp hn))]
  exact le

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
