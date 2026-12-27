/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/-!
import positivity
import TypeFacts

/-!
  What a type writes, takes and leads to, said as relations: no search order, no list of what was seen and no end to the
  search. `PositivityProofs.lean` holds the checker's search to them. Lean can decide the ones about a single type.
-/

namespace types.PositivityFacts
open types.TypeRules types.Positivity

/-- `ty` writes the type name `name`, at any depth. -/
inductive Writes : Ty → String → Prop
  | con : Writes (.con name args) name
  | arg : ty ∈ args → Writes ty inner → Writes (.con name args) inner
  | param : ty ∈ params → Writes ty inner → Writes (.fun params ret) inner
  | ret : Writes ret inner → Writes (.fun params ret) inner
  | record : Writes (.record name fields) name
  | field : (label, ty) ∈ fields → Writes ty inner → Writes (.record name fields) inner
  | union : Writes (.union name variants) name
  | variant : ty ∈ variants → Writes ty inner → Writes (.union name variants) inner

section
variable (written : List (String × List Ty)) (parameters : List (String × List String)) (owners : List (String × String))

/-- `ty` hands a value of the type `name` to a function that is stored in it: it writes the name left of an arrow, or
    gives it as an argument to a declaration that hands that parameter on. -/
inductive Takes : Ty → String → Prop
  | param : ty ∈ params → Writes ty inner → Takes (.fun params ret) inner
  | ret : Takes ret inner → Takes (.fun params ret) inner
  | arg : ty ∈ args → Takes ty inner → Takes (.con name args) inner
  | field : (label, ty) ∈ fields → Takes ty inner → Takes (.record name fields) inner
  | variant : ty ∈ variants → Takes ty inner → Takes (.union name variants) inner
  | handedOn : (parameter, ty) ∈ (parametersOf parameters name).zip args → body ∈ declared written name →
      Takes body parameter → Writes ty inner → Takes (.con name args) inner

/-- The declared type `one` holds a value of the declared type `other`, through any number of declarations. -/
inductive Leads (one : String) : String → Prop
  | here : Leads one one
  | next : Leads one middle → ty ∈ declared written middle → Writes ty name → Leads one (owner written owners name)

/-- `Takes`, when exactly the parameters in `places` are handed on. -/
inductive TakesBy (places : List Place) : Ty → String → Prop
  | param : ty ∈ params → Writes ty inner → TakesBy places (.fun params ret) inner
  | ret : TakesBy places ret inner → TakesBy places (.fun params ret) inner
  | arg : ty ∈ args → TakesBy places ty inner → TakesBy places (.con name args) inner
  | field : (label, ty) ∈ fields → TakesBy places ty inner → TakesBy places (.record name fields) inner
  | variant : ty ∈ variants → TakesBy places ty inner → TakesBy places (.union name variants) inner
  | handedOn : (parameter, ty) ∈ (parametersOf parameters name).zip args → .place name parameter ∈ places →
      Writes ty inner → TakesBy places (.con name args) inner

/-- Every one of `places` is a parameter that its declaration hands on. -/
def Sound (places : List Place) : Prop :=
  ∀ name parameter, .place name parameter ∈ places → ∃ body ∈ declared written name, Takes written parameters body parameter

/-- Every step out of `seen` is seen or pending. -/
def Closed (seen pending : List String) : Prop :=
  ∀ one ∈ seen, ∀ ty ∈ declared written one, ∀ x, Writes ty x → owner written owners x ∈ seen ∨ x ∈ pending

/-- `places` has every parameter that a declaration hands on, when the ones in `places` are handed on. -/
def Settled (places : List Place) : Prop :=
  ∀ entry ∈ parameters, ∀ parameter ∈ entry.2, ∀ body ∈ declared written entry.1,
    TakesBy parameters places body parameter → .place entry.1 parameter ∈ places

/-- The type `name` can hand itself to a function that is stored somewhere inside it. -/
def HandsItself (name : String) : Prop :=
  ∃ holder ty taken, Leads written owners (owner written owners name) holder ∧ ty ∈ declared written holder ∧
    Takes written parameters ty taken ∧ Leads written owners (owner written owners taken) (owner written owners name)
end

mutual
theorem named (ty : Ty) (x : String) : x ∈ namesIn ty ↔ Writes ty x := by
  cases ty with
  | var id => simp only [namesIn]; exact ⟨fun h => by simp at h, fun h => by cases h⟩
  | con name args =>
    simp only [namesIn, List.singleton_append, List.mem_cons, namedEach args x]
    constructor
    · rintro (rfl | ⟨ty, inside, writes⟩)
      · exact .con
      · exact .arg inside writes
    · intro h; cases h with | con => exact .inl rfl | arg inside writes => exact .inr ⟨_, inside, writes⟩
  | «fun» params ret =>
    simp only [namesIn, List.mem_append, namedEach params x, named ret x]
    constructor
    · rintro (⟨ty, inside, writes⟩ | writes)
      · exact .param inside writes
      · exact .ret writes
    · intro h; cases h with | param inside writes => exact .inl ⟨_, inside, writes⟩ | ret writes => exact .inr writes
  | record name fields =>
    simp only [namesIn, List.singleton_append, List.mem_cons, namedFields fields x]
    constructor
    · rintro (rfl | ⟨field, inside, writes⟩)
      · exact .record
      · exact .field (label := field.1) inside writes
    · intro h; cases h with | record => exact .inl rfl | field inside writes => exact .inr ⟨_, inside, writes⟩
  | union name variants =>
    simp only [namesIn, List.singleton_append, List.mem_cons, namedEach variants x]
    constructor
    · rintro (rfl | ⟨ty, inside, writes⟩)
      · exact .union
      · exact .variant inside writes
    · intro h; cases h with | union => exact .inl rfl | variant inside writes => exact .inr ⟨_, inside, writes⟩

theorem namedEach (types : List Ty) (x : String) : x ∈ namesEach types ↔ ∃ ty ∈ types, Writes ty x := by
  cases types with
  | nil => simp [namesEach]
  | cons ty rest => simp [namesEach, named ty x, namedEach rest x]

theorem namedFields (fields : List (String × Ty)) (x : String) :
    x ∈ namesFields fields ↔ ∃ field ∈ fields, Writes field.2 x := by
  cases fields with
  | nil => simp [namesFields]
  | cons field rest => simp [namesFields, namedField field x, namedFields rest x]

theorem namedField (field : String × Ty) (x : String) : x ∈ namesField field ↔ Writes field.2 x := by
  cases field with | mk label ty => simp [namesField, named ty x]
end

mutual
/-- `Writes`, worked out without the checker's own functions. -/
def writes (name : String) (ty : Ty) : Bool :=
  match ty with
  | .var _ => false
  | .con head args => name == head || writesEach name args
  | .fun params ret => writesEach name params || writes name ret
  | .record head fields => name == head || writesFields name fields
  | .union head variants => name == head || writesEach name variants
def writesEach (name : String) (types : List Ty) : Bool :=
  match types with
  | [] => false
  | ty :: rest => writes name ty || writesEach name rest
def writesFields (name : String) (fields : List (String × Ty)) : Bool :=
  match fields with
  | [] => false
  | (_, ty) :: rest => writes name ty || writesFields name rest
end

mutual
theorem same (x : String) (ty : Ty) : writes x ty = true ↔ x ∈ namesIn ty := by
  cases ty <;> simp [writes, namesIn, same, sameEach, sameFields]
theorem sameEach (x : String) (types : List Ty) : writesEach x types = true ↔ x ∈ namesEach types := by
  cases types <;> simp [writesEach, namesEach, same, sameEach]
theorem sameFields (x : String) (fields : List (String × Ty)) : writesFields x fields = true ↔ x ∈ namesFields fields := by
  match fields with
  | [] => simp [writesFields, namesFields]
  | (_, ty) :: rest => simp [writesFields, namesFields, namesField, same, sameFields]
end

instance (ty : Ty) (x : String) : Decidable (Writes ty x) :=
  decidable_of_iff (writes x ty = true) ((same x ty).trans (named ty x))

section
variable {written : List (String × List Ty)} {parameters : List (String × List String)} {owners : List (String × String)}

theorem handed_iff (places : List Place) (declaration : String) (args : List Ty) : ∀ names x,
    x ∈ handed places declaration names args ↔
      ∃ parameter ty, (parameter, ty) ∈ names.zip args ∧ .place declaration parameter ∈ places ∧ Writes ty x := by
  induction args with
  | nil => simp [handed]
  | cons arg others ih =>
    intro names x
    cases names with
    | nil => simp [handed]
    | cons first more =>
      simp only [handed, List.mem_append, ih more x, List.zip_cons_cons, List.mem_cons, Prod.mk.injEq]
      constructor
      · rintro (h | ⟨parameter, ty, inside, rest⟩)
        · split at h
          · exact ⟨first, arg, .inl ⟨rfl, rfl⟩, by simp_all, (named arg x).mp h⟩
          · simp at h
        · exact ⟨parameter, ty, .inr inside, rest⟩
      · rintro ⟨parameter, ty, ⟨rfl, rfl⟩ | inside, listed, writes⟩
        · left; simp [listed, named, writes]
        · exact .inr ⟨parameter, ty, inside, listed, writes⟩

mutual
theorem taken (places : List Place) (ty : Ty) (x : String) :
    x ∈ takenBy parameters places ty ↔ TakesBy parameters places ty x := by
  cases ty with
  | var id => simp only [takenBy]; exact ⟨fun h => by simp at h, fun h => by cases h⟩
  | con name args =>
    simp only [takenBy, List.mem_append, handed_iff, takenAll places args x]
    constructor
    · rintro (⟨parameter, ty, inside, listed, writes⟩ | ⟨ty, inside, takes⟩)
      · exact .handedOn inside listed writes
      · exact .arg inside takes
    · intro h
      cases h with
      | handedOn inside listed writes => exact .inl ⟨_, _, inside, listed, writes⟩
      | arg inside takes => exact .inr ⟨_, inside, takes⟩
  | «fun» params ret =>
    simp only [takenBy, List.mem_append, namedEach params x, taken places ret x]
    constructor
    · rintro (⟨ty, inside, writes⟩ | takes)
      · exact .param inside writes
      · exact .ret takes
    · intro h; cases h with | param inside writes => exact .inl ⟨_, inside, writes⟩ | ret takes => exact .inr takes
  | record name fields =>
    simp only [takenBy, takenAllFields places fields x]
    constructor
    · rintro ⟨field, inside, takes⟩; exact .field (label := field.1) inside takes
    · intro h; cases h with | field inside takes => exact ⟨_, inside, takes⟩
  | union name variants =>
    simp only [takenBy, takenAll places variants x]
    constructor
    · rintro ⟨ty, inside, takes⟩; exact .variant inside takes
    · intro h; cases h with | variant inside takes => exact ⟨_, inside, takes⟩

theorem takenAll (places : List Place) (types : List Ty) (x : String) :
    x ∈ takenEach parameters places types ↔ ∃ ty ∈ types, TakesBy parameters places ty x := by
  cases types with
  | nil => simp [takenEach]
  | cons ty rest => simp [takenEach, taken places ty x, takenAll places rest x]

theorem takenAllFields (places : List Place) (fields : List (String × Ty)) (x : String) :
    x ∈ takenFields parameters places fields ↔ ∃ field ∈ fields, TakesBy parameters places field.2 x := by
  cases fields with
  | nil => simp [takenFields]
  | cons field rest => simp [takenFields, takenOne places field x, takenAllFields places rest x]

theorem takenOne (places : List Place) (field : String × Ty) (x : String) :
    x ∈ takenField parameters places field ↔ TakesBy parameters places field.2 x := by
  cases field with | mk label ty => simp [takenField, taken places ty x]
end

mutual
/-- `TakesBy`, worked out without the checker's own functions. -/
def takes (parameters : List (String × List String)) (places : List Place) (x : String) (ty : Ty) : Bool :=
  match ty with
  | .var _ => false
  | .con name args =>
    (((parametersOf parameters name).zip args).any fun (parameter, arg) => places.contains (.place name parameter) && writes x arg)
      || takesEach parameters places x args
  | .fun params ret => writesEach x params || takes parameters places x ret
  | .record _ fields => takesFields parameters places x fields
  | .union _ variants => takesEach parameters places x variants
def takesEach (parameters : List (String × List String)) (places : List Place) (x : String) (types : List Ty) : Bool :=
  match types with
  | [] => false
  | ty :: rest => takes parameters places x ty || takesEach parameters places x rest
def takesFields (parameters : List (String × List String)) (places : List Place) (x : String)
    (fields : List (String × Ty)) : Bool :=
  match fields with
  | [] => false
  | (_, ty) :: rest => takes parameters places x ty || takesFields parameters places x rest
end

mutual
theorem alike (places : List Place) (x : String) (ty : Ty) :
    takes parameters places x ty = true ↔ x ∈ takenBy parameters places ty := by
  cases ty with
  | con name args =>
    simp only [takes, takenBy, Bool.or_eq_true, List.any_eq_true, List.mem_append, handed_iff, alikeEach places x args,
      Bool.and_eq_true, List.contains_iff_mem, same, named, Prod.exists]
  | _ => simp [takes, takenBy, sameEach, alike, alikeEach, alikeFields]
theorem alikeEach (places : List Place) (x : String) (types : List Ty) :
    takesEach parameters places x types = true ↔ x ∈ takenEach parameters places types := by
  cases types <;> simp [takesEach, takenEach, alike, alikeEach]
theorem alikeFields (places : List Place) (x : String) (fields : List (String × Ty)) :
    takesFields parameters places x fields = true ↔ x ∈ takenFields parameters places fields := by
  match fields with
  | [] => simp [takesFields, takenFields]
  | (_, ty) :: rest => simp [takesFields, takenFields, takenField, alike, alikeFields]
end

instance (places : List Place) (ty : Ty) (x : String) : Decidable (TakesBy parameters places ty x) :=
  decidable_of_iff (takes parameters places x ty = true) ((alike places x ty).trans (taken places ty x))

theorem takes_of_by {places} (sound : Sound written parameters places) {ty x}
    (h : TakesBy parameters places ty x) : Takes written parameters ty x := by
  induction h with
  | param inside writes => exact .param inside writes
  | ret _ ih => exact .ret ih
  | arg inside _ ih => exact .arg inside ih
  | field inside _ ih => exact .field inside ih
  | variant inside _ ih => exact .variant inside ih
  | handedOn inside listed writes =>
    obtain ⟨body, declares, takes⟩ := sound _ _ listed
    exact .handedOn inside declares takes writes

theorem handsOn_iff (places : List Place) (name parameter : String) :
    handsOn written parameters places (.place name parameter) = true ↔
      ∃ body ∈ declared written name, TakesBy parameters places body parameter := by
  simp [handsOn, takenAll]

theorem missing_some {places all : List Place} {place} (h : missing written parameters places all = some place) :
    handsOn written parameters places place = true := by
  induction all with
  | nil => simp [missing] at h
  | cons first rest ih => unfold missing at h; split at h <;> simp_all

theorem missing_none {places all : List Place} (h : missing written parameters places all = none) :
    ∀ place ∈ all, handsOn written parameters places place = true → place ∈ places := by
  induction all with
  | nil => simp
  | cons first rest ih => unfold missing at h; split at h <;> simp_all; exact fun hands => Classical.byContradiction fun new => by simp_all

theorem grown_sound (all places : List Place) (sound : Sound written parameters places) :
    Sound written parameters (grown written parameters all places) := by
  fun_induction grown written parameters all places with
  | case1 => exact sound
  | case2 places place found ih =>
    refine ih fun name parameter listed => ?_
    rcases List.mem_append.mp listed with old | new
    · exact sound name parameter old
    · obtain rfl := List.mem_singleton.mp new
      obtain ⟨body, declares, takes⟩ := (handsOn_iff places name parameter).mp (missing_some found)
      exact ⟨body, declares, takes_of_by sound takes⟩

theorem grown_closed (all places : List Place) : ∀ place ∈ all,
    handsOn written parameters (grown written parameters all places) place = true →
      place ∈ grown written parameters all places := by
  fun_induction grown written parameters all places with
  | case1 places found => exact missing_none found
  | case2 _ _ _ ih => exact ih

theorem placesOf_iff (declaration : String) (names : List String) (place : Place) :
    place ∈ placesOf declaration names ↔ ∃ parameter ∈ names, place = .place declaration parameter := by
  induction names <;> simp_all [placesOf]

theorem everyPlace_has {name parameter : String} (h : parameter ∈ parametersOf parameters name) :
    .place name parameter ∈ everyPlace parameters := by
  unfold parametersOf at h
  split at h
  · rename_i names found
    obtain ⟨before, after, rfl, _⟩ := List.lookup_eq_some_iff.mp found
    clear found
    induction before with
    | nil => simp [everyPlace, placesOf_iff, h]
    | cons entry rest ih => simp_all [everyPlace]
  · simp at h

theorem by_of_takes {ty x} (h : Takes written parameters ty x) :
    TakesBy parameters (handedPlaces written parameters) ty x := by
  induction h with
  | param inside writes => exact .param inside writes
  | ret _ ih => exact .ret ih
  | arg inside _ ih => exact .arg inside ih
  | field inside _ ih => exact .field inside ih
  | variant inside _ ih => exact .variant inside ih
  | handedOn inside declares _ writes ih =>
    refine .handedOn inside ?_ writes
    exact grown_closed _ _ _ (everyPlace_has (List.of_mem_zip inside).1)
      ((handsOn_iff _ _ _).mpr ⟨_, declares, ih⟩)

theorem by_iff (ty : Ty) (x : String) :
    TakesBy parameters (handedPlaces written parameters) ty x ↔ Takes written parameters ty x :=
  ⟨takes_of_by (grown_sound _ _ (by intro _ _ h; simp at h)), by_of_takes⟩

theorem everyPlace_iff (place : Place) :
    place ∈ everyPlace parameters ↔ ∃ entry ∈ parameters, ∃ parameter ∈ entry.2, place = .place entry.1 parameter := by
  induction parameters with
  | nil => simp [everyPlace]
  | cons entry rest ih => simp [everyPlace, placesOf_iff, ih]
end

end types.PositivityFacts
