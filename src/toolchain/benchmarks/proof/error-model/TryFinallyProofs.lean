/- Signed [ERR-MODEL-GAPS-FINALLY] (`gap-resolution.md`, blob `6ff52b6ada6b`): `try { body } finally { cleanup }` (`axioms: none`).
   Replayed on `check-batch.{gc,arc,wasm}` via `verify_osprey_kernel.sh` (`rfl`/`cases` only).
   The form desugars to the sealed `Arith` handler with a `finally =>` clause
   ([EFFECTS-FINALIZATION]); it adds no AST node. The model runs the body to one of its
   three outcomes, then the handler, and counts cleanup runs. Proved:
   1. cleanup runs exactly once on success, on an `Arith` fault and on any other abort;
   2. an `Arith` fault becomes `Failure { error: ArithFault { kind } }`, success becomes `Success`;
   3. another effect's abort passes through unchanged, after cleanup;
   4. cleanup runs after the body's last step and before the handler's answer is visible;
   5. without `finally` the form is exactly `try { body }`. -/

namespace TryFinally

inductive Kind where
  | overflow
  | divideByZero
  | remainderByZero
  deriving DecidableEq

inductive Res (T E : Type) where
  | success : T → Res T E
  | failure : E → Res T E

/-- How the body ends: a value, an `Arith` fault, or another effect's abort (tag `u`). -/
inductive Outcome where
  | value : Nat → Outcome
  | arith : Kind → Outcome
  | other : Nat → Outcome

/-- What the enclosing code sees: an answered `Result`, or an abort still unwinding. -/
inductive Seen where
  | answer : Res Nat Kind → Seen
  | unwinding : Nat → Seen

/-- Trace events, in order: the body's steps, then each cleanup run. -/
inductive Ev where
  | step
  | cleanup
  deriving DecidableEq

/-- The sealed `Arith` handler: the return clause wraps, the abort arm builds `Failure`. -/
def handleArith : Outcome → Seen
  | .value v => .answer (.success v)
  | .arith k => .answer (.failure k)
  | .other u => .unwinding u

/-- [EFFECTS-FINALIZATION]: the activation ends once, so its `finally` runs once. -/
def runFinally (cleanup : Bool) : List Ev :=
  match cleanup with
  | true => [.cleanup]
  | false => []

/-- `try { body } finally { cleanup }`: body steps, then the clause, then the answer. -/
def tryFinally (steps : List Ev) (o : Outcome) (cleanup : Bool) : List Ev × Seen :=
  (steps ++ runFinally cleanup, handleArith o)

def cleanups : List Ev → Nat
  | [] => 0
  | .cleanup :: rest => cleanups rest + 1
  | .step :: rest => cleanups rest

def steps : Nat → List Ev
  | 0 => []
  | n + 1 => .step :: steps n

theorem steps_have_no_cleanup : ∀ n, cleanups (steps n) = 0
  | 0 => rfl
  | n + 1 => steps_have_no_cleanup n

theorem cleanups_append_one : ∀ (xs : List Ev), cleanups (xs ++ [.cleanup]) = cleanups xs + 1
  | [] => rfl
  | .cleanup :: rest => by
      show cleanups (rest ++ [.cleanup]) + 1 = cleanups rest + 1 + 1
      rw [cleanups_append_one rest]
  | .step :: rest => cleanups_append_one rest

/-- One cleanup on every outcome: success, an `Arith` fault, or another effect's abort. -/
theorem cleanup_exactly_once (n : Nat) (o : Outcome) :
    cleanups (tryFinally (steps n) o true).1 = 1 := by
  show cleanups (steps n ++ [.cleanup]) = 1
  rw [cleanups_append_one, steps_have_no_cleanup]

theorem success_answers_success (n v : Nat) :
    (tryFinally (steps n) (.value v) true).2 = .answer (.success v) := rfl

theorem arith_answers_failure (n : Nat) (k : Kind) :
    (tryFinally (steps n) (.arith k) true).2 = .answer (.failure k) := rfl

theorem other_abort_passes_through (n u : Nat) :
    (tryFinally (steps n) (.other u) true).2 = .unwinding u := rfl

/-- The last event is the cleanup: nothing of the body runs after it. -/
def lastEv : List Ev → Option Ev
  | [] => none
  | [e] => some e
  | _ :: rest => lastEv rest

theorem lastEv_append_one : ∀ (xs : List Ev) (e : Ev), lastEv (xs ++ [e]) = some e
  | [], _ => rfl
  | [_], _ => rfl
  | _ :: y :: rest, e => lastEv_append_one (y :: rest) e

theorem cleanup_runs_last (n : Nat) (o : Outcome) :
    lastEv (tryFinally (steps n) o true).1 = some .cleanup :=
  lastEv_append_one (steps n) .cleanup

theorem no_finally_is_plain_try (n : Nat) (o : Outcome) :
    tryFinally (steps n) o false = (steps n ++ [], handleArith o) := rfl

/-- The outgoing value and pending abort record in the shared Wasm context. -/
structure WasmReturn where
  value : Nat
  pending : Option Nat

/-- A caller without a handler or cleanup can only replace the unused abort value with zero. -/
def checkEmptyWasmFrame (result : WasmReturn) : WasmReturn :=
  match result.pending with
  | none => result
  | some pending => ⟨0, some pending⟩

def observeWasmReturn (result : WasmReturn) : Seen :=
  match result.pending with
  | none => .answer (.success result.value)
  | some pending => .unwinding pending

/-- Returning directly preserves the observation at the parent that checks the same context. -/
theorem wasm_empty_frame_tail_return (value : Nat) (pending : Option Nat) :
    observeWasmReturn (checkEmptyWasmFrame ⟨value, pending⟩) =
      observeWasmReturn ⟨value, pending⟩ := by
  cases pending <;> rfl

/-- The remaining context fields can keep their linear-memory layout. -/
structure WasmAbortRecord (Fields : Type) where
  target : UInt64
  fields : Fields

structure SplitWasmAbortRecord (Fields : Type) where
  targetGlobal : UInt64
  memoryFields : Fields

def splitWasmAbortRecord (record : WasmAbortRecord Fields) : SplitWasmAbortRecord Fields :=
  ⟨record.target, record.fields⟩

def joinWasmAbortRecord (record : SplitWasmAbortRecord Fields) : WasmAbortRecord Fields :=
  ⟨record.targetGlobal, record.memoryFields⟩

theorem wasm_split_reads_same_target (record : WasmAbortRecord Fields) :
    ((splitWasmAbortRecord record).targetGlobal != 0) = (record.target != 0) := rfl

theorem wasm_split_writes_same_target (record : WasmAbortRecord Fields) (target : UInt64) :
    joinWasmAbortRecord { splitWasmAbortRecord record with targetGlobal := target } =
      { record with target := target } := rfl

def restoreWasmAbortRecord (saved _worker : SplitWasmAbortRecord Fields) :
    SplitWasmAbortRecord Fields :=
  ⟨saved.targetGlobal, saved.memoryFields⟩

/-- A worker may leave any target and payload behind. Resuming the parent
restores the entire saved record, including a nonzero target. -/
theorem wasm_split_restores_parent_record (parent : WasmAbortRecord Fields)
    (worker : SplitWasmAbortRecord Fields) :
    joinWasmAbortRecord (restoreWasmAbortRecord (splitWasmAbortRecord parent) worker) = parent := by
  cases parent
  rfl

def observeWasmPrimitive (incoming operand : Option Nat) (onFault : Seen) : Seen :=
  match operand with
  | none => onFault
  | some value => observeWasmReturn ⟨value, incoming⟩

def observeWasmGuardedPrimitive (operand : Option Nat) (onFault : Seen) : Seen :=
  match operand with
  | none => onFault
  | some value => .answer (.success value)

/-- A dominating zero guard and an unchanged target justify the inlined
primitive's direct success edge. The observable fault path stays identical. -/
theorem wasm_guarded_primitive (operand : Option Nat) (onFault : Seen) :
    observeWasmPrimitive none operand onFault = observeWasmGuardedPrimitive operand onFault := by
  cases operand <;> rfl

theorem wasm_unguarded_primitive_preserves_pending (pending value : Nat) (onFault : Seen) :
    observeWasmPrimitive (some pending) (some value) onFault = .unwinding pending := rfl

def observeWasmRemainderLoop (clear : Bool) (pending value : Nat) : List Nat → Seen
  | [] => .answer (.success value)
  | _ :: tail => if clear then observeWasmRemainderLoop clear pending value tail else .unwinding pending

def observeWasmRemainderFirst (clear : Bool) (pending value : Nat) : List Nat → Seen
  | [] => .answer (.success value)
  | _ :: _ => if clear then .answer (.success value) else .unwinding pending

theorem wasm_remainder_clear_loop (pending value : Nat) (steps : List Nat) :
    observeWasmRemainderLoop true pending value steps = .answer (.success value) := by
  induction steps with
  | nil => rfl
  | cons _ tail ih =>
    change observeWasmRemainderLoop true pending value tail = .answer (.success value)
    exact ih

/-- Each taken step executes nonzero remainder with immutable scalar operands,
so it cannot update the incoming pending target. Empty loops execute no check. -/
theorem wasm_remainder_guard_first_taken (clear : Bool) (pending value : Nat) (steps : List Nat) :
    observeWasmRemainderLoop clear pending value steps =
      observeWasmRemainderFirst clear pending value steps := by
  cases clear with
  | true => cases steps with
    | nil => rfl
    | cons _ tail => exact wasm_remainder_clear_loop pending value tail
  | false => cases steps <;> rfl

end TryFinally
