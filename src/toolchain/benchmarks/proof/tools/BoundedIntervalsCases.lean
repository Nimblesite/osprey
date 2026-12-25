/- [VERIFY-KERNEL-ONLY] What the definitions of `BoundedIntervals.lean` and
   `BoundedNarrowing.lean` answer on every pair of bounds in a grid, one line per
   case. `src/osprey/examples/proof/safety/bounded_model` prints the same lines
   from the shipped `@osprey/bounded` modules and the compiler's own arithmetic,
   and `scripts/proof/bounded-intervals-ir-lean.sh` fails on any difference, so
   the theorems are about the rules that ship. -/
import BoundedNarrowing

open BoundedIntervals BoundedNarrowing

def grid : List Bound :=
  [⟨int64Min, int64Min⟩, ⟨int64Min, -5⟩, ⟨int64Min, int64Max⟩, ⟨-7, -2⟩, ⟨-3, 4⟩, ⟨0, 0⟩, ⟨0, 9⟩,
   ⟨1, 1⟩, ⟨1, 3⟩, ⟨2, 63⟩, ⟨4, 9⟩, ⟨5, 100⟩, ⟨9, 9⟩, ⟨63, 64⟩, ⟨int64Max - 1, int64Max⟩, ⟨int64Max, int64Max⟩]

def points : List Int := [int64Min, -65, -9, -1, 0, 1, 2, 7, 63, 64, int64Max - 1, int64Max]

def written : Interval → String
  | .known b => s!"[{b.lo}, {b.hi}]"
  | .unknown => "unknown"

/-- The rule each two-sided operation applies when one side may be unknown. -/
def oneSided (both : Bound → Bound → Interval) (left right : Bound → Interval) :
    Interval → Interval → Interval
  | .known a, .known b => both a b
  | .known a, .unknown => left a
  | .unknown, .known b => right b
  | .unknown, .unknown => .unknown

def bitAndInterval : Interval → Interval → Interval :=
  oneSided (fun a b => match bitAndBothBound a b with
    | .known out => .known out
    | .unknown => match bitAndOneBound a with
      | .known out => .known out
      | .unknown => bitAndOneBound b) bitAndOneBound bitAndOneBound

def shiftRightInterval : Interval → Interval → Interval :=
  oneSided (fun a b => match shiftRightTightBound a b with
    | .known out => .known out
    | .unknown => shiftRightNonnegBound a) shiftRightNonnegBound (fun _ => .unknown)

/-- The shipped rule folds a list of corners and the theorems speak of the four corners. The table runs both. -/
def multiplied (a b : Bound) : String :=
  let fold := written (multiplyListFold a b)
  let corners := written (multiply a b)
  if fold = corners then fold else s!"{fold}, but {corners} from the four corners"

def pairRules : List (String × (Bound → Bound → String)) :=
  [("covers", fun a b => toString (covers a b)),
   ("add", fun a b => written (add a b)),
   ("subtract", fun a b => written (subtract a b)),
   ("multiply", multiplied),
   ("satAdd", fun a b => written (.known (satAddBound a b))),
   ("satSub", fun a b => written (.known (satSubBound a b))),
   ("satMul", fun a b => written (.known (satMulBound a b))),
   ("intDiv", fun a b => written (intDivBound a b)),
   ("rem", fun a b => written (remNonnegBound a b)),
   ("join", fun a b => written (.known (joinBound a b))),
   ("meet", fun a b => written (intersectBound a b))]

def sidedRules : List (String × (Interval → Interval → Interval)) :=
  [("min", oneSided (fun a b => .known (minBound a b)) (.known ∘ minUnknownBound) (.known ∘ minUnknownBound)),
   ("max", oneSided (fun a b => .known (maxBound a b)) (.known ∘ maxUnknownBound) (.known ∘ maxUnknownBound)),
   ("bitAnd", bitAndInterval),
   ("shiftRight", shiftRightInterval)]

def comparisons : List (String × Op) :=
  [(">=", .ge), (">", .gt), ("<=", .le), ("<", .lt), ("==", .eq), ("!=", .ne)]

/-- What `x op y` leaves of `x` and of `y`; an unknown side refines nothing. -/
def compared (op : Op) (x y : Interval) : String :=
  let side (op : Op) (current peer : Interval) := match peer with
    | .known k => refine op current k
    | .unknown => current
  s!"{written (side op x y)} {written (side op.flipped y x)}"

/-- The arithmetic the theorems speak of, on the operands they allow. -/
def pointRules : List (String × (Int → Int → Option Int)) :=
  [("satAdd", fun x y => some (satAdd x y)),
   ("satSub", fun x y => some (satSub x y)),
   ("satMul", fun x y => some (satMul x y)),
   ("bitAnd", fun x y => some (bitAnd64 x y)),
   ("shiftRight", fun x y => some (totalShiftRight x y)),
   ("intDiv", fun x y => if 1 ≤ y then some (Int.tdiv x y) else none),
   ("rem", fun x y => if 1 ≤ y then some (Int.tmod x y) else none)]

def main : IO Unit := do
  let sides := Interval.unknown :: grid.map .known
  for a in grid do
    for b in grid do
      for (name, rule) in pairRules do
        IO.println s!"{name} {written (.known a)} {written (.known b)} = {rule a b}"
  for a in sides do
    for b in sides do
      for (name, rule) in sidedRules do
        IO.println s!"{name} {written a} {written b} = {written (rule a b)}"
      for (name, op) in comparisons do
        IO.println s!"true {name} {written a} {written b} = {compared op a b}"
        IO.println s!"false {name} {written a} {written b} = {compared op.negated a b}"
  IO.println s!"length = {written (.known lengthBound)}"
  for x in points do
    IO.println s!"literal {x} = {written (.known (literal x))}"
  for x in points do
    for y in points do
      for (name, rule) in pointRules do
        match rule x y with
        | some z => IO.println s!"{name} {x} {y} = {z}"
        | none => pure ()
