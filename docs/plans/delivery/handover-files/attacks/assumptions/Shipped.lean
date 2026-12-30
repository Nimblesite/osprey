def double (n : Nat) : Nat := n + n
def capped (n : Nat) : Nat := if n * 2 < 100 then n * 2 else 100
