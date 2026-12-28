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

private theorem let_go_parked : after EmittedArcStep.«arc_let_go» 0 = .ok (.int 0, some (.int 0)) := by
  kernel_rfl

theorem let_go_immortal (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    after EmittedArcStep.«arc_let_go» (Int.negSucc k) = .ok (.int 0, some (.int (Int.negSucc k))) := by
  conv => lhs; unfold after; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- The last owner: the block is to be reclaimed. -/
private theorem let_go_last : after EmittedArcStep.«arc_let_go» 1 = .ok (.int 1, some (.int 0)) := by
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

private theorem hold_parked : after EmittedArcStep.«arc_hold» 0 = .ok (.int 0, some (.int 0)) := by kernel_rfl

theorem hold_immortal (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    after EmittedArcStep.«arc_hold» (Int.negSucc k) = .ok (.int 0, some (.int (Int.negSucc k))) := by
  conv => lhs; unfold after; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- The largest count pins the block. -/
private theorem hold_largest : after EmittedArcStep.«arc_hold» 2147483647 = .ok (.int 0, some (.int (-1))) := by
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

/-! ### What the count is for -/

/-- A 32-bit count is parked, pinned for good, or a number of owners. -/
private theorem every_count (rc : Int) (low : -2147483648 ≤ rc) (high : rc < 2147483648) :
    rc = 0 ∨ (∃ k : Nat, Nat.ble k 2147483647 = true ∧ rc = Int.negSucc k) ∨ rc = 1 ∨
      ∃ n : Nat, n + 2 < 2 ^ 31 ∧ rc = .ofNat (n + 2) := by
  match rc, low, high with
  | .ofNat 0, _, _ => exact Or.inl rfl
  | .ofNat 1, _, _ => exact Or.inr (Or.inr (Or.inl rfl))
  | .ofNat (n + 2), _, high => exact Or.inr (Or.inr (Or.inr ⟨n, Int.ofNat_lt.mp high, rfl⟩))
  | .negSucc k, low, _ =>
    exact Or.inr (Or.inl ⟨k, Nat.ble_eq_true_of_le (Nat.le_of_lt_succ (Int.ofNat_le.mp (Int.neg_le_neg_iff.mp low))), rfl⟩)

/-- A drop asks for the block to be reclaimed exactly when it was the only owner, whatever 32-bit count it finds.
    Given low: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (the count is an `int32_t`, here and in `arc_let_go`)
    Given high: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (the count is an `int32_t`, here and in `arc_let_go`)
    If false: a block is reclaimed while somebody still reads it, or it is never reclaimed and leaks. -/
theorem only_the_last_drop_reclaims (rc : Int) (low : -2147483648 ≤ rc) (high : rc < 2147483648) :
    (∃ left, after EmittedArcStep.«arc_let_go» rc = .ok (.int 1, left)) ↔ rc = 1 := by
  constructor
  · intro ⟨left, answered⟩
    rcases every_count rc low high with is | ⟨k, small, is⟩ | is | ⟨n, fits, is⟩ <;> subst is
    · rw [let_go_parked] at answered; nomatch answered
    · rw [let_go_immortal k small] at answered; nomatch answered
    · rfl
    · rw [let_go_shared fits] at answered; nomatch answered
  · intro is; subst is; exact ⟨_, let_go_last⟩

/-- The number in a count's word. -/
def number : Option Val → Int
  | some (.int rc) => rc
  | _ => 0

/-- Taking one more hold and dropping it never reclaims a block and leaves its count as it was, whatever 32-bit count it
    has. Only the largest count changes: the block is pinned for good.
    Given low: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (the count is an `int32_t`, here and in `arc_let_go`)
    Given high: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (the count is an `int32_t`, here and in `arc_let_go`)
    If false: passing a value to a function and back frees it under its owner, or leaks it. -/
theorem an_extra_hold_changes_nothing (rc : Int) (low : -2147483648 ≤ rc) (high : rc < 2147483648) :
    (do
      let held ← after EmittedArcStep.«arc_hold» rc
      after EmittedArcStep.«arc_let_go» (number held.2))
      = .ok (.int 0, some (.int (if rc = 2147483647 then -1 else rc))) := by
  rcases every_count rc low high with is | ⟨k, small, is⟩ | is | ⟨n, fits, is⟩ <;> subst is
  · rw [hold_parked]; exact let_go_parked
  · rw [hold_immortal k small, if_neg (by intro h; nomatch h)]; exact let_go_immortal k small
  · rw [show (1 : Int) = .ofNat (0 + 1) from rfl, hold_counted (by decide), if_neg (by decide)]
    exact let_go_shared (by decide)
  · by_cases largest : n + 2 = 2147483647
    · have top : Int.ofNat (n + 2) = 2147483647 := congrArg Int.ofNat largest
      rw [top, hold_largest, if_pos rfl]
      exact let_go_immortal 0 (by decide)
    · have more : n + 1 + 2 < 2 ^ 31 := Nat.lt_of_le_of_ne fits fun h => largest (Nat.succ.inj h)
      have held : after EmittedArcStep.«arc_hold» (.ofNat (n + 2)) = .ok (.int 0, some (.int (.ofNat (n + 3)))) :=
        hold_counted more
      rw [if_neg fun h : Int.ofNat (n + 2) = 2147483647 => largest (Int.ofNat.inj h), held]
      exact let_go_shared more

end EmittedArcCount
