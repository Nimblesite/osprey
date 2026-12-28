/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [ERR-MODEL-GAPS-FINALLY] [IR-LEAN-SAFETY] Theorems about the LLVM IR the
   Osprey compiler emits for `try { body } finally { cleanup }` and nested
   `try ... finally` (`src/osprey/examples/proof/safety/try_finally.osp`).

   ONE CHOSEN PAIR OF NUMBERS FOR EACH CASE, not every input. Shows on the ARC and ownership
   emitted modules (the GC one is in `EmittedTryFinallyGcChecks`) that, on those pairs:
   - `tryWithCleanup` runs `finally` (`mark(1)`) EXACTLY ONCE on normal return,
     `DivideByZero`, and `Overflow`, leaving `0` live heap blocks.
   - `tryNestedCleanup` runs the inner `finally` (`mark(1)`) strictly BEFORE the
     outer `finally` (`mark(2)`) (trail `12`) on normal return, inner
     `DivideByZero`, and outer `Overflow`, leaving `0` live heap blocks.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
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

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_normal :
    observeCleanup 32 EmittedTryFinallyMod.«tryWithCleanup» 10 2 = some (501, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_div_zero :
    observeCleanup 32 EmittedTryFinallyMod.«tryWithCleanup» 10 0 = some (-99, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_overflow :
    observeCleanup 32 EmittedTryFinallyMod.«tryWithCleanup» (-9223372036854775808) (-1) = some (-99, 0) := by
  kernel_rfl

/-! ### `tryNestedCleanup`: inner `mark(1)` runs strictly before outer `mark(2)` (`trail = 12`) -/

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_normal :
    observeCleanup 32 EmittedTryFinallyMod.«tryNestedCleanup» 10 2 = some (612, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_div_zero :
    observeCleanup 32 EmittedTryFinallyMod.«tryNestedCleanup» 10 0 = some (-88, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_outer_overflow :
    observeCleanup 32 EmittedTryFinallyMod.«tryNestedCleanup» 9223372036854775807 1 = some (-88, 0) := by
  kernel_rfl

/-! ### `osp.any.str.union.ArithKind`: exact tag-to-name dispatch -/

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

def observeArithKind (tag : Int) : Option Val :=
  match runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

-- WEAK: it only repeats the code.
theorem arithKind_overflow :
    observeArithKind 0 = some (.int EmittedTryFinallyMod.«global:.str.0») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_div_zero :
    observeArithKind 1 = some (.int EmittedTryFinallyMod.«global:.str.1») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_rem_zero :
    observeArithKind 2 = some (.int EmittedTryFinallyMod.«global:.str.2») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_unknown :
    observeArithKind 99 = some (.int EmittedTryFinallyMod.«global:.str.3») := by kernel_rfl

end EmittedTryFinallyChecks
