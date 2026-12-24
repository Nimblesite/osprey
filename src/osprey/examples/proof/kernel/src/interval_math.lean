/-!
  Formally verified Cousot & Cousot (POPL 1977) interval abstract interpretation
  arithmetic and comparison predicates ([MATH-CODE], [PROOF-KERNEL-HOARE]).
  Compiled directly into `proof::IntervalMath` by `osprey math` and executed by
  `proof::Hoare`. Every theorem over these exact definitions is machine-checked
  by Lean 4.25.0 in `src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean`.
-/

namespace proof.IntervalMath

/-- True when lower bound `lo` exceeds upper bound `hi` (empty / bottom interval). -/
def iEmpty (lo hi : Int64) : Bool :=
  lo > hi

/-- Concrete membership test `lo <= x <= hi`. -/
def iContains (lo hi x : Int64) : Bool :=
  lo <= x && x <= hi

/-- Sound lower bound of interval addition `[la, ha] + [lb, hb]`. -/
def iAddLo (la lb : Int64) : Int64 :=
  la + lb

/-- Sound upper bound of interval addition `[la, ha] + [lb, hb]`. -/
def iAddHi (ha hb : Int64) : Int64 :=
  ha + hb

/-- Sound lower bound of interval subtraction `[la, ha] - [lb, hb]`. -/
def iSubLo (la hb : Int64) : Int64 :=
  la - hb

/-- Sound upper bound of interval subtraction `[la, ha] - [lb, hb]`. -/
def iSubHi (ha lb : Int64) : Int64 :=
  ha - lb

/-- Least upper bound (`join`) lower endpoint `min(la, lb)`. -/
def iJoinLo (la lb : Int64) : Int64 :=
  min la lb

/-- Least upper bound (`join`) upper endpoint `max(ha, hb)`. -/
def iJoinHi (ha hb : Int64) : Int64 :=
  max ha hb

/-- Greatest lower bound (`meet`) lower endpoint `max(la, lb)`. -/
def iMeetLo (la lb : Int64) : Int64 :=
  max la lb

/-- Greatest lower bound (`meet`) upper endpoint `min(ha, hb)`. -/
def iMeetHi (ha hb : Int64) : Int64 :=
  min ha hb

/-- True when the meet `[la, ha] ⊓ [lb, hb]` is empty (intervals are disjoint). -/
def iMeetEmpty (la ha lb hb : Int64) : Bool :=
  iEmpty (iMeetLo la lb) (iMeetHi ha hb)

/-- Cousot widening lower endpoint: drops to `-limit` if lower bound decreased. -/
def iWidenLo (loOld loCur limit : Int64) : Int64 :=
  if loCur < loOld then -limit else loOld

/-- Cousot widening upper endpoint: rises to `limit` if upper bound increased. -/
def iWidenHi (hiOld hiCur limit : Int64) : Int64 :=
  if hiCur > hiOld then limit else hiOld

/-- Sound abstract equality check: true iff both intervals are the exact same singleton. -/
def iEqAlways (la ha lb hb : Int64) : Bool :=
  la == ha && lb == hb && la == lb

/-- Sound abstract strict less-than check: true iff every element of `a` is strictly `<` every element of `b`. -/
def iLtAlways (ha lb : Int64) : Bool :=
  ha < lb

/-- Sound abstract less-or-equal check: true iff every element of `a` is `<=` every element of `b`. -/
def iLeAlways (ha lb : Int64) : Bool :=
  ha <= lb

/-- Sound abstract disjointness check: true iff `[la, ha]` and `[lb, hb]` share no integer. -/
def iDisjoint (la ha lb hb : Int64) : Bool :=
  iMeetEmpty la ha lb hb

end proof.IntervalMath
