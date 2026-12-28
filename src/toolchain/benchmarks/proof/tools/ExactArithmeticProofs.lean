/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import checked_math
import CheckedMathProofs
/-!
[ARITH-CHECKED-MATH] When the generated arithmetic answers, the answer is right, and when it reports a fault there was no
right answer to give. Each statement says for which whole numbers `n` a function of `checked_math.lean` answers `n`, in
terms of its two operands and nothing else. So a function that gives up on operands with an answer makes it false, and so
does one that returns another number or answers where no number is right.

Stated: for every pair of operands at every width, and nothing is assumed about them. `n` is the answer exactly when it is
the sum, the difference or the product and the type holds it. Quotient and remainder are given by what they are for:
`a = q * b + r`, with `r` smaller than `b` and never of the other sign than `a`. No number is that for a divisor of zero.

Not covered: the generator that writes the LLVM IR, LLVM, and `arithmetic/checked.rs`, which picks the function for each
operator and branches on its fault.
-/
namespace codegen.ExactArithmeticProofs
open codegen.CheckedMath codegen.CheckedMathProofs

/-- What a program gets: the number that `read` finds in the word, or nothing when the fault is reported. -/
def answer (read : BitVec w → Int) (result : BitVec w × Bool) : Option Int :=
  if result.2 then none else some (read result.1)

def signed (a : BitVec w) : Int := a.toInt
def unsigned (a : BitVec w) : Int := a.toNat

private theorem answer_iff {read : BitVec w → Int} {result : BitVec w × Bool} {fits : Int → Prop} {exact n : Int}
    (fault : result.2 = true ↔ ¬fits exact) (right : result.2 = false → read result.1 = exact) :
    answer read result = some n ↔ fits n ∧ n = exact := by
  unfold answer
  cases ok : result.2
  · have fine : fits exact := Classical.not_not.mp fun no => by rw [fault.mpr no] at ok; cases ok
    simp only [Bool.false_eq_true, if_false, Option.some.injEq, right ok]
    exact ⟨fun same => same ▸ ⟨fine, rfl⟩, fun ⟨_, same⟩ => same.symm⟩
  · simp only [if_true, reduceCtorEq, false_iff, not_and]
    exact fun fine same => fault.mp ok (same ▸ fine)

/-- If this is false, an Osprey program can get a wrong sum with no error, or an error for a sum that fits. -/
theorem addSigned_right_iff (a b : BitVec w) (n : Int) :
    answer signed (addSigned a b) = some n ↔ Signed w n ∧ n = signed a + signed b :=
  answer_iff (addSigned_fault a b) (addSigned_exact a b)

/-- If this is false, an Osprey program can get a wrong difference with no error, or an error for a difference that fits. -/
theorem subSigned_right_iff (a b : BitVec w) (n : Int) :
    answer signed (subSigned a b) = some n ↔ Signed w n ∧ n = signed a - signed b :=
  answer_iff (subSigned_fault a b) (subSigned_exact a b)

/-- If this is false, an Osprey program can get a wrong product with no error, or an error for a product that fits. -/
theorem mulSigned_right_iff (a b : BitVec w) (n : Int) :
    answer signed (mulSigned a b) = some n ↔ Signed w n ∧ n = signed a * signed b :=
  answer_iff (mulSigned_fault a b) (mulSigned_exact a b)

/-- If this is false, an Osprey program can get a wrong sum of unsigned numbers with no error, or an error for a sum of unsigned numbers that fits. -/
theorem addUnsigned_right_iff (a b : BitVec w) (n : Int) :
    answer unsigned (addUnsigned a b) = some n ↔ Unsigned w n ∧ n = unsigned a + unsigned b :=
  answer_iff (addUnsigned_fault a b) (fun ok => congrArg Int.ofNat (addUnsigned_exact a b ok))

/-- If this is false, an Osprey program can get a wrong difference of unsigned numbers with no error, or an error for a difference of unsigned numbers that fits. -/
theorem subUnsigned_right_iff (a b : BitVec w) (n : Int) :
    answer unsigned (subUnsigned a b) = some n ↔ Unsigned w n ∧ n = unsigned a - unsigned b :=
  answer_iff (subUnsigned_fault a b) (subUnsigned_exact a b)

/-- If this is false, an Osprey program can get a wrong product of unsigned numbers with no error, or an error for a product of unsigned numbers that fits. -/
theorem mulUnsigned_right_iff (a b : BitVec w) (n : Int) :
    answer unsigned (mulUnsigned a b) = some n ↔ Unsigned w n ∧ n = unsigned a * unsigned b :=
  answer_iff (mulUnsigned_fault a b) (fun ok => congrArg Int.ofNat (mulUnsigned_exact a b ok))

/-- `q` and `r` are quotient and remainder of `a` by `b`: together they make `a`, `r` is smaller than `b`, and has the
    sign of `a` when it has one. -/
def Divides (a b q r : Int) : Prop := a = q * b + r ∧ r.natAbs < b.natAbs ∧ 0 ≤ r * a

/-- Only one pair does, and none does for a divisor of zero. -/
private theorem divides_iff (a b q r : Int) : Divides a b q r ↔ b ≠ 0 ∧ q = a.tdiv b ∧ r = a.tmod b := by
  constructor
  · rintro ⟨whole, small, sign⟩
    have some : b ≠ 0 := fun zero => by simp [zero] at small
    refine ⟨some, ?_⟩
    have whole : r + b * q = a := by rw [whole, Int.mul_comm]; omega
    have sides : 0 ≤ a ∧ 0 ≤ r ∨ a ≤ 0 ∧ r ≤ 0 := by
      rcases Int.lt_trichotomy a 0 with down | zero | up
      · exact .inr ⟨by omega, Int.not_lt.mp fun up => by have := Int.mul_neg_of_pos_of_neg up down; omega⟩
      · omega
      · exact .inl ⟨by omega, Int.not_lt.mp fun down => by have := Int.mul_neg_of_neg_of_pos down up; omega⟩
    rcases sides with ⟨up, more⟩ | ⟨down, less⟩
    · have := (Int.tdiv_tmod_unique up some).mpr ⟨whole, more, by omega⟩
      exact ⟨this.1.symm, this.2.symm⟩
    · have := (Int.tdiv_tmod_unique' down some).mpr ⟨whole, by omega, less⟩
      exact ⟨this.1.symm, this.2.symm⟩
  · rintro ⟨some, rfl, rfl⟩
    refine ⟨by rw [Int.mul_comm]; exact (Int.mul_tdiv_add_tmod a b).symm, ?_, ?_⟩
    · rw [Int.natAbs_tmod]; exact Nat.mod_lt _ (Int.natAbs_pos.mpr some)
    · rcases Int.le_total 0 a with up | down
      · exact Int.mul_nonneg (Int.tmod_nonneg b up) up
      · have : 0 ≤ (-a).tmod b := Int.tmod_nonneg b (by omega)
        rw [Int.neg_tmod] at this
        exact Int.mul_nonneg_of_nonpos_of_nonpos (by omega) down

/-- What a division answers when its fault is a divisor of zero and it otherwise reads `exact`. -/
private theorem divided_iff {read : BitVec w → Int} {result : BitVec w × Bool} {divisor exact n : Int}
    (fault : result.2 = true ↔ divisor = 0) (right : result.2 = false → read result.1 = exact) :
    answer read result = some n ↔ divisor ≠ 0 ∧ n = exact :=
  answer_iff (fits := fun _ => divisor ≠ 0) (fault.trans Classical.not_not.symm) right

/-- If this is false, an Osprey program can get a wrong quotient with no error, an error for a quotient that exists, or the
    error of a zero divisor for a quotient that is too large. -/
theorem divSigned_right_iff (a b : BitVec w) (q : Int) :
    ((divSigned a b).2.1 = true ↔ signed b = 0) ∧
      (answer signed ((divSigned a b).1, (divSigned a b).2.1 || (divSigned a b).2.2) = some q ↔
        Signed w q ∧ ∃ r, Divides (signed a) (signed b) q r) := by
  refine ⟨divSigned_by_zero a b, ?_⟩
  have fault : ((divSigned a b).2.1 || (divSigned a b).2.2) = true ↔
      ¬(signed b ≠ 0 ∧ Signed w ((signed a).tdiv (signed b))) := by
    rw [Bool.or_eq_true, divSigned_by_zero, divSigned_fault]
    simp only [signed]
    by_cases zero : b.toInt = 0 <;> simp [zero]
  rw [answer_iff (fits := fun n => signed b ≠ 0 ∧ Signed w n) fault fun ok =>
    divSigned_exact a b (Bool.or_eq_false_iff.mp ok).1 (Bool.or_eq_false_iff.mp ok).2]
  constructor
  · rintro ⟨⟨some, fits⟩, rfl⟩
    exact ⟨fits, _, (divides_iff _ _ _ _).mpr ⟨some, rfl, rfl⟩⟩
  · rintro ⟨fits, _, made⟩
    have made := (divides_iff _ _ _ _).mp made
    exact ⟨⟨made.1, fits⟩, made.2.1⟩

/-- If this is false, an Osprey program can get a wrong remainder with no error, or an error for a remainder that exists. -/
theorem remSigned_right_iff (a b : BitVec w) (r : Int) :
    answer signed (remSigned a b) = some r ↔ ∃ q, Divides (signed a) (signed b) q r := by
  rw [divided_iff (read := signed) (divisor := signed b) (remSigned_by_zero a b) (remSigned_exact a b)]
  simp only [divides_iff, signed]
  exact ⟨fun ⟨real, same⟩ => ⟨_, real, rfl, same⟩, fun ⟨_, real, _, same⟩ => ⟨real, same⟩⟩

/-- If this is false, an Osprey program can get a wrong quotient of unsigned numbers with no error, or an error for a quotient of unsigned numbers that exists. -/
theorem divUnsigned_right_iff (a b : BitVec w) (q : Int) :
    answer unsigned (divUnsigned a b) = some q ↔ ∃ r, Divides (unsigned a) (unsigned b) q r := by
  rw [divided_iff (divisor := unsigned b) ((divUnsigned_by_zero a b).trans Int.natCast_eq_zero.symm)
    fun ok => congrArg Int.ofNat (divUnsigned_exact a b ok)]
  simp only [divides_iff, unsigned]
  exact ⟨fun ⟨real, same⟩ => ⟨_, real, same.trans (Int.ofNat_tdiv _ _), rfl⟩,
    fun ⟨_, real, same, _⟩ => ⟨real, same.trans (Int.ofNat_tdiv _ _).symm⟩⟩

/-- If this is false, an Osprey program can get a wrong remainder of unsigned numbers with no error, or an error for a remainder of unsigned numbers that exists. -/
theorem remUnsigned_right_iff (a b : BitVec w) (r : Int) :
    answer unsigned (remUnsigned a b) = some r ↔ ∃ q, Divides (unsigned a) (unsigned b) q r := by
  rw [divided_iff (divisor := unsigned b) ((remUnsigned_by_zero a b).trans Int.natCast_eq_zero.symm)
    fun ok => congrArg Int.ofNat (remUnsigned_exact a b ok)]
  simp only [divides_iff, unsigned]
  exact ⟨fun ⟨real, same⟩ => ⟨_, real, rfl, same.trans (Int.ofNat_tmod _ _)⟩,
    fun ⟨_, real, _, same⟩ => ⟨real, same.trans (Int.ofNat_tmod _ _).symm⟩⟩

end codegen.ExactArithmeticProofs
