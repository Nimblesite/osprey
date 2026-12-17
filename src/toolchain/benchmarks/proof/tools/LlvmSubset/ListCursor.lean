/- [BUILTIN-LIST-GET] The cursor a loop keeps on the list it reads. The runtime
   points it at a run of the list's elements, and the emitted code then loads
   from that run itself.

   An element is addressed inside its list's own block, past the header, so a
   cursor used after the list is freed faults like any other stale pointer. One
   run covers the whole list here. The C runtime's runs are its 32-slot chunks:
   an index outside one refills the cursor and reads the same element. -/
import LlvmSubset.Runtime
namespace LlvmSubset

/-- Where a list block's elements start: `sizeof(OspreyList)`. -/
def elemsBase : Nat := 56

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

/-- Load the element at byte `off` of the list block `b`. -/
def loadSlot (b off : Nat) (blk : Blk) (elems : List Val) : M Val :=
  match slotAt off elems elemsBase with
  | some v => do
    touch b blk.cells blk.obj
    pure v
  | none => fault .outOfBounds

/-- Point the cursor at byte `off` of `c` to every element `source` has: the
    first index, how many there are, and their address. -/
def fillCursor (source c off : Nat) : M Unit := do
  let (backing, elems, _, skip) ← resolveList source
  forceNat (off + 8) fun count =>
    forceNat (off + 16) fun slots =>
      forceNat (elemsBase + 8 * skip) fun start => do
        storeAt (.int 64) (.int 0) (.ptr c off)
        storeAt (.int 64) (.int elems.length) (.ptr c count)
        storeAt .ptr (.ptr backing start) (.ptr c slots)

/-- `osprey_list_read_chunk`: `osprey_list_try_get` that also fills the cursor.
    An index out of range leaves the cursor as it was. -/
def extListReadChunk : List Val → M Val
  | [.ptr source 0, .int idx, out, .ptr c off] => do
    let found ← tryGetAt source idx out
    match found with
    | .int 1 => do
      fillCursor source c off
      pure found
    | _ => pure found
  | _ => fault .badArguments

end LlvmSubset
