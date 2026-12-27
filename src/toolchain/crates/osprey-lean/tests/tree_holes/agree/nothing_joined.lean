namespace holes.NothingJoined

/-- `[]` behind `++` once became a `Vec` whose items Rust could not name the type of. -/
def same (xs : List UInt32) : List UInt32 := xs ++ []

def kept (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => [] ++ (if x == 1 then kept rest else x :: kept rest)

end holes.NothingJoined
