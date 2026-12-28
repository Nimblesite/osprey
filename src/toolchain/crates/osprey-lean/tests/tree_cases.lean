/- [MATH-CODE-TREE-AGREES] Definitions that prove nothing and ship nowhere: each is a shape of Lean the tree target has
   to spell without changing its meaning, or a place where its reader could group or lay out a term differently from
   Lean. `trees-agree-with-lean.sh` runs them in Lean and in the generated Rust and compares every answer. -/
import sorted_map

namespace lean.TreeCases

inductive Tree where
  | leaf (id : UInt32)
  | node (name : String) (kids : List Tree)
  | pair (left : Tree) (right : Tree)
  | table (rows : Map Tree none) (flag : Bool)

-- How tightly the operators bind.

def orOfAnds (a b c d : Bool) : Bool := a || b && c || d

def notFirst (a b : Bool) : Bool := !a && b || !(a || b)

def notOfEqual (a b : Bool) : Bool := !a == b

def equalInAnd (a b : UInt32) (c : Bool) : Bool := a == b && c || b != 3 && !c

def joinThenPut (a b c : List UInt32) (x y : UInt32) : List UInt32 := [x] ++ a ++ ([y] ++ b) ++ c

def putChain (a : List UInt32) (x y : UInt32) : List UInt32 := [x, y] ++ a

def joinedTexts (a b : String) (n : UInt32) : Bool := a ++ b ++ "x" == "x" ++ toString n || a == b ++ ""

def callsBindTighter (a : List UInt32) (x : UInt32) : List UInt32 := a ++ putChain a x 1 ++ [x]

-- Where a term ends: the next line, an indented argument, a value over several lines.

def valueOverLines (a b : String) (on : Bool) : String :=
  let both :=
    if on then a
    else
      b ++
        a
  let more := both
    ++ "!"
  more ++ both

def letInArm (a : Option UInt32) (b : List UInt32) : List UInt32 :=
  match a with
  | none => b
  | some x =>
    let once := [x]
    let twice := once ++ once
    twice ++ b

def argumentsOverLines (a : List UInt32) (x y : UInt32) : List UInt32 :=
  putChain
    (a ++ [x])
    y
    x

def matchInArm (a b : Option UInt32) : UInt32 :=
  match a with
  | none => (match b with
    | none => 0
    | some y => y)
  | some x => match b with
    | none => x
    | some y => if x == y then 1 else 2

def armsOfAnswer (on : Bool) (a : Option UInt32) : UInt32 :=
  if on then (match a with
    | some 7 => 1
    | some _ => 2
    | none => 3) else 4

-- /- a comment that opens nothing -/
def comments (a : String) : String := /- before -/ a ++ "-- not a comment" /- a /- nested -/ one -/ ++ "/- nor this -/" -- after

def danglingElse (a b c : Bool) (x : UInt32) : UInt32 :=
  if a then if b then x else 1 else if c then 2 else 3

def ifInParens (a : Bool) (xs : List UInt32) : List UInt32 := (if a then xs else []) ++ (if a then [] else [1]) ++ xs

def ifTakesRest (a : Bool) (xs : List UInt32) : List UInt32 := if a then xs else [1] ++ xs

def letTakesRest (a : List UInt32) (b : Bool) : List UInt32 := let c := a ++ [1]; if b then c ++ a else c

-- What a pattern matches first.

def firstArmWins (a : String) (n : UInt32) : UInt32 :=
  match a with
  | "a" => (match n with
    | 0 => 10
    | 1 => 11
    | _ => 12)
  | "any" => 20
  | _ => n

def kindOf (t : Tree) (n : UInt32) : UInt32 :=
  match t with
  | .leaf 0 => 1
  | .leaf id => if id == n then 2 else id
  | .node name _ => if name == "b" then 3 else 4
  | .table _ true => 5
  | .table _ false => 6
  | .pair _ _ => n

def twoPatterns (p : Option (UInt32 × Bool)) : UInt32 :=
  match p with
  | some (1, true) => 0
  | some (n, false) => n
  | some (_, true) => 1
  | none => 2

def firstOf (xs : List UInt32) : UInt32 :=
  match xs with
  | [] => 0
  | 7 :: _ => 1
  | x :: _ => x

-- Walks along a list, and what they leave behind them.

def upTo (stop : UInt32) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => if x == stop then [x, x] else x :: upTo stop rest

def onlyBig (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => [0]
  | x :: rest => if x == 1 then onlyBig rest else [x] ++ [x] ++ onlyBig rest

def lastOf (found : UInt32) (xs : List UInt32) : UInt32 :=
  match xs with
  | [] => found
  | x :: rest => lastOf x rest

def reversed (found xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => found
  | x :: rest => reversed ([x] ++ found) rest

def swapped (a b xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => a ++ [9] ++ b
  | x :: rest => swapped b (a ++ [x]) rest

def separated (first : Bool) (names : List String) : String :=
  match names with
  | [] => "."
  | name :: rest => (if first then "" else ", ") ++ name ++ separated false rest

def someOdd (on : UInt32 → Bool) (xs : List UInt32) : Bool :=
  match xs with
  | [] => false
  | x :: rest => on x && !on 0 || someOdd on rest

def allOdd (on : UInt32 → Bool) (xs : List UInt32) : Bool :=
  match xs with
  | [] => true
  | x :: rest => (on x || x == 3) && allOdd on rest

def pairUp (names : List String) (xs : List UInt32) : List (UInt32 × String) :=
  match xs with
  | [] => []
  | x :: others => match names with
    | [] => [(x, "none")]
    | name :: more => (x, name) :: pairUp more others

def appliedEach (f : UInt32 → UInt32) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => f x :: appliedEach f rest

-- Trees, and maps in them.

mutual
def shown (t : Tree) : String :=
  match t with
  | .leaf id => "#" ++ toString id
  | .node name kids => name ++ "{" ++ shownEach kids ++ "}"
  | .pair left right => "(" ++ shown left ++ "," ++ shown right ++ ")"
  | .table rows flag => shownRows rows ++ (if flag then "+" else "-")
termination_by structural t

def shownEach (kids : List Tree) : String :=
  match kids with
  | [] => ""
  | kid :: rest => shown kid ++ ";" ++ shownEach rest
termination_by structural kids

def shownRows {before : Option String} (rows : Map Tree before) : String :=
  match rows with
  | .empty => "|"
  | .entry name inner _ rest => name ++ "=" ++ shown inner ++ shownRows rest
termination_by structural rows
end

mutual
def renamed (f : UInt32 → Tree) (t : Tree) : Tree :=
  match t with
  | .leaf id => f id
  | .node name kids => .node (name ++ "'") (renamedEach f kids)
  | .pair left right => .pair (renamed f right) (renamed f left)
  | .table rows flag => .table (renamedRows f rows) (!flag)
termination_by structural t

def renamedEach (f : UInt32 → Tree) (kids : List Tree) : List Tree :=
  match kids with
  | [] => [.leaf 1]
  | kid :: rest => renamed f kid :: renamedEach f rest
termination_by structural kids

def renamedRows (f : UInt32 → Tree) {before : Option String} (rows : Map Tree before) : Map Tree before :=
  match rows with
  | .empty => .empty
  | .entry name inner behind rest => .entry name (renamed f inner) behind (renamedRows f rest)
termination_by structural rows
end

def shownMaybe (t : Option Tree) : String :=
  match t with
  | none => "?"
  | some inner => shown inner

def renamedMaybe (f : UInt32 → Tree) (t : Option Tree) : Option Tree :=
  match t with
  | none => none
  | some inner => some (renamed f inner)

def oneRow (name : String) (x : UInt32) : List (String × UInt32) := [(name, x)]

def noEntry (rows : Map UInt32 none) (on : Bool) : Map UInt32 none := if on then rows else .empty

def namesInOrder {before : Option String} (rows : Map UInt32 before) : List String :=
  match rows with
  | .empty => []
  | .entry name x _ rest => (name ++ toString x) :: namesInOrder rest

def highest (found : UInt32) {before : Option String} (rows : Map UInt32 before) : UInt32 :=
  match rows with
  | .empty => found
  | .entry _ x _ rest => highest (if x == 0 then found else x) rest

def noRow (rows : List (String × UInt32)) (on : Bool) : List (String × UInt32) := if on then rows else []

def foundRow (rows : Map UInt32 none) (name other : String) : UInt32 :=
  match rows.lookup name with
  | some x => x
  | none => match rows.lookup other with
    | some x => if x == 0 then 1 else x
    | none => 4294967295

def bigRows (rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => []
  | (name, x) :: rest => if x == 1 || name == "a" then bigRows rest else (name, x) :: bigRows rest

def rowsInOrder (rows : List (String × UInt32)) : List String :=
  match rows with
  | [] => []
  | (name, x) :: rest => (name ++ toString x) :: rowsInOrder rest

def usesTwice (xs : List UInt32) (names : List String) : List UInt32 × (List String × Bool) :=
  let more := xs ++ [5]
  (more ++ more, (names ++ names, more.contains 7 || names.isEmpty))

/-- Every name that `pending` leads to, each once. -/
def reached (seen pending : List String) : List String :=
  match pending with
  | [] => seen
  | name :: rest => if seen.contains name then reached seen rest else reached (seen ++ [name]) rest

end lean.TreeCases
