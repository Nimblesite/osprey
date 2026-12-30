namespace Fz

inductive T where
  | leaf (id : UInt32)
  | node (name : String) (kids : List T)
  | tab (rows : List (String × T))

mutual
def ids (on : Bool) (t : T) : List UInt32 :=
  match t with
  | .leaf id => if on then [id] else []
  | .node _ kids => idsEach on kids
  | .tab rows => idsRows rows
termination_by structural t
def idsEach (on : Bool) (kids : List T) : List UInt32 :=
  match kids with
  | [] => []
  | k :: rest => ids on k ++ (match k with
    | .leaf 0 => 5 :: idsEach false rest
    | .node name _ => if name == "a" then [] else idsEach true rest
    | _ => idsEach on rest)
termination_by structural kids
def idsRows (rows : List (String × T)) : List UInt32 :=
  match rows with
  | [] => []
  | r :: rest => (match r with | (name, t) => ids (name == "b") t) ++ idsRows rest
termination_by structural rows
end

end Fz
