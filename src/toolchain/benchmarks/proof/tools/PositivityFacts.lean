/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import positivity
import TypeFacts

/-!
  What a type writes, takes and leads to, said as relations: no search order, no list of what was seen and no end to the
  search. `PositivityProofs.lean` holds the checker's search to them. Lean can decide the ones about a single type.
-/

namespace types.PositivityFacts
open types.TypeRules types.Positivity

/-- The types that the declaration of `name` writes, read off the map. -/
def bodies (written : Map (List Ty) none) (name : String) : List Ty := (written.lookup name).getD []

/-- The type parameters that `name` declares, read off the map. -/
def namesOf (parameters : Map (List String) none) (name : String) : List String := (parameters.lookup name).getD []

/-- The declared type that `name` stands for: itself when it is declared, or else the union that has it as a variant. -/
def home (written : Map (List Ty) none) (owners : Map String none) (name : String) : String :=
  if (written.lookup name).isSome then name else (owners.lookup name).getD name

/-- `ty` writes the type name `name`, at any depth. -/
inductive Writes : Ty → String → Prop
  | con : Writes (.con name args) name
  | arg : ty ∈ args → Writes ty inner → Writes (.con name args) inner
  | param : ty ∈ params → Writes ty inner → Writes (.fun params ret) inner
  | ret : Writes ret inner → Writes (.fun params ret) inner
  | record : Writes (.record name fields) name
  | field : (label, ty) ∈ fields.entries → Writes ty inner → Writes (.record name fields) inner
  | union : Writes (.union name variants) name
  | variant : ty ∈ variants → Writes ty inner → Writes (.union name variants) inner

section
variable (written : Map (List Ty) none) (parameters : Map (List String) none) (owners : Map String none)

/-- `ty` hands a value of the type `name` to a function that is stored in it: it writes the name left of an arrow, or
    gives it as an argument to a declaration that hands that parameter on. -/
inductive Takes : Ty → String → Prop
  | param : ty ∈ params → Writes ty inner → Takes (.fun params ret) inner
  | ret : Takes ret inner → Takes (.fun params ret) inner
  | arg : ty ∈ args → Takes ty inner → Takes (.con name args) inner
  | field : (label, ty) ∈ fields.entries → Takes ty inner → Takes (.record name fields) inner
  | variant : ty ∈ variants → Takes ty inner → Takes (.union name variants) inner
  | handedOn : (parameter, ty) ∈ (namesOf parameters name).zip args → body ∈ bodies written name →
      Takes body parameter → Writes ty inner → Takes (.con name args) inner

/-- The declared type `one` holds a value of the declared type `other`, through any number of declarations. -/
inductive Leads (one : String) : String → Prop
  | here : Leads one one
  | next : Leads one middle → ty ∈ bodies written middle → Writes ty name → Leads one (home written owners name)

/-- `Takes`, when exactly the parameters in `places` are handed on. -/
inductive TakesBy (places : List Place) : Ty → String → Prop
  | param : ty ∈ params → Writes ty inner → TakesBy places (.fun params ret) inner
  | ret : TakesBy places ret inner → TakesBy places (.fun params ret) inner
  | arg : ty ∈ args → TakesBy places ty inner → TakesBy places (.con name args) inner
  | field : (label, ty) ∈ fields.entries → TakesBy places ty inner → TakesBy places (.record name fields) inner
  | variant : ty ∈ variants → TakesBy places ty inner → TakesBy places (.union name variants) inner
  | handedOn : (parameter, ty) ∈ (namesOf parameters name).zip args → .place name parameter ∈ places →
      Writes ty inner → TakesBy places (.con name args) inner

/-- Every one of `places` is a parameter that its declaration hands on. -/
def Sound (places : List Place) : Prop :=
  ∀ name parameter, .place name parameter ∈ places → ∃ body ∈ bodies written name, Takes written parameters body parameter

/-- Every step out of `seen` is seen or pending. -/
def Closed (seen pending : List String) : Prop :=
  ∀ one ∈ seen, ∀ ty ∈ bodies written one, ∀ x, Writes ty x → home written owners x ∈ seen ∨ x ∈ pending

/-- The type `name` can hand itself to a function that is stored somewhere inside it. -/
def HandsItself (name : String) : Prop :=
  ∃ holder, Leads written owners (home written owners name) holder ∧ ∃ ty ∈ bodies written holder,
    ∃ taken, Takes written parameters ty taken ∧ Leads written owners (home written owners taken) (home written owners name)
end

theorem declared_is : declared = bodies := by
  funext written name; unfold declared bodies; cases written.lookup name <;> rfl
theorem parametersOf_is : parametersOf = namesOf := by
  funext parameters name; unfold parametersOf namesOf; cases parameters.lookup name <;> rfl
theorem owner_is : owner = home := by
  funext written owners name; unfold owner home
  cases written.lookup name <;> cases owners.lookup name <;> rfl

theorem named (ty : Ty) (x : String) : x ∈ namesIn ty ↔ Writes ty x := by
  refine Ty.rec (motive_1 := fun ty => x ∈ namesIn ty ↔ Writes ty x)
    (motive_2 := fun types => x ∈ namesEach types ↔ ∃ ty ∈ types, Writes ty x)
    (motive_3 := fun _ fields => x ∈ namesFields fields ↔ ∃ field ∈ fields.entries, Writes field.2 x)
    ?var ?con ?func ?record ?union (by simp [namesEach]) (fun _ _ one more => by simp [namesEach, one, more])
    (by simp [namesFields, Map.entries]) (fun _ _ _ _ one more => by simp [namesFields, Map.entries, one, more]) ty
  case var => intro id; simp only [namesIn]; exact ⟨fun h => by simp at h, fun h => by cases h⟩
  case con =>
    intro name args each
    simp only [namesIn, List.singleton_append, List.mem_cons, each]
    constructor
    · rintro (rfl | ⟨ty, inside, writes⟩)
      · exact .con
      · exact .arg inside writes
    · intro h; cases h with | con => exact .inl rfl | arg inside writes => exact .inr ⟨_, inside, writes⟩
  case func =>
    intro params ret each last
    simp only [namesIn, List.mem_append, each, last]
    constructor
    · rintro (⟨ty, inside, writes⟩ | writes)
      · exact .param inside writes
      · exact .ret writes
    · intro h; cases h with | param inside writes => exact .inl ⟨_, inside, writes⟩ | ret writes => exact .inr writes
  case record =>
    intro name fields each
    simp only [namesIn, List.singleton_append, List.mem_cons, each]
    constructor
    · rintro (rfl | ⟨field, inside, writes⟩)
      · exact .record
      · exact .field (label := field.1) inside writes
    · intro h; cases h with | record => exact .inl rfl | field inside writes => exact .inr ⟨_, inside, writes⟩
  case union =>
    intro name variants each
    simp only [namesIn, List.singleton_append, List.mem_cons, each]
    constructor
    · rintro (rfl | ⟨ty, inside, writes⟩)
      · exact .union
      · exact .variant inside writes
    · intro h; cases h with | union => exact .inl rfl | variant inside writes => exact .inr ⟨_, inside, writes⟩

theorem namedEach (types : List Ty) (x : String) : x ∈ namesEach types ↔ ∃ ty ∈ types, Writes ty x := by
  induction types <;> simp_all [namesEach, named]

section
variable {written : Map (List Ty) none} {parameters : Map (List String) none} {owners : Map String none}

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

theorem taken (places : List Place) (ty : Ty) (x : String) :
    x ∈ takenBy parameters places ty ↔ TakesBy parameters places ty x := by
  refine Ty.rec (motive_1 := fun ty => x ∈ takenBy parameters places ty ↔ TakesBy parameters places ty x)
    (motive_2 := fun types => x ∈ takenEach parameters places types ↔ ∃ ty ∈ types, TakesBy parameters places ty x)
    (motive_3 := fun _ fields => x ∈ takenFields parameters places fields ↔
      ∃ field ∈ fields.entries, TakesBy parameters places field.2 x)
    ?var ?con ?func ?record ?union (by simp [takenEach]) (fun _ _ one more => by simp [takenEach, one, more])
    (by simp [takenFields, Map.entries]) (fun _ _ _ _ one more => by simp [takenFields, Map.entries, one, more]) ty
  case var => intro id; simp only [takenBy]; exact ⟨fun h => by simp at h, fun h => by cases h⟩
  case con =>
    intro name args each
    simp only [takenBy, parametersOf_is, List.mem_append, handed_iff, each]
    constructor
    · rintro (⟨parameter, ty, inside, listed, writes⟩ | ⟨ty, inside, takes⟩)
      · exact .handedOn inside listed writes
      · exact .arg inside takes
    · intro h
      cases h with
      | handedOn inside listed writes => exact .inl ⟨_, _, inside, listed, writes⟩
      | arg inside takes => exact .inr ⟨_, inside, takes⟩
  case func =>
    intro params ret _ last
    simp only [takenBy, List.mem_append, namedEach params x, last]
    constructor
    · rintro (⟨ty, inside, writes⟩ | takes)
      · exact .param inside writes
      · exact .ret takes
    · intro h; cases h with | param inside writes => exact .inl ⟨_, inside, writes⟩ | ret takes => exact .inr takes
  case record =>
    intro name fields each
    simp only [takenBy, each]
    constructor
    · rintro ⟨field, inside, takes⟩; exact .field (label := field.1) inside takes
    · intro h; cases h with | field inside takes => exact ⟨_, inside, takes⟩
  case union =>
    intro name variants each
    simp only [takenBy, each]
    constructor
    · rintro ⟨ty, inside, takes⟩; exact .variant inside takes
    · intro h; cases h with | variant inside takes => exact ⟨_, inside, takes⟩

theorem takenAll (places : List Place) (types : List Ty) (x : String) :
    x ∈ takenEach parameters places types ↔ ∃ ty ∈ types, TakesBy parameters places ty x := by
  induction types <;> simp_all [takenEach, taken]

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
      ∃ body ∈ bodies written name, TakesBy parameters places body parameter := by
  simp [handsOn, takenAll, declared_is]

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

theorem everyPlace_iff {before : Option String} (parameters : Map (List String) before) (place : Place) :
    place ∈ everyPlace parameters ↔
      ∃ entry ∈ parameters.entries, ∃ parameter ∈ entry.2, place = .place entry.1 parameter := by
  induction parameters with
  | empty => simp [everyPlace, Map.entries]
  | entry name names behind rest ih => simp [everyPlace, Map.entries, placesOf_iff, ih]

theorem lookup_mem {map : Map α none} {name value} (h : map.lookup name = some value) : (name, value) ∈ map.entries := by
  obtain ⟨before, after, same, _⟩ := List.lookup_eq_some_iff.mp h
  simp [same]

theorem everyPlace_has {name parameter : String} (h : parameter ∈ namesOf parameters name) :
    .place name parameter ∈ everyPlace parameters := by
  unfold namesOf Option.getD at h
  split at h
  · exact (everyPlace_iff ..).mpr ⟨_, lookup_mem ‹_›, _, h, rfl⟩
  · simp at h

theorem by_of_takes {places : List Place} (closed : ∀ name, ∀ parameter ∈ namesOf parameters name,
      (∃ body ∈ bodies written name, TakesBy parameters places body parameter) → .place name parameter ∈ places)
    {ty x} (h : Takes written parameters ty x) : TakesBy parameters places ty x := by
  induction h with
  | param inside writes => exact .param inside writes
  | ret _ ih => exact .ret ih
  | arg inside _ ih => exact .arg inside ih
  | field inside _ ih => exact .field inside ih
  | variant inside _ ih => exact .variant inside ih
  | handedOn inside declares _ writes ih =>
    exact .handedOn inside (closed _ _ (List.of_mem_zip inside).1 ⟨_, declares, ih⟩) writes

theorem handed_sound : Sound written parameters (handedPlaces written parameters) :=
  grown_sound _ _ (by intro _ _ h; simp at h)

theorem by_iff (ty : Ty) (x : String) :
    TakesBy parameters (handedPlaces written parameters) ty x ↔ Takes written parameters ty x :=
  ⟨takes_of_by handed_sound, by_of_takes fun _ _ listed hands =>
    grown_closed _ _ _ (everyPlace_has listed) ((handsOn_iff _ _ _).mpr hands)⟩

end

end types.PositivityFacts
