import sorted_map

namespace holes.ConsOntoIf

/-- The walk goes on inside the `if` behind the `::`, and once pushed to a list that was never declared. -/
def bug (flag : Bool) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => x :: (if flag then bug false rest else bug true rest)

/-- The same on a list of pairs, which keeps its order and a name that is there twice. -/
def bugRows (flag : Bool) (rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => []
  | row :: rest => row :: (if flag then bugRows false rest else bugRows true rest)

/-- And on a map. -/
def bugMap (flag : Bool) {before : Option String} (rows : Map UInt32 before) : Map UInt32 before :=
  match rows with
  | .empty => .empty
  | .entry name x behind rest => .entry name x behind (if flag then bugMap false rest else bugMap true rest)

def onMatch (flag : Bool) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => [9]
  | x :: rest => [x, x] ++ (match x with
    | 0 => onMatch false rest
    | 1 => []
    | _ => if flag then x :: onMatch flag rest else onMatch true rest)

def onLet (stop : UInt32) (xs : List UInt32) : String :=
  match xs with
  | [] => "end"
  | x :: rest => toString x ++ (let last := x == stop; if last then onLet x rest else "," ++ onLet stop rest)

/-- Here nothing is put in a list: each way through answers or goes on. -/
def onOr (flag : Bool) (xs : List UInt32) : Bool :=
  match xs with
  | [] => flag
  | x :: rest => x == 3 || (if flag then x == 2 && onOr false rest else onOr true rest)

end holes.ConsOntoIf
