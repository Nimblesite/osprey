/-!
  Formally verified Boolean literal evaluation, unit propagation, and Robinson
  binary resolution check predicates ([MATH-CODE], [PROOF-KERNEL-SAT]).
  Compiled directly into `proof::SatMath` by `osprey math` and executed by
  `proof::Sat`. Machine-checked by Lean 4.25.0 in
  `src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean`.
-/

namespace proof.SatMath

/-- Evaluate a propositional literal with polarity `isNeg` under truth value `varVal`. -/
def evalLitBool (isNeg varVal : Bool) : Bool :=
  if isNeg then !varVal else varVal

/-- Logical negation of a literal's polarity bit. -/
def negateFlag (isNeg : Bool) : Bool :=
  !isNeg

/-- Value that satisfies a unit clause whose single literal has polarity `isNeg`. -/
def unitAssignVal (isNeg : Bool) : Bool :=
  !isNeg

/-- True iff two parent clauses contain complementary polarities of the pivot atom. -/
def pivotSidesValid (leftHasPos rightHasNeg leftHasNeg rightHasPos : Bool) : Bool :=
  (leftHasPos && rightHasNeg) || (leftHasNeg && rightHasPos)

/-- True iff a Robinson resolution step resolves two known clauses matching the expected resolvent. -/
def resolutionStepOk (leftKnown rightKnown dir1Ok dir2Ok : Bool) : Bool :=
  leftKnown && rightKnown && (dir1Ok || dir2Ok)

/-- Disjunctive clause satisfaction fold step. -/
def clauseAccStep (alreadySat litSat : Bool) : Bool :=
  alreadySat || litSat

/-- Conjunctive CNF satisfaction fold step. -/
def cnfAccStep (allSatSoFar clauseIsSat : Bool) : Bool :=
  allSatSoFar && clauseIsSat

end proof.SatMath
