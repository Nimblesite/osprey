/-!
[MATH-CODE-LLVM] LLVM's signed and unsigned division, which are undefined for some operands.

LLVM's Language Reference: "Division by zero is undefined behavior. ... Overflow also leads to
undefined behavior", for `sdiv` and `srem` alike; the one overflow is the least number by `-1`.
A definition that `osprey-lean` turns into LLVM IR divides only with the operations below. Each
one asks Lean for a proof that its operands are defined, found from the tests around the call. So
a definition that could reach an undefined division does not compile, and no IR is written from it.
-/

namespace Llvm

/-- `sdiv a b` and `srem a b` are defined. -/
def SignedDefined {w : Nat} (a b : BitVec w) : Prop := b ≠ 0 ∧ ¬(a = BitVec.intMin w ∧ b = -1)

/-- `udiv a b` and `urem a b` are defined. -/
def UnsignedDefined {w : Nat} (_a b : BitVec w) : Prop := b ≠ 0

/-- Shows that a division is defined from the tests it stands behind. -/
macro "defined" : tactic =>
  `(tactic| first
    | (simp only [SignedDefined, UnsignedDefined]; first | assumption | exact ⟨‹_›, ‹_›⟩ | exact ⟨‹_›, fun edge => absurd edge.2 ‹_›⟩)
    | fail "this division may be undefined: test for a zero divisor, and for the least number by -1, before it")

/-- LLVM's `sdiv`: the quotient, rounded toward zero. -/
def sdiv {w : Nat} (a b : BitVec w) (_defined : SignedDefined a b := by defined) : BitVec w := a.sdiv b

/-- LLVM's `srem`: the remainder, with the sign of `a`. -/
def srem {w : Nat} (a b : BitVec w) (_defined : SignedDefined a b := by defined) : BitVec w := a.srem b

/-- LLVM's `udiv`. -/
def udiv {w : Nat} (a b : BitVec w) (_defined : UnsignedDefined a b := by defined) : BitVec w := a.udiv b

/-- LLVM's `urem`. -/
def urem {w : Nat} (a b : BitVec w) (_defined : UnsignedDefined a b := by defined) : BitVec w := a.umod b

end Llvm
