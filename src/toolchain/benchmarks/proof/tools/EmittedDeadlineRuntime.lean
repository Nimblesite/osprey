/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE-RT] [ERR-DEADLINE] [ERR-MODEL-GAPS-CLOCK]
   The deadline functions of `src/toolchain/compiler/runtime/fiber_deadline.h` as Linux ships them inside
   `fiber_runtime.c`, for the inputs written here:
   - The clock (`fiber_ticks_now`) is nanoseconds of `clock_gettime`, and 0 when that fails.
   - Conversion (`fiber_ticks_from_ms`, `fiber_ticks_to_ms`, `fiber_deadline_from_budget`): a budget past the last
     tick is the last tick and never wraps, and a part of a millisecond counts as a whole one.
   - Tie (`fiber_cutoff_reached`, `fiber_cutoff_remaining_ms`): time is up at the very tick of the cutoff.
   - Shield and sticky expiry (`fiber_shielded`, `fiber_state_reached`, `fiber_state_remaining_ms`): a fiber without a
     deadline, one whose return is committed and one inside a `finally` never expire. Any other one is marked
     `*expired := 1` at the tie and stays expired.

   `EmittedDeadlineRt` is generated on every run by `scripts/proof/deadline-runtime-ir-lean.sh`, from the LLVM IR that
   clang makes of the runtime with the flags it ships with and no test clock. `clock_gettime` is the one function
   that is not in it: `dispatch` answers it as POSIX says. macOS and Windows count other ticks (`fiber_qpc_*`), and no
   theorem here is about those.

   NOT THE SHIPPED BUILD. `fiber_runtime.c` is compiled with the command that builds `bin/fiber_runtime.o` AND
   INLINING OFF. In the archives none of the nine functions proved here has IR of its own: each is copied into its
   callers, and nothing here is about those callers.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedDeadlineRt

namespace EmittedDeadlineRuntime
open LlvmSubset

/-- What `clock_gettime` does at a time: it writes the seconds and the nanoseconds past them, and answers 0. Without
    a time it fails, writes nothing and answers -1. -/
def clockGettime : Option (Int × Int) → List Val → M Val
  | some (seconds, rest), [.int 1, spec@(.ptr block off)] => do
    storeAt (.int 64) (.int seconds) spec
    storeAt (.int 64) (.int rest) (.ptr block (off + 8))
    pure (.int 0)
  | none, [.int 1, .ptr _ _] => pure (.int (-1))
  | _, _ => fault .badArguments

/-- Calls between the extracted functions, with the clock standing at `now`. -/
def dispatch (now : Option (Int × Int)) : Nat → CallFn
  | 0, _, _ => fault .fuel
  | fuel + 1, index, args =>
    if Nat.beq index EmittedDeadlineRt.«clock_gettime» then clockGettime now args
    else
      match EmittedDeadlineRt.module.funcs[index]? with
      | some ⟨entry :: rest⟩ =>
        runBlocks (dispatch now fuel) fuel ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
      | _ => fault .noFunction

/-- What a function answers at `now`, read unsigned as every tick is. -/
def ticks (now : Option (Int × Int)) (fnIdx : Nat) (args : List Val) : Option Int :=
  match dispatch now 8 fnIdx args St.empty with
  | .ok (.int v, _) => some (unsigned 64 v)
  | _ => none

/-- What a function answers `now` nanoseconds after the clock began, less than a second. -/
def evalInt (now : Int) (fnIdx : Nat) (args : List Val) : Option Int :=
  match dispatch (some (0, now)) 8 fnIdx args St.empty with
  | .ok (.int v, _) => some v
  | _ => none

/-- Initial state holding a 1-byte `bool expired` cell at block 0, offset 0. -/
def expiredState (expiredVal : Int) : St :=
  { mem := [⟨true, false, 8, 0, [(0, .int expiredVal)], .raw, 1, false, [(0, 1)]⟩],
    log := [(0, .alloc 0)] }

/-- Run `fiber_state_reached` or `fiber_state_remaining_ms`, returning `(result, expiredAfter)`. -/
def evalState (now : Int) (fnIdx : Nat) (timed shielded expiredIn cutoff : Int) : Option (Int × Int) :=
  match dispatch (some (0, now)) 8 fnIdx [.int timed, .int shielded, .ptr 0 0, .int cutoff] (expiredState expiredIn) with
  | .ok (.int v, after) =>
    match after.mem[0]? with
    | some blk =>
      match blk.cells.lookup 0 with
      | some (.int ex) => some (v, ex)
      | _ => none
    | none => none
  | _ => none

/-! ### 1. The clock and the conversions -/

theorem clock_counts_nanoseconds :
    [(0, 0), (0, 1), (0, 999999999), (1, 0), (123456789, 12345678)].map (fun now => ticks (some now) EmittedDeadlineRt.«fiber_ticks_now» []) =
      [some 0, some 1, some 999999999, some 1000000000, some 123456789012345678] := by
  kernel_rfl

theorem clock_error_is_zero : ticks none EmittedDeadlineRt.«fiber_ticks_now» [] = some 0 := by
  kernel_rfl

theorem ms_to_ticks :
    [1, 10, 5000].map (fun ms => ticks none EmittedDeadlineRt.«fiber_ticks_from_ms» [.int ms]) =
      [some 1000000, some 10000000, some 5000000000] := by
  kernel_rfl

theorem no_budget_is_no_ticks :
    [0, -1, -9223372036854775808].map (fun ms => ticks none EmittedDeadlineRt.«fiber_ticks_from_ms» [.int ms]) =
      [some 0, some 0, some 0] := by
  kernel_rfl

/-- The greatest budget whose ticks fit a word, the next one, and the greatest there is. -/
theorem ms_to_ticks_saturates :
    [18446744073709, 18446744073710, 9223372036854775807].map
        (fun ms => ticks none EmittedDeadlineRt.«fiber_ticks_from_ms» [.int ms]) =
      [some 18446744073709000000, some 18446744073709551615, some 18446744073709551615] := by
  kernel_rfl

theorem ticks_to_ms_rounds_up :
    [0, 1, 999999, 1000000, 1000001, -1].map (fun left => ticks none EmittedDeadlineRt.«fiber_ticks_to_ms» [.int left]) =
      [some 0, some 1, some 1, some 1, some 2, some 18446744073710] := by
  kernel_rfl

theorem from_budget_normal :
    ticks (some (0, 100000000)) EmittedDeadlineRt.«fiber_deadline_from_budget» [.int 10] = some 110000000 := by
  kernel_rfl

theorem from_budget_nothing_left :
    [0, -5].map (fun ms => ticks (some (0, 100000000)) EmittedDeadlineRt.«fiber_deadline_from_budget» [.int ms]) =
      [some 100000000, some 100000000] := by
  kernel_rfl

theorem from_budget_saturates :
    [18446744073709, 9223372036854775807].map
        (fun ms => ticks (some (1, 0)) EmittedDeadlineRt.«fiber_deadline_from_budget» [.int ms]) =
      [some 18446744073709551615, some 18446744073709551615] := by
  kernel_rfl

/-! ### 2. Time left and the tie -/

theorem cutoff_reached_before_is_false :
    evalInt 9999999 EmittedDeadlineRt.«fiber_cutoff_reached» [.int 10000000] = some 0 := by
  kernel_rfl

theorem cutoff_reached_at_tie_is_true :
    [10000000, 10000001].map (fun now => evalInt now EmittedDeadlineRt.«fiber_cutoff_reached» [.int 10000000]) =
      [some 1, some 1] := by
  kernel_rfl

/-- One tick before the cutoff a whole millisecond is left, so a wait never ends early. -/
theorem remaining_ms_before_and_after :
    [8999999, 9000000, 9999999, 10000000, 11000000].map
        (fun now => evalInt now EmittedDeadlineRt.«fiber_cutoff_remaining_ms» [.int 10000000]) =
      [some 2, some 1, some 1, some 0, some 0] := by
  kernel_rfl

/-! ### 3. Shields and sticky expiry -/

theorem untimed_never_expires :
    evalState 100 EmittedDeadlineRt.«fiber_state_reached» 0 0 0 10 = some (0, 0) := by
  kernel_rfl

/-- A return committed before the cutoff survives cleanup that runs past it. -/
theorem committed_ignores_late_clock :
    evalState 11 EmittedDeadlineRt.«fiber_state_reached» 1 1 0 10 = some (0, 0) := by
  kernel_rfl

theorem active_before_cutoff_runs :
    evalState 9 EmittedDeadlineRt.«fiber_state_reached» 1 0 0 10 = some (0, 0) := by
  kernel_rfl

/-- At the tick of the cutoff, expiry wins the tie and latches `*expired := 1`. -/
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

theorem remaining_expired_is_zero :
    evalState 5 EmittedDeadlineRt.«fiber_state_remaining_ms» 1 0 1 10 = some (0, 1) := by
  kernel_rfl

/-- With a millisecond and one tick to go, two whole milliseconds are waited for. -/
theorem remaining_before_cutoff_waits :
    evalState 8999999 EmittedDeadlineRt.«fiber_state_remaining_ms» 1 0 0 10000000 = some (2, 0) := by
  kernel_rfl

end EmittedDeadlineRuntime
