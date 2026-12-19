/- [BUILTIN-LIST-GET] The cursor a loop keeps on the list it reads. The runtime
   points it at the 32-slot chunk covering the requested index (clamped to the
   list's `[offset, offset + length)` window for views), and the emitted code
   then loads directly from that run until the index leaves the chunk (#617).

   An element is addressed inside its list's own block, past the header, so a
   cursor used after the list is freed faults like any other stale pointer. -/
import LlvmSubset.Runtime
namespace LlvmSubset

/-- Where a list block's elements start: `sizeof(OspreyList)`. -/
def elemsBase : Nat := 56

/-- The trie's chunk width: `OSPREY_LIST_BRANCH` (32 slots). -/
def chunkBranch : Nat := 32

/-- Physical start of the 32-slot chunk containing `skip + idx`, clamped to
    the view's own start `skip` so dropped prefix slots are never exposed. -/
def chunkFromPhys (skip idx : Nat) : Nat :=
  max (((skip + idx) / chunkBranch) * chunkBranch) skip

/-- Logical start index (`at->from`) of the 32-slot cursor window. -/
def chunkFrom (skip idx : Nat) : Nat :=
  chunkFromPhys skip idx - skip

/-- Number of valid slots (`at->count`) in the 32-slot cursor window, clamped
    to both the chunk boundary and the end of the list. -/
def chunkCount (skip len idx : Nat) : Nat :=
  min (skip + len) ((((skip + idx) / chunkBranch) * chunkBranch) + chunkBranch) -
    chunkFromPhys skip idx

/-- Every in-bounds index lies inside its own cursor window. -/
theorem chunkWindow_contains (skip len idx : Nat) (h : idx < len) :
    chunkFrom skip idx ≤ idx ∧ idx < chunkFrom skip idx + chunkCount skip len idx := by
  simp only [chunkFrom, chunkCount, chunkFromPhys, chunkBranch]
  omega

/-- The cursor window never extends past the list's length. -/
theorem chunkWindow_in_bounds (skip len idx : Nat) (h : idx < len) :
    chunkFrom skip idx + chunkCount skip len idx ≤ len := by
  simp only [chunkFrom, chunkCount, chunkFromPhys, chunkBranch]
  omega

/-- A cursor window never exceeds one 32-slot trie chunk. -/
theorem chunkWindow_le_branch (skip len idx : Nat) :
    chunkCount skip len idx ≤ chunkBranch := by
  simp only [chunkCount, chunkFromPhys, chunkBranch]
  omega

/-- An in-bounds refill always yields at least one readable slot. -/
theorem chunkWindow_pos (skip len idx : Nat) (h : idx < len) :
    0 < chunkCount skip len idx := by
  simp only [chunkCount, chunkFromPhys, chunkBranch]
  omega

/-- A drop view's first chunk starts at logical index 0 and never reads before
    `skip`, so at most `32 - (skip % 32)` slots are exposed in chunk 0. -/
theorem chunkWindow_drop_clamped (skip len : Nat) :
    chunkFrom skip 0 = 0 ∧ chunkCount skip len 0 ≤ chunkBranch - skip % chunkBranch := by
  simp only [chunkFrom, chunkCount, chunkFromPhys, chunkBranch]
  omega

/-- The element at byte `at'` of a run whose first element lies at `base`. -/
def slotAt (at' : Nat) : List Val → Nat → Option Val
  | [], _ => none
  | v :: rest, base => if Nat.beq at' base then some v else slotAt at' rest (base + 8)

/-- Element `i` is the one `i` words past the first, for every list and index. -/
theorem slotAt_elem (elems : List Val) (i base : Nat) :
    slotAt (base + 8 * i) elems base = elems[i]? := by
  induction elems generalizing i base with
  | nil => rfl
  | cons v rest ih =>
    cases i with
    | zero => simp [slotAt]
    | succ i =>
      have far : Nat.beq (base + 8 * (i + 1)) base = false := by
        rw [← Bool.not_eq_true, Nat.beq_eq]; omega
      have step : base + 8 * (i + 1) = (base + 8) + 8 * i := by omega
      simp only [slotAt, far, Bool.false_eq_true, if_false, List.getElem?_cons_succ]
      rw [step, ih]

/-- Loading slot `k` from the cursor's `slots` pointer returns the exact
    backing element at `skip + chunkFrom skip idx + k`, matching `listGet`. -/
theorem chunkWindow_slot_eq (backingElems : List Val) (skip idx k : Nat) :
    slotAt (elemsBase + 8 * chunkFromPhys skip idx + 8 * k) backingElems elemsBase =
      backingElems[skip + chunkFrom skip idx + k]? := by
  have haddr : elemsBase + 8 * chunkFromPhys skip idx + 8 * k =
      elemsBase + 8 * (skip + chunkFrom skip idx + k) := by
    simp only [chunkFrom, chunkFromPhys, chunkBranch]
    omega
  rw [haddr]
  exact slotAt_elem backingElems (skip + chunkFrom skip idx + k) elemsBase

/-- Load the element at byte `off` of the list block `b`. -/
def loadSlot (b off : Nat) (blk : Blk) (elems : List Val) : M Val :=
  match slotAt off elems elemsBase with
  | some v => do
    touch b blk.cells blk.obj
    pure v
  | none => fault .outOfBounds

/-- Point the cursor at byte `off` of `c` to the 32-slot chunk covering logical
    index `idx`, clamped to `[0, elems.length)` ([BUILTIN-LIST-GET], #617). -/
def fillCursor (source c off idx : Nat) : M Unit := do
  let (backing, elems, _, skip) ← resolveList source
  let fromLog := chunkFrom skip idx
  let cnt := chunkCount skip elems.length idx
  let fromPhys := chunkFromPhys skip idx
  forceNat (off + 8) fun count =>
    forceNat (off + 16) fun slots =>
      forceNat (elemsBase + 8 * fromPhys) fun start => do
        storeAt (.int 64) (.int (Int.ofNat fromLog)) (.ptr c off)
        storeAt (.int 64) (.int (Int.ofNat cnt)) (.ptr c count)
        storeAt .ptr (.ptr backing start) (.ptr c slots)

/-- `osprey_list_read_chunk`: `osprey_list_try_get` that also fills the cursor
    with the 32-slot chunk covering `idx`. An index out of range leaves the
    cursor as it was. -/
def extListReadChunk : List Val → M Val
  | [.ptr source 0, .int idx, out, .ptr c off] => do
    let found ← tryGetAt source idx out
    match found with
    | .int 1 => do
      fillCursor source c off idx.toNat
      pure found
    | _ => pure found
  | _ => fault .badArguments

end LlvmSubset
