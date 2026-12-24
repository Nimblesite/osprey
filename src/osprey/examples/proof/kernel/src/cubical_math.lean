/-!
  Formally verified Cartesian/De Morgan interval algebra, Kan `coe` regularity,
  controlled unfolding, and homotopy level (`hlevel`) stratification rules
  ([MATH-CODE], [PROOF-KERNEL-CUBICAL]).
  Compiled directly into `proof::CubicalMath` by `osprey math` and executed by
  `proof::Cubical`. Machine-checked by Lean 4.25.0 in
  `src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean`.
-/

namespace proof.CubicalMath

/-- De Morgan interval reversal (`0 <-> 1`, leaving dimension variable codes `>= 2` unchanged). -/
def dimRev (d : Int64) : Int64 :=
  if d == 0 then 1 else if d == 1 then 0 else d

/-- De Morgan / Cartesian interval meet (`0` absorbs, `1` is identity, idempotent on identical vars, `-1` symbolic). -/
def dimMeet (a b : Int64) : Int64 :=
  if a == 0 || b == 0 then 0
  else if a == 1 then b
  else if b == 1 then a
  else if a == b then a
  else -1

/-- De Morgan / Cartesian interval join (`1` absorbs, `0` is identity, idempotent on identical vars, `-1` symbolic). -/
def dimJoin (a b : Int64) : Int64 :=
  if a == 1 || b == 1 then 1
  else if a == 0 then b
  else if b == 0 then a
  else if a == b then a
  else -1

/-- Kan coercion regularity and constant-line reduction rule:
    `coe r->s (i. A) a ≡ a` whenever `r == s` (regularity) or `i ∉ FV(A)` (constant line). -/
def coeReduces (sameEndpoints lineMentionsDim : Bool) : Bool :=
  sameEndpoints || !lineMentionsDim

/-- Gratzer-Sterling-Birkedal controlled unfolding rule: a constant unfolds iff
    it is explicitly listed in the active unfold set AND marked unfoldable. -/
def canUnfoldDef (inUnfoldSet isUnfoldable : Bool) : Bool :=
  inUnfoldSet && isUnfoldable

/-- Cubical path endpoint judgment: both `p @ 0 == lhs` and `p @ 1 == rhs` must hold. -/
def pathEndpointsMatch (lhsMatch rhsMatch : Bool) : Bool :=
  lhsMatch && rhsMatch

/-- Homotopy truncation descent (`Path A a b` drops truncation level by 1, clamped at `Contr = -2`). -/
def hlevelPathRank (rank : Int64) : Int64 :=
  if rank <= -2 then -2 else rank - 1

/-- Homotopy level cumulativity check: `actualRank <= requiredRank` (`Contr <= Prop <= Set <= Groupoid`). -/
def hlevelCumulOk (actualRank requiredRank : Int64) : Bool :=
  actualRank <= requiredRank

end proof.CubicalMath
