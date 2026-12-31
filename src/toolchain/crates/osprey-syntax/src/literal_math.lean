/-!
[MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] [ARITH-NEG-LITERAL] The number that a sign and written digits stand for.

`osprey-syntax`'s build writes its Rust from this file. `signed_int` in `lib.rs` hands it the sign
and the digits read as a `UInt64`, and the Python flavor reads every `int` in a pattern or an
expression through that. `LiteralMathProofs.lean` states them for both signs and every magnitude:
`literalFits` is true exactly when an `int` holds the number, and exactly then `word` has that number's bits.

Not proved: the hand-written Rust that finds the sign in the source, reads the digits, asks `literalFits`
first and takes the bits as signed (tested only), and the generator that writes the Rust
(`make _test_rust_agrees_with_lean` compares it with Lean on chosen inputs).
-/

namespace syntax.LiteralMath

/-- Whether an `int` holds the number: below zero there is one more than above it. -/
def literalFits (negative : Bool) (magnitude : UInt64) : Bool :=
  if negative then magnitude <= 9223372036854775807 + 1 else magnitude <= 9223372036854775807

/-- The 64 bits of the number; meaningful when `literalFits`. `1 - magnitude - 1` is `0 - magnitude`, which
    Lean 4.25 compiles to `magnitude`, though its kernel and the Rust get it right. -/
def word (negative : Bool) (magnitude : UInt64) : UInt64 :=
  if negative then 1 - magnitude - 1 else magnitude

end syntax.LiteralMath
