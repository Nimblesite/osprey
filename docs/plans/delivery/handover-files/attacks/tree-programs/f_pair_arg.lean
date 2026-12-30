namespace Fz

def g (p : String × UInt32) : UInt32 := match p with
  | (_, n) => n
def f (n : UInt32) : UInt32 := g ("a", n)

end Fz
