/- [MATH-CODE-RUST-AGREES] Definitions that prove nothing and ship nowhere: each is a shape of Lean the Rust
   target has to spell without changing its meaning. `rust-agrees-with-lean.sh` runs them in Lean and in the
   generated Rust and compares every answer. -/
namespace lean.AgreeCases

def negativeFirst (a : Int64) : Int64 := -5 + a

def leastFirst (a : Int64) : Int64 := -9223372036854775808 + a

def negativeTimes (a : Int64) : Int64 := -70000 * a - -1

def grouping (a b c : Int64) : Int64 := a - (b - c) - a * (b + c)

def leftToRight (a b c : Int64) : Int64 := a - b - c + a * b * c

-- NOT COMPARED: the least `Int64` divided by `-1`. Lean defines it (the quotient wraps to the least `Int64`), but
-- Lean 4.25's own runtime stops there with a floating point exception, so there is no answer to compare with.
def quotient (a b : Int64) : Int64 := if b == -1 then 0 - a else a / b

def quotientOfNegative (a b : Int64) : Int64 :=
  let negated := if b == -9223372036854775808 then b else b / -1
  negated + -7 / a + b / -2

def least (a b : Int64) : Int64 := min a (max b (0 - a))

def bindings (a b : Int64) : Int64 :=
  let sum := a + b
  let twice := sum * 2
  if twice <= a then
    let low := twice - b
    low
  else if twice == b then 0
  else
    let high := twice + a
    high - sum

def shifts (a b : Int64) : Int64 := (a >>> b) + (a <<< b) - (a >>> 63)

def bits (a b c : Int64) : Int64 := a &&& b ||| c ^^^ a &&& 7 + b

def oneBit (a b : Int64) : Bool := (a >>> b) &&& 1 == 1

def flags (a b : Int64) (on : Bool) : Bool := (a < b || on) && !(a == b) && (a >= 0 || b != 0)

def choose (on off : Bool) (a : Int64) : Int64 := if on && !off then a else if off then 0 - a else 0

end lean.AgreeCases
