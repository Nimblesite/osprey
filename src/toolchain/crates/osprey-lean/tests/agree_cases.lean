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

-- Places where a reader could group or lay out a term differently from Lean.

def helper (a b : Int64) : Int64 := a * 3 - b

def callsBindTighter (a b : Int64) : Int64 := helper a b + helper b a * 2 - helper (a + 1) (b - 1)

def negatedCall (a b : Int64) : Int64 := -helper a b - -a * b

def notBindsTighter (a b : Int64) (on : Bool) : Bool := !on && a < b || !(on || a == b)

def notOfEqual (on off : Bool) : Bool := !on == off

def comparesLast (a b : Int64) : Bool := a + b * 2 == b - a || a &&& 3 == b &&& 3

def mixedBits (a b c : Int64) : Int64 := a ||| b &&& c ^^^ a + b <<< 1 - c

def shiftsAfterSums (a b : Int64) : Int64 := a + b <<< 2 + b

def leastOfSums (a b : Int64) : Int64 := min a b + max (a + 1) b * 2 - min (max a b) 7

def valueOverLines (a b : Int64) : Int64 :=
  let sum :=
    if a < b then a
    else
      b
        - a
  let more := sum
    + 1
  more * sum

def letTakesRest (a b : Int64) : Int64 :=
  let twice := a + a; twice - b * 2

def elseTakesRest (a b : Int64) (on : Bool) : Int64 := if on then a else b + 1 - a * 2

def danglingElse (a : Int64) (on off : Bool) : Int64 :=
  if on then if off then a else 1 else if off then 2 else 3

def chained (a b c : Int64) : Bool := a < b && b < c && !(a == c) || a >= c && c != 0

/- a comment /- inside -/ another -/
def comments (a b : Int64) : Int64 := a /- - 1 -/ - b -- - 1
  - 2

end lean.AgreeCases
