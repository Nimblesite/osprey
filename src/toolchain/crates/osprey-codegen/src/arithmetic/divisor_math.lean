/-!
[ARITH-CHECKED-MATH] [CORRECT-BY-CONSTRUCTION] [MATH-CODE-RUST] Which tests a divisor written as a number settles.

For `x / 8` the compiler leaves out the branch to a fault that cannot happen. It
asks these definitions, written into `osprey-codegen` by its build, and leaves a
branch out only where the answer is false. `DivisorMathProofs.lean` proves that a branch
is left out exactly when no 64-bit dividend can reach it. Narrower divisions keep theirs.
-/

namespace codegen.DivisorMath

/-- Whether dividing by `divisor` can fault because it is zero. -/
def mayBeZero (divisor : Int64) : Bool := divisor == 0

/-- Whether a quotient by `divisor` can be past its type. -/
def mayPass (divisor : Int64) : Bool := divisor == -1

end codegen.DivisorMath
