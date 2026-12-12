/- [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] End-to-end proofs about the compiler's
   actual `--memory=arc` LLVM IR for `single_owner.test.osp`. Each theorem runs
   the emitted ARC function through `LlvmSubset`, verifies its exact byte output,
   asserts that every surviving heap block has `rc = 1` and releasing the return
   value leaves zero leaked blocks, and proves `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedArcCodegenMod
namespace EmittedArcCodegenStrings
open LlvmSubset

/-- Extract string bytes from a heap `.str` pointer or constant rodata address. -/
def strBytesOf (s : St) : Val → Option (List Nat)
  | .ptr b 0 =>
    match getBlk s.mem b with
    | some blk => (match blk.obj with | .str bs => some bs | _ => none)
    | none => none
  | .int addr => lookupRodataBytes addr s.rodata
  | _ => none

/-- Reference counts of all currently live heap blocks. -/
def liveHeapRcs (s : St) : List Nat :=
  (s.mem.filter fun b => b.heap && b.live).map (·.rc)

/-- Run a string-returning function under `--memory=arc`, release its return
    value with `releaseVal`, and observe `(bytes, liveRcsAtReturn, liveRcsAfterRelease)`. -/
def observeArcStr (fn : Nat) (args : List Val) (fuel : Nat := 12) :
    Option (Option (List Nat) × List Nat × List Nat) :=
  match runFn EmittedArcCodegenMod.module fuel fn args (St.withRodata EmittedArcCodegenMod.rodata) with
  | .ok (result, after) =>
    match releaseVal 16 result after with
    | .ok (_, drained) => some (strBytesOf after result, liveHeapRcs after, liveHeapRcs drained)
    | .error _ => none
  | .error _ => none

/-- Run any heap-returning ARC function, release its result, and observe remaining live blocks. -/
def observeArcDrained (fn : Nat) (args : List Val) (fuel : Nat := 12) : Option (List Nat) :=
  match runFn EmittedArcCodegenMod.module fuel fn args (St.withRodata EmittedArcCodegenMod.rodata) with
  | .ok (result, after) =>
    match releaseVal 16 result after with
    | .ok (_, drained) => some (liveHeapRcs drained)
    | .error _ => none
  | .error _ => none

private theorem ledger_of (fn : Nat) (args : List Val) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module fuel fn args (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedArcCodegenMod.module fuel fn args
    (St.withRodata EmittedArcCodegenMod.rodata) r v
    (St.withRodata_good EmittedArcCodegenMod.rodata) done

/-! ### Core ARC scenarios: exact byte output + rc = 1 + zero leaks + ledger soundness -/

theorem compiledArcSpans :
    observeArcStr EmittedArcCodegenMod.«spans()» [] 12
      = some (some (115 :: 112 :: 97 :: 110 :: 115 :: 32 :: 56 :: 32 :: 53 :: 32 :: 49 :: 51 :: []), [1], []) := by kernel_rfl

theorem compiledArcSpansLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 12 EmittedArcCodegenMod.«spans()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcSpanDot (x y : Int) :
    (let seed := (St.withRodata EmittedArcCodegenMod.rodata).allocated true 24 0 [(0, .int 0), (8, .int x), (16, .int y)] .raw
     let shape := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     match runFn EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«span(ptr)» [.ptr 1 0] shape with
     | .ok (val, after) => some (val, liveHeapRcs after)
     | .error _ => none)
    = some (.int x, [1, 1]) := by
  cases x with
  | ofNat n => cases n <;> kernel_rfl
  | negSucc n => cases n <;> kernel_rfl

theorem compiledArcElements :
    observeArcStr EmittedArcCodegenMod.«elements()» [] 36
      = some (some (101 :: 108 :: 101 :: 109 :: 101 :: 110 :: 116 :: 115 :: 32 :: 49 :: 32 :: 50 :: []), [1], []) := by kernel_rfl

theorem compiledArcElementsLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 36 EmittedArcCodegenMod.«elements()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcLastUses :
    observeArcStr EmittedArcCodegenMod.«lastUses()» [] 24
      = some (some (108 :: 97 :: 115 :: 116 :: 32 :: 117 :: 115 :: 101 :: 115 :: 32 :: 108 :: 55 :: 114 :: 55 :: 50 :: []), [1], []) := by kernel_rfl

theorem compiledArcLastUsesLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 24 EmittedArcCodegenMod.«lastUses()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcPickZero :
    observeArcDrained EmittedArcCodegenMod.«pick(i64)» [.int 0] 12 = some [] := by kernel_rfl

theorem compiledArcPickNonZero :
    observeArcDrained EmittedArcCodegenMod.«pick(i64)» [.int 3] 12 = some [] := by kernel_rfl

theorem compiledArcWrappedZero :
    observeArcStr EmittedArcCodegenMod.«wrapped(i64)» [.int 0] 12
      = some (some (109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: []), [1], []) := by kernel_rfl

theorem compiledArcWrappedNonZero :
    observeArcStr EmittedArcCodegenMod.«wrapped(i64)» [.int 5] 12
      = some (some (108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), [1], []) := by kernel_rfl

theorem compiledArcPaths :
    observeArcStr EmittedArcCodegenMod.«paths()» [] 16
      = some (some (112 :: 97 :: 116 :: 104 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 32 :: 111 :: 116 :: 104 :: 101 :: 114 :: 51 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: 32 :: 108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), [1], []) := by kernel_rfl

theorem compiledArcPathsLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 16 EmittedArcCodegenMod.«paths()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcLiterals :
    observeArcStr EmittedArcCodegenMod.«literals()» [] 24
      = some (some (108 :: 105 :: 116 :: 101 :: 114 :: 97 :: 108 :: 115 :: 32 :: 110 :: 111 :: 110 :: 101 :: 33 :: 32 :: 104 :: 97 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 49 :: 32 :: 120 :: 50 :: 33 :: []), [1], []) := by kernel_rfl

theorem compiledArcLiteralsLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 24 EmittedArcCodegenMod.«literals()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcFindZero :
    observeArcDrained EmittedArcCodegenMod.«find(i64)» [.int 0] 10 = some [] := by kernel_rfl

theorem compiledArcDivideZero :
    observeArcDrained EmittedArcCodegenMod.«divide(i64,i64)» [.int 6, .int 0] 10 = some [] := by kernel_rfl

theorem compiledArcErrors :
    observeArcStr EmittedArcCodegenMod.«errors()» [] 60
      = some (some (101 :: 114 :: 114 :: 111 :: 114 :: 115 :: 32 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: 44 :: 32 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 52 :: 44 :: 32 :: 98 :: 97 :: 100 :: 44 :: 32 :: 111 :: 107 :: 32 :: 55 :: []), [1], []) := by kernel_rfl

theorem compiledArcErrorsLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 60 EmittedArcCodegenMod.«errors()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcBorrows :
    observeArcStr EmittedArcCodegenMod.«borrows()» [] 32
      = some (some (98 :: 111 :: 114 :: 114 :: 111 :: 119 :: 115 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 47 :: 114 :: 105 :: 103 :: 104 :: 116 :: 50 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 32 :: 51 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: []), [1], []) := by kernel_rfl

theorem compiledArcBorrowsLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 32 EmittedArcCodegenMod.«borrows()» []
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcFoe :
    observeArcDrained EmittedArcCodegenMod.«foe(i64)» [.int 3] 10 = some [] := by kernel_rfl

theorem compiledArcFoeBox :
    observeArcDrained EmittedArcCodegenMod.«foeBox(i64)» [.int 3] 10 = some [] := by kernel_rfl

theorem compiledArcVerdictZero :
    observeArcDrained EmittedArcCodegenMod.«verdict(i64)» [.int 0] 10 = some [] := by kernel_rfl

theorem compiledArcToldZero :
    observeArcStr EmittedArcCodegenMod.«told(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), [1], []) := by kernel_rfl

theorem compiledArcDetailedZero :
    observeArcStr EmittedArcCodegenMod.«detailed(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: []), [1], []) := by kernel_rfl

theorem compiledArcTakes :
    observeArcStr EmittedArcCodegenMod.«takes(i64)» [.int 3] 28
      = some (some (116 :: 97 :: 107 :: 101 :: 115 :: 32 :: 102 :: 111 :: 101 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 98 :: 111 :: 120 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 102 :: 111 :: 101 :: 51 :: 98 :: 111 :: 120 :: 51 :: 102 :: 111 :: 101 :: 51 :: []), [1], []) := by kernel_rfl

theorem compiledArcTakesLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 28 EmittedArcCodegenMod.«takes(i64)» [.int 3]
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcWide :
    observeArcDrained EmittedArcCodegenMod.«wide(i64)» [.int 5] 16 = some [] := by kernel_rfl

theorem compiledArcUpdates :
    observeArcStr EmittedArcCodegenMod.«updates(i64)» [.int 5] 32
      = some (some (117 :: 112 :: 100 :: 97 :: 116 :: 101 :: 115 :: 32 :: 120 :: 53 :: 110 :: 101 :: 119 :: 53 :: 54 :: 49 :: 32 :: 119 :: 48 :: 98 :: 53 :: []), [1], []) := by kernel_rfl

theorem compiledArcUpdatesLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 32 EmittedArcCodegenMod.«updates(i64)» [.int 5]
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcStoresZero :
    observeArcStr EmittedArcCodegenMod.«stores(i64)» [.int 0] 40
      = some (some (115 :: 116 :: 111 :: 114 :: 101 :: 115 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: 97 :: 48 :: 45 :: 98 :: 48 :: 32 :: 98 :: 48 :: 32 :: 97 :: 48 :: 48 :: 32 :: 97 :: 48 :: 116 :: 48 :: 32 :: 97 :: 48 :: 52 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: []), [1], []) := by kernel_rfl

theorem compiledArcStoresLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 40 EmittedArcCodegenMod.«stores(i64)» [.int 0]
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledArcLinkTextSolo :
    (let seed := (St.withRodata EmittedArcCodegenMod.rodata).allocated true 2 0 [] (.str [120])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let solo := box.allocated true 16 257 [(0, .int 0), (8, .ptr 1 0)] .raw
     match runFn EmittedArcCodegenMod.module 10 EmittedArcCodegenMod.«linkText(ptr)» [.ptr 2 0] solo with
     | .ok (res, after) => some (strBytesOf after res, liveHeapRcs after)
     | .error _ => none)
    = some (some [120], [1, 1, 1, 1]) := by kernel_rfl

theorem compiledArcHeldText :
    (let seed := (St.withRodata EmittedArcCodegenMod.rodata).allocated true 2 0 [] (.str [97])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let held := box.allocated true 24 257 [(0, .int 0), (8, .ptr 1 0), (16, .int 7)] .raw
     match runFn EmittedArcCodegenMod.module 10 EmittedArcCodegenMod.«heldText(ptr)» [.ptr 2 0] held with
     | .ok (res, after) =>
       match releaseVal 12 res after with
       | .ok (_, drained) => some (strBytesOf after res, liveHeapRcs drained)
       | .error _ => none
     | .error _ => none)
    = some (some [97, 55], [1, 1, 1]) := by kernel_rfl

theorem compiledArcMissingZero :
    observeArcStr EmittedArcCodegenMod.«missing(i64)» [.int 0] 12
      = some (some [110, 111, 32, 48], [1], []) := by kernel_rfl

theorem compiledArcMissingKeptZero :
    observeArcStr EmittedArcCodegenMod.«missingKept(i64)» [.int 0] 24
      = some (some (52 :: 47 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: []), [1], []) := by kernel_rfl

theorem compiledArcMissingKeptPos :
    observeArcStr EmittedArcCodegenMod.«missingKept(i64)» [.int 3] 24
      = some (some (51 :: 47 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 51 :: []), [1], []) := by kernel_rfl

theorem compiledArcMissingKeptLedger (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 24 EmittedArcCodegenMod.«missingKept(i64)» [.int 0]
        (St.withRodata EmittedArcCodegenMod.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

end EmittedArcCodegenStrings
