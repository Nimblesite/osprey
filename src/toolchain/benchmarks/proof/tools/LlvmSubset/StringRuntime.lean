/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-STRING-RUNTIME] The runtime's string operations, `sprintf` of a
   64-bit number (`"%lld"`), and the dispatch of every runtime call. -/
import LlvmSubset.OwnedInsert
import LlvmSubset.ListCursor
namespace LlvmSubset

/-- Look up a constant rodata string by its non-null module global address. -/
def lookupRodataBytes (addr : Int) : List (Int × List Nat) → Option (List Nat)
  | [] => none
  | (k, bs) :: rest => if intEq addr k then some bs else lookupRodataBytes addr rest

/-- What a C function reads of a text: the bytes before the first zero byte. -/
def untilZero : List Nat → List Nat
  | [] => []
  | b :: rest => if Nat.beq b 0 then [] else b :: untilZero rest

/-- Read a live string's byte contents from a heap `.str` block or rodata
    global address. Returns `none` for C `NULL` (`0`); faults on freed or
    non-string pointers. -/
def readStrBytes : Val → M (Option (List Nat))
  | .pair _ _ | .poison => fault .badPointer
  | .int addr =>
    if intEq addr 0 then pure none
    else do
      let ro ← currentRodata
      match lookupRodataBytes addr ro with
      | some bs => pure (some (untilZero bs))
      | none => fault .badPointer
  | .ptr b off =>
    if !(Nat.beq off 0) then fault .badPointer
    else do
      let blk ← liveBlk .useAfterFree b
      match blk.obj with
      | .str bs => do
        touch b blk.cells blk.obj
        pure (some bs)
      | _ => fault .badPointer

/-- `osp_string_compare` of two texts: the difference of the first bytes that
    differ, where a text that ends goes on with a zero byte. A text that ends
    where the other has a zero byte of its own comes first. -/
def cmpBytes : List Nat → List Nat → Int
  | [], [] => 0
  | [], b :: _ => if Nat.beq b 0 then -1 else -Int.ofNat b
  | a :: _, [] => if Nat.beq a 0 then 1 else Int.ofNat a
  | a :: as, b :: bs =>
    if Nat.beq a b then cmpBytes as bs
    else Int.ofNat a - Int.ofNat b

private def decDigit (n p : Nat) : Nat :=
  let d8 := if Nat.ble (p * 8) n then 8 else 0
  let n8 := if Nat.ble (p * 8) n then n - p * 8 else n
  let d4 := if Nat.ble (p * 4) n8 then 4 else 0
  let n4 := if Nat.ble (p * 4) n8 then n8 - p * 4 else n8
  let d2 := if Nat.ble (p * 2) n4 then 2 else 0
  let n2 := if Nat.ble (p * 2) n4 then n4 - p * 2 else n4
  let d1 := if Nat.ble p n2 then 1 else 0
  d8 + d4 + d2 + d1

private def decPowers : List Nat :=
  [ 1000000000000000000, 100000000000000000, 10000000000000000,
    1000000000000000, 100000000000000, 10000000000000,
    1000000000000, 100000000000, 10000000000,
    1000000000, 100000000, 10000000,
    1000000, 100000, 10000, 1000, 100, 10 ]

private def revAppend : List Nat → List Nat → List Nat
  | [], acc => acc
  | h :: t, acc => revAppend t (h :: acc)

private def natToDecLoop (started : Bool) (n : Nat) : List Nat → List Nat → List Nat
  | [], acc => revAppend ((48 + n) :: acc) []
  | p :: ps, acc =>
    if started || Nat.ble p n then
      forceNat (decDigit n p) fun d =>
        forceNat (n - d * p) fun rem =>
          forceNat (48 + d) fun ch => natToDecLoop true rem ps (ch :: acc)
    else
      natToDecLoop false n ps acc

/-- Format a 64-bit signed integer as ASCII decimal bytes (`sprintf("%lld", n)`). -/
def i64ToBytes (x : Int) : List Nat :=
  let a := if intLe (-9223372036854775808) x && intLe x 9223372036854775807 then x else fastBmod 64 x
  forceInt a fun a =>
    let digits (mag : Nat) : List Nat :=
      if Nat.ble mag 9 then [48 + mag]
      else if Nat.ble mag 99 then
        forceNat (decDigit mag 10) fun d =>
          forceNat (mag - d * 10) fun rem =>
            forceNat (48 + d) fun hi => forceNat (48 + rem) fun lo => [hi, lo]
      else natToDecLoop false mag decPowers []
    if intLt a 0 then
      forceNat (-a).toNat fun mag => 45 :: digits mag
    else
      forceNat a.toNat fun mag => digits mag

private def fmtLldBytes : List Nat := [37, 108, 108, 100]

private def bytesEq : List Nat → List Nat → Bool
  | [], [] => true
  | a :: as, b :: bs => if Nat.beq a b then bytesEq as bs else false
  | _, _ => false

/-- `osp_strlen`: `NULL` returns `0`; live string returns its byte length
    (`string_runtime.c:56`). -/
def strLenCall (v : Val) : M Val := do
  match ← readStrBytes v with
  | none => pure (.int 0)
  | some bs => pure (.int bs.length)

/-- `osp_string_compare`: byte-exact comparison (`string_runtime.c:63`). -/
def strCompareCall (left right : Val) : M Val := do
  match ← readStrBytes left, ← readStrBytes right with
  | none, none => pure (.int 0)
  | none, some _ => pure (.int (-1))
  | some _, none => pure (.int 1)
  | some a, some b => pure (.int (cmpBytes a b))

/-- A new heap string of `size` bytes holding `bytes`. Where the heap has no
    room the string runtime answers a null string (`osp_string_alloc_internal`,
    `string_runtime.c`); the run ends here with `.memoryNull`, because this
    description does not say what compiled code does with that NULL. -/
def heapStr (size : Nat) (bytes : List Nat) : M Val := do
  roomOrNull
  let blk ← allocBlk true size 0 [] (.str bytes)
  pure (.ptr blk 0)

/-- `osp_string_concat`: returns `NULL` if either input is `NULL`, else
    allocates a fresh heap `.str` holding `left ++ right` (`string_runtime.c:76`). -/
def strConcatCall (left right : Val) : M Val := do
  match ← readStrBytes left, ← readStrBytes right with
  | some a, some b =>
    let combined := a ++ b
    forceNat (combined.length + 1) fun sz => do
      heapStr sz combined
  | _, _ => pure (.int 0)

def collectStrParts (partsBlk : Nat) (off : Nat) : Nat → M (List Nat)
  | 0 => pure []
  | remaining + 1 => do
    let blk ← liveBlk .useAfterFree partsBlk
    match lookupReg off blk.cells with
    | none => fault .uninitialised
    | some elem => do
      let headOpt ← readStrBytes elem
      let tailBytes ← collectStrParts partsBlk (off + 8) remaining
      match headOpt with
      | none => pure tailBytes
      | some bs => pure (bs ++ tailBytes)

/-- `osp_string_concat_parts(count, parts)`: validates `parts` liveness, bounds
    and every non-null element, then allocates a fresh heap `.str`
    (`string_runtime.c:89`). -/
def strConcatPartsCall (count : Int) (parts : Val) : M Val :=
  if intLe count 0 then do
    heapStr 1 []
  else match parts with
  | .int 0 => do
    heapStr 1 []
  | .ptr partsBlk 0 => do
    let pb ← liveBlk .useAfterFree partsBlk
    forceNat count.toNat fun n =>
      if Nat.ble (n * 8) pb.size then do
        let combined ← collectStrParts partsBlk 0 n
        forceNat (combined.length + 1) fun sz => do
          heapStr sz combined
      else fault .outOfBounds
  | _ => fault .badPointer

/-- Validated `sprintf(buf, "%lld", i64)`: requires format `"%lld"`, live `buf`
    large enough for digits plus NUL terminator, stores `.str` bytes into `buf`,
    and returns the byte count written. -/
def sprintfI64Call (buf fmt : Val) (n : Int) : M Val := do
  match ← readStrBytes fmt with
  | some fmtBytes =>
    if bytesEq fmtBytes fmtLldBytes then
      match buf with
      | .ptr b 0 => do
        let blk ← liveBlk .useAfterFree b
        let bs := i64ToBytes n
        forceNat (bs.length + 1) fun need =>
          if Nat.ble need blk.size then do
            touch b [] (.str bs)
            pure (.int bs.length)
          else fault .outOfBounds
      | _ => fault .badPointer
    else fault .badArguments
  | none => fault .badArguments

def extStrlen : List Val → M Val
  | [v] => strLenCall v
  | _ => fault .badArguments

def extStrCompare : List Val → M Val
  | [a, b] => strCompareCall a b
  | _ => fault .badArguments

def extStrConcat : List Val → M Val
  | [a, b] => strConcatCall a b
  | _ => fault .badArguments

def extStrConcatParts : List Val → M Val
  | [.int count, parts] => strConcatPartsCall count parts
  | _ => fault .badArguments

def extSprintfI64 : List Val → M Val
  | [buf, fmt, .int n] => sprintfI64Call buf fmt n
  | _ => fault .badArguments

/-- The runtime entry points, dispatched through flat per-entry helpers so
    opening `callExt` never copies unrelated match arms ([IR-LEAN-FORCE]). -/
def callExt (fuel : Nat) (name : Ext) (args : List Val) : M Val :=
  match name with
  | .osp_alloc => extAlloc args
  | .osp_alloc_tagged => extAllocTagged args
  | .osp_alloc_tagged_noinit => extAllocTaggedNoinit args
  | .osp_ownership_free => extFree fuel args
  | .osp_retain => extRetain args
  | .osp_release => extRelease fuel args
  | .osp_release_unique => extRelease fuel args
  | .osp_reuse => extReuse fuel args
  | .osprey_list_append_of => extListAppendOf args
  | .osprey_list_append_take => extListAppendTake fuel args
  | .osprey_list_append_take_owned => extListAppendTakeOwned fuel args
  | .osprey_list_append_take_owned_cursor => extListAppendTakeOwnedCursor fuel args
  | .osprey_list_read_chunk => extListReadChunk args
  | .osprey_list_length => extListLength args
  | .osprey_list_in_bounds => extListInBounds args
  | .osprey_list_get => extListGet args
  | .osp_prof_boot => extNullaryOk args
  | .osp_mem_boot => extNullaryOk args
  | .osprey_list_empty => extListEmpty args
  | .osprey_list_elem_managed => extListElemManaged args
  | .osprey_list_builder_new_of => extBuilderNewOf args
  | .osprey_list_builder_push_borrowed => extBuilderPushBorrowed args
  | .osprey_list_builder_push_of => extBuilderPushOf args
  | .osprey_list_builder_seal => extBuilderSeal args
  | .osprey_list_try_get => extListTryGet args
  | .osp_strlen => extStrlen args
  | .osp_string_compare => extStrCompare args
  | .osp_string_concat => extStrConcat args
  | .osp_string_concat_parts => extStrConcatParts args
  | .sprintf_i64 => extSprintfI64 args

theorem readStrBytes_preserves (v : Val) : Preserves (readStrBytes v) := by
  cases v with
  | pair _ _ | poison => exact Preserves.fault _
  | int addr =>
    dsimp only [readStrBytes]; split
    · exact Preserves.pure _
    · apply Preserves.bind currentRodata_preserves; intro ro
      cases lookupRodataBytes addr ro
      · exact Preserves.fault _
      · exact Preserves.pure _
  | ptr b off =>
    dsimp only [readStrBytes]; split
    · exact Preserves.fault _
    · apply Preserves.bind (liveBlk_preserves _ _); intro blk
      cases blk.obj with
      | str bs => apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
      | _ => exact Preserves.fault _

theorem strLenCall_preserves (v : Val) : Preserves (strLenCall v) := by
  unfold strLenCall
  apply Preserves.bind (readStrBytes_preserves _); intro r
  cases r <;> exact Preserves.pure _

theorem strCompareCall_preserves (left right : Val) : Preserves (strCompareCall left right) := by
  unfold strCompareCall
  apply Preserves.bind (readStrBytes_preserves _); intro a
  apply Preserves.bind (readStrBytes_preserves _); intro b
  cases a <;> cases b <;> exact Preserves.pure _

theorem heapStr_preserves (size : Nat) (bytes : List Nat) : Preserves (heapStr size bytes) := by
  unfold heapStr
  apply Preserves.bind roomOrNull_preserves; intro _
  apply Preserves.bind (allocBlk_preserves _ _ _ _ _); intro _; exact Preserves.pure _

theorem strConcatCall_preserves (left right : Val) : Preserves (strConcatCall left right) := by
  unfold strConcatCall
  apply Preserves.bind (readStrBytes_preserves _); intro a
  apply Preserves.bind (readStrBytes_preserves _); intro b
  cases a <;> cases b <;> try exact Preserves.pure _
  dsimp only; rw [forceNat_eq]
  exact heapStr_preserves _ _

theorem collectStrParts_preserves (partsBlk : Nat) :
    ∀ off remaining, Preserves (collectStrParts partsBlk off remaining) := by
  intro off remaining
  induction remaining generalizing off with
  | zero => exact Preserves.pure _
  | succ n ih =>
    unfold collectStrParts
    apply Preserves.bind (liveBlk_preserves _ _); intro blk
    cases lookupReg off blk.cells with
    | none => exact Preserves.fault _
    | some elem =>
      apply Preserves.bind (readStrBytes_preserves _); intro headOpt
      apply Preserves.bind (ih _); intro _
      cases headOpt <;> exact Preserves.pure _

theorem strConcatPartsCall_preserves (count : Int) (parts : Val) :
    Preserves (strConcatPartsCall count parts) := by
  unfold strConcatPartsCall; split
  · exact heapStr_preserves _ _
  · cases parts with
    | int v =>
      cases v with
      | ofNat n => cases n with
        | zero => exact heapStr_preserves _ _
        | succ _ => exact Preserves.fault _
      | negSucc _ => exact Preserves.fault _
    | ptr pb off =>
      cases off with
      | zero =>
        apply Preserves.bind (liveBlk_preserves _ _); intro blk
        dsimp only; rw [forceNat_eq]; split
        · apply Preserves.bind (collectStrParts_preserves _ _ _); intro _
          dsimp only; rw [forceNat_eq]
          exact heapStr_preserves _ _
        · exact Preserves.fault _
      | succ _ => exact Preserves.fault _
    | pair _ _ | poison => exact Preserves.fault _

theorem sprintfI64Call_preserves (buf fmt : Val) (n : Int) :
    Preserves (sprintfI64Call buf fmt n) := by
  unfold sprintfI64Call
  apply Preserves.bind (readStrBytes_preserves _); intro f
  cases f with
  | none => exact Preserves.fault _
  | some fmtBytes =>
    dsimp only; split
    · cases buf with
      | ptr b off =>
        cases off with
        | zero =>
          dsimp only
          apply Preserves.bind (liveBlk_preserves _ _); intro blk
          dsimp only; rw [forceNat_eq]; split
          · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
          · exact Preserves.fault _
        | succ _ => exact Preserves.fault _
      | _ => exact Preserves.fault _
    · exact Preserves.fault _

end LlvmSubset
