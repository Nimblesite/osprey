/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import type_rules
import TypeFacts

/-!
  What the checker's walks over a type do, for every type ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]). The compiler's
  build writes `Type`, `map_type_vars`, `any_type_var`, `has_type_var` and `vars_of` from the `type_rules.lean` that this
  file imports. Trusted: Lean, the generator, the Rust compiler, that a caller's closure answers the same each time it is
  asked, and that `Map` is what
  `BTreeMap<String, _>` is: both hold their names in rising order and each once ([MATH-CODE-TREE-MAP]), and Lean and Rust
  put two texts in the same order.
-/

namespace types.TypeRulesProofs
open types.TypeRules

/-! ## A type, written out

The theorems compare the walks with the type written out as one line of marks, where a variable is one mark. Nothing here
uses the checker's own functions. -/

/-- One mark of a type written out. -/
inductive Mark where
  | var (id : UInt32)
  | con (name : String)
  | record (name : String)
  | union (name : String)
  | field (name : String)
  | «fun»
  | arrow
  | close
deriving DecidableEq

mutual
/-- `ty` written out: `Pair<t1, t2>` is `con Pair`, `var 1`, `var 2`, `close`. No two types are written the same. -/
def line (ty : Ty) : List Mark :=
  match ty with
  | .var id => [.var id]
  | .con name args => .con name :: (lineEach args ++ [.close])
  | .fun params ret => .fun :: (lineEach params ++ .arrow :: line ret)
  | .record name fields => .record name :: (lineFields fields ++ [.close])
  | .union name variants => .union name :: (lineEach variants ++ [.close])
def lineEach (types : List Ty) : List Mark :=
  match types with
  | [] => []
  | ty :: rest => line ty ++ lineEach rest
def lineFields {before : Option String} (fields : Map Ty before) : List Mark :=
  match fields with
  | .empty => []
  | .entry name ty _ rest => .field name :: (line ty ++ lineFields rest)
end

/-- The variables among some marks, from left to right. -/
def among (marks : List Mark) : List UInt32 :=
  marks.filterMap fun
    | .var id => some id
    | _ => none

/-- The variables that `ty` writes, from left to right. -/
def written (ty : Ty) : List UInt32 := among (line ty)

/-- What stands in a mark's place once every variable gives way to its replacement. -/
def replaced (onVar : UInt32 → Ty) (mark : Mark) : List Mark :=
  match mark with
  | .var id => line (onVar id)
  | other => [other]

/-- A mark that no type begins with. -/
private def Ends (mark : Mark) : Prop := mark = .arrow ∨ mark = .close

private theorem line_begins (ty : Ty) : ∃ mark rest, line ty = mark :: rest ∧ ¬ Ends mark := by
  cases ty <;> exact ⟨_, _, by simp only [line]; rfl, by simp [Ends]⟩

mutual
private theorem line_tells (a b : Ty) (s t : List Mark) (same : line a ++ s = line b ++ t) : a = b ∧ s = t := by
  cases a <;> cases b <;> simp only [line, List.cons_append, List.append_assoc, List.nil_append, List.cons.injEq,
    Mark.var.injEq, Mark.con.injEq, Mark.record.injEq, Mark.union.injEq, reduceCtorEq, false_and, true_and] at same
  case var => exact ⟨by rw [same.1], same.2⟩
  case con =>
    obtain ⟨args, _, rest⟩ := lineEach_tells _ _ _ _ (.inr rfl) (.inr rfl) _ _ same.2
    exact ⟨by rw [same.1, args], rest⟩
  case «fun» =>
    obtain ⟨params, _, rest⟩ := lineEach_tells _ _ _ _ (.inl rfl) (.inl rfl) _ _ same
    obtain ⟨ret, rest⟩ := line_tells _ _ _ _ rest
    exact ⟨by rw [params, ret], rest⟩
  case record =>
    obtain ⟨fields, rest⟩ := lineFields_tells _ _ _ _ same.2
    exact ⟨by rw [same.1, fields], rest⟩
  case union =>
    obtain ⟨variants, _, rest⟩ := lineEach_tells _ _ _ _ (.inr rfl) (.inr rfl) _ _ same.2
    exact ⟨by rw [same.1, variants], rest⟩
private theorem lineEach_tells (a b : List Ty) (m n : Mark) (stop : Ends m) (halt : Ends n) (s t : List Mark)
    (same : lineEach a ++ m :: s = lineEach b ++ n :: t) : a = b ∧ m = n ∧ s = t := by
  cases a with
  | nil =>
    cases b with
    | nil => simpa [lineEach] using same
    | cons ty rest =>
      obtain ⟨mark, more, begins, other⟩ := line_begins ty
      simp only [lineEach, begins, List.nil_append, List.cons_append, List.cons.injEq] at same
      exact (other (same.1 ▸ stop)).elim
  | cons ty rest =>
    cases b with
    | nil =>
      obtain ⟨mark, more, begins, other⟩ := line_begins ty
      simp only [lineEach, begins, List.nil_append, List.cons_append, List.cons.injEq] at same
      exact (other (same.1 ▸ halt)).elim
    | cons two others =>
      simp only [lineEach, List.append_assoc] at same
      obtain ⟨first, same⟩ := line_tells _ _ _ _ same
      obtain ⟨more, marks, last⟩ := lineEach_tells _ _ _ _ stop halt _ _ same
      exact ⟨by rw [first, more], marks, last⟩
private theorem lineFields_tells {before : Option String} (a b : Map Ty before) (s t : List Mark)
    (same : lineFields a ++ .close :: s = lineFields b ++ .close :: t) : a = b ∧ s = t := by
  cases a with
  | empty =>
    cases b with
    | empty => simpa [lineFields] using same
    | entry => simp [lineFields] at same
  | entry name ty behind rest =>
    cases b with
    | empty => simp [lineFields] at same
    | entry label two after others =>
      simp only [lineFields, List.cons_append, List.append_assoc, List.cons.injEq, Mark.field.injEq] at same
      obtain ⟨rfl, same⟩ := same
      obtain ⟨first, more⟩ := line_tells _ _ _ _ same
      subst first
      obtain ⟨others, last⟩ := lineFields_tells _ _ _ _ more
      subst others
      exact ⟨rfl, last⟩
end

mutual
private theorem lined (onVar : UInt32 → Ty) (ty : Ty) : line (mapTypeVars onVar ty) = (line ty).flatMap (replaced onVar) := by
  cases ty <;> simp [mapTypeVars, line, replaced, lined, linedEach, linedFields]
private theorem linedEach (onVar : UInt32 → Ty) (types : List Ty) :
    lineEach (mapEach onVar types) = (lineEach types).flatMap (replaced onVar) := by
  cases types <;> simp [mapEach, lineEach, lined, linedEach]
private theorem linedFields (onVar : UInt32 → Ty) {before : Option String} (fields : Map Ty before) :
    lineFields (mapFields onVar fields) = (lineFields fields).flatMap (replaced onVar) := by
  cases fields <;> simp [mapFields, lineFields, replaced, lined, linedFields]
end

/-- A replacement makes exactly one type of `ty`: the one written as `ty` is, but with each variable's replacement written in
    its place and every other mark left as it was.
    If this is false: a variable deep inside a type keeps standing once the checker knows what it is, or a name, a field or an
    argument of the type is lost, and code is made for the wrong type. -/
theorem replaced_where_written (onVar : UInt32 → Ty) (ty new : Ty) :
    mapTypeVars onVar ty = new ↔ line new = (line ty).flatMap (replaced onVar) := by
  rw [← lined]
  exact ⟨fun same => by rw [same], fun same => (line_tells _ _ [] [] (by simpa using same.symm)).1⟩

mutual
private theorem found_written (found : UInt32 → Bool) (ty : Ty) : anyTypeVar found ty = (among (line ty)).any found := by
  cases ty <;> simp [anyTypeVar, line, among, found_written, found_each, found_fields, List.filterMap_append]
private theorem found_each (found : UInt32 → Bool) (types : List Ty) :
    anyOf found types = (among (lineEach types)).any found := by
  cases types <;> simp [anyOf, lineEach, among, found_written, found_each, List.filterMap_append]
private theorem found_fields (found : UInt32 → Bool) {before : Option String} (fields : Map Ty before) :
    anyField found fields = (among (lineFields fields)).any found := by
  cases fields <;> simp [anyField, lineFields, among, found_written, found_fields, List.filterMap_append]
end

/-- The checker says that a type mentions one of the variables asked about exactly when one of them is written in it.
    If this is false: a variable deep inside a type is overlooked, and code is made for a type that isn't settled, or a
    settled type is worked out again for every use. -/
theorem found_iff_written (found : UInt32 → Bool) (ty : Ty) :
    anyTypeVar found ty = true ↔ ∃ id ∈ written ty, found id = true := by
  rw [found_written]; exact List.any_eq_true

/-- The checker calls a type open exactly when a variable is written in it.
    If this is false: the compiler makes one copy of a function whose type still depends on its caller. -/
theorem open_iff_written (ty : Ty) : hasTypeVar ty = true ↔ written ty ≠ [] := by
  unfold hasTypeVar
  rw [found_iff_written, List.ne_nil_iff_exists_cons]
  cases written ty <;> simp

mutual
private theorem listed (id : UInt32) (found : List UInt32) (ty : Ty) :
    id ∈ varsInto found ty ↔ id ∈ found ∨ anyTypeVar (· == id) ty = true := by
  cases ty <;> simp only [varsInto, anyTypeVar, Bool.or_eq_true]
  case var one =>
    split <;> rename_i known <;> simp only [List.contains_iff_mem] at known
    · constructor
      · exact .inl
      · rintro (h | h)
        · exact h
        · exact (beq_iff_eq.1 h) ▸ known
    · simp only [List.mem_append, List.mem_singleton, beq_iff_eq]; exact or_congr_right eq_comm
  case con => exact listedEach ..
  case «fun» => rw [listed, listedEach, or_assoc]
  case record => exact listedFields ..
  case union => exact listedEach ..
private theorem listedEach (id : UInt32) (found : List UInt32) (types : List Ty) :
    id ∈ varsEach found types ↔ id ∈ found ∨ anyOf (· == id) types = true := by
  cases types <;> simp only [varsEach, anyOf, Bool.or_eq_true]
  · simp
  · rw [listedEach, listed, or_assoc]
private theorem listedFields (id : UInt32) (found : List UInt32) {before : Option String} (fields : Map Ty before) :
    id ∈ varsFields found fields ↔ id ∈ found ∨ anyField (· == id) fields = true := by
  cases fields <;> simp only [varsFields, anyField, Bool.or_eq_true]
  · simp
  · rw [listedFields, listed, or_assoc]
end

mutual
private theorem once (found : List UInt32) (ty : Ty) (start : found.Nodup) : (varsInto found ty).Nodup := by
  cases ty <;> simp only [varsInto]
  case var one =>
    split <;> rename_i known
    · exact start
    · simp only [List.contains_iff_mem] at known
      exact List.nodup_append.mpr ⟨start, by simp, by rintro a inside b last rfl; simp_all⟩
  case con => exact onceEach _ _ start
  case «fun» => exact once _ _ (onceEach _ _ start)
  case record => exact onceFields _ _ start
  case union => exact onceEach _ _ start
private theorem onceEach (found : List UInt32) (types : List Ty) (start : found.Nodup) : (varsEach found types).Nodup := by
  cases types <;> simp only [varsEach]
  · exact start
  · exact onceEach _ _ (once _ _ start)
private theorem onceFields (found : List UInt32) {before : Option String} (fields : Map Ty before) (start : found.Nodup) :
    (varsFields found fields).Nodup := by
  cases fields <;> simp only [varsFields]
  · exact start
  · exact onceFields _ _ (once _ _ start)
end

/-- The checker lists exactly the variables that are written in a type, each of them once.
    If this is false: a variable of a built-in's argument misses its constraint, so your editor shows no `printable` or
    `comparable` where the checker asks for one, or shows one twice or on a variable that has none. -/
theorem listed_iff_written (ty : Ty) : (∀ id, id ∈ varsOf ty ↔ id ∈ written ty) ∧ (varsOf ty).Nodup := by
  refine ⟨fun id => ?_, once [] ty List.nodup_nil⟩
  unfold varsOf
  rw [listed, found_iff_written]; simp

end types.TypeRulesProofs
