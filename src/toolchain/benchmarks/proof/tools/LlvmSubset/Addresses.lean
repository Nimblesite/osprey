/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-GLOBALS] [IR-LEAN-PLACED] What the addresses that are numbers name: the globals of a module, and an
   allocation that a theorem puts at a number. -/
import LlvmSubset.Memory
import LlvmSubset.Arithmetic
import LlvmSubset.Force
namespace LlvmSubset

/-- [IR-LEAN-GLOBALS] The allocation behind the address of a module global, and the offset into it. `ir_lean`
    numbers the globals of a module from 1 and puts them 65536 bytes apart. A state that holds global `g` holds it
    as allocation `g - 1`, of the kind `Obj.global`, so two globals are never one allocation and nothing else
    answers to a number. A number that names no such allocation is no address. -/
def moduleGlobalAt (mem : Mem) : Int → Option (Nat × Nat)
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

/-- [IR-LEAN-PLACED] The first of `mem`, counted from `b`, that starts at a number and has the address `n`, which may
    be just past its end, and the offset into it. -/
def placedAt : Mem → Nat → Nat → Option (Nat × Nat)
  | [], _, _ => none
  | blk :: rest, b, n =>
    match blk.obj with
    | .placed base => if Nat.ble base n && Nat.ble n (base + blk.size) then some (b, n - base) else placedAt rest (b + 1) n
    | _ => placedAt rest (b + 1) n

/-- The allocation behind an address that is a number, and the offset into it. -/
def globalAt (mem : Mem) (address : Int) : Option (Nat × Nat) :=
  match moduleGlobalAt mem address with
  | some found => some found
  | none =>
    match address with
    | .ofNat n => placedAt mem 0 n
    | .negSucc _ => none

end LlvmSubset
