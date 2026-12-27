import sorted_map
import decimal

/-! [MATH-CODE-TREE-AGREES] `Int64`: copied like a `UInt32`, below zero too, and its text has a `-` only there. -/
namespace lean.SignedNumbers

inductive Cell where
  | held (value : Int64) (name : String)
  | bare (value : Int64)
  | blank

def shown (cell : Cell) : String :=
  match cell with
  | .held value name => name ++ "=" ++ decimal value
  | .bare value => decimal value
  | .blank => "-"

def between (a b : Int64) (mark : String) : String := decimal a ++ mark ++ decimal b ++ decimal (if a == b then a else b)

def small (n : Int64) : String :=
  match n with
  | 0 => "none"
  | 7 => "seven"
  | _ => decimal n

def big (n : Int64) (m : Int64) : Bool := n == 4294967295 || n != 3 && n == m || m == 2147483648

def among (all : List Int64) (n : Int64) : Bool := all.contains n || all == [n, 9] || all == []

def texts (all : List Int64) : List String :=
  match all with
  | [] => []
  | n :: rest => decimal n :: texts rest

def raised (n up : Int64) : Cell := if up == n then .bare n else .held up (decimal n)

def first (all : List Int64) : Option Int64 :=
  match all with
  | [] => none
  | n :: _ => some n

def under (all : Map Int64 none) (name : String) (other : Int64) : Int64 :=
  match all.lookup name with
  | none => other
  | some n => n

end lean.SignedNumbers
