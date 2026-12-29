/- [IR-LEAN-RUNTIME] The Osprey C runtime as the proofs see it: allocation,
   reference counts, persistent lists and builders. RuntimeTable.lean holds every
   entry point here to the runtime that ships ([IR-LEAN-DIFFERENTIAL]). -/
import LlvmSubset.Arithmetic
import LlvmSubset.Reuse
namespace LlvmSubset

abbrev Env := List (Nat × Val)

/-- `env.lookup id`, asking `Nat.beq` directly. The kernel answers that on
    two numerals in one step; `==` reaches it through `Nat.decEq`, a proof
    carried per comparison ([IR-LEAN-FORCE]). -/
def lookupReg (id : Nat) : Env → Option Val
  | [] => none
  | cell :: rest => match Nat.beq id cell.1 with
    | true => some cell.2
    | false => lookupReg id rest

/-- Structural `n / 2` for small masks (`n ≤ 64`), avoiding `Nat.div`/`Acc.rec`
    in Osprey's proof kernel ([IR-LEAN-FORCE]). -/
def halfNatSmall : Nat → Nat
  | 0 => 0
  | 1 => 0
  | n + 2 => halfNatSmall n + 1

/-- Collect set bit positions of `mask` starting at `word`, stopping as soon as `mask = 0`.
    Uses `halfNatSmall`/`quotientAt` and `Nat.beq` so bit decoding stays on Osprey's kernel
    fast-paths rather than unary `Nat.div`/`Nat.mod` ([IR-LEAN-FORCE]). -/
def maskWords (fuel : Nat) (mask word : Nat) : List Nat :=
  match fuel, mask with
  | 0, _ => []
  | _, 0 => []
  | fuel + 1, m =>
    forceNat (if Nat.ble m 64 then halfNatSmall m else quotientAt 56 m 2) fun half =>
      let rest := maskWords fuel half (word + 1)
      if Nat.beq m (half * 2 + 1) then word :: rest else rest

/-- High-byte layout mask `layout / 256` computed via `quotientAt` so tagged
    allocations (`KIND_MASK = 1`, `KIND_MASK_DIRECT = 5`) reduce quickly in
    Osprey's proof kernel ([IR-LEAN-FORCE]). -/
def layoutMask (layout : Nat) : Nat :=
  if Nat.ble layout 65535 then quotientAt 8 layout 256
  else quotientAt 56 layout 256

/-- Structural lookup of each marked word offset in `cells`, avoiding `List.mapM`/`List.reverse`
    in Osprey's proof kernel ([IR-LEAN-FORCE]). -/
def lookupWords (cells : List (Nat × Val)) : List Nat → Except Fault (List Val)
  | [] => .ok []
  | word :: rest =>
    match lookupReg (8 * word) cells with
    | some v =>
      match lookupWords cells rest with
      | .ok vs => .ok (v :: vs)
      | .error e => .error e
    | none => .error .uninitialised

/-- The `count` words from byte `off` on. A drop reads every one of them, so
    each has to be stored: a word nobody wrote holds whatever was there before. -/
def readWords (cells : List (Nat × Val)) (off : Nat) : Nat → Except Fault (List Val)
  | 0 => .ok []
  | n + 1 =>
    match lookupReg off cells with
    | some v =>
      match readWords cells (off + 8) n with
      | .ok vs => .ok (v :: vs)
      | .error e => .error e
    | none => .error .uninitialised

/-- Children of a `{ i64 len, ptr data }` list header (`OSP_MEM_LIST_HDR_PTR` = 2,
    `OSP_MEM_LIST_HDR_SCALAR` = 3; `memory_arc_drop.h`, `arc_drop_list_hdr`). -/
def listHdrChildren (mem : Mem) (blk : Blk) (dropElems : Bool) : Except Fault (List Val) :=
  if !(Nat.ble 16 blk.size) then .ok []
  else match lookupReg 8 blk.cells with
  | some (.int 0) => .ok []
  | some (data@(.ptr db 0)) =>
    if dropElems then
      match lookupReg 0 blk.cells with
      | some (.int len) =>
        if intLe len 0 then .ok [data]
        else match getBlk mem db with
        | some dblk =>
          match readWords dblk.cells 0 len.toNat with
          | .ok elems => .ok (elems ++ [data])
          | .error e => .error e
        | none => .error .badPointer
      | _ => .error .uninitialised
    else .ok [data]
  | none => .error .uninitialised
  | some _ => .error .badPointer

/-- The address of a constant block: 16 bytes into a module global, behind the
    header the compiler gives it, whose count says that it never dies. ir_lean
    puts the globals 65536 bytes apart. The header itself is not modelled. -/
def constantBlock : Int → Bool
  | .ofNat n => forceNat (quotientAt 56 n 65536) fun global =>
    !(Nat.beq global 0) && Nat.beq n (global * 65536 + 16)
  | .negSucc _ => false

/-- What has a header in front of it, or is null. -/
def hasHeader : Val → Bool
  | .ptr _ _ => true
  | .int n => intEq n 0 || constantBlock n
  | .pair _ _ | .poison => false

/-- The children `OSP_MEM_MASK_DIRECT` names. The runtime reads the header of
    each without asking whether it has one. -/
def directChildren : List Val → Except Fault (List Val)
  | [] => .ok []
  | v :: rest =>
    if hasHeader v then
      match directChildren rest with
      | .ok vs => .ok (v :: vs)
      | .error e => .error e
    else .error .badPointer

/-- The values a dying allocation owns (`memory_arc_drop.h`, `arc_drop_body`):
    the words of a mask (`OSP_MEM_MASK`, `OSP_MEM_MASK_DIRECT`), a list header
    (2, 3), an array of pointers (4), or a persistent list's managed elements.
    An external header (6) runs a finalizer of its own, which has no model. -/
def childrenOf (mem : Mem) (blk : Blk) : Except Fault (List Val) :=
  match blk.obj with
  | .list elems managed handedOver => .ok (if managed && !handedOver then elems else [])
  | .builder elems managed => .ok (if managed then elems else [])
  | .str _ => .ok []
  | .global => .ok []
  | .raw =>
    if Nat.beq blk.layout 0 then .ok []
    else if Nat.beq blk.layout 2 then listHdrChildren mem blk true
    else if Nat.beq blk.layout 3 then listHdrChildren mem blk false
    else if Nat.beq blk.layout 4 then readWords blk.cells 0 (quotientAt 16 blk.size 8)
    else
      forceNat (layoutMask blk.layout) fun mask =>
        forceNat (mask * 256) fun base =>
          if Nat.beq blk.layout (base + 1) then lookupWords blk.cells (maskWords 56 mask 0)
          else if Nat.beq blk.layout (base + 5) then
            match lookupWords blk.cells (maskWords 56 mask 0) with
            | .ok found => directChildren found
            | .error e => .error e
          else if Nat.beq blk.layout (base + 6) then .error .unsupported
          else .ok []

def freeEach (free : Val → M Unit) : List Val → M Unit
  | [] => pure ()
  | v :: rest => do
    settled (free v)
    freeEach free rest

/-- `osp_ownership_free`: drops one owner (`OSP_OWN_MOVING` 2 → 1, or 1 → free
    and drop the children). A block taken twice before its handover
    (`OSP_OWN_SHARED`) is never freed, so freeing one is a fault. -/
def freeVal : Nat → Val → M Unit
  | 0, _ => fault .fuel
  | _ + 1, .int _ => pure ()
  | _ + 1, .pair _ _ | _ + 1, .poison => fault .badPointer
  | fuel + 1, .ptr b off =>
    if !(Nat.beq off 0) then fault .freeInside else do
      let blk ← liveBlk .doubleFree b
      if blk.immortal then pure ()
      else if blk.heap then
        if Nat.ble blk.rc 1 then do
          let mem ← currentMem
          let owned ← liftM (childrenOf mem blk)
          killBlk b
          freeEach (freeVal fuel) owned
        else if Nat.beq blk.rc 2 then setRc b 1
        else fault .movedFrom
      else fault .freeOfStack

/-- `osp_retain`: increment the reference count of a live heap allocation.
    Null, foreign, or immortal singleton values are safe no-ops. -/
def retainVal : Val → M Unit
  | .int _ => pure ()
  | .pair _ _ | .poison => fault .badPointer
  | .ptr b off =>
    if !(Nat.beq off 0) then fault .freeInside else do
      let blk ← liveBlk .useAfterFree b
      if blk.immortal then pure ()
      else if blk.heap then forceNat (blk.rc + 1) fun nextRc => setRc b nextRc else fault .freeOfStack

/-- `osp_release` / `osp_release_unique`: decrement the reference count of a live
    heap allocation; when the last owner drops (`rc ≤ 1`), kill the block and
    recursively release its managed children. Immortal singletons are no-ops. -/
def releaseVal : Nat → Val → M Unit
  | 0, _ => fault .fuel
  | _ + 1, .int _ => pure ()
  | _ + 1, .pair _ _ | _ + 1, .poison => fault .badPointer
  | fuel + 1, .ptr b off =>
    if !(Nat.beq off 0) then fault .freeInside else do
      let blk ← liveBlk .doubleFree b
      if blk.immortal then pure ()
      else if blk.heap then
        if Nat.ble blk.rc 1 then do
          let mem ← currentMem
          let owned ← liftM (childrenOf mem blk)
          killBlk b
          freeEach (releaseVal fuel) owned
        else forceNat (blk.rc - 1) fun nextRc => setRc b nextRc
      else fault .freeOfStack

/-- Structural zeroed 8-byte words up to `size` bytes (avoids `Nat.div`/`List.range`/`List.map`
    in Osprey's proof kernel, [IR-LEAN-FORCE]). -/
def zeroedWords : Nat → Nat → List (Nat × Val)
  | off, n + 8 => (off, .int 0) :: zeroedWords (off + 8) n
  | _, _ => []

def zeroed (size : Nat) : List (Nat × Val) :=
  zeroedWords 0 size

/-- The largest body the real allocators hand out (`OSP_ARC_MAX_BODY`). -/
def largestBody : Int := 4294967295

/-- The layout kind of a string block (`OSP_MEM_STRING`): the low byte of the layout. -/
def stringKind : Nat := 7

/-- Whether the real allocators refuse the request before they ask for memory:
    a body over `largestBody`, or a string block of no bytes (`arc_request`,
    `arc_alloc_string_tagged` in `memory_tracked_heap.h`). -/
def refusedRequest (size : Int) (layout : Nat) : Bool :=
  intLt largestBody size || (Nat.beq (layout - layoutMask layout * 256) stringKind && intLt size 1)

/-- What the allocators compiled code calls do with a request (`osp_alloc`,
    `osp_alloc_tagged`, `osp_alloc_tagged_noinit`). A refused request and a
    heap with no room left end the run before anything is written: compiled
    code has no branch for a refusal, and the runtime never hands it NULL
    ([MEM-REFUSED-STOP], `osp_alloc_for_compiled` in `memory_refused.h`).
    Nothing here assumes that an allocation succeeds. -/
def allocated (size layout : Int) (cells : List (Nat × Val)) : M Val :=
  if intLt size 0 || intLt layout 0 then fault .badArguments else
    forceNat size.toNat fun sz =>
      forceNat layout.toNat fun ly =>
        if refusedRequest size ly then fault .memoryStop else
        forceCellSpine cells fun cells => do
          roomOrStop
          let b ← allocBlk true sz ly cells .raw
          pure (.ptr b 0)

/-- The elements of the live list `source`, and whether they are managed. -/
def resolveList (source : Nat) : M (List Val × Bool) := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems managed _ => do
    touch source blk.cells blk.obj
    pure (elems, managed)
  | _ => fault .badPointer

/-- A new version of `source` with `v` at its end, stored as `stored` says. The
    elements pass to it, so `source` cannot give them away again. A list of one
    kind of element takes no other. -/
def appendTo (source : Nat) (v : Val) (managed : Bool) (stored : Nat) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems kind false =>
    if kind == managed || elems.isEmpty then do
      if !blk.immortal then touch source blk.cells (.list elems managed true) else pure ()
      roomOrStop
      let b ← allocBlk true 0 stored [] (.list (elems ++ [v]) managed false)
      pure (.ptr b 0)
    else fault .badArguments
  | .list _ _ true => fault .movedFrom
  | _ => fault .badPointer

def lengthOf (source : Nat) : M Val := do
  let (elems, _) ← resolveList source
  pure (.int elems.length)

def inBoundsOf (source : Nat) (idx : Int) : M Val := do
  let (elems, _) ← resolveList source
  pure (.int (if intLe 0 idx && intLt idx elems.length then 1 else 0))

def getAt (source : Nat) (idx : Int) : M Val := do
  let (elems, _) ← resolveList source
  if intLe 0 idx && intLt idx elems.length then
    match elems[idx.toNat]? with
    | some v => pure v
    | none => pure (.int 0)
  else pure (.int 0)

/-- Whether byte ranges `[a, a + sa)` and `[b, b + sb)` intersect (uses `Nat.ble` directly). -/
def rangesOverlap (a sa b sb : Nat) : Bool :=
  !(Nat.ble (b + sb) a || Nat.ble (a + sa) b)

/-- Drop every existing `(cell, width)` overlapping `[off, off + sz)` in one
    linear CPS pass — zero `Prod` projections, zero `List.filter`, zero
    call-by-name duplication ([IR-LEAN-FORCE]). -/
def pruneOverlapK {β : Sort u} (off sz : Nat) :
    List (Nat × Val) → List (Nat × Nat) →
    (List (Nat × Val) → List (Nat × Nat) → β) → β
  | [], _, k => k [] []
  | (c, val) :: cs, (cwOff, cw) :: ws, k =>
    let w := if Nat.beq c cwOff then cw else 8
    if rangesOverlap off sz c w then pruneOverlapK off sz cs ws k
    else pruneOverlapK off sz cs ws fun rc rw => k ((c, val) :: rc) ((c, w) :: rw)
  | (c, val) :: cs, [], k =>
    if rangesOverlap off sz c 8 then pruneOverlapK off sz cs [] k
    else pruneOverlapK off sz cs [] fun rc rw => k ((c, val) :: rc) ((c, 8) :: rw)

def storeAtRaw (b off sz : Nat) (v : Val) (blk : Blk) : M Unit :=
  if Nat.ble (off + sz) blk.size then
    pruneOverlapK off sz blk.cells blk.widths fun kc kw =>
      forceVal v fun v =>
        forceCellSpine kc fun kc =>
          forceWidths kw fun kw =>
            touchWithWidths b ((off, v) :: kc) ((off, sz) :: kw) blk.obj
  else fault .outOfBounds

/-- What a loop writes into its own list of numbers without a call: the next slot
    of the run, as long as the run has one, then the length the list has now. -/
def storeAtList (b off sz : Nat) (v : Val) (blk : Blk) (elems : List Val) : M Unit :=
  if Nat.beq off 0 && Nat.beq sz 8 then
    match v with
    | .int n =>
      if intEq n (Int.ofNat elems.length) && Nat.ble blk.rc 1 then
        touch b blk.cells blk.obj
      else fault .outOfBounds
    | _ => fault .badArguments
  else if Nat.beq off (56 + 8 * elems.length) && Nat.beq sz 8 then
    if Nat.ble blk.rc 1 && Nat.blt elems.length blk.layout then
      forceVal v fun v => touch b blk.cells (.list (elems ++ [v]) false false)
    else fault .movedFrom
  else fault .outOfBounds

/-- [IR-LEAN-GLOBALS] The allocation behind the address of a module global, and the offset into it. `ir_lean`
    numbers the globals of a module from 1 and puts them 65536 bytes apart. A state that holds global `g` holds it
    as allocation `g - 1`, of the kind `Obj.global`, so two globals are never one allocation and nothing else
    answers to a number. A number that names no such allocation is no address. -/
def globalAt (mem : Mem) : Int → Option (Nat × Nat)
  | .ofNat n => forceNat (quotientAt 56 n 65536) fun g =>
    match g with
    | 0 => none
    | b + 1 =>
      match getBlk mem b with
      | some blk =>
        match blk.obj with
        | .global => some (b, n - (b + 1) * 65536)
        | _ => none
      | none => none
  | .negSucc _ => none

def storeInto (ty : Ty) (v : Val) (b off : Nat) : M Unit := do
  let blk ← liveBlk .useAfterFree b
  match blk.obj with
  | .list elems false false => storeAtList b off ty.size v blk elems
  | .raw | .global => storeAtRaw b off ty.size v blk
  | _ => fault .badPointer

def storeAt (ty : Ty) (v : Val) : Val → M Unit
  | .pair _ _ | .poison => fault .badPointer
  | .int address => do
    match globalAt (← currentMem) address with
    | some (b, off) => storeInto ty v b off
    | none => fault .badPointer
  | .ptr b off => storeInto ty v b off

/-- `osprey_list_try_get`: write the element at `idx` through `out` and answer
    `1`, or answer `0` for an out-of-range index without touching `out`. -/
def tryGetAt (source : Nat) (idx : Int) (out : Val) : M Val := do
  let (elems, _) ← resolveList source
  if intLe 0 idx && intLt idx elems.length then
    match elems[idx.toNat]? with
    | some v => do
      storeAt (.int 64) v out
      pure (.int 1)
    | none => pure (.int 0)
  else pure (.int 0)

def elemManagedOf (source : Nat) : M Val := do
  let (_, managed) ← resolveList source
  pure (.int (if managed then 1 else 0))

/-- `osprey_list_builder_push_borrowed` (`retainElem = true`, `latch = none`) or
    `osprey_list_builder_push_of` (`retainElem = false`, `latch = some em`,
    matching `list_rebuild.c:100`). Fails if the builder was already sealed. -/
def builderPush (builder : Nat) (v : Val) (retainElem : Bool) (latch : Option Bool) : M Val := do
  let blk ← liveBlk .useAfterFree builder
  match blk.obj with
  | .builder elems managed => do
    let nextManaged := latch.getD managed
    if !elems.isEmpty && nextManaged != managed then fault .badArguments
    else do
      if retainElem && nextManaged then retainVal v else pure ()
      touch builder blk.cells (.builder (elems ++ [v]) nextManaged)
      pure (.int 0)
  | _ => fault .badPointer

/-- `osprey_list_builder_seal`: consumes and frees the builder (so reusing it
    faults with `.useAfterFree`), returning the immortal empty singleton when
    empty or a fresh list block otherwise (matching `list_rebuild.c:121`). -/
def builderSeal (builder : Nat) : M Val := do
  let blk ← liveBlk .useAfterFree builder
  match blk.obj with
  | .builder elems managed => do
    killBlk builder
    if elems.isEmpty then do
      let e ← emptyListSingleton
      pure (.ptr e 0)
    else do
      roomOrStop
      let b ← allocBlk true 0 0 [] (.list elems managed false)
      pure (.ptr b 0)
  | _ => fault .badPointer

def extAlloc : List Val → M Val
  | [.int size] => allocated size 0 []
  | _ => fault .badArguments

/-- `osp_alloc_tagged`: words nobody wrote are zero, except in a block without
    children (`OSP_MEM_RAW`), which keeps what was there before. -/
def extAllocTagged : List Val → M Val
  | [.int size, .int layout] =>
    if intLt size 0 || intLt layout 0 then fault .badArguments
    else forceNat size.toNat fun sz =>
      forceNat layout.toNat fun ly =>
        allocated (.ofNat sz) (.ofNat ly) (if Nat.beq (layoutMask ly * 256) ly then [] else zeroed sz)
  | _ => fault .badArguments

def extAllocTaggedNoinit : List Val → M Val
  | [.int size, .int layout] => allocated size layout []
  | _ => fault .badArguments

def extFree (fuel : Nat) : List Val → M Val
  | [v] => do freeVal fuel v; pure (.int 0)
  | _ => fault .badArguments

def extRetain : List Val → M Val
  | [v] => do retainVal v; pure (.int 0)
  | _ => fault .badArguments

def extRelease (fuel : Nat) : List Val → M Val
  | [v] => do releaseVal fuel v; pure (.int 0)
  | _ => fault .badArguments

/-- What a copy made by `osp_reuse` holds: the children its layout names, for a
    block of plain words or of masked pointers (`arc_hold_children`). A list
    header and an array of pointers are never copied this way: no model. -/
def copyHolds (mem : Mem) (blk : Blk) (ly : Nat) : Except Fault (List Val) :=
  match blk.obj with
  | .raw =>
    if Nat.beq ly 2 || Nat.beq ly 3 || Nat.beq ly 4 then .error .unsupported
    else childrenOf mem { blk with layout := ly }
  | _ => .error .unsupported

/-- `osp_reuse` [MEM-REUSE-RULE] (`memory_arc_reuse.h`): the block itself when
    `reusesBlock` says so: the caller is its one owner and it already has the
    wanted layout. `ArcCountProofs.model_reuses_as_the_rule` ties that to
    `reusable` of `arc_count.lean`, which the C is generated from. Any
    other block is copied: the copy holds each of its children once more, and
    the caller's reference to the old block is dropped. A size that is not the
    block's own has no model. -/
def reuseVal (fuel : Nat) (b sz ly : Nat) : M Val := do
  let blk ← liveBlk .useAfterFree b
  if !(Nat.beq blk.size sz) then fault .badArguments
  else if blk.heap && !blk.immortal && reusesBlock blk.rc blk.layout blk.size ly sz then pure (.ptr b 0)
  else do
    let made ← allocated (.ofNat sz) (.ofNat ly) blk.cells
    match made with
    | .ptr copy _ => do
      touchWithWidths copy blk.cells blk.widths .raw
      let mem ← currentMem
      let held ← liftM (copyHolds mem blk ly)
      freeEach retainVal held
      releaseVal fuel (.ptr b 0)
      pure made
    | _ => fault .badPointer

def extReuse (fuel : Nat) : List Val → M Val
  | [.ptr b off, .int size, .int layout] =>
    if !(Nat.beq off 0) || intLt size 0 || intLt layout 0 then fault .badArguments
    else forceNat size.toNat fun sz => forceNat layout.toNat fun ly => reuseVal fuel b sz ly
  | _ => fault .badArguments

def extListAppendOf : List Val → M Val
  | [.int 0, v, .int managed] => do
    roomOrStop
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | [.ptr source 0, v, .int managed] => appendTo source v (managed != 0) 0
  | _ => fault .badArguments

/-- `osp_list_flat_next_cap`: the capacity after `cap` slots are full. -/
def nextRun (cap : Nat) : Nat := if Nat.blt cap 4096 then cap * 4 else cap * 2

/-- How the runtime stores a list it grows by one: in its run of slots, moved to
    a longer one when full, as long as the list has one owner; else in the trie. -/
def grownRun (source : Nat) : M Nat := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ _ =>
    pure (if Nat.beq blk.layout 0 then 0
      else if !(Nat.ble blk.rc 1) then 0
      else if Nat.blt elems.length blk.layout then blk.layout else nextRun blk.layout)
  | _ => pure 0

/-- The cell of a list block that counts how often its elements may have moved. -/
def movesKey : Nat := 8

/-- How often the runtime has filled the trie list `blk` in place. -/
def movesOf (blk : Blk) : Nat :=
  match lookupReg movesKey blk.cells with
  | some (.int (.ofNat moves)) => moves
  | _ => 0

/-- The bytes between the windows two fills in place hand out: more than any list is long. -/
def elemsWindow : Nat := 1099511627776

/-- Where a list block's elements start: `sizeof(OspreyList)` past its address, in the window of its last move. -/
def elemsStart (blk : Blk) : Nat := 56 + movesOf blk * elemsWindow

/-- Whether `n` is 32, or 32 times such a number: the elements a trie holds when every chunk at its height
    is full. -/
def fullTrie : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, n =>
    if Nat.beq n 32 then true
    else if Nat.blt n 32 then false
    else Nat.beq (n % 32) 0 && fullTrie fuel (n / 32)

/-- Whether a trie list of `len` elements, at least one, has room for one more where it is: in its last chunk
    of 32, or else for that chunk in the trie below it. A list of 32 has no trie yet, and a full trie has to
    grow a level: both are copied into a new list (`append_chunk` in list_runtime.c). -/
def trieHasRoom (len : Nat) : Bool :=
  !(Nat.beq (len % 32) 0) || !(Nat.beq len 32 || fullTrie 13 (len - 32))

/-- [BUILTIN-LIST-APPEND] Whether the runtime writes one more element into `source` itself: the caller is its
    one owner, it is no constant, and the element fits where the list keeps its elements. That is a free slot
    of its run of slots, or its trie, which holds elements of this kind already and has room. -/
def fillsInPlace (source : Nat) (managed : Bool) : M Bool := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems kind false =>
    pure (blk.heap && !blk.immortal && Nat.ble blk.rc 1 &&
      (if Nat.beq blk.layout 0 then !elems.isEmpty && kind == managed && trieHasRoom elems.length
       else !managed && !kind && Nat.blt elems.length blk.layout))
  | _ => pure false

/-- The cells of a list filled in place. A trie may move its last chunk to make room, so every address among
    its elements that was handed out before is void: its elements start one window further on (`elemsStart`).
    A run of slots with room stays where it is. -/
def filledCells (blk : Blk) : List (Nat × Val) :=
  if Nat.beq blk.layout 0 then [(movesKey, .int (Int.ofNat (movesOf blk + 1)))] else blk.cells

/-- `source` with `v` after its last element: the same list, at the same address. -/
def fillInPlace (source : Nat) (v : Val) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems kind false => do
    touch source (filledCells blk) (.list (elems ++ [v]) kind false)
    pure (.ptr source 0)
  | _ => fault .badPointer

/-- `osprey_list_append_take`: `osprey_list_append_of`, consuming its source. A list with one owner is filled
    in place and handed back; any other is copied into a new list, and the caller's reference released. -/
def extListAppendTake (fuel : Nat) : List Val → M Val
  | [.int 0, v, .int managed] => do
    roomOrStop
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | [.ptr source 0, v, .int managed] => do
    let fills ← fillsInPlace source (managed != 0)
    match fills with
    | true => fillInPlace source v
    | false => do
      let stored ← grownRun source
      let grown ← appendTo source v (managed != 0) stored
      releaseVal fuel (.ptr source 0)
      pure grown
  | _ => fault .badArguments

def extListLength : List Val → M Val
  | [.ptr source 0] => lengthOf source
  | _ => fault .badArguments

def extListInBounds : List Val → M Val
  | [.ptr source 0, .int idx] => inBoundsOf source idx
  | _ => fault .badArguments

def extListGet : List Val → M Val
  | [.ptr source 0, .int idx] => getAt source idx
  | _ => fault .badArguments

def extListTryGet : List Val → M Val
  | [.ptr source 0, .int idx, out] => tryGetAt source idx out
  | [.int 0, _, _] => pure (.int 0)
  | _ => fault .badArguments

def extNullaryOk : List Val → M Val
  | [] => pure (.int 0)
  | _ => fault .badArguments

def extListEmpty : List Val → M Val
  | [] => do let e ← emptyListSingleton; pure (.ptr e 0)
  | _ => fault .badArguments

def extListElemManaged : List Val → M Val
  | [.ptr source 0] => elemManagedOf source
  | _ => fault .badArguments

def extBuilderNewOf : List Val → M Val
  | [.int managed] => do
    roomOrStop
    let b ← allocBlk true 0 0 [] (.builder [] (managed != 0))
    pure (.ptr b 0)
  | _ => fault .badArguments

def extBuilderPushBorrowed : List Val → M Val
  | [.ptr builder 0, v] => builderPush builder v true none
  | _ => fault .badArguments

def extBuilderPushOf : List Val → M Val
  | [.ptr builder 0, v, .int em] => builderPush builder v false (some (em != 0))
  | _ => fault .badArguments

def extBuilderSeal : List Val → M Val
  | [.ptr builder 0] => builderSeal builder
  | _ => fault .badArguments

end LlvmSubset
