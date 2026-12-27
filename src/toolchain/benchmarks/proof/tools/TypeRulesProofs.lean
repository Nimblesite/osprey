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

mutual
private theorem mappedAny (found : UInt32 → Bool) (onVar : UInt32 → Ty) (ty : Ty) :
    anyTypeVar found (mapTypeVars onVar ty) = anyTypeVar (fun id => anyTypeVar found (onVar id)) ty := by
  cases ty <;> simp [mapTypeVars, anyTypeVar, mappedAny, mappedAnyEach, mappedAnyFields]
private theorem mappedAnyEach (found : UInt32 → Bool) (onVar : UInt32 → Ty) (types : List Ty) :
    anyOf found (mapEach onVar types) = anyOf (fun id => anyTypeVar found (onVar id)) types := by
  cases types <;> simp [mapEach, anyOf, mappedAny, mappedAnyEach]
private theorem mappedAnyFields (found : UInt32 → Bool) (onVar : UInt32 → Ty) {before : Option String} (fields : Map Ty before) :
    anyField found (mapFields onVar fields) = anyField (fun id => anyTypeVar found (onVar id)) fields := by
  cases fields <;> simp [mapFields, anyField, mappedAny, mappedAnyFields]
end

mutual
private theorem twice (first second : UInt32 → Ty) (ty : Ty) :
    mapTypeVars second (mapTypeVars first ty) = mapTypeVars (fun id => mapTypeVars second (first id)) ty := by
  cases ty <;> simp [mapTypeVars, twice, twiceEach, twiceFields]
private theorem twiceEach (first second : UInt32 → Ty) (types : List Ty) :
    mapEach second (mapEach first types) = mapEach (fun id => mapTypeVars second (first id)) types := by
  cases types <;> simp [mapEach, twice, twiceEach]
private theorem twiceFields (first second : UInt32 → Ty) {before : Option String} (fields : Map Ty before) :
    mapFields second (mapFields first fields) = mapFields (fun id => mapTypeVars second (first id)) fields := by
  cases fields <;> simp [mapFields, twice, twiceFields]
end

/-- For each variable asked about, a type that is not that variable; for the others, itself. -/
private def moved (found : UInt32 → Bool) (id : UInt32) : Ty :=
  if found id then .con "" [.var id] else .var id

/-- `onVar` leaves alone every variable that `found` does not ask about. -/
private def Keeps (found : UInt32 → Bool) (onVar : UInt32 → Ty) : Prop := ∀ id, found id = false → onVar id = .var id

mutual
private theorem kept {found : UInt32 → Bool} {onVar : UInt32 → Ty} (others : Keeps found onVar)
    (ty : Ty) (no : anyTypeVar found ty = false) : mapTypeVars onVar ty = ty := by
  cases ty <;> simp only [anyTypeVar, Bool.or_eq_false_iff] at no <;> simp only [mapTypeVars]
  case var => exact others _ no
  case con => rw [keptEach others _ no]
  case «fun» => rw [keptEach others _ no.1, kept others _ no.2]
  case record => rw [keptFields others _ no]
  case union => rw [keptEach others _ no]
private theorem keptEach {found : UInt32 → Bool} {onVar : UInt32 → Ty} (others : Keeps found onVar)
    (types : List Ty) (no : anyOf found types = false) : mapEach onVar types = types := by
  cases types with
  | nil => rfl
  | cons ty rest =>
    simp only [anyOf, Bool.or_eq_false_iff] at no
    simp only [mapEach]; rw [kept others _ no.1, keptEach others _ no.2]
private theorem keptFields {found : UInt32 → Bool} {onVar : UInt32 → Ty} (others : Keeps found onVar)
    {before : Option String} (fields : Map Ty before) (no : anyField found fields = false) : mapFields onVar fields = fields := by
  cases fields with
  | empty => rfl
  | entry name ty behind rest =>
    simp only [anyField, Bool.or_eq_false_iff] at no
    simp only [mapFields]; rw [kept others _ no.1, keptFields others _ no.2]
end

mutual
private theorem moves (found : UInt32 → Bool) (ty : Ty) (same : mapTypeVars (moved found) ty = ty) :
    anyTypeVar found ty = false := by
  cases ty <;> simp only [mapTypeVars, Ty.con.injEq, Ty.fun.injEq, Ty.record.injEq, Ty.union.injEq, true_and] at same <;>
    simp only [anyTypeVar, Bool.or_eq_false_iff]
  case var id => by_cases yes : found id <;> simp_all [moved]
  case con => exact movesEach found _ same
  case «fun» => exact ⟨movesEach found _ same.1, moves found _ same.2⟩
  case record => exact movesFields found _ same
  case union => exact movesEach found _ same
private theorem movesEach (found : UInt32 → Bool) (types : List Ty) (same : mapEach (moved found) types = types) :
    anyOf found types = false := by
  cases types with
  | nil => rfl
  | cons ty rest =>
    simp only [mapEach, List.cons.injEq] at same
    simp only [anyOf, Bool.or_eq_false_iff]; exact ⟨moves found _ same.1, movesEach found _ same.2⟩
private theorem movesFields (found : UInt32 → Bool) {before : Option String} (fields : Map Ty before)
    (same : mapFields (moved found) fields = fields) : anyField found fields = false := by
  cases fields with
  | empty => rfl
  | entry name ty behind rest =>
    simp only [mapFields, Map.entry.injEq, true_and] at same
    simp only [anyField, Bool.or_eq_false_iff]; exact ⟨moves found _ same.1, movesFields found _ (eq_of_heq same.2)⟩
end

/-- A variable asked about by `found` appears after replacing variables by `onVar` if and only if the original type
    contained some variable whose replacement mentions it.
    If this is false: substituting a type drops a variable inside a constructor, function, record, or union, or
    invents a variable that neither the type nor the replacement contained. -/
theorem mapped_mentions_iff (found : UInt32 → Bool) (onVar : UInt32 → Ty) (ty : Ty) :
    (let after := mapTypeVars onVar ty
     anyTypeVar found after = true) ↔ anyTypeVar (fun id => anyTypeVar found (onVar id)) ty = true := by
  dsimp only
  rw [mappedAny]

/-- Two replacements in a row are one: each variable gets what the first gives it, after the second.
    If this is false: a function's type depends on the order in which the checker learns what its variables stand for. -/
theorem replacements_compose (first second : UInt32 → Ty) (ty : Ty) :
    (let once := mapTypeVars first ty; mapTypeVars second once) = mapTypeVars (fun id => mapTypeVars second (first id)) ty :=
  twice first second ty

/-- `anyTypeVar` answers no exactly when no replacement of the variables asked about can change the type.
    If this is false: a type that still depends on such a variable is taken for settled and code is made for the wrong
    type, or a settled type is worked out again for every use. -/
theorem no_such_variable_iff_unchanged (found : UInt32 → Bool) (ty : Ty) :
    anyTypeVar found ty = false ↔
      ∀ onVar : UInt32 → Ty, mapTypeVars (fun id => if found id then onVar id else .var id) ty = ty :=
  ⟨fun no onVar => kept (fun id no => by simp [no]) ty no, fun all => moves found ty (all fun id => .con "" [.var id])⟩

/-- A type is closed exactly when no replacement of variables changes it.
    If this is false: the compiler makes one copy of a function whose type still depends on its caller. -/
theorem closed_iff_unchanged (ty : Ty) : hasTypeVar ty = false ↔ ∀ onVar : UInt32 → Ty, mapTypeVars onVar ty = ty := by
  simpa using no_such_variable_iff_unchanged (fun _ => true) ty

/-- The checker says that a type mentions one of the variables asked about exactly when putting another type in the place
    of those changes it.
    If this is false: a variable deep inside a type is overlooked, and code is made for a type that isn't settled. -/
theorem asked_variable_shows (found : UInt32 → Bool) (ty : Ty) :
    anyTypeVar found ty = true ↔ mapTypeVars (fun id => if found id then .con "" [.var id] else .var id) ty ≠ ty := by
  rw [← Bool.not_eq_false, no_such_variable_iff_unchanged]
  exact not_congr ⟨fun all => all _, fun one => (no_such_variable_iff_unchanged found ty).1 (moves found ty one)⟩

/-- The checker calls a type open exactly when putting another type in the place of its variables changes it.
    If this is false: the compiler makes one copy of a function whose type still depends on its caller. -/
theorem open_type_shows (ty : Ty) : hasTypeVar ty = true ↔ mapTypeVars (fun id => .con "" [.var id]) ty ≠ ty := by
  simpa using asked_variable_shows (fun _ => true) ty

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
private theorem once (found : List UInt32) (ty : Ty) (h : found.Nodup) : (varsInto found ty).Nodup := by
  cases ty <;> simp only [varsInto]
  case var one =>
    split <;> rename_i known <;> simp only [List.contains_iff_mem] at known
    · exact h
    · rw [List.nodup_append]; simp only [List.mem_singleton]
      exact ⟨h, by simp, fun a ha b hb same => known (hb ▸ same ▸ ha)⟩
  case con => exact onceEach _ _ h
  case «fun» => exact once _ _ (onceEach _ _ h)
  case record => exact onceFields _ _ h
  case union => exact onceEach _ _ h
private theorem onceEach (found : List UInt32) (types : List Ty) (h : found.Nodup) : (varsEach found types).Nodup := by
  cases types <;> simp only [varsEach]
  · exact h
  · exact onceEach _ _ (once _ _ h)
private theorem onceFields (found : List UInt32) {before : Option String} (fields : Map Ty before) (h : found.Nodup) :
    (varsFields found fields).Nodup := by
  cases fields <;> simp only [varsFields]
  · exact h
  · exact onceFields _ _ (once _ _ h)
end

/-- If this is false: a variable of a built-in's argument misses its constraint, so your editor shows no `printable` or
    `comparable` where the checker asks for one, or shows one on a variable that has none. -/
theorem listed_iff_mentioned (id : UInt32) (ty : Ty) :
    id ∈ varsOf ty ↔ anyTypeVar (· == id) ty = true := by
  unfold varsOf; rw [listed]; simp

/-- If this is false: the checker goes over one variable of a type more than once. -/
theorem each_listed_once (ty : Ty) : (varsOf ty).Nodup := once [] ty .nil

end types.TypeRulesProofs
