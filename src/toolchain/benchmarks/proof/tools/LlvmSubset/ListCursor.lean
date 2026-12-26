/- [BUILTIN-LIST-GET] The cursor a loop keeps on the list it reads. The runtime
   points it at the slots around the requested index, and the emitted code then
   loads directly from there until the index leaves them (#617).

   An element is addressed inside its list's own block, past the header, so a
   cursor used after the list is freed faults like any other stale pointer. -/
import LlvmSubset.Runtime
namespace LlvmSubset

/-- Where a list block's elements start: `sizeof(OspreyList)`. -/
def elemsBase : Nat := 56

/-- The trie's chunk width: `OSPREY_LIST_BRANCH` (32 slots). -/
def chunkBranch : Nat := 32

/-- The element at byte `at'` of a run whose first element lies at `base`. -/
def slotAt (at' : Nat) : List Val → Nat → Option Val
  | [], _ => none
  | v :: rest, base => if Nat.beq at' base then some v else slotAt at' rest (base + 8)

/-- Load the element at byte `off` of the list block `b`. -/
def loadSlot (b off : Nat) (blk : Blk) (elems : List Val) : M Val :=
  match slotAt off elems elemsBase with
  | some v => do
    touch b blk.cells blk.obj
    pure v
  | none => fault .outOfBounds

/-- The first element the cursor reaches, and how many follow it with that one:
    all of a list kept in one run of slots, else the trie chunk around `idx`. -/
def cursorWindow (stored len idx : Nat) : Nat × Nat :=
  if Nat.beq stored 0 then
    let first := idx / chunkBranch * chunkBranch
    (first, min chunkBranch (len - first))
  else (0, len)

/-- Point the cursor at byte `off` of `c` to the elements around index `idx` ([BUILTIN-LIST-GET], #617).
    No list of the model is a packed byte list, so its last field says "words". -/
def fillCursor (source c off idx : Nat) : M Unit := do
  let (elems, _) ← resolveList source
  let blk ← liveBlk .useAfterFree source
  let (first, count) := cursorWindow blk.layout elems.length idx
  forceNat (off + 8) fun countOff =>
    forceNat (off + 16) fun slotsOff =>
      forceNat (off + 24) fun packedOff =>
      forceNat (elemsBase + 8 * first) fun start => do
        storeAt (.int 64) (.int (Int.ofNat first)) (.ptr c off)
        storeAt (.int 64) (.int (Int.ofNat count)) (.ptr c countOff)
        storeAt .ptr (.ptr source start) (.ptr c slotsOff)
        storeAt (.int 64) (.int 0) (.ptr c packedOff)

/-- `osprey_list_read_chunk`: `osprey_list_try_get` that also fills the cursor.
    An index out of range leaves the cursor as it was. -/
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
