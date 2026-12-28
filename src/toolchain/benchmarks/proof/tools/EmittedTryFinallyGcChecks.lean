/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [ERR-MODEL-GAPS-FINALLY] [IR-LEAN-SAFETY] Tracing-GC backend companion to
   `EmittedTryFinallyChecks`: proves the GC-emitted LLVM IR for `tryWithCleanup`
   and `tryNestedCleanup` executes `finally` exactly once, inner before outer,
   on normal return, `DivideByZero`, and `Overflow`: ONE CHOSEN PAIR OF NUMBERS FOR EACH
   CASE, not every input.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedTryFinallyMod

namespace EmittedTryFinallyGcChecks
open LlvmSubset

def observeGc (fuel fnIdx : Nat) (a b : Int) : Option Int :=
  match runFn EmittedTryFinallyMod.module fuel fnIdx [.int 0, .int a, .int b] St.empty with
  | .ok (.int n, _) => some n
  | _ => none

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_gc_normal :
    observeGc 32 EmittedTryFinallyMod.«tryWithCleanup» 10 2 = some 501 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_gc_div_zero :
    observeGc 32 EmittedTryFinallyMod.«tryWithCleanup» 10 0 = some (-99) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryWithCleanup_gc_overflow :
    observeGc 32 EmittedTryFinallyMod.«tryWithCleanup» (-9223372036854775808) (-1) = some (-99) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_gc_normal :
    observeGc 32 EmittedTryFinallyMod.«tryNestedCleanup» 10 2 = some 612 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_gc_div_zero :
    observeGc 32 EmittedTryFinallyMod.«tryNestedCleanup» 10 0 = some (-88) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryNestedCleanup_gc_outer_overflow :
    observeGc 32 EmittedTryFinallyMod.«tryNestedCleanup» 9223372036854775807 1 = some (-88) := by
  kernel_rfl

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

def observeArithKindGc (tag : Int) : Option Val :=
  match runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

-- WEAK: it only repeats the code.
theorem arithKind_gc_overflow :
    observeArithKindGc 0 = some (.int EmittedTryFinallyMod.«global:.str.0») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_gc_div_zero :
    observeArithKindGc 1 = some (.int EmittedTryFinallyMod.«global:.str.1») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_gc_rem_zero :
    observeArithKindGc 2 = some (.int EmittedTryFinallyMod.«global:.str.2») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_gc_unknown :
    observeArithKindGc 99 = some (.int EmittedTryFinallyMod.«global:.str.3») := by kernel_rfl

end EmittedTryFinallyGcChecks
