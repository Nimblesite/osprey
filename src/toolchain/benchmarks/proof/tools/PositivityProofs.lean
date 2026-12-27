/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import positivity
import PositivityFacts

/-!
  The checker finds every type that can hand itself to a function that it stores, and names no other
  ([EFFECTS-DIV-POSITIVITY], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]). The compiler's build writes these functions
  from the `positivity.lean` that this file imports. What a type writes, takes and leads to is said here again as
  relations, with no search order, no list of what was seen and no end to the search. Trusted: Lean, the generator, the
  Rust compiler, that `Map` is what
  `BTreeMap<String, _>` is: both hold their names in rising order and each once ([MATH-CODE-TREE-MAP]), and Lean and Rust
  put two texts in the same order, and that `Positivity` fills the three maps from the program's
  declarations and asks with `handedPlaces` of the same maps.
-/

namespace types.PositivityProofs
open types.TypeRules types.Positivity types.PositivityFacts

/-- The names that the checker finds in a type are exactly the ones written in it.
    If this is false: a type nested in an argument or a field is overlooked, and a program that never returns passes. -/
theorem names_are_the_written_ones (ty : Ty) (name : String) : name ∈ namesIn ty ↔ Writes ty name :=
  named ty name

section
variable {written : Map (List Ty) none} {parameters : Map (List String) none} {owners : Map String none}

/-- With the parameters that are handed on known, the names found are exactly the ones that a type hands to its functions.
    If this is false: a type left of an arrow is overlooked, or one that is only returned counts as handed on. -/
theorem taken_follows_the_places (parameters : Map (List String) none) (places : List Place) (ty : Ty) (name : String) :
    name ∈ takenBy parameters places ty ↔ TakesBy parameters places ty name :=
  taken places ty name

private theorem parameter_known {name parameter : String} (h : .place name parameter ∈ everyPlace parameters) :
    parameter ∈ parametersOf parameters name := by
  obtain ⟨entry, known, listed, inside, same⟩ := (everyPlace_iff ..).mp h
  obtain ⟨rfl, rfl⟩ := Place.place.inj same
  obtain ⟨before, after, split⟩ := List.append_of_mem known
  have rise := split ▸ parameters.names_rise
  have found : parameters.lookup entry.1 = some entry.2 := List.lookup_eq_some_iff.mpr ⟨before, after, split, fun other earlier => by
    have := (List.pairwise_append.mp rise).2.2 other earlier entry List.mem_cons_self
    simpa using fun (same : entry.1 = other.1) => String.lt_irrefl _ (same ▸ this)⟩
  simpa [parametersOf, found] using inside

private theorem missing_known {places all : List Place} {place} (h : missing written parameters places all = some place) :
    place ∈ all := by
  induction all with
  | nil => simp [missing] at h
  | cons first rest ih => unfold missing at h; split at h <;> simp_all

private theorem grown_known (all places : List Place) (start : ∀ place ∈ places, place ∈ all) :
    ∀ place ∈ grown written parameters all places, place ∈ all := by
  fun_induction grown written parameters all places with
  | case1 => exact start
  | case2 places place found ih =>
    exact ih fun one inside => (List.mem_append.mp inside).elim (start one) fun last =>
      List.mem_singleton.mp last ▸ missing_known found

/-- The search finds a parameter exactly when its declaration has it and hands it to a stored function, through any number of
    declarations: none is missing and none is there in vain.
    If this is false: a parameter handed on through a second declaration is overlooked and a program that never returns passes,
    or a harmless generic record counts as one that hands its argument on and a total call is refused. -/
theorem places_are_the_handed_ones (written : Map (List Ty) none) (parameters : Map (List String) none)
    (name parameter : String) :
    .place name parameter ∈ handedPlaces written parameters ↔
      parameter ∈ parametersOf parameters name ∧ ∃ body ∈ declared written name, Takes written parameters body parameter :=
  ⟨fun found => ⟨parameter_known (grown_known _ [] (by simp) _ found), handed_sound _ _ found⟩,
   fun ⟨listed, body, declares, takes⟩ => grown_closed _ _ _ (everyPlace_has listed)
    ((handsOn_iff _ _ _).mpr ⟨body, declares, (by_iff body parameter).mpr takes⟩)⟩

/-- The names that the checker says a type hands to its stored functions are exactly the ones it does hand over, through
    any number of generic declarations, also ones that name each other or themselves with their parameters swapped.
    If this is false: a generic record that passes its argument on is overlooked, and a program that never returns passes. -/
theorem taken_are_the_handed_ones (ty : Ty) (name : String) :
    (let places := handedPlaces written parameters; name ∈ takenBy parameters places ty) ↔
      Takes written parameters ty name :=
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

private theorem lookup_none {α} {map : Map α none} {name} (h : map.lookup name = none) :
    name ∉ map.entries.map (·.1) := by
  intro inside
  obtain ⟨entry, known, rfl⟩ := List.mem_map.mp inside
  simpa using List.lookup_eq_none_iff.mp h entry known

/-- A declared type has the types that its own declaration writes, and any other name has none.
    If this is false: the checker judges a type by another one's declaration. -/
theorem declared_is_its_own (written : Map (List Ty) none) (name : String) :
    (name ∈ written.entries.map (·.1) → (name, declared written name) ∈ written.entries) ∧
      (name ∉ written.entries.map (·.1) → declared written name = []) := by
  unfold declared
  cases h : written.lookup name with
  | some types => have := lookup_mem h; exact ⟨fun _ => this, fun no => absurd (List.mem_map_of_mem this) no⟩
  | none => exact ⟨fun yes => absurd yes (lookup_none h), fun _ => rfl⟩

/-- The same of its type parameters.
    If this is false: an argument is held against a parameter of another declaration. -/
theorem parameters_are_its_own (parameters : Map (List String) none) (name : String) :
    (name ∈ parameters.entries.map (·.1) → (name, parametersOf parameters name) ∈ parameters.entries) ∧
      (name ∉ parameters.entries.map (·.1) → parametersOf parameters name = []) := by
  unfold parametersOf
  cases h : parameters.lookup name with
  | some names => have := lookup_mem h; exact ⟨fun _ => this, fun no => absurd (List.mem_map_of_mem this) no⟩
  | none => exact ⟨fun yes => absurd yes (lookup_none h), fun _ => rfl⟩

/-- A declared type stands for itself, also when a union reuses its name for a variant. A variant stands for its union, and any
    other name for itself.
    If this is false: a cycle through a variant's name is overlooked, or a type is taken for a union that reuses its name. -/
theorem owner_is_the_declaration (written : Map (List Ty) none) (owners : Map String none) (name : String) :
    (name ∈ written.entries.map (·.1) → owner written owners name = name) ∧
      (name ∉ written.entries.map (·.1) → name ∈ owners.entries.map (·.1) → (name, owner written owners name) ∈ owners.entries) ∧
      (name ∉ written.entries.map (·.1) → name ∉ owners.entries.map (·.1) → owner written owners name = name) := by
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
theorem knots_through_one_holder (written : Map (List Ty) none) (parameters : Map (List String) none)
    (owners : Map String none) (places : List Place) (name : String) :
    knots written parameters owners places name = true ↔
      ∃ holder ∈ reach written owners [] [name], ∃ ty ∈ declared written holder, ∃ taken ∈ takenBy parameters places ty,
        owner written owners name ∈ reach written owners [] [taken] := by
  have reach_empty (names : List String) (other : String) :
      other ∈ reach written owners [] names ↔ ∃ n ∈ names, Leads written owners (owner written owners n) other := by
    simpa using reach_spec (written := written) (owners := owners) [] names (by intro _ h; simp at h) other
  simp only [knots, List.contains_iff_mem, reach_empty (takenIn _ _ _ _), takenIn_has]
  constructor
  · rintro ⟨x, ⟨holder, inside, ty, declares, takes⟩, back⟩
    exact ⟨holder, inside, ty, declares, x, takes, (reach_empty _ _).mpr ⟨x, by simp, back⟩⟩
  · rintro ⟨holder, inside, ty, declares, x, takes, back⟩
    obtain ⟨y, one, leads⟩ := (reach_empty _ _).mp back
    obtain rfl := List.mem_singleton.mp one
    exact ⟨y, ⟨holder, inside, ty, declares, takes⟩, leads⟩

/-- A call through a stored function carries `div` exactly when one type that it takes leads back to its record or to `any`, or
    one that it names can hand itself on.
    If this is false: a call that never returns is called total, or a total call is refused. -/
theorem call_knots_through_one_type (written : Map (List Ty) none) (parameters : Map (List String) none)
    (owners : Map String none) (places : List Place) (constructor : String) (field : Ty) :
    callKnots written parameters owners places constructor field = true ↔
      (∃ taken ∈ takenBy parameters places field, owner written owners constructor ∈ reach written owners [] [taken] ∨
        "any" ∈ reach written owners [] [taken]) ∨
      ∃ name ∈ namesIn field, knots written parameters owners places name = true := by
  have reach_empty (names : List String) (other : String) :
      other ∈ reach written owners [] names ↔ ∃ n ∈ names, Leads written owners (owner written owners n) other := by
    simpa using reach_spec (written := written) (owners := owners) [] names (by intro _ h; simp at h) other
  have any (names : List String) : anyKnots written parameters owners places names = true ↔
      ∃ name ∈ names, knots written parameters owners places name = true := by
    induction names <;> simp_all [anyKnots]
  have through (other : String) : other ∈ reach written owners [] (takenBy parameters places field) ↔
      ∃ taken ∈ takenBy parameters places field, other ∈ reach written owners [] [taken] := by
    rw [reach_empty]
    refine exists_congr fun taken => and_congr_right fun _ => ?_
    rw [reach_empty]; simp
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
    (let places := handedPlaces written parameters; knots written parameters owners places name = true) ↔
      HandsItself written parameters owners name := by
  have reach_empty (names : List String) (other : String) :
      other ∈ reach written owners [] names ↔ ∃ n ∈ names, Leads written owners (owner written owners n) other := by
    simpa using reach_spec (written := written) (owners := owners) [] names (by intro _ h; simp at h) other
  dsimp only
  simp only [knots, List.contains_iff_mem, reach_empty, takenIn_iff, List.mem_singleton, HandsItself]
  constructor
  · rintro ⟨taken, ⟨holder, ⟨_, rfl, leads⟩, ty, declares, takes⟩, back⟩
    exact ⟨holder, leads, ty, declares, taken, takes, back⟩
  · rintro ⟨holder, leads, ty, declares, taken, takes, back⟩
    exact ⟨taken, ⟨holder, ⟨_, rfl, leads⟩, ty, declares, takes⟩, back⟩

private theorem anyKnots_iff (places : List Place) (names : List String) :
    anyKnots written parameters owners places names = true ↔
      ∃ name ∈ names, knots written parameters owners places name = true := by
  induction names <;> simp_all [anyKnots]

/-- A call through a stored function carries `div` exactly when its type takes something that leads back to the record or
    to `any`, or names a type that can hand itself on.
    If this is false: a call that can come back to itself for ever is called total, or a call that cannot is refused. -/
theorem call_knots_iff (constructor : String) (field : Ty) :
    (let places := handedPlaces written parameters; callKnots written parameters owners places constructor field = true) ↔
      (∃ taken, Takes written parameters field taken ∧
        (Leads written owners (owner written owners taken) (owner written owners constructor) ∨
          Leads written owners (owner written owners taken) "any")) ∨
      ∃ name, Writes field name ∧ HandsItself written parameters owners name := by
  have reach_empty (names : List String) (other : String) :
      other ∈ reach written owners [] names ↔ ∃ n ∈ names, Leads written owners (owner written owners n) other := by
    simpa using reach_spec (written := written) (owners := owners) [] names (by intro _ h; simp at h) other
  have knots_iff (n : String) :
      knots written parameters owners (handedPlaces written parameters) n = true ↔
        HandsItself written parameters owners n :=
    knots_iff_hands_itself n
  have taken_iff (ty : Ty) (n : String) :
      n ∈ takenBy parameters (handedPlaces written parameters) ty ↔ Takes written parameters ty n :=
    taken_are_the_handed_ones ty n
  dsimp only
  simp only [callKnots, Bool.or_eq_true, List.contains_iff_mem, reach_empty, anyKnots_iff,
    knots_iff, taken_iff, named]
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
