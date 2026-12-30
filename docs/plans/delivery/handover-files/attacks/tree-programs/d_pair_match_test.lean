namespace Fz

def f (p : String × UInt32) : UInt32 := if (match p with | (_, n) => n == 1) then 2 else 3

end Fz
