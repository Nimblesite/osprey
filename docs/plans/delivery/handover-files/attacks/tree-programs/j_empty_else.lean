namespace Fz

def f (on : Bool) (xs : List UInt32) : List UInt32 := xs ++ (if on then [] else [1]) ++ ([] ++ [])

end Fz
