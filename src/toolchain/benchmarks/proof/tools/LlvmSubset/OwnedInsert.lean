/- [BUILTIN-LIST-APPEND] The append a loop uses on its own list accumulator, in
   place when its slot `made` names that list, and its inline flat write cursor (#619). -/
import LlvmSubset.Runtime
namespace LlvmSubset

/-- What `osprey_list_append_take_owned` relies on: when `source` is the list the
    loop's slot `made` names, the insert writes it in place, so a second owner
    would see the write. That is a fault here ([BUILTIN-LIST-APPEND]). -/
def soleWhenMade (source : Val) : Val → M Unit
  | .ptr slot off => do
    let held ← liveBlk .useAfterFree slot
    match lookupReg off held.cells, source with
    | none, _ => fault .uninitialised
    | some (.ptr last 0), .ptr list 0 =>
      if Nat.beq last list then do
        let blk ← liveBlk .useAfterFree list
        if Nat.ble blk.rc 1 then pure () else fault .movedFrom
      else pure ()
    | _, _ => pure ()
  | _ => fault .badPointer

/-- `osprey_list_append_take_owned`: the consuming append, whose result the
    loop's slot `made` then names. -/
def extListAppendTakeOwned (fuel : Nat) : List Val → M Val
  | [source, v, managed, made] => do
    soleWhenMade source made
    let grown ← extListAppendTake fuel [source, v, managed]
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

/-- Populate an `OspreyListAppendCursor` for a unique flat scalar list (#619). -/
def fillWriteCursor (grown : Val) : Val → M Unit
  | .ptr c off => do
    match grown with
    | .ptr b 0 => do
      let blk ← liveBlk .useAfterFree b
      match blk.obj with
      | .list elems false false =>
        if Nat.ble blk.rc 1 then
          forceNat (off + 8) fun sOff =>
            forceNat (off + 16) fun lOff =>
              forceNat (off + 24) fun cOff => do
                storeAt .ptr (.ptr b 0) (.ptr c off)
                storeAt .ptr (.ptr b 56) (.ptr c sOff)
                storeAt (.int 64) (.int (Int.ofNat elems.length)) (.ptr c lOff)
                storeAt (.int 64) (.int 64) (.ptr c cOff)
        else zeroWriteCursor c off
      | _ => zeroWriteCursor c off
    | _ => zeroWriteCursor c off
  | _ => fault .badPointer

/-- `osprey_list_append_take_owned_cursor`: consuming scalar append that also
    populates the loop's `OspreyListAppendCursor` for inline flat writes (#619). -/
def extListAppendTakeOwnedCursor (fuel : Nat) : List Val → M Val
  | [source, v, made, cursor] => do
    soleWhenMade source made
    let grown ← extListAppendTake fuel [source, v, .int 0]
    storeAt .ptr grown made
    fillWriteCursor grown cursor
    pure grown
  | _ => fault .badArguments

end LlvmSubset
