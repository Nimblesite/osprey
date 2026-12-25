/- [IR-LEAN-RUNTIME] Modeled Osprey C-runtime entry points (`osp_alloc`, ARC,
   persistent lists, builders, lent views, and ownership frames). Split out of
   `Exec.lean` so each module stays concise and focused. -/
import LlvmSubset.Arithmetic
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

theorem lookupReg_eq (id : Nat) (env : Env) : lookupReg id env = env.lookup id := by
  induction env with
  | nil => rfl
  | cons cell rest ih =>
    obtain ⟨key, v⟩ := cell
    have asked : Nat.beq id key = (id == key) := by
      cases answer : Nat.beq id key
      · exact (beq_false_of_ne (Nat.ne_of_beq_eq_false answer)).symm
      · exact (beq_iff_eq.mpr (Nat.eq_of_beq_eq_true answer)).symm
    simp only [lookupReg, List.lookup, asked, ih]
    cases id == key <;> rfl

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

theorem layoutMask_eq_div (layout : Nat) : layoutMask layout = layout / 256 := by
  unfold layoutMask
  split <;> exact quotientAt_eq_div _ _ _ (by decide)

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

/-- Read `count` consecutive 8-byte words starting at byte offset `off`. -/
def readPtrSlots (cells : List (Nat × Val)) (off : Nat) : Nat → List Val
  | 0 => []
  | n + 1 =>
    match lookupReg off cells with
    | some v => v :: readPtrSlots cells (off + 8) n
    | none => readPtrSlots cells (off + 8) n

/-- Children of `{ i64 len, ptr data }` list headers (`OSP_MEM_LIST_HDR_PTR` = 2,
    `OSP_MEM_LIST_HDR_SCALAR` = 3, `OSP_MEM_LIST_HDR_EXTERN` = 6; `memory_arc_drop.h:161`). -/
def listHdrChildren (mem : Mem) (blk : Blk) (dropElems : Bool) : Except Fault (List Val) :=
  if !(Nat.ble 16 blk.size) then .ok []
  else match lookupReg 8 blk.cells with
  | none | some (.int 0) => .ok []
  | some (data@(.ptr db 0)) =>
    if dropElems then
      match lookupReg 0 blk.cells with
      | some (.int len) =>
        if intLe len 0 then .ok [data]
        else match getBlk mem db with
        | some dblk => .ok (readPtrSlots dblk.cells 0 len.toNat ++ [data])
        | none => .error .badPointer
      | _ => .ok [data]
    else .ok [data]
  | some _ => .error .badPointer

/-- The values a dying allocation owns (`memory_arc_drop.h:194`): masked word
    offsets (`OSP_MEM_MASK`/`OSP_MEM_MASK_DIRECT`), list headers (`2`/`3`/`6`),
    pointer arrays (`4`), or a persistent list's managed elements. -/
def childrenOf (mem : Mem) (blk : Blk) : Except Fault (List Val) :=
  match blk.obj with
  | .list elems managed handedOver => .ok (if managed && !handedOver then elems else [])
  | .builder elems managed => .ok (if managed then elems else [])
  | .listView _ _ => .ok []
  | .str _ => .ok []
  | .raw =>
    if Nat.beq blk.layout 0 then .ok []
    else if Nat.beq blk.layout 2 then listHdrChildren mem blk true
    else if Nat.beq blk.layout 3 then listHdrChildren mem blk false
    else if Nat.beq blk.layout 4 then .ok (readPtrSlots blk.cells 0 (quotientAt 16 blk.size 8))
    else
      forceNat (layoutMask blk.layout) fun mask =>
        forceNat (mask * 256) fun base =>
          if Nat.beq blk.layout (base + 1) || Nat.beq blk.layout (base + 5) then
            lookupWords blk.cells (maskWords 56 mask 0)
          else .ok []

def freeEach (free : Val → M Unit) : List Val → M Unit
  | [] => pure ()
  | v :: rest => do
    settled (free v)
    freeEach free rest

/-- `osp_ownership_free`: drops one owner (`OSP_OWN_MOVING` 2 → 1, or `1` →
    free and recursively drop children, matching `memory_ownership.c:173`). -/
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
        else forceNat (blk.rc - 1) fun nextRc => setRc b nextRc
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

def allocated (size layout : Int) (cells : List (Nat × Val)) : M Val :=
  if intLt size 0 || intLt layout 0 then fault .badArguments else
    forceNat size.toNat fun sz =>
      forceNat layout.toNat fun ly =>
        forceCellSpine cells fun cells => do
          let b ← allocBlk true sz ly cells .raw
          pure (.ptr b 0)

/-- Read a list or a lent list view; reading a view after its backing source has
    been freed faults with `.useAfterFree` (matching `list_runtime.c:339`). -/
def resolveList (source : Nat) : M (Nat × List Val × Bool × Nat) := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems managed _ => do
    touch source blk.cells blk.obj
    pure (source, elems, managed, 0)
  | .listView backing skip => do
    let srcBlk ← liveBlk .useAfterFree backing
    match srcBlk.obj with
    | .list elems managed _ => do
      touch source blk.cells blk.obj
      touch backing srcBlk.cells srcBlk.obj
      pure (backing, elems.drop skip, managed, skip)
    | _ => fault .badPointer
  | _ => fault .badPointer

def appendTo (source : Nat) (v : Val) (managed : Bool) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ false => do
    if !blk.immortal then touch source blk.cells (.list elems managed true) else pure ()
    let b ← allocBlk true 0 0 [] (.list (elems ++ [v]) managed false)
    pure (.ptr b 0)
  | .list _ _ true => fault .movedFrom
  | .listView backing skip => do
    let srcBlk ← liveBlk .useAfterFree backing
    match srcBlk.obj with
    | .list elems _ _ => do
      touch source blk.cells blk.obj
      touch backing srcBlk.cells srcBlk.obj
      let b ← allocBlk true 0 0 [] (.list (elems.drop skip ++ [v]) managed false)
      pure (.ptr b 0)
    | _ => fault .badPointer
  | _ => fault .badPointer

def lengthOf (source : Nat) : M Val := do
  let (_, elems, _, _) ← resolveList source
  pure (.int elems.length)

def inBoundsOf (source : Nat) (idx : Int) : M Val := do
  let (_, elems, _, _) ← resolveList source
  pure (.int (if intLe 0 idx && intLt idx elems.length then 1 else 0))

def getAt (source : Nat) (idx : Int) : M Val := do
  let (_, elems, _, _) ← resolveList source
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

def storeAtList (b off sz : Nat) (v : Val) (blk : Blk) (elems : List Val) : M Unit :=
  if Nat.beq off 0 && Nat.beq sz 8 then
    match v with
    | .int n =>
      if intEq n (Int.ofNat elems.length) && Nat.ble blk.rc 1 then
        touch b blk.cells blk.obj
      else fault .outOfBounds
    | _ => fault .badArguments
  else if Nat.beq off (56 + 8 * elems.length) && Nat.beq sz 8 then
    if Nat.ble blk.rc 1 then
      forceVal v fun v => touch b blk.cells (.list (elems ++ [v]) false false)
    else fault .movedFrom
  else fault .outOfBounds

def storeAt (ty : Ty) (v : Val) : Val → M Unit
  | .int _ | .pair _ _ | .poison => fault .badPointer
  | .ptr b off => do
    let blk ← liveBlk .useAfterFree b
    match blk.obj with
    | .list elems false false => storeAtList b off ty.size v blk elems
    | _ => storeAtRaw b off ty.size v blk

/-- `osprey_list_try_get`: write the element at `idx` through `out` and answer
    `1`, or answer `0` for an out-of-range index without touching `out`. -/
def tryGetAt (source : Nat) (idx : Int) (out : Val) : M Val := do
  let (_, elems, _, _) ← resolveList source
  if intLe 0 idx && intLt idx elems.length then
    match elems[idx.toNat]? with
    | some v => do
      storeAt (.int 64) v out
      pure (.int 1)
    | none => pure (.int 0)
  else pure (.int 0)

def elemManagedOf (source : Nat) : M Val := do
  let (_, _, managed, _) ← resolveList source
  pure (.int (if managed then 1 else 0))

def retainEach : List Val → M Unit
  | [] => pure ()
  | v :: rest => do
    retainVal v
    retainEach rest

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
      let b ← allocBlk true 0 0 [] (.list elems managed false)
      pure (.ptr b 0)
  | _ => fault .badPointer

/-- `osprey_list_drop`: retains and returns `source` unchanged for `count <= 0`,
    returns the immortal empty singleton for `count >= len`, else allocates an
    owned slice retaining managed elements (matching `list_runtime.c:317`). -/
def dropList (source : Nat) (count : Int) : M Val := do
  let (_, elems, managed, _) ← resolveList source
  if intLe count 0 then do
    retainVal (.ptr source 0)
    pure (.ptr source 0)
  else if !(intLt count elems.length) then do
    let e ← emptyListSingleton
    pure (.ptr e 0)
  else do
    let rest := elems.drop count.toNat
    if managed then retainEach rest else pure ()
    let b ← allocBlk true 0 0 [] (.list rest managed false)
    pure (.ptr b 0)

/-- `osprey_list_view`: returns the immortal empty singleton for `skip >= len`,
    else a lent view header whose reads require the backing source to remain
    live (matching `list_runtime.c:339`). -/
def viewList (source : Nat) (count : Int) : M Val := do
  let (backing, elems, _, baseSkip) ← resolveList source
  let skip := if intLe count 0 then 0 else count.toNat
  if elems.length ≤ skip then do
    let e ← emptyListSingleton
    pure (.ptr e 0)
  else do
    let b ← allocBlk true 0 0 [] (.listView backing (baseSkip + skip))
    pure (.ptr b 0)

/-- `__osprey_owner_frame_push(frame, slots, count)`: verifies `frame` and any
    referenced `slots` array are live and pushes `frame` onto the LIFO stack. -/
def pushFrameCall (frame : Nat) (slots : Val) (count : Int) : M Val := do
  let _ ← liveBlk .useAfterFree frame
  if intLt count 0 then fault .badArguments
  else if intLt 0 count then
    match slots with
    | .ptr slotsBlk 0 => do
      let sb ← liveBlk .useAfterFree slotsBlk
      if Nat.ble (count.toNat * 8) sb.size then do
        pushOwnerFrame frame (some slotsBlk)
        pure (.int 0)
      else fault .outOfBounds
    | _ => fault .badPointer
  else do
    pushOwnerFrame frame none
    pure (.int 0)

def popFrameCall (frame : Nat) : M Val := do
  let _ ← liveBlk .useAfterFree frame
  let slotsOpt ← popOwnerFrame frame
  match slotsOpt with
  | some slotsBlk => do let _ ← liveBlk .useAfterFree slotsBlk; pure (.int 0)
  | none => pure (.int 0)

def extAlloc : List Val → M Val
  | [.int size] => allocated size 0 []
  | _ => fault .badArguments

def extAllocTagged : List Val → M Val
  | [.int size, .int layout] =>
    if intLt size 0 then fault .badArguments
    else forceNat size.toNat fun sz => allocated (.ofNat sz) layout (zeroed sz)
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

def extListAppendOf : List Val → M Val
  | [.int 0, v, .int managed] => do
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | [.ptr source 0, v, .int managed] => appendTo source v (managed != 0)
  | _ => fault .badArguments

def extListAppendTake (fuel : Nat) : List Val → M Val
  | [.int 0, v, .int managed] => do
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | [.ptr source 0, v, .int managed] => do
    let grown ← appendTo source v (managed != 0)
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

def extOwnerFramePush : List Val → M Val
  | [.ptr frame 0, slots, .int count] => pushFrameCall frame slots count
  | _ => fault .badArguments

def extOwnerFramePop : List Val → M Val
  | [.ptr frame 0] => popFrameCall frame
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

def extListDrop : List Val → M Val
  | [.ptr source 0, .int count] => dropList source count
  | _ => fault .badArguments

def extListView : List Val → M Val
  | [.ptr source 0, .int count] => viewList source count
  | _ => fault .badArguments

end LlvmSubset
