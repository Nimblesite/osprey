/-! Band-limited oscillator kernels: the fragment's constructs in one source. -/
namespace synth.Kernels

/-- Fractional part. -/
def wrap (phase : Float) : Float := phase - Float.floor phase

/-- Polynomial band-limited step correction, one sample either side. -/
def blep (phase step : Float) : Float :=
  if step ≤ 0 then 0
  else if phase < step then
    let x := phase / step
    x + x - x * x - 1
  else if phase > 1 - step then
    let x := (phase - 1) / step
    x * x + x + x + 1
  else 0

private def tau : Float := 6.283185307179586

/-- One cycle of a sine per unit phase. -/
def sine (phase : Float) : Float := Float.sin (tau * phase)

def sq (x : Float) : Float := x ^ 2

def inside (x y : Float) (strict : Bool) : Bool :=
  x < y ∧ y < 1 || x == y && !strict

def shifted (x : Float) : Float := -x + 1e-3 + 2.5e2 - -x ^ 2

private def half (x : Float) : Float :=
  let y : Float := x / 2; y.sqrt + (x * 2).abs

def pick (x : Float) : Float :=
  let big := if x ≥ 1 then x.log else Float.atan2 x 2
  let small := half big
  if inside small big true then synth.Kernels.sq small else wrap (x.pow 0.5)

/-- Clamp `x` to `[lo, hi]` with Lean's exact `min`/`max` semantics. -/
def clamp (x lo hi : Float) : Float := min (max x lo) hi

/-- Ties-away-from-zero rounding matching Lean's `Float.round`. -/
def rounded (x : Float) : Float := Float.round x

/-- Clamp to `[0, 1]`, scale to `[0, 255]`, round ties away from zero, and convert to `Int64`. -/
def toByte (x : Float) : Int64 := (Float.round (clamp x 0 1 * 255)).toInt64

/-- Direct `Float.toInt64` conversion covering NaN, infinities, and out-of-range saturation. -/
def truncInt64 (x : Float) : Int64 := x.toInt64

/-- Wrapping `Int64` arithmetic, `min`/`max`, and `Int64.toFloat`. -/
def clampInt (n lo hi : Int64) : Int64 := min (max n lo) hi

def intWrap (a b : Int64) : Int64 := a + b - a * (-b)

/-- Division toward zero as Lean has it: by zero it is `0`, and the least `Int64` by `-1` is itself. -/
def intQuotient (a b : Int64) : Int64 := a / b

def intToFloat (n : Int64) : Float := n.toFloat

end synth.Kernels

#eval synth.Kernels.pick 3
#guard synth.Kernels.sq 3 == 9
#guard synth.Kernels.toByte 0.5 == 128
#guard synth.Kernels.clampInt 300 0 255 == 255
#guard synth.Kernels.intQuotient (-7) 2 == -3
#guard synth.Kernels.intQuotient 7 0 == 0
-- Lean's own runtime stops at this division on x86, so the kernel works it out.
#check (by decide : synth.Kernels.intQuotient (-9223372036854775808) (-1) = -9223372036854775808)
