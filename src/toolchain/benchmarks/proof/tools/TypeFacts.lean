import type_rules

/-! Lean can decide whether two of the checker's types are the same, so a claim about types can be tried on broken code. -/

namespace types.TypeFacts
open types.TypeRules

mutual
def sameType (a b : Ty) : Decidable (a = b) :=
  match a, b with
  | .var one, .var two => decidable_of_iff (one = two) (by simp)
  | .con one args, .con two others =>
    have := sameTypes args others
    decidable_of_iff (one = two ∧ args = others) (by simp)
  | .fun params ret, .fun others last =>
    have := sameTypes params others
    have := sameType ret last
    decidable_of_iff (params = others ∧ ret = last) (by simp)
  | .record one fields, .record two others =>
    have := sameFields fields others
    decidable_of_iff (one = two ∧ fields = others) (by simp)
  | .union one variants, .union two others =>
    have := sameTypes variants others
    decidable_of_iff (one = two ∧ variants = others) (by simp)
  | .var _, .con .. | .var _, .fun .. | .var _, .record .. | .var _, .union ..
  | .con .., .var _ | .con .., .fun .. | .con .., .record .. | .con .., .union ..
  | .fun .., .var _ | .fun .., .con .. | .fun .., .record .. | .fun .., .union ..
  | .record .., .var _ | .record .., .con .. | .record .., .fun .. | .record .., .union ..
  | .union .., .var _ | .union .., .con .. | .union .., .fun .. | .union .., .record .. => .isFalse nofun

def sameTypes (a b : List Ty) : Decidable (a = b) :=
  match a, b with
  | [], [] => .isTrue rfl
  | [], _ :: _ | _ :: _, [] => .isFalse nofun
  | one :: rest, two :: others =>
    have := sameType one two
    have := sameTypes rest others
    decidable_of_iff (one = two ∧ rest = others) (by simp)

def sameFields {before : Option String} (a b : Map Ty before) : Decidable (a = b) :=
  match a, b with
  | .empty, .empty => .isTrue rfl
  | .empty, .entry .. | .entry .., .empty => .isFalse nofun
  | .entry label one _ rest, .entry other two _ others =>
    if same : label = other then by
      subst same
      have := sameType one two
      have := sameFields rest others
      exact decidable_of_iff (one = two ∧ rest = others) (by simp)
    else .isFalse (by simp [same])
end

instance : DecidableEq Ty := sameType

end types.TypeFacts
