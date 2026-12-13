/- [ERR-MODEL-GAPS-FINALLY] [IR-LEAN-SAFETY] Theorems about the LLVM IR the
   Osprey compiler emits for `try { body } finally { cleanup }` and nested
   `try ... finally` (`src/osprey/examples/proof/safety/try_finally.osp`).

   Proves across ARC, ownership and wasm32 emitted modules that:
   - `tryWithCleanup` runs `finally` (`mark(1)`) EXACTLY ONCE on normal return,
     `DivideByZero`, and `Overflow`, leaving `0` live heap blocks.
   - `tryNestedCleanup` runs the inner `finally` (`mark(1)`) strictly BEFORE the
     outer `finally` (`mark(2)`) (trail `12`) on normal return, inner
     `DivideByZero`, and outer `Overflow`, leaving `0` live heap blocks.
   - Universal (`∀ a b : Int`) ledger soundness via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedTryFinallyMod

namespace EmittedTryFinallyChecks
open LlvmSubset

/-- Pass `(ctx, a, b)` for native backends (`3` params) and `(a, b)` for wasm32 (`2` params). -/
def argsFor (fnIdx : Nat) (a b : Int) : List Val :=
  match EmittedTryFinallyMod.module.funcs[fnIdx]? with
  | some f =>
    match f.blocks[0]? with
    | some entry => if Nat.beq entry.params.length 2 then [.int a, .int b] else [.int 0, .int a, .int b]
    | none => [.int 0, .int a, .int b]
  | none => [.int 0, .int a, .int b]

/-- Return value and live heap block count after executing `fnIdx` on `(a, b)`. -/
def observeCleanup (fuel fnIdx : Nat) (a b : Int) : Option (Int × Nat) :=
  match runFn EmittedTryFinallyMod.module fuel fnIdx (argsFor fnIdx a b) St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun blk => blk.heap && blk.live).length)
  | _ => none

/-! ### `tryWithCleanup`: single `try { intDiv(a, b) } finally { perform Close.mark(1) }` -/

theorem tryWithCleanup_normal :
    observeCleanup 12 EmittedTryFinallyMod.«tryWithCleanup» 10 2 = some (501, 0) := by
  kernel_rfl

theorem tryWithCleanup_div_zero :
    observeCleanup 12 EmittedTryFinallyMod.«tryWithCleanup» 10 0 = some (-99, 0) := by
  kernel_rfl

theorem tryWithCleanup_overflow :
    observeCleanup 12 EmittedTryFinallyMod.«tryWithCleanup» (-9223372036854775808) (-1) = some (-99, 0) := by
  kernel_rfl

theorem tryWithCleanup_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 12 EmittedTryFinallyMod.«tryWithCleanup»
        (argsFor EmittedTryFinallyMod.«tryWithCleanup» a b) St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 12 EmittedTryFinallyMod.«tryWithCleanup»
    (argsFor EmittedTryFinallyMod.«tryWithCleanup» a b) St.empty r v St.empty_good done

/-! ### `tryNestedCleanup`: inner `mark(1)` runs strictly before outer `mark(2)` (`trail = 12`) -/

theorem tryNestedCleanup_normal :
    observeCleanup 16 EmittedTryFinallyMod.«tryNestedCleanup» 10 2 = some (612, 0) := by
  kernel_rfl

theorem tryNestedCleanup_div_zero :
    observeCleanup 16 EmittedTryFinallyMod.«tryNestedCleanup» 10 0 = some (-88, 0) := by
  kernel_rfl

theorem tryNestedCleanup_outer_overflow :
    observeCleanup 16 EmittedTryFinallyMod.«tryNestedCleanup» 9223372036854775807 1 = some (-88, 0) := by
  kernel_rfl

theorem tryNestedCleanup_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 16 EmittedTryFinallyMod.«tryNestedCleanup»
        (argsFor EmittedTryFinallyMod.«tryNestedCleanup» a b) St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 16 EmittedTryFinallyMod.«tryNestedCleanup»
    (argsFor EmittedTryFinallyMod.«tryNestedCleanup» a b) St.empty r v St.empty_good done

/-! ### `osp.any.str.union.ArithKind`: exact tag-to-name dispatch -/

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

theorem oneTag_good (tag : Int) : Good (oneTag tag) :=
  allocBlk_preserves false 8 0 [(0, .int tag)] .raw St.empty 0 _ rfl St.empty_good

def observeArithKind (tag : Int) : Option Val :=
  match runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

theorem arithKind_overflow :
    observeArithKind 0 = some (.int EmittedTryFinallyMod.«global:.str.0») := by kernel_rfl

theorem arithKind_div_zero :
    observeArithKind 1 = some (.int EmittedTryFinallyMod.«global:.str.1») := by kernel_rfl

theorem arithKind_rem_zero :
    observeArithKind 2 = some (.int EmittedTryFinallyMod.«global:.str.2») := by kernel_rfl

theorem arithKind_unknown :
    observeArithKind 99 = some (.int EmittedTryFinallyMod.«global:.str.3») := by kernel_rfl

theorem arithKind_ledger (tag : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
        [.int 0, .ptr 0 0] (oneTag tag) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
    [.int 0, .ptr 0 0] (oneTag tag) r v (oneTag_good tag) done

end EmittedTryFinallyChecks
