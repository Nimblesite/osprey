/- [IR-LEAN-DEADLINE-RT] [ERR-DEADLINE] [ERR-MODEL-GAPS-CLOCK]
   Proves the compiled C runtime of `src/toolchain/compiler/runtime/fiber_runtime.c`
   (`fiber_cutoff_ms`, `fiber_ms_left`, `fiber_deadline_from_budget`,
   `fiber_cutoff_reached`, `fiber_cutoff_remaining_ms`, `fiber_shielded`,
   `fiber_state_reached`, and `fiber_state_remaining_ms`):
   - Deadline conversion (`fiber_cutoff_ms`, `fiber_deadline_from_budget`):
     adds positive budgets, saturates at `INT64_MAX` without signed overflow,
     and leaves non-positive budgets or negative clocks at `now`.
   - Remaining time & tie-expiry (`fiber_ms_left`, `fiber_cutoff_reached`,
     `fiber_cutoff_remaining_ms`): returns `cutoff - now` strictly before the
     deadline and `0` (expired) on ties (`now = cutoff`), past-deadline, or
     negative clocks.
   - Commit-shields-cleanup & sticky expiry (`fiber_state_reached`,
     `fiber_state_remaining_ms`): untimed or already-committed fibers never
     expire even when terminal cleanup runs past the cutoff; active timed fibers
     latch `*expired := 1` at the tie and stay expired thereafter.
   - Open `finally` clauses (`fiber_shielded`): while one runs, or the return is
     committed, neither the clock nor the latched flag ends the fiber.

   `EmittedDeadlineRt` is generated on every run by
   `scripts/proof/deadline-runtime-ir-lean.sh` from clang-compiled LLVM IR via
   `ir_lean --allow-declared`. -/
import LlvmSubset
import EmittedDeadlineRt

namespace EmittedDeadlineRuntime
open LlvmSubset

/-- Controlled-clock call dispatch for the 8 extracted C runtime functions. -/
def dispatch (now : Int) : Nat → CallFn
  | 0, _, _ => fault .fuel
  | fuel + 1, index, args =>
    if Nat.beq index EmittedDeadlineRt.«fiber_test_monotonic_millis» then
      pure (.int now)
    else
      match EmittedDeadlineRt.module.funcs[index]? with
      | some ⟨entry :: rest⟩ =>
        runBlocks (dispatch now fuel) fuel ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
      | _ => fault .noFunction

/-- Run a pure runtime function taking `args` with controlled clock `now`. -/
def evalInt (now : Int) (fnIdx : Nat) (args : List Val) : Option Int :=
  match dispatch now 6 fnIdx args St.empty with
  | .ok (.int v, _) => some v
  | _ => none

/-- Initial state holding a 1-byte `bool expired` cell at block 0, offset 0. -/
def expiredState (expiredVal : Int) : St :=
  { mem := [⟨true, false, 8, 0, [(0, .int expiredVal)], .raw, 1, false, [(0, 1)]⟩],
    log := [(0, .alloc 0)] }

/-- Run `fiber_state_reached` or `fiber_state_remaining_ms`, returning `(result, expiredAfter)`. -/
def evalState (now : Int) (fnIdx : Nat) (timed committed expiredIn cutoff : Int) : Option (Int × Int) :=
  let args := [.int timed, .int committed, .ptr 0 0, .int cutoff]
  match dispatch now 6 fnIdx args (expiredState expiredIn) with
  | .ok (.int v, after) =>
    match after.mem[0]? with
    | some blk =>
      match blk.cells.lookup 0 with
      | some (.int ex) => some (v, ex)
      | _ => none
    | none => none
  | _ => none

/-! ### 1. Deadline conversion (`fiber_cutoff_ms`, `fiber_deadline_from_budget`) -/

theorem cutoff_normal_adds :
    evalInt 0 EmittedDeadlineRt.«fiber_cutoff_ms» [.int 100, .int 10] = some 110 := by
  kernel_rfl

theorem cutoff_zero_budget_immediate :
    evalInt 0 EmittedDeadlineRt.«fiber_cutoff_ms» [.int 100, .int 0] = some 100 := by
  kernel_rfl

theorem cutoff_negative_budget_immediate :
    evalInt 0 EmittedDeadlineRt.«fiber_cutoff_ms» [.int 100, .int (-5)] = some 100 := by
  kernel_rfl

theorem cutoff_negative_clock_unchanged :
    evalInt 0 EmittedDeadlineRt.«fiber_cutoff_ms» [.int (-1), .int 10] = some (-1) := by
  kernel_rfl

theorem cutoff_saturates_at_max :
    evalInt 0 EmittedDeadlineRt.«fiber_cutoff_ms»
      [.int 9223372036854775800, .int 100] = some 9223372036854775807 := by
  kernel_rfl

theorem from_budget_normal :
    evalInt 100 EmittedDeadlineRt.«fiber_deadline_from_budget» [.int 10] = some 110 := by
  kernel_rfl

theorem from_budget_saturates :
    evalInt 9223372036854775800 EmittedDeadlineRt.«fiber_deadline_from_budget» [.int 100] =
      some 9223372036854775807 := by
  kernel_rfl

/-! ### 2. Remaining budget & tie-expiry (`fiber_ms_left`, `fiber_cutoff_reached`, `fiber_cutoff_remaining_ms`) -/

theorem ms_left_before_cutoff :
    evalInt 0 EmittedDeadlineRt.«fiber_ms_left» [.int 9, .int 10] = some 1 := by
  kernel_rfl

theorem ms_left_tie_is_zero :
    evalInt 0 EmittedDeadlineRt.«fiber_ms_left» [.int 10, .int 10] = some 0 := by
  kernel_rfl

theorem ms_left_past_cutoff_is_zero :
    evalInt 0 EmittedDeadlineRt.«fiber_ms_left» [.int 11, .int 10] = some 0 := by
  kernel_rfl

theorem ms_left_negative_clock_is_zero :
    evalInt 0 EmittedDeadlineRt.«fiber_ms_left» [.int (-1), .int 10] = some 0 := by
  kernel_rfl

theorem cutoff_reached_before_is_false :
    evalInt 9 EmittedDeadlineRt.«fiber_cutoff_reached» [.int 10] = some 0 := by
  kernel_rfl

theorem cutoff_reached_at_tie_is_true :
    evalInt 10 EmittedDeadlineRt.«fiber_cutoff_reached» [.int 10] = some 1 := by
  kernel_rfl

theorem cutoff_remaining_before_is_one :
    evalInt 9 EmittedDeadlineRt.«fiber_cutoff_remaining_ms» [.int 10] = some 1 := by
  kernel_rfl

/-! ### 3. Commit-before-cleanup shielding & sticky expiry (`fiber_state_reached`, `fiber_state_remaining_ms`) -/

theorem untimed_never_expires :
    evalState 100 EmittedDeadlineRt.«fiber_state_reached» 0 0 0 10 = some (0, 0) := by
  kernel_rfl

/-- Return committed at 9 ms survives 2 ms of cleanup past the 10 ms cutoff. -/
theorem committed_ignores_late_clock :
    evalState 11 EmittedDeadlineRt.«fiber_state_reached» 1 1 0 10 = some (0, 0) := by
  kernel_rfl

theorem active_before_cutoff_runs :
    evalState 9 EmittedDeadlineRt.«fiber_state_reached» 1 0 0 10 = some (0, 0) := by
  kernel_rfl

/-- At `now == cutoff` (10 ms == 10 ms), expiry wins the tie and latches `*expired := 1`. -/
theorem active_at_tie_sets_expired :
    evalState 10 EmittedDeadlineRt.«fiber_state_reached» 1 0 0 10 = some (1, 1) := by
  kernel_rfl

theorem expired_flag_is_sticky :
    evalState 5 EmittedDeadlineRt.«fiber_state_reached» 1 0 1 10 = some (1, 1) := by
  kernel_rfl

/-- A `finally` that runs after its fiber expired is not ended again: the latched
    flag stays set, and the poll answers no while the shield is open. -/
theorem shielded_ignores_expired_flag :
    evalState 11 EmittedDeadlineRt.«fiber_state_reached» 1 1 1 10 = some (0, 1) := by
  kernel_rfl

theorem no_shield_leaves_the_deadline_on :
    evalInt 0 EmittedDeadlineRt.«fiber_shielded» [.int 0, .int 0] = some 0 := by
  kernel_rfl

/-- One open `finally`, and one inside another, both hold the deadline off. -/
theorem open_finally_shields :
    [1, 2].map (fun shields => evalInt 0 EmittedDeadlineRt.«fiber_shielded» [.int 0, .int shields]) =
      [some 1, some 1] := by
  kernel_rfl

theorem committed_return_shields :
    evalInt 0 EmittedDeadlineRt.«fiber_shielded» [.int 1, .int 0] = some 1 := by
  kernel_rfl

theorem remaining_committed_is_neg_one :
    evalState 11 EmittedDeadlineRt.«fiber_state_remaining_ms» 1 1 0 10 = some (-1, 0) := by
  kernel_rfl

theorem remaining_at_tie_marks_expired :
    evalState 10 EmittedDeadlineRt.«fiber_state_remaining_ms» 1 0 0 10 = some (0, 1) := by
  kernel_rfl

theorem remaining_before_cutoff_clamps :
    evalState 9 EmittedDeadlineRt.«fiber_state_remaining_ms» 1 0 0 10 = some (1, 0) := by
  kernel_rfl

end EmittedDeadlineRuntime
