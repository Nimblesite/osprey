/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import positivity
import PositivityFacts

/-!
  The checker finds every type that can hand itself to a function that it stores, and names no other
  ([EFFECTS-DIV-POSITIVITY], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]). The compiler's build writes these functions
  from the `positivity.lean` that this file imports. What a type writes, takes and leads to is said here again as
  relations, with no search order, no list of what was seen and no end to the search. Trusted: Lean, the generator, the
  Rust compiler, that each map names a key once, which `BTreeMap` holds, and that `Positivity` fills the three maps from
  the program's declarations and asks with `handedPlaces` of the same maps.
-/

namespace types.PositivityProofs
open types.TypeRules types.Positivity types.PositivityFacts

/-- The names that the checker finds in a type are exactly the ones written in it.
    If this is false: a type nested in an argument or a field is overlooked, and a program that never returns passes. -/
theorem names_are_the_written_ones (ty : Ty) (name : String) : name ∈ namesIn ty ↔ Writes ty name :=
  named ty name

section
variable {written : List (String × List Ty)} {parameters : List (String × List String)} {owners : List (String × String)}

/-- With the parameters that are handed on known, the names found are exactly the ones that a type hands to its functions.
    If this is false: a type left of an arrow is overlooked, or one that is only returned counts as handed on. -/
theorem taken_follows_the_places (parameters : List (String × List String)) (places : List Place) (ty : Ty) (name : String) :
    name ∈ takenBy parameters places ty ↔ TakesBy parameters places ty name :=
  taken places ty name

/-- Every parameter that a declaration hands to a stored function, given the ones found, is among the ones found.
    If this is false: the search stops too early, and a parameter handed on through a second declaration is overlooked. -/
theorem no_handed_place_is_missing (written : List (String × List Ty)) (parameters : List (String × List String)) :
    Settled written parameters (handedPlaces written parameters) :=
  fun entry known parameter listed body declares takes => grown_closed _ _ _
    ((everyPlace_iff _).mpr ⟨entry, known, parameter, listed, rfl⟩) ((handsOn_iff _ _ _).mpr ⟨body, declares, takes⟩)

private theorem more {one two : List Place} (all : ∀ place ∈ one, place ∈ two) {ty x} (h : TakesBy parameters one ty x) :
    TakesBy parameters two ty x := by
  induction h with
  | param inside writes => exact .param inside writes
  | ret _ ih => exact .ret ih
  | arg inside _ ih => exact .arg inside ih
  | field inside _ ih => exact .field inside ih
  | variant inside _ ih => exact .variant inside ih
  | handedOn inside listed writes => exact .handedOn inside (all _ listed) writes

private theorem missing_known {places all : List Place} {place} (h : missing written parameters places all = some place) :
    place ∈ all := by
  induction all with
  | nil => simp [missing] at h
  | cons first rest ih => unfold missing at h; split at h <;> simp_all

private theorem grown_least (all places others : List Place)
    (closed : ∀ place ∈ all, handsOn written parameters others place = true → place ∈ others)
    (start : ∀ place ∈ places, place ∈ others) : ∀ place ∈ grown written parameters all places, place ∈ others := by
  fun_induction grown written parameters all places with
  | case1 => exact start
  | case2 places place found ih =>
    refine ih fun one listed => ?_
    rcases List.mem_append.mp listed with old | new
    · exact start one old
    · obtain rfl := List.mem_singleton.mp new
      refine closed one (missing_known found) ?_
      cases one with
      | place name parameter =>
        obtain ⟨body, declares, takes⟩ := (handsOn_iff _ _ _).mp (missing_some found)
        exact (handsOn_iff _ _ _).mpr ⟨body, declares, more start takes⟩

/-- Any other list of parameters that has every one handed on has all that the search found: it finds none too many.
    If this is false: a harmless generic record counts as one that hands its argument on, and a total call is refused. -/
theorem no_place_is_found_in_vain (written : List (String × List Ty)) (parameters : List (String × List String))
    (others : List Place)
    (settled : Settled written parameters others) :
    ∀ place ∈ handedPlaces written parameters, place ∈ others := by
  refine grown_least _ _ _ (fun place known hands => ?_) (by simp)
  obtain ⟨entry, inside, parameter, listed, rfl⟩ := (everyPlace_iff _).mp known
  obtain ⟨body, declares, takes⟩ := (handsOn_iff _ _ _).mp hands
  exact settled entry inside parameter listed body declares takes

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

/-- What the checker follows from some names has their declared types, and each one that a type in it leads to.
    If this is false: the search stops too early, and a cycle through one more declaration is overlooked. -/
theorem reach_goes_all_the_way (written : List (String × List Ty)) (owners : List (String × String)) (names : List String) :
    (∀ name ∈ names, owner written owners name ∈ reach written owners [] names) ∧
      ∀ one ∈ reach written owners [] names, ∀ ty ∈ declared written one, ∀ inner ∈ namesIn ty,
        owner written owners inner ∈ reach written owners [] names := by
  simp only [reach_is_what_names_lead_to]
  exact ⟨fun name inside => ⟨name, inside, .here⟩, fun one ⟨name, inside, leads⟩ ty declares inner writes =>
    ⟨name, inside, .next leads declares ((named ty inner).mp writes)⟩⟩

/-- Any other list that has all of those has every type that the checker follows: it follows none too many.
    If this is false: a type that has nothing to do with the call is held against it, and a total call is refused. -/
theorem reach_goes_no_further (written : List (String × List Ty)) (owners : List (String × String))
    (names others : List String) (start : ∀ name ∈ names, owner written owners name ∈ others)
    (closed : ∀ one ∈ others, ∀ ty ∈ declared written one, ∀ inner ∈ namesIn ty, owner written owners inner ∈ others) :
    ∀ one ∈ reach written owners [] names, one ∈ others := by
  intro one inside
  obtain ⟨name, given, leads⟩ := (reach_is_what_names_lead_to names one).mp inside
  induction leads with
  | here => exact start name given
  | next leads declares writes ih =>
    exact closed _ (ih ((reach_is_what_names_lead_to names _).mpr ⟨name, given, leads⟩)) _ declares _ ((named _ _).mpr writes)

private theorem lookup_mem {α} {entries : List (String × α)} {name value} (h : entries.lookup name = some value) :
    (name, value) ∈ entries := by
  obtain ⟨before, after, rfl, _⟩ := List.lookup_eq_some_iff.mp h; simp

private theorem lookup_none {α} {entries : List (String × α)} {name} (h : entries.lookup name = none) :
    name ∉ entries.map (·.1) := by
  intro inside
  obtain ⟨entry, known, rfl⟩ := List.mem_map.mp inside
  simpa using List.lookup_eq_none_iff.mp h entry known

/-- A declared type has the types that its own declaration writes, and any other name has none.
    If this is false: the checker judges a type by another one's declaration. -/
theorem declared_is_its_own (written : List (String × List Ty)) (name : String) :
    (name ∈ written.map (·.1) → (name, declared written name) ∈ written) ∧
      (name ∉ written.map (·.1) → declared written name = []) := by
  unfold declared
  cases h : written.lookup name with
  | some types => have := lookup_mem h; exact ⟨fun _ => this, fun no => absurd (List.mem_map_of_mem this) no⟩
  | none => exact ⟨fun yes => absurd yes (lookup_none h), fun _ => rfl⟩

/-- The same of its type parameters.
    If this is false: an argument is held against a parameter of another declaration. -/
theorem parameters_are_its_own (parameters : List (String × List String)) (name : String) :
    (name ∈ parameters.map (·.1) → (name, parametersOf parameters name) ∈ parameters) ∧
      (name ∉ parameters.map (·.1) → parametersOf parameters name = []) := by
  unfold parametersOf
  cases h : parameters.lookup name with
  | some names => have := lookup_mem h; exact ⟨fun _ => this, fun no => absurd (List.mem_map_of_mem this) no⟩
  | none => exact ⟨fun yes => absurd yes (lookup_none h), fun _ => rfl⟩

/-- A declared type stands for itself, also when a union reuses its name for a variant. A variant stands for its union, and any
    other name for itself.
    If this is false: a cycle through a variant's name is overlooked, or a type is taken for a union that reuses its name. -/
theorem owner_is_the_declaration (written : List (String × List Ty)) (owners : List (String × String)) (name : String) :
    (name ∈ written.map (·.1) → owner written owners name = name) ∧
      (name ∉ written.map (·.1) → name ∈ owners.map (·.1) → (name, owner written owners name) ∈ owners) ∧
      (name ∉ written.map (·.1) → name ∉ owners.map (·.1) → owner written owners name = name) := by
  unfold owner
  cases h : written.lookup name with
  | some types =>
    have := List.mem_map_of_mem (f := (·.1)) (lookup_mem h)
    exact ⟨fun _ => rfl, fun no => absurd this no, fun no => absurd this no⟩
  | none =>
    refine ⟨fun yes => absurd yes (lookup_none h), fun _ => ?_, fun _ => ?_⟩ <;> cases k : owners.lookup name with
    | some of => first | exact fun _ => lookup_mem k | exact fun no => absurd (List.mem_map_of_mem (f := (·.1)) (lookup_mem k)) no
    | none => first | exact fun _ => rfl | exact fun yes => absurd yes (lookup_none k)

private theorem takenIn_has (places : List Place) (names : List String) (x : String) :
    x ∈ takenIn written parameters places names ↔
      ∃ name ∈ names, ∃ ty ∈ declared written name, x ∈ takenBy parameters places ty := by
  induction names with
  | nil => simp [takenIn]
  | cons first rest ih => simp [takenIn, ih, takenAll, taken]

/-- A type can hand itself on exactly when one type that it leads to takes a type that leads back to it.
    If this is false: a type that knots itself through another one passes, or two harmless types are held against each other. -/
theorem knots_through_one_holder (written : List (String × List Ty)) (parameters : List (String × List String))
    (owners : List (String × String)) (places : List Place) (name : String) :
    knots written parameters owners places name = true ↔
      ∃ holder ∈ reach written owners [] [name], ∃ ty ∈ declared written holder, ∃ taken ∈ takenBy parameters places ty,
        owner written owners name ∈ reach written owners [] [taken] := by
  simp only [knots, List.contains_iff_mem, reach_is_what_names_lead_to (takenIn _ _ _ _), takenIn_has]
  constructor
  · rintro ⟨x, ⟨holder, inside, ty, declares, takes⟩, back⟩
    exact ⟨holder, inside, ty, declares, x, takes, (reach_is_what_names_lead_to _ _).mpr ⟨x, by simp, back⟩⟩
  · rintro ⟨holder, inside, ty, declares, x, takes, back⟩
    obtain ⟨y, one, leads⟩ := (reach_is_what_names_lead_to _ _).mp back
    obtain rfl := List.mem_singleton.mp one
    exact ⟨y, ⟨holder, inside, ty, declares, takes⟩, leads⟩

/-- A call through a stored function carries `div` exactly when one type that it takes leads back to its record or to `any`, or
    one that it names can hand itself on.
    If this is false: a call that never returns is called total, or a total call is refused. -/
theorem call_knots_through_one_type (written : List (String × List Ty)) (parameters : List (String × List String))
    (owners : List (String × String)) (places : List Place) (constructor : String) (field : Ty) :
    callKnots written parameters owners places constructor field = true ↔
      (∃ taken ∈ takenBy parameters places field, owner written owners constructor ∈ reach written owners [] [taken] ∨
        "any" ∈ reach written owners [] [taken]) ∨
      ∃ name ∈ namesIn field, knots written parameters owners places name = true := by
  have any (names : List String) : anyKnots written parameters owners places names = true ↔
      ∃ name ∈ names, knots written parameters owners places name = true := by
    induction names <;> simp_all [anyKnots]
  have through (other : String) : other ∈ reach written owners [] (takenBy parameters places field) ↔
      ∃ taken ∈ takenBy parameters places field, other ∈ reach written owners [] [taken] := by
    rw [reach_is_what_names_lead_to]
    refine exists_congr fun taken => and_congr_right fun _ => ?_
    rw [reach_is_what_names_lead_to]; simp
  unfold callKnots
  rw [Bool.or_eq_true, Bool.or_eq_true, List.contains_iff_mem, List.contains_iff_mem, any, through, through]
  constructor
  · rintro ((⟨x, takes, leads⟩ | ⟨x, takes, leads⟩) | h)
    · exact .inl ⟨x, takes, .inl leads⟩
    · exact .inl ⟨x, takes, .inr leads⟩
    · exact .inr h
  · rintro (⟨x, takes, leads | leads⟩ | h)
    · exact .inl (.inl ⟨x, takes, leads⟩)
    · exact .inl (.inr ⟨x, takes, leads⟩)
    · exact .inr h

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
