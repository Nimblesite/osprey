-- Used by own-check.test.sh, to test the tool. It proves nothing about Osprey.
inductive LlvmSubset.Val | int (v : Int) | ptr (block off : Nat) | pair (value : Int) (flags : List Bool) | poison
deriving DecidableEq
namespace demo.Answers
open LlvmSubset
def bound (i size : Int) : Except String Val := if size < 0 then .error "size" else .ok (.int (max 0 (min i size)))
def last (count : Int) : Except String (Bool × Int) := .ok (count == 1, count - 1)
end demo.Answers
