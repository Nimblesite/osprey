/- [ERR-MODEL-GAPS-FINALLY] [IR-LEAN-SAFETY] Tracing-GC backend companion to
   `EmittedTryFinallyChecks`: proves the GC-emitted LLVM IR for `tryWithCleanup`
   and `tryNestedCleanup` executes `finally` exactly once, inner before outer,
   on normal return, `DivideByZero`, and `Overflow`. -/
import LlvmSubset
import EmittedTryFinallyMod

namespace EmittedTryFinallyGcChecks
open LlvmSubset

def observeGc (fuel fnIdx : Nat) (a b : Int) : Option Int :=
  match runFn EmittedTryFinallyMod.module fuel fnIdx [.int 0, .int a, .int b] St.empty with
  | .ok (.int n, _) => some n
  | _ => none

theorem tryWithCleanup_gc_normal :
    observeGc 12 EmittedTryFinallyMod.«tryWithCleanup» 10 2 = some 501 := by kernel_rfl

theorem tryWithCleanup_gc_div_zero :
    observeGc 12 EmittedTryFinallyMod.«tryWithCleanup» 10 0 = some (-99) := by kernel_rfl

theorem tryWithCleanup_gc_overflow :
    observeGc 12 EmittedTryFinallyMod.«tryWithCleanup» (-9223372036854775808) (-1) = some (-99) := by
  kernel_rfl

theorem tryNestedCleanup_gc_normal :
    observeGc 16 EmittedTryFinallyMod.«tryNestedCleanup» 10 2 = some 612 := by kernel_rfl

theorem tryNestedCleanup_gc_div_zero :
    observeGc 16 EmittedTryFinallyMod.«tryNestedCleanup» 10 0 = some (-88) := by kernel_rfl

theorem tryNestedCleanup_gc_outer_overflow :
    observeGc 16 EmittedTryFinallyMod.«tryNestedCleanup» 9223372036854775807 1 = some (-88) := by
  kernel_rfl

theorem tryWithCleanup_gc_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 12 EmittedTryFinallyMod.«tryWithCleanup»
        [.int 0, .int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 12 EmittedTryFinallyMod.«tryWithCleanup»
    [.int 0, .int a, .int b] St.empty r v St.empty_good done

theorem tryNestedCleanup_gc_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 16 EmittedTryFinallyMod.«tryNestedCleanup»
        [.int 0, .int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 16 EmittedTryFinallyMod.«tryNestedCleanup»
    [.int 0, .int a, .int b] St.empty r v St.empty_good done

end EmittedTryFinallyGcChecks
