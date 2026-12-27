/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] The two functions that change an ARC block's count, `arc_let_go` and
   `arc_hold` in `src/toolchain/compiler/runtime/memory_arc.c`, on every 32-bit count. `EmittedArcStep` is
   generated on every run by `scripts/proof/arc-ir-lean.sh` from that file compiled with the command that
   builds `bin/memory_arc.o`, inlining ON: both are `noinline`, so the archive holds each one's own code.

   NOT COVERED: who calls them and when, the lock, the registry, the reclaim, threads.
   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is
   about those.

   TRUSTED, NOT PROVED: `LlvmSubset` and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import LlvmSubset.Counts
import EmittedArcStep

namespace EmittedArcCount
open LlvmSubset

/-- One 32-bit word holding the count. -/
def holding (rc : Int) (log : Log) : St :=
  { St.empty with mem := [⟨true, true, 4, 0, [(0, .int rc)], .raw, 1, false, [(0, 4)]⟩], log := log }

def run (index : Nat) : M Val :=
  match EmittedArcStep.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    runBlocks (fun _ _ => fault .noFunction) 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip [.ptr 0 0])
  | _ => fault .noFunction

/-- What a call answers and the count it leaves. -/
def after (index : Nat) (rc : Int) : Except Fault (Val × Option Val) :=
  (run index (holding rc [])).map fun (v, s) => (v, (s.mem[0]?).bind (·.cells.lookup 0))

attribute [local irreducible] asSigned unsigned keeps wrap signedAddFast

/-! ### `arc_let_go`: every count -/

theorem let_go_parked : after EmittedArcStep.«arc_let_go» 0 = .ok (.int 0, some (.int 0)) := by
  kernel_rfl

theorem let_go_immortal (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    after EmittedArcStep.«arc_let_go» (Int.negSucc k) = .ok (.int 0, some (.int (Int.negSucc k))) := by
  conv => lhs; unfold after; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- The last owner: the block is to be reclaimed. -/
theorem let_go_last : after EmittedArcStep.«arc_let_go» 1 = .ok (.int 1, some (.int 0)) := by
  kernel_rfl

/-- Any other owner left: one owner less and NOT reclaimed. -/
theorem let_go_shared {n : Nat} (fits : n + 2 < 2 ^ 31) :
    after EmittedArcStep.«arc_let_go» (.ofNat (n + 2)) = .ok (.int 0, some (.int (.ofNat (n + 1)))) := by
  unfold after
  run_to_word
  rw [zero_read, count_read fits]
  run_to_word
  rw [less_read, count_read fits, one_less_fits fits]
  run_to_word
  rw [one_less_wraps fits]
  run_to_word
  rw [one_read, count_read fits]
  kernel_rfl

/-! ### `arc_hold`: every count -/

theorem hold_parked : after EmittedArcStep.«arc_hold» 0 = .ok (.int 0, some (.int 0)) := by kernel_rfl

theorem hold_immortal (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    after EmittedArcStep.«arc_hold» (Int.negSucc k) = .ok (.int 0, some (.int (Int.negSucc k))) := by
  conv => lhs; unfold after; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- The largest count pins the block. -/
theorem hold_largest : after EmittedArcStep.«arc_hold» 2147483647 = .ok (.int 0, some (.int (-1))) := by
  kernel_rfl

theorem hold_counted {n : Nat} (fits : n + 2 < 2 ^ 31) :
    after EmittedArcStep.«arc_hold» (.ofNat (n + 1)) = .ok (.int 0, some (.int (.ofNat (n + 2)))) := by
  unfold after
  run_to_word
  rw [zero_read, count_read (Nat.lt_of_succ_lt fits)]
  run_to_word
  rw [one_read, count_read (Nat.lt_of_succ_lt fits), one_more_fits fits]
  run_to_word
  rw [one_unsigned, count_unsigned (Nat.lt_of_succ_lt fits), one_more_fits_unsigned fits]
  run_to_word
  rw [not_largest fits]
  run_to_word
  rw [one_more_wraps fits]
  kernel_rfl

end EmittedArcCount
