namespace Fz

def f (s : String) (xs : List String) : List String :=
  match xs with
  | [] => [s]
  | x :: rest => (s ++ x) :: (match x with | "a" => f x rest | "any" => f (s ++ "!") rest | _ => [x] ++ f s rest)

end Fz
