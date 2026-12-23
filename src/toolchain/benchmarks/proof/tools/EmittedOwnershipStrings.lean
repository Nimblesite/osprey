/- [IR-LEAN-EMITTED] [MEM-OWNERSHIP-STATIC] End-to-end proofs about the
   compiler's actual `--memory=ownership` LLVM IR for `single_owner.test.osp`.
   Each theorem runs the compiler-emitted function through `LlvmSubset`,
   verifies its exact output bytes (or result value), checks that every
   temporary allocation was freed before return and releasing the return value
   leaves zero leaked heap blocks, and proves `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import Emitted
namespace EmittedOwnershipStrings
open LlvmSubset

/-- Extract string bytes from a heap `.str` pointer or constant rodata address. -/
def strBytesOf (s : St) : Val → Option (List Nat)
  | .ptr b 0 =>
    match getBlk s.mem b with
    | some blk => (match blk.obj with | .str bs => some bs | _ => none)
    | none => none
  | .int addr => lookupRodataBytes addr s.rodata
  | _ => none

/-- Live heap block count (`heap && live`). -/
def liveHeapCount (s : St) : Nat :=
  (s.mem.filter fun b => b.heap && b.live).length

/-- Run a string-returning function under `--memory=ownership`, release its
    return value with `freeVal`, and observe `(bytes, liveAtReturn, liveAfterFree)`. -/
def observeOwnedStr (fn : Nat) (args : List Val) (fuel : Nat := 12) :
    Option (Option (List Nat) × Nat × Nat) :=
  match runFn Emitted.module fuel fn args (St.withRodata Emitted.rodata) with
  | .ok (result, after) =>
    match freeVal 16 result after with
    | .ok (_, drained) => some (strBytesOf after result, liveHeapCount after, liveHeapCount drained)
    | .error _ => none
  | .error _ => none

/-- Run any heap-returning function, free its result, and observe `liveAfterFree`. -/
def observeOwnedDrained (fn : Nat) (args : List Val) (fuel : Nat := 12) : Option Nat :=
  match runFn Emitted.module fuel fn args (St.withRodata Emitted.rodata) with
  | .ok (result, after) =>
    match freeVal 16 result after with
    | .ok (_, drained) => some (liveHeapCount drained)
    | .error _ => none
  | .error _ => none

/-- Ledger soundness for any function run from `Emitted.rodata`. -/
private theorem ledger_of (fn : Nat) (args : List Val) (fuel : Nat) (r : St) (v : Val)
    (done : runFn Emitted.module fuel fn args (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module fuel fn args (St.withRodata Emitted.rodata) r v
    (St.withRodata_good Emitted.rodata) done

/-! ### Core ownership scenarios: exact byte output + zero leaks + ledger soundness -/

theorem compiledSpans :
    observeOwnedStr Emitted.«spans()» [] 12
      = some (some (115 :: 112 :: 97 :: 110 :: 115 :: 32 :: 56 :: 32 :: 53 :: 32 :: 49 :: 51 :: []), 1, 0) := by kernel_rfl

theorem compiledSpansLedger (r : St) (v : Val)
    (done : runFn Emitted.module 12 Emitted.«spans()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledSpanDot (x y : Int) :
    (let seed := (St.withRodata Emitted.rodata).allocated true 24 0 [(0, .int 0), (8, .int x), (16, .int y)] .raw
     let shape := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     match runFn Emitted.module 8 Emitted.«span(ptr)» [.ptr 1 0] shape with
     | .ok (val, after) => some (val, liveHeapCount after)
     | .error _ => none)
    = some (.int x, 2) := by
  cases x with
  | ofNat n => cases n <;> kernel_rfl
  | negSucc n => cases n <;> kernel_rfl

theorem compiledElements :
    observeOwnedStr Emitted.«elements()» [] 36
      = some (some (101 :: 108 :: 101 :: 109 :: 101 :: 110 :: 116 :: 115 :: 32 :: 49 :: 32 :: 50 :: []), 1, 0) := by kernel_rfl

theorem compiledElementsLedger (r : St) (v : Val)
    (done : runFn Emitted.module 36 Emitted.«elements()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledLastUses :
    observeOwnedStr Emitted.«lastUses()» [] 24
      = some (some (108 :: 97 :: 115 :: 116 :: 32 :: 117 :: 115 :: 101 :: 115 :: 32 :: 108 :: 55 :: 114 :: 55 :: 50 :: []), 1, 0) := by kernel_rfl

theorem compiledLastUsesLedger (r : St) (v : Val)
    (done : runFn Emitted.module 24 Emitted.«lastUses()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledPickZero :
    observeOwnedDrained Emitted.«pick(i64)» [.int 0] 12 = some 0 := by kernel_rfl

theorem compiledPickNonZero :
    observeOwnedDrained Emitted.«pick(i64)» [.int 3] 12 = some 0 := by kernel_rfl

theorem compiledWrappedZero :
    observeOwnedStr Emitted.«wrapped(i64)» [.int 0] 12
      = some (some (109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: []), 1, 0) := by kernel_rfl

theorem compiledWrappedNonZero :
    observeOwnedStr Emitted.«wrapped(i64)» [.int 5] 12
      = some (some (108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledPaths :
    observeOwnedStr Emitted.«paths()» [] 16
      = some (some (112 :: 97 :: 116 :: 104 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 32 :: 111 :: 116 :: 104 :: 101 :: 114 :: 51 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: 32 :: 108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledPathsLedger (r : St) (v : Val)
    (done : runFn Emitted.module 16 Emitted.«paths()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledLiterals :
    observeOwnedStr Emitted.«literals()» [] 24
      = some (some (108 :: 105 :: 116 :: 101 :: 114 :: 97 :: 108 :: 115 :: 32 :: 110 :: 111 :: 110 :: 101 :: 33 :: 32 :: 104 :: 97 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 49 :: 32 :: 120 :: 50 :: 33 :: []), 1, 0) := by kernel_rfl

theorem compiledLiteralsLedger (r : St) (v : Val)
    (done : runFn Emitted.module 24 Emitted.«literals()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledFindZero :
    observeOwnedDrained Emitted.«find(i64)» [.int 0] 10 = some 0 := by kernel_rfl

theorem compiledDivideZero :
    observeOwnedDrained Emitted.«divide(i64,i64)» [.int 6, .int 0] 10 = some 0 := by kernel_rfl

theorem compiledErrors :
    observeOwnedStr Emitted.«errors()» [] 60
      = some (some (101 :: 114 :: 114 :: 111 :: 114 :: 115 :: 32 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: 44 :: 32 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 52 :: 44 :: 32 :: 98 :: 97 :: 100 :: 44 :: 32 :: 111 :: 107 :: 32 :: 55 :: []), 1, 0) := by kernel_rfl

theorem compiledErrorsLedger (r : St) (v : Val)
    (done : runFn Emitted.module 60 Emitted.«errors()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledBorrows :
    observeOwnedStr Emitted.«borrows()» [] 32
      = some (some (98 :: 111 :: 114 :: 114 :: 111 :: 119 :: 115 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 47 :: 114 :: 105 :: 103 :: 104 :: 116 :: 50 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 32 :: 51 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: []), 1, 0) := by kernel_rfl

theorem compiledBorrowsLedger (r : St) (v : Val)
    (done : runFn Emitted.module 32 Emitted.«borrows()» [] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledFoe :
    observeOwnedDrained Emitted.«foe(i64)» [.int 3] 10 = some 0 := by kernel_rfl

theorem compiledFoeBox :
    observeOwnedDrained Emitted.«foeBox(i64)» [.int 3] 10 = some 0 := by kernel_rfl

theorem compiledVerdictZero :
    observeOwnedDrained Emitted.«verdict(i64)» [.int 0] 10 = some 0 := by kernel_rfl

theorem compiledToldZero :
    observeOwnedStr Emitted.«told(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), 1, 0) := by kernel_rfl

theorem compiledDetailedZero :
    observeOwnedStr Emitted.«detailed(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: []), 1, 0) := by kernel_rfl

/-- Every whole `partsOfWholes` makes is freed exactly once, whether the function
    that keeps a part of it frees the rest or this one does. -/
theorem compiledPartsOfWholes :
    observeOwnedStr Emitted.«partsOfWholes(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), 1, 0) := by kernel_rfl

theorem compiledPartsOfWholesLedger (r : St) (v : Val)
    (done : runFn Emitted.module 28 Emitted.«partsOfWholes(i64)» [.int 3]
        (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

/-- The same when the part leaves on one path only. -/
theorem compiledPartsOnOnePath :
    observeOwnedStr Emitted.«partsOnOnePath(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 110 :: 111 :: 98 :: 111 :: 100 :: 121 :: 32 :: 115 :: 109 :: 97 :: 108 :: 108 :: 52 :: 32 :: 98 :: 111 :: 120 :: 49 :: 50 :: 51 :: 52 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledPartsOnOnePathLedger (r : St) (v : Val)
    (done : runFn Emitted.module 28 Emitted.«partsOnOnePath(i64)» [.int 3]
        (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledTakes :
    observeOwnedStr Emitted.«takes(i64)» [.int 3] 28
      = some (some (116 :: 97 :: 107 :: 101 :: 115 :: 32 :: 102 :: 111 :: 101 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 98 :: 111 :: 120 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 102 :: 111 :: 101 :: 51 :: 98 :: 111 :: 120 :: 51 :: 102 :: 111 :: 101 :: 51 :: []), 1, 0) := by kernel_rfl

theorem compiledTakesLedger (r : St) (v : Val)
    (done : runFn Emitted.module 28 Emitted.«takes(i64)» [.int 3] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledWide :
    observeOwnedDrained Emitted.«wide(i64)» [.int 5] 16 = some 0 := by kernel_rfl

theorem compiledUpdates :
    observeOwnedStr Emitted.«updates(i64)» [.int 5] 32
      = some (some (117 :: 112 :: 100 :: 97 :: 116 :: 101 :: 115 :: 32 :: 120 :: 53 :: 110 :: 101 :: 119 :: 53 :: 54 :: 49 :: 32 :: 119 :: 48 :: 98 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledUpdatesLedger (r : St) (v : Val)
    (done : runFn Emitted.module 32 Emitted.«updates(i64)» [.int 5] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledStoresZero :
    observeOwnedStr Emitted.«stores(i64)» [.int 0] 40
      = some (some (115 :: 116 :: 111 :: 114 :: 101 :: 115 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: 97 :: 48 :: 45 :: 98 :: 48 :: 32 :: 98 :: 48 :: 32 :: 97 :: 48 :: 48 :: 32 :: 97 :: 48 :: 116 :: 48 :: 32 :: 97 :: 48 :: 52 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: []), 1, 0) := by kernel_rfl

theorem compiledStoresLedger (r : St) (v : Val)
    (done : runFn Emitted.module 40 Emitted.«stores(i64)» [.int 0] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledLinkTextSolo :
    (let seed := (St.withRodata Emitted.rodata).allocated true 2 0 [] (.str [120])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let solo := box.allocated true 16 257 [(0, .int 0), (8, .ptr 1 0)] .raw
     match runFn Emitted.module 10 Emitted.«linkText(ptr)» [.ptr 2 0] solo with
     | .ok (res, after) => some (strBytesOf after res, liveHeapCount after)
     | .error _ => none)
    = some (some [120], 4) := by kernel_rfl

theorem compiledHeldText :
    (let seed := (St.withRodata Emitted.rodata).allocated true 2 0 [] (.str [97])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let held := box.allocated true 24 257 [(0, .int 0), (8, .ptr 1 0), (16, .int 7)] .raw
     match runFn Emitted.module 10 Emitted.«heldText(ptr)» [.ptr 2 0] held with
     | .ok (res, after) =>
       match freeVal 12 res after with
       | .ok (_, drained) => some (strBytesOf after res, liveHeapCount drained)
       | .error _ => none
     | .error _ => none)
    = some (some [97, 55], 3) := by kernel_rfl

theorem compiledMissingZero :
    observeOwnedStr Emitted.«missing(i64)» [.int 0] 12
      = some (some [110, 111, 32, 48], 1, 0) := by kernel_rfl

theorem compiledMissingKeptZero :
    observeOwnedStr Emitted.«missingKept(i64)» [.int 0] 24
      = some (some (52 :: 47 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: []), 1, 0) := by kernel_rfl

theorem compiledMissingKeptPos :
    observeOwnedStr Emitted.«missingKept(i64)» [.int 3] 24
      = some (some (51 :: 47 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 51 :: []), 1, 0) := by kernel_rfl

theorem compiledMissingKeptLedger (r : St) (v : Val)
    (done : runFn Emitted.module 24 Emitted.«missingKept(i64)» [.int 0] (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledPairUpOwned :
    (let seed := (St.withRodata Emitted.rodata).allocated true 8 0 [] .raw
     let two := seed.allocated true 8 0 [] .raw
     match runFn Emitted.module 8 Emitted.«pairUp(ptr,ptr)» [.ptr 0 0, .ptr 1 0] two with
     | .ok (res, after) =>
       match freeVal 12 res after with
       | .ok (_, drained) => some (liveHeapCount drained)
       | .error _ => none
     | .error _ => none)
    = some 0 := by kernel_rfl

private theorem allocated_good (s : St) (h : Good s) (size layout : Nat)
    (cells : List (Nat × Val)) (obj : Obj) : Good (s.allocated true size layout cells obj) :=
  allocBlk_preserves true size layout cells obj s s.mem.length _ rfl h

/-! ### Closures and folds under single ownership: moved captures, zero leaks after free -/

/-- Live heap blocks as `(size, string bytes)`, to name exactly what survives. -/
def liveShapes (s : St) : List (Nat × Option (List Nat)) :=
  (s.mem.filter fun b => b.heap && b.live).map fun b =>
    (b.size, match b.obj with | .str bs => some bs | _ => none)

/-- Run `fn`, then free its result: `(live count at return, what survives free)`. -/
def observeOwnedRelease (fn : Nat) (args : List Val) (s0 : St) (fuel : Nat := 10) :
    Option (Nat × List (Nat × Option (List Nat))) :=
  match runFn Emitted.module fuel fn args s0 with
  | .ok (result, after) =>
    match freeVal 16 result after with
    | .ok (_, drained) => some (liveHeapCount after, liveShapes drained)
    | .error _ => none
  | .error _ => none

/-- Two boxes, each owning a one-byte string in its pointer slot. -/
def twoBoxes : St :=
  let l := (St.withRodata Emitted.rodata).allocated true 2 0 [] (.str [108])
  let r := l.allocated true 2 0 [] (.str [114])
  let x := r.allocated true 16 513 [(0, .int 0), (8, .ptr 0 0)] .raw
  x.allocated true 16 513 [(0, .int 0), (8, .ptr 1 0)] .raw

theorem twoBoxes_good : Good twoBoxes := by
  unfold twoBoxes
  repeat first | exact St.withRodata_good _ | apply allocated_good

/-- `joiner` moves both boxes into its closure: freeing the closure frees it,
    both boxes, and both strings with zero leaks. -/
theorem compiledJoinerMoves :
    observeOwnedRelease Emitted.«joiner(ptr,ptr)» [.ptr 2 0, .ptr 3 0] twoBoxes
      = some (5, []) := by kernel_rfl

/-- `tagger` moves its tag into the closure beside the `"l!"` mark it built:
    freeing the closure frees the closure, the tag, and the mark. -/
theorem compiledTaggerMoves :
    observeOwnedRelease Emitted.«tagger(ptr)» [.ptr 0 0] twoBoxes
      = some (6, [(2, some [114]), (16, none), (16, none)]) := by kernel_rfl

/-- `folded 0` returns the static empty list: nothing is allocated. -/
theorem compiledFoldedZero :
    observeOwnedRelease Emitted.«folded(i64)» [.int 0] (St.withRodata Emitted.rodata) 40
      = some (0, []) := by kernel_rfl

/-- `folded 3` appends three fresh strings to the accumulator it owns: freeing
    the returned list leaves zero live heap blocks. -/
theorem compiledFoldedThree :
    observeOwnedRelease Emitted.«folded(i64)» [.int 3] (St.withRodata Emitted.rodata) 40
      = some (4, []) := by kernel_rfl

theorem compiledJoinerLedger (r : St) (v : Val)
    (done : runFn Emitted.module 10 Emitted.«joiner(ptr,ptr)» [.ptr 2 0, .ptr 3 0] twoBoxes = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 10 Emitted.«joiner(ptr,ptr)» [.ptr 2 0, .ptr 3 0] twoBoxes r v
    twoBoxes_good done

theorem compiledTaggerLedger (r : St) (v : Val)
    (done : runFn Emitted.module 10 Emitted.«tagger(ptr)» [.ptr 0 0] twoBoxes = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 10 Emitted.«tagger(ptr)» [.ptr 0 0] twoBoxes r v
    twoBoxes_good done

theorem compiledFoldedLedger (r : St) (v : Val)
    (done : runFn Emitted.module 40 Emitted.«folded(i64)» [.int 3]
        (St.withRodata Emitted.rodata) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) := ledger_of _ _ _ r v done

theorem compiledClosuresLedger (n : Int) (r : St) (v : Val)
    (done : runFn Emitted.module 64 Emitted.«closures(i64)» [.int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 64 Emitted.«closures(i64)» [.int n] St.empty r v
    St.empty_good done

/-- `pickOne true` moves `left` into its closure and frees `right`: freeing the
    returned closure frees the closure, `left`, and its string with zero leaks. -/
theorem compiledPickOneTrue :
    observeOwnedRelease Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 1] twoBoxes
      = some (3, []) := by kernel_rfl

/-- `pickOne false` moves `right` into its closure and frees `left`: freeing
    the returned closure frees the closure, `right`, and its string with zero leaks. -/
theorem compiledPickOneFalse :
    observeOwnedRelease Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 0] twoBoxes
      = some (3, []) := by kernel_rfl

theorem compiledPickOneLedger (first : Int) (r : St) (v : Val)
    (done : runFn Emitted.module 10 Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int first] twoBoxes = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 10 Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int first] twoBoxes r v
    twoBoxes_good done

theorem compiledNameWhenLedger (f : Val) (wanted : Int) (r : St) (v : Val)
    (done : runFn Emitted.module 20 Emitted.«nameWhen(ptr,i1)» [f, .int wanted] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 20 Emitted.«nameWhen(ptr,i1)» [f, .int wanted] St.empty r v
    St.empty_good done

theorem compiledBoxOfLedger (f : Val) (r : St) (v : Val)
    (done : runFn Emitted.module 20 Emitted.«boxOf(ptr)» [f] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 20 Emitted.«boxOf(ptr)» [f] St.empty r v
    St.empty_good done

theorem compiledRunWithLedger (f c : Val) (n : Int) (r : St) (v : Val)
    (done : runFn Emitted.module 20 Emitted.«runWith(ptr,ptr,i64)» [f, c, .int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 20 Emitted.«runWith(ptr,ptr,i64)» [f, c, .int n] St.empty r v
    St.empty_good done

theorem compiledReturnedLedger (n : Int) (r : St) (v : Val)
    (done : runFn Emitted.module 64 Emitted.«returned(i64)» [.int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger Emitted.module 64 Emitted.«returned(i64)» [.int n] St.empty r v
    St.empty_good done

end EmittedOwnershipStrings
