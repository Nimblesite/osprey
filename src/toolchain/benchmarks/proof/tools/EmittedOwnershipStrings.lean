/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-EMITTED] [MEM-OWNERSHIP-STATIC] End-to-end proofs about the
   compiler's actual `--memory=ownership` LLVM IR for `single_owner.test.osp`.
   Each theorem runs the compiler-emitted function through `LlvmSubset`,
   verifies its exact output bytes (or result value), and checks that every
   temporary allocation was freed before return and releasing the return value
   leaves zero leaked heap blocks.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_ownership_free`, `osp_string_compare`, `osp_string_concat`, `osp_string_concat_parts`, `osp_strlen`,
   `osprey_list_append_of`, `osprey_list_append_take`, `osprey_list_append_take_owned`,
   `osprey_list_builder_new_of`, `osprey_list_builder_push_borrowed`, `osprey_list_builder_seal`,
   `osprey_list_empty`, `osprey_list_get`, `osprey_list_length`, `sprintf_i64`) does what `LlvmSubset` says it does
   (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table` tests that description against
   the C runtime on scripted calls, and is not known to cover every call listed here. No theorem ties the
   description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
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

/-! ### Core ownership scenarios: exact byte output + zero leaks -/

theorem compiledSpans :
    observeOwnedStr Emitted.«spans()» [] 12
      = some (some (115 :: 112 :: 97 :: 110 :: 115 :: 32 :: 56 :: 32 :: 53 :: 32 :: 49 :: 51 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only repeats the code.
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

theorem compiledLastUses :
    observeOwnedStr Emitted.«lastUses()» [] 24
      = some (some (108 :: 97 :: 115 :: 116 :: 32 :: 117 :: 115 :: 101 :: 115 :: 32 :: 108 :: 55 :: 114 :: 55 :: 50 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledPickZero :
    observeOwnedDrained Emitted.«pick(i64)» [.int 0] 12 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledPickNonZero :
    observeOwnedDrained Emitted.«pick(i64)» [.int 3] 12 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledWrappedZero :
    observeOwnedStr Emitted.«wrapped(i64)» [.int 0] 12
      = some (some (109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledWrappedNonZero :
    observeOwnedStr Emitted.«wrapped(i64)» [.int 5] 12
      = some (some (108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledPaths :
    observeOwnedStr Emitted.«paths()» [] 16
      = some (some (112 :: 97 :: 116 :: 104 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 32 :: 111 :: 116 :: 104 :: 101 :: 114 :: 51 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: 32 :: 108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), 1, 0) := by kernel_rfl

theorem compiledLiterals :
    observeOwnedStr Emitted.«literals()» [] 24
      = some (some (108 :: 105 :: 116 :: 101 :: 114 :: 97 :: 108 :: 115 :: 32 :: 110 :: 111 :: 110 :: 101 :: 33 :: 32 :: 104 :: 97 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 49 :: 32 :: 120 :: 50 :: 33 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledFindZero :
    observeOwnedDrained Emitted.«find(i64)» [.int 0] 10 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledDivideZero :
    observeOwnedDrained Emitted.«divide(i64,i64)» [.int 6, .int 0] 10 = some 0 := by kernel_rfl

theorem compiledErrors :
    observeOwnedStr Emitted.«errors()» [] 60
      = some (some (101 :: 114 :: 114 :: 111 :: 114 :: 115 :: 32 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: 44 :: 32 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 52 :: 44 :: 32 :: 98 :: 97 :: 100 :: 44 :: 32 :: 111 :: 107 :: 32 :: 55 :: []), 1, 0) := by kernel_rfl

theorem compiledBorrows :
    observeOwnedStr Emitted.«borrows()» [] 32
      = some (some (98 :: 111 :: 114 :: 114 :: 111 :: 119 :: 115 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 47 :: 114 :: 105 :: 103 :: 104 :: 116 :: 50 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 32 :: 51 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledFoe :
    observeOwnedDrained Emitted.«foe(i64)» [.int 3] 10 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledFoeBox :
    observeOwnedDrained Emitted.«foeBox(i64)» [.int 3] 10 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledVerdictZero :
    observeOwnedDrained Emitted.«verdict(i64)» [.int 0] 10 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledToldZero :
    observeOwnedStr Emitted.«told(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledDetailedZero :
    observeOwnedStr Emitted.«detailed(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Every whole `partsOfWholes` makes is freed exactly once, whether the function
    that keeps a part of it frees the rest or this one does. -/
theorem compiledPartsOfWholes :
    observeOwnedStr Emitted.«partsOfWholes(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- The same when the part leaves on one path only. -/
theorem compiledPartsOnOnePath :
    observeOwnedStr Emitted.«partsOnOnePath(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 110 :: 111 :: 98 :: 111 :: 100 :: 121 :: 32 :: 115 :: 109 :: 97 :: 108 :: 108 :: 52 :: 32 :: 98 :: 111 :: 120 :: 49 :: 50 :: 51 :: 52 :: 53 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledTakes :
    observeOwnedStr Emitted.«takes(i64)» [.int 3] 28
      = some (some (116 :: 97 :: 107 :: 101 :: 115 :: 32 :: 102 :: 111 :: 101 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 98 :: 111 :: 120 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 102 :: 111 :: 101 :: 51 :: 98 :: 111 :: 120 :: 51 :: 102 :: 111 :: 101 :: 51 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledWide :
    observeOwnedDrained Emitted.«wide(i64)» [.int 5] 16 = some 0 := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledUpdates :
    observeOwnedStr Emitted.«updates(i64)» [.int 5] 32
      = some (some (117 :: 112 :: 100 :: 97 :: 116 :: 101 :: 115 :: 32 :: 120 :: 53 :: 110 :: 101 :: 119 :: 53 :: 54 :: 49 :: 32 :: 119 :: 48 :: 98 :: 53 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledStoresZero :
    observeOwnedStr Emitted.«stores(i64)» [.int 0] 40
      = some (some (115 :: 116 :: 111 :: 114 :: 101 :: 115 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: 97 :: 48 :: 45 :: 98 :: 48 :: 32 :: 98 :: 48 :: 32 :: 97 :: 48 :: 48 :: 32 :: 97 :: 48 :: 116 :: 48 :: 32 :: 97 :: 48 :: 52 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledLinkTextSolo :
    (let seed := (St.withRodata Emitted.rodata).allocated true 2 0 [] (.str [120])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let solo := box.allocated true 16 257 [(0, .int 0), (8, .ptr 1 0)] .raw
     match runFn Emitted.module 10 Emitted.«linkText(ptr)» [.ptr 2 0] solo with
     | .ok (res, after) => some (strBytesOf after res, liveHeapCount after)
     | .error _ => none)
    = some (some [120], 4) := by kernel_rfl

-- WEAK: it only checks picked inputs.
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

-- WEAK: it only checks picked inputs.
theorem compiledMissingZero :
    observeOwnedStr Emitted.«missing(i64)» [.int 0] 12
      = some (some [110, 111, 32, 48], 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledMissingKeptZero :
    observeOwnedStr Emitted.«missingKept(i64)» [.int 0] 24
      = some (some (52 :: 47 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledMissingKeptPos :
    observeOwnedStr Emitted.«missingKept(i64)» [.int 3] 24
      = some (some (51 :: 47 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 51 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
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

-- WEAK: it only repeats the code.
/-- `joiner` moves both boxes into its closure: freeing the closure frees it,
    both boxes, and both strings with zero leaks. -/
theorem compiledJoinerMoves :
    observeOwnedRelease Emitted.«joiner(ptr,ptr)» [.ptr 2 0, .ptr 3 0] twoBoxes
      = some (5, []) := by kernel_rfl

-- WEAK: it only repeats the code.
/-- `tagger` moves its tag into the closure beside the `"l!"` mark it built:
    freeing the closure frees the closure, the tag, and the mark. -/
theorem compiledTaggerMoves :
    observeOwnedRelease Emitted.«tagger(ptr)» [.ptr 0 0] twoBoxes
      = some (6, [(2, some [114]), (16, none), (16, none)]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `folded 0` returns the static empty list: nothing is allocated. -/
theorem compiledFoldedZero :
    observeOwnedRelease Emitted.«folded(i64)» [.int 0] (St.withRodata Emitted.rodata) 40
      = some (0, []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `folded 3` appends three fresh strings to the accumulator it owns: freeing
    the returned list leaves zero live heap blocks. -/
theorem compiledFoldedThree :
    observeOwnedRelease Emitted.«folded(i64)» [.int 3] (St.withRodata Emitted.rodata) 40
      = some (4, []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `pickOne true` moves `left` into its closure and frees `right`: freeing the
    returned closure frees the closure, `left`, and its string with zero leaks. -/
theorem compiledPickOneTrue :
    observeOwnedRelease Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 1] twoBoxes
      = some (3, []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `pickOne false` moves `right` into its closure and frees `left`: freeing
    the returned closure frees the closure, `right`, and its string with zero leaks. -/
theorem compiledPickOneFalse :
    observeOwnedRelease Emitted.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 0] twoBoxes
      = some (3, []) := by kernel_rfl

/-! ### Calls through closures, and parts taken out of a value built first -/

-- WEAK: it only checks picked inputs.
/-- `closures(0)` ONLY, with exact bytes. At `n = 0` the fold runs zero times, so the closure
    built inside the fold's lambda is never built: that way of building a closure is not covered. -/
theorem compiledClosures :
    observeOwnedStr Emitted.«closures(i64)» [.int 0] 64
      = some (some (99 :: 108 :: 111 :: 115 :: 117 :: 114 :: 101 :: 115 :: 32 :: 99 :: 48 :: 49 :: 32 :: 99 :: 48 :: 50 :: 32 :: 99 :: 48 :: 51 :: 33 :: 32 :: 99 :: 48 :: 52 :: 33 :: 32 :: 99 :: 48 :: 47 :: 53 :: 32 :: 99 :: 48 :: 47 :: 54 :: 32 :: 99 :: 48 :: 110 :: 48 :: 32 :: 32 :: 99 :: 48 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Closures that leave their maker: called, and dropped uncalled. -/
theorem compiledReturned :
    observeOwnedStr Emitted.«returned(i64)» [.int 3] 64
      = some (some (114 :: 101 :: 116 :: 117 :: 114 :: 110 :: 101 :: 100 :: 32 :: 108 :: 51 :: 49 :: 114 :: 51 :: 108 :: 51 :: 50 :: 114 :: 51 :: 32 :: 111 :: 110 :: 101 :: 51 :: 51 :: 32 :: 116 :: 51 :: 116 :: 51 :: 33 :: 52 :: 32 :: 119 :: 51 :: 119 :: 51 :: 33 :: 53 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `runWith(tagger("l"), 5)` calls the closure it is handed. Block 4 is the
    context, whose first word says no error is pending. -/
theorem compiledRunWith :
    (do let start := twoBoxes.allocated false 56 0 [(0, .int 0)] .raw
        let (closure, made) ← (runFn Emitted.module 20 Emitted.«tagger(ptr)» [.ptr 0 0] start).toOption
        let (text, after) ← (runFn Emitted.module 20 Emitted.«runWith(ptr,ptr,i64)» [.ptr 4 0, closure, .int 5] made).toOption
        strBytesOf after text) = some (108 :: 108 :: 33 :: 53 :: []) := by kernel_rfl

/-- The first string a value holds, looking at most `depth` blocks down. -/
def textIn (s : St) : Nat → Val → Option (List Nat)
  | 0, _ => none
  | depth + 1, v => match strBytesOf s v, v with
    | some bytes, _ => some bytes
    | none, .ptr b 0 => (getBlk s.mem b).bind fun blk =>
        blk.cells.findSome? fun cell => textIn s depth cell.2
    | none, _ => none

/-- Build a value with `maker`, pass it to `fn` with `rest`, then release the
    result: `(bytes, live at return, live after release)`. The bytes are the
    first string in the result. -/
def observeFrom (maker : Nat) (n : Int) (fn : Nat) (rest : List Val) :
    Option (Option (List Nat) × Nat × Nat) := do
  let start := St.withRodata Emitted.rodata
  let (made, built) ← (runFn Emitted.module 20 maker [.int n] start).toOption
  let (result, after) ← (runFn Emitted.module 20 fn (made :: rest) built).toOption
  let (_, drained) ← (freeVal 16 result after).toOption
  return (textIn after 3 result, liveHeapCount after, liveHeapCount drained)

-- WEAK: it only checks picked inputs.
/-- `nameWhen` takes the name on one path and frees the whole `Foe` on the other. -/
theorem compiledNameWhenTaken :
    observeFrom Emitted.«foe(i64)» 3 Emitted.«nameWhen(ptr,i1)» [.int 1]
      = some (some (102 :: 111 :: 101 :: 51 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledNameWhenNot :
    observeFrom Emitted.«foe(i64)» 3 Emitted.«nameWhen(ptr,i1)» [.int 0]
      = some (some (110 :: 111 :: 98 :: 111 :: 100 :: 121 :: []), 0, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A short name frees the `Foe` and builds a box; a long one gives up its box. -/
theorem compiledBoxOfSmall :
    observeFrom Emitted.«foe(i64)» 3 Emitted.«boxOf(ptr)» []
      = some (some (115 :: 109 :: 97 :: 108 :: 108 :: 52 :: []), 2, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledBoxOfTaken :
    observeFrom Emitted.«foe(i64)» 12345 Emitted.«boxOf(ptr)» []
      = some (some (98 :: 111 :: 120 :: 49 :: 50 :: 51 :: 52 :: 53 :: []), 2, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `choose` owns its parameter: it returns it, or frees it and builds another. -/
theorem compiledChooseGiven :
    observeFrom Emitted.«foeBox(i64)» 3 Emitted.«choose(ptr,i64)» [.int 0]
      = some (some (98 :: 111 :: 120 :: 51 :: []), 2, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledChooseBuilt :
    observeFrom Emitted.«foeBox(i64)» 3 Emitted.«choose(ptr,i64)» [.int 1]
      = some (some (110 :: 111 :: 110 :: 101 :: 49 :: []), 2, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `vetted` moves the box into a `Success`, or frees it and builds an `Error`. -/
theorem compiledVettedSuccess :
    observeFrom Emitted.«foeBox(i64)» 3 Emitted.«vetted(ptr,i1)» [.int 1]
      = some (some (98 :: 111 :: 120 :: 51 :: []), 3, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledVettedError :
    observeFrom Emitted.«foeBox(i64)» 3 Emitted.«vetted(ptr,i1)» [.int 0]
      = some (some (115 :: 104 :: 111 :: 114 :: 116 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), 2, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `reasonOf` takes the text out of the verdict it owns and frees the rest. -/
theorem compiledReasonOfHalted :
    observeFrom Emitted.«verdict(i64)» 0 Emitted.«reasonOf(ptr)» []
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), 1, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledReasonOfPassed :
    observeFrom Emitted.«verdict(i64)» 3 Emitted.«reasonOf(ptr)» []
      = some (some (112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), 1, 0) := by kernel_rfl

/-- `verdictOf` reads a box or a message out of the `Result` it borrows. The
    `Result` lives on without the text, and freeing it leaves no block. -/
def observeVerdictOf (long : Int) : Option (Option (List Nat) × Nat × Nat) := do
  let start := St.withRodata Emitted.rodata
  let (box, made) ← (runFn Emitted.module 20 Emitted.«foeBox(i64)» [.int 3] start).toOption
  let (outcome, built) ← (runFn Emitted.module 20 Emitted.«vetted(ptr,i1)» [box, .int long] made).toOption
  let (text, after) ← (runFn Emitted.module 20 Emitted.«verdictOf(ptr)» [outcome] built).toOption
  let (_, kept) ← (freeVal 16 text after).toOption
  let (_, drained) ← (freeVal 16 outcome kept).toOption
  return (strBytesOf after text, liveHeapCount kept, liveHeapCount drained)

-- WEAK: it only checks picked inputs.
theorem compiledVerdictOf :
    observeVerdictOf 1 = some (some (111 :: 107 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), 3, 0) ∧
    observeVerdictOf 0 = some (some (101 :: 114 :: 114 :: 32 :: 115 :: 104 :: 111 :: 114 :: 116 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), 2, 0) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-- `captures` calls a closure held in a record and one passed straight to a
    function: exact bytes, and nothing they captured is left. -/
theorem compiledCaptures :
    observeOwnedStr Emitted.«captures()» [] 40
      = some (some (99 :: 97 :: 112 :: 116 :: 117 :: 114 :: 101 :: 115 :: 32 :: 97 :: 49 :: 51 :: 122 :: 50 :: 52 :: []), 1, 0) := by kernel_rfl

end EmittedOwnershipStrings
