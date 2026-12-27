/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import positivity

/-!
  The checker finds every type that can hand itself to a function that it stores, and names no other
  ([EFFECTS-DIV-POSITIVITY], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]). The compiler's build writes these functions
  from the `positivity.lean` that this file imports. What a type writes, takes and leads to is said here again as
  relations, with no search order, no list of what was seen and no end to the search. Trusted: Lean, the generator, the
  Rust compiler, that each map names a key once, which `BTreeMap` holds, and that `Positivity` fills the three maps from
  the program's declarations and asks with `handedPlaces` of the same maps.
-/

namespace types.PositivityProofs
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

/-- `Takes`, with `places` in place of what the declarations hand on. -/
private inductive TakesBy (places : List Place) : Ty → String → Prop
  | param : ty ∈ params → Writes ty inner → TakesBy places (.fun params ret) inner
  | ret : TakesBy places ret inner → TakesBy places (.fun params ret) inner
  | arg : ty ∈ args → TakesBy places ty inner → TakesBy places (.con name args) inner
  | field : (label, ty) ∈ fields → TakesBy places ty inner → TakesBy places (.record name fields) inner
  | variant : ty ∈ variants → TakesBy places ty inner → TakesBy places (.union name variants) inner
  | handedOn : (parameter, ty) ∈ (parametersOf parameters name).zip args → .place name parameter ∈ places →
      Writes ty inner → TakesBy places (.con name args) inner

/-- Every one of `places` is a parameter that its declaration hands on. -/
private def Sound (places : List Place) : Prop :=
  ∀ name parameter, .place name parameter ∈ places → ∃ body ∈ declared written name, Takes written parameters body parameter

/-- Every step out of `seen` is seen or pending. -/
private def Closed (seen pending : List String) : Prop :=
  ∀ one ∈ seen, ∀ ty ∈ declared written one, ∀ x, Writes ty x → owner written owners x ∈ seen ∨ x ∈ pending

/-- The type `name` can hand itself to a function that is stored somewhere inside it. -/
def HandsItself (name : String) : Prop :=
  ∃ holder ty taken, Leads written owners (owner written owners name) holder ∧ ty ∈ declared written holder ∧
    Takes written parameters ty taken ∧ Leads written owners (owner written owners taken) (owner written owners name)
end

mutual
private theorem named (ty : Ty) (x : String) : x ∈ namesIn ty ↔ Writes ty x := by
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

private theorem namedEach (types : List Ty) (x : String) : x ∈ namesEach types ↔ ∃ ty ∈ types, Writes ty x := by
  cases types with
  | nil => simp [namesEach]
  | cons ty rest => simp [namesEach, named ty x, namedEach rest x]

private theorem namedFields (fields : List (String × Ty)) (x : String) :
    x ∈ namesFields fields ↔ ∃ field ∈ fields, Writes field.2 x := by
  cases fields with
  | nil => simp [namesFields]
  | cons field rest => simp [namesFields, namedField field x, namedFields rest x]

private theorem namedField (field : String × Ty) (x : String) : x ∈ namesField field ↔ Writes field.2 x := by
  cases field with | mk label ty => simp [namesField, named ty x]
end

/-- The names that the checker finds in a type are exactly the ones written in it.
    If this is false: a type nested in an argument or a field is overlooked, and a program that never returns passes. -/
theorem names_are_the_written_ones (ty : Ty) (name : String) : name ∈ namesIn ty ↔ Writes ty name :=
  named ty name

section
variable {written : List (String × List Ty)} {parameters : List (String × List String)} {owners : List (String × String)}

private theorem handed_iff (places : List Place) (declaration : String) (args : List Ty) : ∀ names x,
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
private theorem taken (places : List Place) (ty : Ty) (x : String) :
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

private theorem takenAll (places : List Place) (types : List Ty) (x : String) :
    x ∈ takenEach parameters places types ↔ ∃ ty ∈ types, TakesBy parameters places ty x := by
  cases types with
  | nil => simp [takenEach]
  | cons ty rest => simp [takenEach, taken places ty x, takenAll places rest x]

private theorem takenAllFields (places : List Place) (fields : List (String × Ty)) (x : String) :
    x ∈ takenFields parameters places fields ↔ ∃ field ∈ fields, TakesBy parameters places field.2 x := by
  cases fields with
  | nil => simp [takenFields]
  | cons field rest => simp [takenFields, takenOne places field x, takenAllFields places rest x]

private theorem takenOne (places : List Place) (field : String × Ty) (x : String) :
    x ∈ takenField parameters places field ↔ TakesBy parameters places field.2 x := by
  cases field with | mk label ty => simp [takenField, taken places ty x]
end

private theorem takes_of_by {places} (sound : Sound written parameters places) {ty x}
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

private theorem handsOn_iff (places : List Place) (name parameter : String) :
    handsOn written parameters places (.place name parameter) = true ↔
      ∃ body ∈ declared written name, TakesBy parameters places body parameter := by
  simp [handsOn, takenAll]

private theorem missing_some {places all : List Place} {place} (h : missing written parameters places all = some place) :
    handsOn written parameters places place = true := by
  induction all with
  | nil => simp [missing] at h
  | cons first rest ih => unfold missing at h; split at h <;> simp_all

private theorem missing_none {places all : List Place} (h : missing written parameters places all = none) :
    ∀ place ∈ all, handsOn written parameters places place = true → place ∈ places := by
  induction all with
  | nil => simp
  | cons first rest ih => unfold missing at h; split at h <;> simp_all; exact fun hands => Classical.byContradiction fun new => by simp_all

private theorem grown_sound (all places : List Place) (sound : Sound written parameters places) :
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

private theorem grown_closed (all places : List Place) : ∀ place ∈ all,
    handsOn written parameters (grown written parameters all places) place = true →
      place ∈ grown written parameters all places := by
  fun_induction grown written parameters all places with
  | case1 places found => exact missing_none found
  | case2 _ _ _ ih => exact ih

private theorem placesOf_iff (declaration : String) (names : List String) (place : Place) :
    place ∈ placesOf declaration names ↔ ∃ parameter ∈ names, place = .place declaration parameter := by
  induction names <;> simp_all [placesOf]

private theorem everyPlace_has {name parameter : String} (h : parameter ∈ parametersOf parameters name) :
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

private theorem by_of_takes {ty x} (h : Takes written parameters ty x) :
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

private theorem by_iff (ty : Ty) (x : String) :
    TakesBy parameters (handedPlaces written parameters) ty x ↔ Takes written parameters ty x :=
  ⟨takes_of_by (grown_sound _ _ (by intro _ _ h; simp at h)), by_of_takes⟩

/-- The names that the checker says a type hands to its stored functions are exactly the ones it does hand over, through
    any number of generic declarations, also ones that name each other or themselves with their parameters swapped.
    If this is false: a generic record that passes its argument on is overlooked, and a program that never returns passes. -/
theorem taken_are_the_handed_ones (ty : Ty) (name : String) :
    name ∈ takenBy parameters (handedPlaces written parameters) ty ↔ Takes written parameters ty name :=
  (taken _ ty name).trans (by_iff ty name)

private theorem leads_trans {a b c} (one : Leads written owners a b) (two : Leads written owners b c) :
    Leads written owners a c := by
  induction two with
  | here => exact one
  | next _ inside writes ih => exact .next ih inside writes

private theorem reach_spec (seen pending : List String) (closed : Closed written owners seen pending) (x : String) :
    x ∈ reach written owners seen pending ↔
      x ∈ seen ∨ ∃ name ∈ pending, Leads written owners (owner written owners name) x := by
  fun_induction reach written owners seen pending with
  | case1 => simp
  | case2 seen name rest own known ih =>
    have known : own ∈ seen := by simpa using known
    have closed' : Closed written owners seen rest := by
      intro one inside ty declares y writes
      rcases closed one inside ty declares y writes with h | h
      · exact .inl h
      · rcases List.mem_cons.mp h with rfl | h
        · exact .inl known
        · exact .inr h
    rw [ih closed']
    constructor
    · rintro (h | ⟨n, inside, leads⟩)
      · exact .inl h
      · exact .inr ⟨n, List.mem_cons_of_mem _ inside, leads⟩
    · rintro (h | ⟨n, inside, leads⟩)
      · exact .inl h
      · rcases List.mem_cons.mp inside with rfl | inside
        · clear ih inside
          have inside_or : ∀ z, Leads written owners own z →
              z ∈ seen ∨ ∃ name ∈ rest, Leads written owners (owner written owners name) z := by
            intro z leads
            induction leads with
            | here => exact .inl known
            | next _ declares writes ih =>
              rcases ih with h | ⟨n, inside, leads⟩
              · rcases closed' _ h _ declares _ writes with h | h
                · exact .inl h
                · exact .inr ⟨_, h, .here⟩
              · exact .inr ⟨n, inside, .next leads declares writes⟩
          exact inside_or x leads
        · exact .inr ⟨n, inside, leads⟩
  | case3 seen name rest own fresh ih =>
    have closed' : Closed written owners (seen ++ [own]) (rest ++ namesEach (declared written own)) := by
      intro one inside ty declares y writes
      rcases List.mem_append.mp inside with old | new
      · rcases closed one old ty declares y writes with h | h
        · exact .inl (List.mem_append_left _ h)
        · rcases List.mem_cons.mp h with rfl | h
          · exact .inl (by simp [own])
          · exact .inr (List.mem_append_left _ h)
      · obtain rfl := List.mem_singleton.mp new
        exact .inr (List.mem_append_right _ ((namedEach _ y).mpr ⟨ty, declares, writes⟩))
    rw [ih closed']
    constructor
    · rintro (h | ⟨n, inside, leads⟩)
      · rcases List.mem_append.mp h with h | h
        · exact .inl h
        · obtain rfl := List.mem_singleton.mp h
          exact .inr ⟨name, List.mem_cons_self, .here⟩
      · rcases List.mem_append.mp inside with inside | inside
        · exact .inr ⟨n, List.mem_cons_of_mem _ inside, leads⟩
        · obtain ⟨ty, declares, writes⟩ := (namedEach _ n).mp inside
          exact .inr ⟨name, List.mem_cons_self, leads_trans (.next .here declares writes) leads⟩
    · rintro (h | ⟨n, inside, leads⟩)
      · exact .inl (List.mem_append_left _ h)
      · rcases List.mem_cons.mp inside with rfl | inside
        · clear ih inside
          have inside_or : ∀ z, Leads written owners own z → z ∈ seen ++ [own] ∨
              ∃ name ∈ rest ++ namesEach (declared written own), Leads written owners (owner written owners name) z := by
            intro z leads
            induction leads with
            | here => exact .inl (by simp)
            | next _ declares writes ih =>
              rcases ih with h | ⟨n, inside, leads⟩
              · rcases closed' _ h _ declares _ writes with h | h
                · exact .inl h
                · exact .inr ⟨_, h, .here⟩
              · exact .inr ⟨n, inside, .next leads declares writes⟩
          exact inside_or x leads
        · exact .inr ⟨n, List.mem_append_left _ inside, leads⟩

/-- The types that the checker follows from some names are exactly the ones that those lead to.
    If this is false: a cycle through one more declaration hides a type that can hand itself on, or a safe type is refused. -/
theorem reach_is_what_names_lead_to (names : List String) (other : String) :
    other ∈ reach written owners [] names ↔ ∃ name ∈ names, Leads written owners (owner written owners name) other := by
  simpa using reach_spec (written := written) (owners := owners) [] names (by intro _ h; simp at h) other

private theorem takenIn_iff (names : List String) (x : String) :
    x ∈ takenIn written parameters (handedPlaces written parameters) names ↔
      ∃ name ∈ names, ∃ ty ∈ declared written name, Takes written parameters ty x := by
  induction names with
  | nil => simp [takenIn]
  | cons first rest ih => simp [takenIn, ih, takenAll, by_iff]

/-- The checker says that a type can hand itself to a function that it stores exactly when it can.
    If this is false: `fn run(k) = k.step(k)` is called pure and total and never returns, or a harmless type carries `div`. -/
theorem knots_iff_hands_itself (name : String) :
    knots written parameters owners (handedPlaces written parameters) name = true ↔
      HandsItself written parameters owners name := by
  simp only [knots, List.contains_iff_mem, reach_is_what_names_lead_to, takenIn_iff, List.mem_singleton, HandsItself]
  constructor
  · rintro ⟨taken, ⟨holder, ⟨_, rfl, leads⟩, ty, declares, takes⟩, back⟩
    exact ⟨holder, ty, taken, leads, declares, takes, back⟩
  · rintro ⟨holder, ty, taken, leads, declares, takes, back⟩
    exact ⟨taken, ⟨holder, ⟨_, rfl, leads⟩, ty, declares, takes⟩, back⟩

private theorem anyKnots_iff (places : List Place) (names : List String) :
    anyKnots written parameters owners places names = true ↔
      ∃ name ∈ names, knots written parameters owners places name = true := by
  induction names <;> simp_all [anyKnots]

/-- A call through a stored function carries `div` exactly when its type takes something that leads back to the record or
    to `any`, or names a type that can hand itself on.
    If this is false: a call that can come back to itself for ever is called total, or a call that cannot is refused. -/
theorem call_knots_iff (constructor : String) (field : Ty) :
    callKnots written parameters owners (handedPlaces written parameters) constructor field = true ↔
      (∃ taken, Takes written parameters field taken ∧
        (Leads written owners (owner written owners taken) (owner written owners constructor) ∨
          Leads written owners (owner written owners taken) "any")) ∨
      ∃ name, Writes field name ∧ HandsItself written parameters owners name := by
  simp only [callKnots, Bool.or_eq_true, List.contains_iff_mem, reach_is_what_names_lead_to, anyKnots_iff,
    knots_iff_hands_itself, taken_are_the_handed_ones, named]
  constructor
  · rintro ((⟨t, takes, leads⟩ | ⟨t, takes, leads⟩) | ⟨n, writes, hands⟩)
    · exact .inl ⟨t, takes, .inl leads⟩
    · exact .inl ⟨t, takes, .inr leads⟩
    · exact .inr ⟨n, writes, hands⟩
  · rintro (⟨t, takes, leads | leads⟩ | ⟨n, writes, hands⟩)
    · exact .inl (.inl ⟨t, takes, leads⟩)
    · exact .inl (.inr ⟨t, takes, leads⟩)
    · exact .inr ⟨n, writes, hands⟩
end

end types.PositivityProofs
