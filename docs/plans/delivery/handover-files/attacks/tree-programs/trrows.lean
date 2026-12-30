namespace Fz

inductive T where
  | leaf (id : UInt32)
  | tab (rows : List (String × T))

mutual
def up (on : Bool) (t : T) : T :=
  match t with
  | .leaf id => if on then .leaf 3 else .leaf id
  | .tab rows => .tab (upRows on rows)
termination_by structural t
def upRows (on : Bool) (rows : List (String × T)) : List (String × T) :=
  match rows with
  | [] => []
  | r :: rest => if on then upRow on r :: upRows false rest else upRows true rest
termination_by structural rows
def upRow (on : Bool) (r : String × T) : String × T :=
  match r with
  | (n, t) => (n, up on t)
termination_by structural r
end

end Fz
