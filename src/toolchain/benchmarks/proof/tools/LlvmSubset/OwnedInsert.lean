/- [BUILTIN-LIST-APPEND] The append a loop uses on its own list accumulator, in
   place when its slot `made` names that list, and its inline flat write cursor (#619). -/
import LlvmSubset.Runtime
namespace LlvmSubset

/-- Whether the address of `last` may be the address of `list`: it is that list, or
    one that is gone, whose address the runtime may have given to `list`. -/
def mayName (last list : Nat) : M Bool :=
  if Nat.beq last list then pure true else do
    let mem ← currentMem
    match getBlk mem last with
    | some blk => pure (!blk.live)
    | none => fault .badPointer

/-- What `osprey_list_append_take_owned` relies on: when the address of `source` is
    the one in the loop's slot `made`, the insert writes it in place, so a second
    owner would see the write. That is a fault here ([BUILTIN-LIST-APPEND]). -/
def soleWhenMade (source : Val) : Val → M Unit
  | .ptr slot off => do
    let held ← liveBlk .useAfterFree slot
    match lookupReg off held.cells, source with
    | none, _ => fault .uninitialised
    | some (.ptr last 0), .ptr list 0 => do
      let named ← mayName last list
      if named then do
        let blk ← liveBlk .useAfterFree list
        if Nat.ble blk.rc 1 then pure () else fault .movedFrom
      else pure ()
    | _, _ => pure ()
  | _ => fault .badPointer

/-- The slots a loop's own list of numbers starts with: `OSP_LIST_FLAT_INIT_CAP`. -/
def firstRun : Nat := 64

/-- Whether `source` is no list at all, or one without elements. -/
def noElements : Val → M Bool
  | .int 0 => pure true
  | .ptr list 0 => do
    let (elems, _) ← resolveList list
    pure elems.isEmpty
  | _ => fault .badArguments

/-- Whether the append starts a run of slots: numbers, and none there yet. -/
def startsRun (source : Val) (managed : Int) : M Bool :=
  if intEq managed 0 then noElements source else pure false

/-- The list a loop's append hands back. A list of numbers without elements
    starts a run of slots; any other grows as `osprey_list_append_take` grows it. -/
def ownedAppend (fuel : Nat) (source v : Val) (managed : Int) : M Val := do
  let starts ← startsRun source managed
  if starts then do
    roomOrStop
    let b ← allocBlk true 0 firstRun [] (.list [v] false false)
    releaseVal fuel source
    pure (.ptr b 0)
  else extListAppendTake fuel [source, v, .int managed]

/-- `osprey_list_append_take_owned`: the consuming append, whose result the
    loop's slot `made` then names. -/
def extListAppendTakeOwned (fuel : Nat) : List Val → M Val
  | [source, v, .int managed, made] => do
    soleWhenMade source made
    let grown ← ownedAppend fuel source v managed
    storeAt .ptr grown made
    pure grown
  | _ => fault .badArguments

/-- Clear an `OspreyListAppendCursor` (`{ owner, slots, len, cap }`) to zero. -/
def zeroWriteCursor (c off : Nat) : M Unit :=
  forceNat (off + 8) fun sOff =>
    forceNat (off + 16) fun lOff =>
      forceNat (off + 24) fun cOff => do
        storeAt .ptr (.int 0) (.ptr c off)
        storeAt .ptr (.int 0) (.ptr c sOff)
        storeAt (.int 64) (.int 0) (.ptr c lOff)
        storeAt (.int 64) (.int 0) (.ptr c cOff)

/-- Point an `OspreyListAppendCursor` at the run of slots of `grown`, or at
    nothing when the runtime keeps that list in its trie (#619). -/
def fillWriteCursor (grown : Val) : Val → M Unit
  | .ptr c off => do
    match grown with
    | .ptr b 0 => do
      let blk ← liveBlk .useAfterFree b
      match blk.obj with
      | .list elems false false =>
        if Nat.ble blk.rc 1 && !(Nat.beq blk.layout 0) then
          forceNat (off + 8) fun sOff =>
            forceNat (off + 16) fun lOff =>
              forceNat (off + 24) fun cOff => do
                storeAt .ptr (.ptr b 0) (.ptr c off)
                storeAt .ptr (.ptr b 56) (.ptr c sOff)
                storeAt (.int 64) (.int (Int.ofNat elems.length)) (.ptr c lOff)
                storeAt (.int 64) (.int (Int.ofNat blk.layout)) (.ptr c cOff)
        else zeroWriteCursor c off
      | _ => zeroWriteCursor c off
    | _ => zeroWriteCursor c off
  | _ => fault .badPointer

/-- `osprey_list_append_take_owned_cursor`: consuming scalar append that also
    populates the loop's `OspreyListAppendCursor` for inline flat writes (#619). -/
def extListAppendTakeOwnedCursor (fuel : Nat) : List Val → M Val
  | [source, v, made, cursor] => do
    soleWhenMade source made
    let grown ← ownedAppend fuel source v 0
    storeAt .ptr grown made
    fillWriteCursor grown cursor
    pure grown
  | _ => fault .badArguments

end LlvmSubset
