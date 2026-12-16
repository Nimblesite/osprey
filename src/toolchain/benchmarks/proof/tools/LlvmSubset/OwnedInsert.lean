/- [BUILTIN-LIST-APPEND] The append a loop uses on its own list accumulator, in
   place when its slot `made` names that list. -/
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

end LlvmSubset
