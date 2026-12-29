/- [IR-LEAN-PROOF] [BUILTIN-LIST-APPEND] When the C runtime appends to a list where it is, in the Lean model of the runtime that
   `LlvmSubset/Runtime.lean` holds. -/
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

/-- The cell of a list block that counts how often its elements may have moved. -/
def movesKey : Nat := 8

/-- How often the runtime has filled the trie list `blk` in place. -/
def movesOf (blk : Blk) : Nat :=
  match lookupReg movesKey blk.cells with
  | some (.int (.ofNat moves)) => moves
  | _ => 0

/-- The bytes between the windows two fills in place hand out: more than any list is long. -/
def elemsWindow : Nat := 1099511627776

/-- Where a list block's elements start: `sizeof(OspreyList)` past its address, in the window of its last move.
    The moves are worked out first: a kernel multiplies by the window in one step only when no variable is left
    in the other number, and counts the window down one by one when one is ([IR-LEAN-FORCE]). -/
def elemsStart (blk : Blk) : Nat := forceNat (movesOf blk) fun moves => 56 + moves * elemsWindow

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

end LlvmSubset
