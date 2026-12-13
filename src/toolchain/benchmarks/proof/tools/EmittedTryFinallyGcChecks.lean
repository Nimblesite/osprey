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

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

theorem oneTag_good (tag : Int) : Good (oneTag tag) :=
  allocBlk_preserves false 8 0 [(0, .int tag)] .raw St.empty 0 _ rfl St.empty_good

def observeArithKindGc (tag : Int) : Option Val :=
  match runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

theorem arithKind_gc_overflow :
    observeArithKindGc 0 = some (.int EmittedTryFinallyMod.«global:.str.0») := by kernel_rfl

theorem arithKind_gc_div_zero :
    observeArithKindGc 1 = some (.int EmittedTryFinallyMod.«global:.str.1») := by kernel_rfl

theorem arithKind_gc_rem_zero :
    observeArithKindGc 2 = some (.int EmittedTryFinallyMod.«global:.str.2») := by kernel_rfl

theorem arithKind_gc_unknown :
    observeArithKindGc 99 = some (.int EmittedTryFinallyMod.«global:.str.3») := by kernel_rfl

theorem arithKind_gc_ledger (tag : Int) (r : St) (v : Val)
    (done : runFn EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
        [.int 0, .ptr 0 0] (oneTag tag) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTryFinallyMod.module 8 EmittedTryFinallyMod.«osp.any.str.union.ArithKind(ptr,i64)»
    [.int 0, .ptr 0 0] (oneTag tag) r v (oneTag_good tag) done

end EmittedTryFinallyGcChecks
