/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] End-to-end proofs about the compiler's
   actual `--memory=arc` LLVM IR for `single_owner.test.osp`. Each theorem runs
   the emitted ARC function through `LlvmSubset`, verifies its exact byte output,
   and asserts that every surviving heap block has `rc = 1` and releasing the
   return value leaves zero leaked blocks.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_release`, `osp_retain`, `osp_string_compare`, `osp_string_concat`, `osp_string_concat_parts`, `osp_strlen`,
   `osprey_list_append_of`, `osprey_list_append_take`, `osprey_list_append_take_owned`,
   `osprey_list_append_take_owned_cursor`, `osprey_list_builder_new_of`, `osprey_list_builder_push_borrowed`,
   `osprey_list_builder_seal`, `osprey_list_empty`, `osprey_list_get`, `osprey_list_length`, `sprintf_i64`) does
   what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table`
   tests that description against the C runtime on scripted calls, and is not known to cover every call listed here.
   No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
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

/-! ### Core ARC scenarios: exact byte output + rc = 1 + zero leaks -/

theorem compiledArcSpans :
    observeArcStr EmittedArcCodegenMod.«spans()» [] 12
      = some (some (115 :: 112 :: 97 :: 110 :: 115 :: 32 :: 56 :: 32 :: 53 :: 32 :: 49 :: 51 :: []), [1], []) := by kernel_rfl

-- WEAK: it only repeats the code.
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

theorem compiledArcLastUses :
    observeArcStr EmittedArcCodegenMod.«lastUses()» [] 24
      = some (some (108 :: 97 :: 115 :: 116 :: 32 :: 117 :: 115 :: 101 :: 115 :: 32 :: 108 :: 55 :: 114 :: 55 :: 50 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcPickZero :
    observeArcDrained EmittedArcCodegenMod.«pick(i64)» [.int 0] 12 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcPickNonZero :
    observeArcDrained EmittedArcCodegenMod.«pick(i64)» [.int 3] 12 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcWrappedZero :
    observeArcStr EmittedArcCodegenMod.«wrapped(i64)» [.int 0] 12
      = some (some (109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcWrappedNonZero :
    observeArcStr EmittedArcCodegenMod.«wrapped(i64)» [.int 5] 12
      = some (some (108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), [1], []) := by kernel_rfl

theorem compiledArcPaths :
    observeArcStr EmittedArcCodegenMod.«paths()» [] 16
      = some (some (112 :: 97 :: 116 :: 104 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 32 :: 111 :: 116 :: 104 :: 101 :: 114 :: 51 :: 32 :: 109 :: 97 :: 100 :: 101 :: 48 :: 43 :: 114 :: 105 :: 103 :: 104 :: 116 :: 32 :: 108 :: 101 :: 102 :: 116 :: 43 :: 111 :: 116 :: 104 :: 101 :: 114 :: 53 :: []), [1], []) := by kernel_rfl

theorem compiledArcLiterals :
    observeArcStr EmittedArcCodegenMod.«literals()» [] 24
      = some (some (108 :: 105 :: 116 :: 101 :: 114 :: 97 :: 108 :: 115 :: 32 :: 110 :: 111 :: 110 :: 101 :: 33 :: 32 :: 104 :: 97 :: 115 :: 32 :: 109 :: 97 :: 100 :: 101 :: 49 :: 32 :: 120 :: 50 :: 33 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcFindZero :
    observeArcDrained EmittedArcCodegenMod.«find(i64)» [.int 0] 10 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcDivideZero :
    observeArcDrained EmittedArcCodegenMod.«divide(i64,i64)» [.int 6, .int 0] 10 = some [] := by kernel_rfl

theorem compiledArcErrors :
    observeArcStr EmittedArcCodegenMod.«errors()» [] 60
      = some (some (101 :: 114 :: 114 :: 111 :: 114 :: 115 :: 32 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: 44 :: 32 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 52 :: 44 :: 32 :: 98 :: 97 :: 100 :: 44 :: 32 :: 111 :: 107 :: 32 :: 55 :: []), [1], []) := by kernel_rfl

theorem compiledArcBorrows :
    observeArcStr EmittedArcCodegenMod.«borrows()» [] 32
      = some (some (98 :: 111 :: 114 :: 114 :: 111 :: 119 :: 115 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 47 :: 114 :: 105 :: 103 :: 104 :: 116 :: 50 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: 32 :: 51 :: 32 :: 108 :: 101 :: 102 :: 116 :: 49 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcFoe :
    observeArcDrained EmittedArcCodegenMod.«foe(i64)» [.int 3] 10 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcFoeBox :
    observeArcDrained EmittedArcCodegenMod.«foeBox(i64)» [.int 3] 10 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcVerdictZero :
    observeArcDrained EmittedArcCodegenMod.«verdict(i64)» [.int 0] 10 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcToldZero :
    observeArcStr EmittedArcCodegenMod.«told(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcDetailedZero :
    observeArcStr EmittedArcCodegenMod.«detailed(i64)» [.int 0] 12
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Every whole `partsOfWholes` makes is freed exactly once, whether the function
    that keeps a part of it frees the rest or this one does. -/
theorem compiledArcPartsOfWholes :
    observeArcStr EmittedArcCodegenMod.«partsOfWholes(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- The same when the part leaves on one path only. -/
theorem compiledArcPartsOnOnePath :
    observeArcStr EmittedArcCodegenMod.«partsOnOnePath(i64)» [.int 3] 28
      = some (some (102 :: 111 :: 101 :: 51 :: 32 :: 110 :: 111 :: 98 :: 111 :: 100 :: 121 :: 32 :: 115 :: 109 :: 97 :: 108 :: 108 :: 52 :: 32 :: 98 :: 111 :: 120 :: 49 :: 50 :: 51 :: 52 :: 53 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcTakes :
    observeArcStr EmittedArcCodegenMod.«takes(i64)» [.int 3] 28
      = some (some (116 :: 97 :: 107 :: 101 :: 115 :: 32 :: 102 :: 111 :: 101 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 32 :: 98 :: 111 :: 120 :: 51 :: 98 :: 111 :: 120 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 47 :: 48 :: 32 :: 112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: 32 :: 102 :: 111 :: 101 :: 51 :: 98 :: 111 :: 120 :: 51 :: 102 :: 111 :: 101 :: 51 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcWide :
    observeArcDrained EmittedArcCodegenMod.«wide(i64)» [.int 5] 16 = some [] := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcUpdates :
    observeArcStr EmittedArcCodegenMod.«updates(i64)» [.int 5] 32
      = some (some (117 :: 112 :: 100 :: 97 :: 116 :: 101 :: 115 :: 32 :: 120 :: 53 :: 110 :: 101 :: 119 :: 53 :: 54 :: 49 :: 32 :: 119 :: 48 :: 98 :: 53 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcStoresZero :
    observeArcStr EmittedArcCodegenMod.«stores(i64)» [.int 0] 40
      = some (some (115 :: 116 :: 111 :: 114 :: 101 :: 115 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: 97 :: 48 :: 45 :: 98 :: 48 :: 32 :: 98 :: 48 :: 32 :: 97 :: 48 :: 48 :: 32 :: 97 :: 48 :: 116 :: 48 :: 32 :: 97 :: 48 :: 52 :: 32 :: 97 :: 48 :: 97 :: 48 :: 32 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcLinkTextSolo :
    (let seed := (St.withRodata EmittedArcCodegenMod.rodata).allocated true 2 0 [] (.str [120])
     let box := seed.allocated true 16 257 [(0, .int 0), (8, .ptr 0 0)] .raw
     let solo := box.allocated true 16 257 [(0, .int 0), (8, .ptr 1 0)] .raw
     match runFn EmittedArcCodegenMod.module 10 EmittedArcCodegenMod.«linkText(ptr)» [.ptr 2 0] solo with
     | .ok (res, after) => some (strBytesOf after res, liveHeapRcs after)
     | .error _ => none)
    = some (some [120], [1, 1, 1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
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

-- WEAK: it only checks picked inputs.
theorem compiledArcMissingZero :
    observeArcStr EmittedArcCodegenMod.«missing(i64)» [.int 0] 12
      = some (some [110, 111, 32, 48], [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcMissingKeptZero :
    observeArcStr EmittedArcCodegenMod.«missingKept(i64)» [.int 0] 24
      = some (some (52 :: 47 :: 109 :: 105 :: 115 :: 115 :: 105 :: 110 :: 103 :: 58 :: 32 :: 110 :: 111 :: 32 :: 48 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcMissingKeptPos :
    observeArcStr EmittedArcCodegenMod.«missingKept(i64)» [.int 3] 24
      = some (some (51 :: 47 :: 102 :: 111 :: 117 :: 110 :: 100 :: 32 :: 51 :: []), [1], []) := by kernel_rfl

/-! ### Closures and folds that take ownership: moved captures, zero leaks after release -/

/-- Live heap blocks as `(size, string bytes)`, to name exactly what survives. -/
def liveShapes (s : St) : List (Nat × Option (List Nat)) :=
  (s.mem.filter fun b => b.heap && b.live).map fun b =>
    (b.size, match b.obj with | .str bs => some bs | _ => none)

/-- Run `fn`, then release its result: `(rcs at return, what survives release)`. -/
def observeArcRelease (fn : Nat) (args : List Val) (s0 : St) (fuel : Nat := 10) :
    Option (List Nat × List (Nat × Option (List Nat))) :=
  match runFn EmittedArcCodegenMod.module fuel fn args s0 with
  | .ok (result, after) =>
    match releaseVal 16 result after with
    | .ok (_, drained) => some (liveHeapRcs after, liveShapes drained)
    | .error _ => none
  | .error _ => none

/-- Two boxes, each owning a one-byte string in its pointer slot. -/
def twoBoxes : St :=
  let l := (St.withRodata EmittedArcCodegenMod.rodata).allocated true 2 0 [] (.str [108])
  let r := l.allocated true 2 0 [] (.str [114])
  let x := r.allocated true 16 513 [(0, .int 0), (8, .ptr 0 0)] .raw
  x.allocated true 16 513 [(0, .int 0), (8, .ptr 1 0)] .raw

-- WEAK: it only repeats the code.
theorem compiledArcJoinerMoves :
    observeArcRelease EmittedArcCodegenMod.«joiner(ptr,ptr)» [.ptr 2 0, .ptr 3 0] twoBoxes
      = some ([1, 1, 1, 1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tagger` moves its tag into the closure beside the `"l!"` mark it built:
    releasing the closure frees the closure, the tag and the mark. -/
theorem compiledArcTaggerMoves :
    observeArcRelease EmittedArcCodegenMod.«tagger(ptr)» [.ptr 0 0] twoBoxes
      = some ([1, 1, 1, 1, 1, 1], [(2, some [114]), (16, none), (16, none)]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `folded 0` returns the static empty list: nothing is allocated. -/
theorem compiledArcFoldedZero :
    observeArcRelease EmittedArcCodegenMod.«folded(i64)» [.int 0] (St.withRodata EmittedArcCodegenMod.rodata) 40
      = some ([], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `folded 3` appends three fresh strings to the accumulator it owns: each
    block has `rc = 1`, and releasing the list leaves no block alive. -/
theorem compiledArcFoldedThree :
    observeArcRelease EmittedArcCodegenMod.«folded(i64)» [.int 3] (St.withRodata EmittedArcCodegenMod.rodata) 40
      = some ([1, 1, 1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `pickOne true` moves `left` into its closure and releases `right`: every
    surviving block has `rc = 1`, and releasing the closure leaves zero leaks. -/
theorem compiledArcPickOneTrue :
    observeArcRelease EmittedArcCodegenMod.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 1] twoBoxes
      = some ([1, 1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `pickOne false` moves `right` into its closure and releases `left`: every
    surviving block has `rc = 1`, and releasing the closure leaves zero leaks. -/
theorem compiledArcPickOneFalse :
    observeArcRelease EmittedArcCodegenMod.«pickOne(ptr,ptr,i1)» [.ptr 2 0, .ptr 3 0, .int 0] twoBoxes
      = some ([1, 1, 1], []) := by kernel_rfl

/-- Start each run with one private empty list, then release the result.
    An integer loop leaves just the list live, a string append also holds
    the string, and neither leaks a block [BUILTIN-LIST-APPEND]. -/
def privateList : St :=
  (St.withRodata EmittedArcCodegenMod.rodata).allocated true 56 0 [(0, .int 0)] (.list [] false false)

-- WEAK: it only checks picked inputs.
theorem compiledArcGatherThree :
    observeArcRelease EmittedArcCodegenMod.«gather(i64,ptr)» [.int 3, .ptr 0 0] privateList 50
      = some ([1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcGrown :
    observeArcRelease EmittedArcCodegenMod.«grown(ptr,i64)» [.ptr 0 0, .int 3] privateList 50
      = some ([1, 1], []) := by kernel_rfl

/-! ### Calls through closures, and parts taken out of a value built first -/

-- WEAK: it only checks picked inputs.
/-- `closures(0)` ONLY, with exact bytes. At `n = 0` the fold runs zero times, so the closure
    built inside the fold's lambda is never built: that way of building a closure is not covered. -/
theorem compiledArcClosures :
    observeArcStr EmittedArcCodegenMod.«closures(i64)» [.int 0] 64
      = some (some (99 :: 108 :: 111 :: 115 :: 117 :: 114 :: 101 :: 115 :: 32 :: 99 :: 48 :: 49 :: 32 :: 99 :: 48 :: 50 :: 32 :: 99 :: 48 :: 51 :: 33 :: 32 :: 99 :: 48 :: 52 :: 33 :: 32 :: 99 :: 48 :: 47 :: 53 :: 32 :: 99 :: 48 :: 47 :: 54 :: 32 :: 99 :: 48 :: 110 :: 48 :: 32 :: 32 :: 99 :: 48 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Closures that leave their maker: called, and dropped uncalled. -/
theorem compiledArcReturned :
    observeArcStr EmittedArcCodegenMod.«returned(i64)» [.int 3] 64
      = some (some (114 :: 101 :: 116 :: 117 :: 114 :: 110 :: 101 :: 100 :: 32 :: 108 :: 51 :: 49 :: 114 :: 51 :: 108 :: 51 :: 50 :: 114 :: 51 :: 32 :: 111 :: 110 :: 101 :: 51 :: 51 :: 32 :: 116 :: 51 :: 116 :: 51 :: 33 :: 52 :: 32 :: 119 :: 51 :: 119 :: 51 :: 33 :: 53 :: []), [1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `runWith(tagger("l"), 5)` calls the closure it is handed. Block 4 is the
    context, whose first word says no error is pending. -/
theorem compiledArcRunWith :
    (do let start := twoBoxes.allocated false 56 0 [(0, .int 0)] .raw
        let (closure, made) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«tagger(ptr)» [.ptr 0 0] start).toOption
        let (text, after) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«runWith(ptr,ptr,i64)» [.ptr 4 0, closure, .int 5] made).toOption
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
    Option (Option (List Nat) × List Nat × List Nat) := do
  let start := St.withRodata EmittedArcCodegenMod.rodata
  let (made, built) ← (runFn EmittedArcCodegenMod.module 20 maker [.int n] start).toOption
  let (result, after) ← (runFn EmittedArcCodegenMod.module 20 fn (made :: rest) built).toOption
  let (_, drained) ← (releaseVal 16 result after).toOption
  return (textIn after 3 result, liveHeapRcs after, liveHeapRcs drained)

-- WEAK: it only checks picked inputs.
/-- `nameWhen` borrows the `Foe`: the name it returns has one count more until released. -/
theorem compiledArcNameWhenTaken :
    observeFrom EmittedArcCodegenMod.«foe(i64)» 3 EmittedArcCodegenMod.«nameWhen(ptr,i1)» [.int 1]
      = some (some (102 :: 111 :: 101 :: 51 :: []), [2, 1, 1, 1], [1, 1, 1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcNameWhenNot :
    observeFrom EmittedArcCodegenMod.«foe(i64)» 3 EmittedArcCodegenMod.«nameWhen(ptr,i1)» [.int 0]
      = some (some (110 :: 111 :: 98 :: 111 :: 100 :: 121 :: []), [1, 1, 1, 1], [1, 1, 1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `boxOf` builds a box for a short name and shares the box of a `Foe` with a long one. -/
theorem compiledArcBoxOfSmall :
    observeFrom EmittedArcCodegenMod.«foe(i64)» 3 EmittedArcCodegenMod.«boxOf(ptr)» []
      = some (some (115 :: 109 :: 97 :: 108 :: 108 :: 52 :: []), [1, 1, 1, 1, 1, 1], [1, 1, 1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcBoxOfShared :
    observeFrom EmittedArcCodegenMod.«foe(i64)» 12345 EmittedArcCodegenMod.«boxOf(ptr)» []
      = some (some (98 :: 111 :: 120 :: 49 :: 50 :: 51 :: 52 :: 53 :: []), [1, 1, 2, 1], [1, 1, 1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `choose` owns its parameter: it returns it, or frees it and builds another. -/
theorem compiledArcChooseGiven :
    observeFrom EmittedArcCodegenMod.«foeBox(i64)» 3 EmittedArcCodegenMod.«choose(ptr,i64)» [.int 0]
      = some (some (98 :: 111 :: 120 :: 51 :: []), [1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcChooseBuilt :
    observeFrom EmittedArcCodegenMod.«foeBox(i64)» 3 EmittedArcCodegenMod.«choose(ptr,i64)» [.int 1]
      = some (some (110 :: 111 :: 110 :: 101 :: 49 :: []), [1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `vetted` moves the box into a `Success`, or frees it and builds an `Error`. -/
theorem compiledArcVettedSuccess :
    observeFrom EmittedArcCodegenMod.«foeBox(i64)» 3 EmittedArcCodegenMod.«vetted(ptr,i1)» [.int 1]
      = some (some (98 :: 111 :: 120 :: 51 :: []), [1, 1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcVettedError :
    observeFrom EmittedArcCodegenMod.«foeBox(i64)» 3 EmittedArcCodegenMod.«vetted(ptr,i1)» [.int 0]
      = some (some (115 :: 104 :: 111 :: 114 :: 116 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), [1, 1], []) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Both arms of `reasonOf` share the string of the verdict they borrow. -/
theorem compiledArcReasonOfHalted :
    observeFrom EmittedArcCodegenMod.«verdict(i64)» 0 EmittedArcCodegenMod.«reasonOf(ptr)» []
      = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: []), [2, 1], [1, 1]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem compiledArcReasonOfPassed :
    observeFrom EmittedArcCodegenMod.«verdict(i64)» 3 EmittedArcCodegenMod.«reasonOf(ptr)» []
      = some (some (112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), [2, 1], [1, 1]) := by kernel_rfl

/-- `deepest` on `Core { verdict }`: a part two patterns down, or a string built
    from two parts. Only the borrowed `Core` survives the release. -/
def observeDeepest (n : Int) : Option (Option (List Nat) × List Nat) := do
  let start := St.withRodata EmittedArcCodegenMod.rodata
  let (made, built) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«verdict(i64)» [.int n] start).toOption
  let core := built.allocated true 16 513 [(0, .int 0), (8, made)] .raw
  let (result, after) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«deepest(ptr)» [.ptr built.mem.length 0] core).toOption
  let (_, drained) ← (releaseVal 16 result after).toOption
  return (strBytesOf after result, liveHeapRcs drained)

-- WEAK: it only checks picked inputs.
theorem compiledArcDeepest :
    observeDeepest 3 = some (some (112 :: 97 :: 115 :: 115 :: 101 :: 100 :: 51 :: []), [1, 1, 1]) ∧
    observeDeepest 0 = some (some (104 :: 97 :: 108 :: 116 :: 101 :: 100 :: 48 :: 48 :: []), [1, 1, 1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-- `verdictOf` reads a box or a message out of the `Result` it borrows. The
    `Result` lives on without the text, and releasing it leaves no block. -/
def observeVerdictOf (long : Int) : Option (Option (List Nat) × List Nat × List Nat) := do
  let start := St.withRodata EmittedArcCodegenMod.rodata
  let (box, made) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«foeBox(i64)» [.int 3] start).toOption
  let (outcome, built) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«vetted(ptr,i1)» [box, .int long] made).toOption
  let (text, after) ← (runFn EmittedArcCodegenMod.module 20 EmittedArcCodegenMod.«verdictOf(ptr)» [outcome] built).toOption
  let (_, kept) ← (releaseVal 16 text after).toOption
  let (_, drained) ← (releaseVal 16 outcome kept).toOption
  return (strBytesOf after text, liveHeapRcs kept, liveHeapRcs drained)

-- WEAK: it only checks picked inputs.
theorem compiledArcVerdictOf :
    observeVerdictOf 1 = some (some (111 :: 107 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), [1, 1, 1], []) ∧
    observeVerdictOf 0 = some (some (101 :: 114 :: 114 :: 32 :: 115 :: 104 :: 111 :: 114 :: 116 :: 32 :: 98 :: 111 :: 120 :: 51 :: []), [1, 1], []) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-- `captures` calls a closure held in a record and one passed straight to a
    function: exact bytes, and nothing they captured is left. -/
theorem compiledArcCaptures :
    observeArcStr EmittedArcCodegenMod.«captures()» [] 40
      = some (some (99 :: 97 :: 112 :: 116 :: 117 :: 114 :: 101 :: 115 :: 32 :: 97 :: 49 :: 51 :: 122 :: 50 :: 52 :: []), [1], []) := by kernel_rfl

end EmittedArcCodegenStrings
