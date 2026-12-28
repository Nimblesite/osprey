/- [MATH-CODE-TREE-AGREES] A function that answers with what stands around it: it may be called again, so it cannot give that away. -/
namespace lean.TreeHole

def calls (f : UInt32 → List UInt32) (n : UInt32) : List UInt32 := f n ++ f n

def around (n : UInt32) : List UInt32 :=
  let kept := [n, 1]
  calls (fun _ => kept) n

end lean.TreeHole
