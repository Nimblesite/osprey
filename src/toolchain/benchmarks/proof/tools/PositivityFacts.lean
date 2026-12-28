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

theorem namedFields {before : Option String} (fields : Map Ty before) (x : String) :
    x ∈ namesFields fields ↔ ∃ field ∈ fields.entries, Writes field.2 x := by
  cases fields with
  | empty => simp [namesFields, Map.entries]
  | entry name ty behind rest => simp [namesFields, Map.entries, named ty x, namedFields rest x]
end

mutual
/-- The names that `ty` writes, worked out without the checker's own functions. -/
def heads (ty : Ty) : List String :=
  match ty with
  | .var _ => []
  | .con name args => name :: headsEach args
  | .fun params ret => heads ret ++ headsEach params
  | .record name fields => name :: headsFields fields
  | .union name variants => name :: headsEach variants
def headsEach (types : List Ty) : List String :=
  match types with
  | [] => []
  | ty :: rest => headsEach rest ++ heads ty
def headsFields {before : Option String} (fields : Map Ty before) : List String :=
  match fields with
  | .empty => []
  | .entry _ ty _ rest => headsFields rest ++ heads ty
end

mutual
theorem same (x : String) (ty : Ty) : x ∈ heads ty ↔ x ∈ namesIn ty := by
  cases ty <;> simp [heads, namesIn, same, sameEach, sameFields, or_comm]
theorem sameEach (x : String) (types : List Ty) : x ∈ headsEach types ↔ x ∈ namesEach types := by
  cases types <;> simp [headsEach, namesEach, same, sameEach, or_comm]
theorem sameFields (x : String) {before : Option String} (fields : Map Ty before) :
    x ∈ headsFields fields ↔ x ∈ namesFields fields := by
  cases fields <;> simp [headsFields, namesFields, same, sameFields, or_comm]
end

theorem in_heads (ty : Ty) (x : String) : x ∈ heads ty ↔ Writes ty x := (same x ty).trans (named ty x)

instance (ty : Ty) (x : String) : Decidable (Writes ty x) := decidable_of_iff _ (in_heads ty x)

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

mutual
theorem taken (places : List Place) (ty : Ty) (x : String) :
    x ∈ takenBy parameters places ty ↔ TakesBy parameters places ty x := by
  cases ty with
  | var id => simp only [takenBy]; exact ⟨fun h => by simp at h, fun h => by cases h⟩
  | con name args =>
    simp only [takenBy, parametersOf_is, List.mem_append, handed_iff, takenAll places args x]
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

theorem takenAllFields (places : List Place) {before : Option String} (fields : Map Ty before) (x : String) :
    x ∈ takenFields parameters places fields ↔ ∃ field ∈ fields.entries, TakesBy parameters places field.2 x := by
  cases fields with
  | empty => simp [takenFields, Map.entries]
  | entry name ty behind rest => simp [takenFields, Map.entries, taken places ty x, takenAllFields places rest x]
end

mutual
/-- `TakesBy`, worked out without the checker's own functions. -/
def takes (parameters : Map (List String) none) (places : List Place) (x : String) (ty : Ty) : Bool :=
  match ty with
  | .var _ => false
  | .con name args =>
    (((namesOf parameters name).zip args).any fun (parameter, arg) => places.contains (.place name parameter) && (heads arg).contains x)
      || takesEach parameters places x args
  | .fun params ret => (headsEach params).contains x || takes parameters places x ret
  | .record _ fields => takesFields parameters places x fields
  | .union _ variants => takesEach parameters places x variants
def takesEach (parameters : Map (List String) none) (places : List Place) (x : String) (types : List Ty) : Bool :=
  match types with
  | [] => false
  | ty :: rest => takes parameters places x ty || takesEach parameters places x rest
def takesFields (parameters : Map (List String) none) (places : List Place) (x : String)
    {before : Option String} (fields : Map Ty before) : Bool :=
  match fields with
  | .empty => false
  | .entry _ ty _ rest => takes parameters places x ty || takesFields parameters places x rest
end

mutual
theorem alike (places : List Place) (x : String) (ty : Ty) :
    takes parameters places x ty = true ↔ x ∈ takenBy parameters places ty := by
  cases ty with
  | con name args =>
    simp only [takes, takenBy, parametersOf_is, Bool.or_eq_true, List.any_eq_true, List.mem_append, handed_iff, alikeEach places x args,
      Bool.and_eq_true, List.contains_iff_mem, same, named, Prod.exists]
  | _ => simp [takes, takenBy, sameEach, alike, alikeEach, alikeFields]
theorem alikeEach (places : List Place) (x : String) (types : List Ty) :
    takesEach parameters places x types = true ↔ x ∈ takenEach parameters places types := by
  cases types <;> simp [takesEach, takenEach, alike, alikeEach]
theorem alikeFields (places : List Place) (x : String) {before : Option String} (fields : Map Ty before) :
    takesFields parameters places x fields = true ↔ x ∈ takenFields parameters places fields := by
  cases fields <;> simp [takesFields, takenFields, alike, alikeFields]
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

/-! ## Deciding `Takes` and `Leads`, without the checker's search

A theorem says something of broken code only when Lean can work out both of its sides, so these take nothing from the search. -/

/-- What `more` adds to `seen` in one round. -/
def round [DecidableEq α] (all : List α) (more : List α → α → Bool) (seen : List α) : List α :=
  all.filter fun one => !seen.contains one && more seen one

/-- `seen`, and everything in `all` that `more` adds to it, one round after another. -/
def closure [DecidableEq α] (all : List α) (more : List α → α → Bool) (seen : List α) : List α :=
  if (round all more seen).isEmpty then seen else closure all more (seen ++ round all more seen)
termination_by (all.filter fun one => !seen.contains one).length
decreasing_by
  rename_i some
  obtain ⟨one, inside⟩ := List.exists_mem_of_ne_nil (round all more seen) (by simpa using some)
  have ⟨known, fresh⟩ := List.mem_filter.mp inside
  rw [show (all.filter fun one => !(seen ++ round all more seen).contains one)
      = (all.filter fun one => !seen.contains one).filter fun one => !(round all more seen).contains one by
    rw [List.filter_filter]; congr 1; funext one; simp [Bool.and_comm]]
  exact List.length_filter_lt_length_iff_exists.mpr ⟨one, by simp_all, by simpa using inside⟩

theorem closure_only [DecidableEq α] {all : List α} {more : List α → α → Bool} {P : α → Prop}
    (step : ∀ seen, (∀ one ∈ seen, P one) → ∀ one, more seen one = true → P one) (seen : List α)
    (start : ∀ one ∈ seen, P one) : ∀ one ∈ closure all more seen, P one := by
  fun_induction closure all more seen with
  | case1 => exact start
  | case2 seen _ ih =>
    refine ih fun one inside => (List.mem_append.mp inside).elim (start one) fun inside => step seen start one ?_
    have := (List.mem_filter.mp inside).2
    simp_all

theorem closure_all [DecidableEq α] (all : List α) (more : List α → α → Bool) (seen : List α) :
    (∀ one ∈ seen, one ∈ closure all more seen) ∧
      ∀ one ∈ all, more (closure all more seen) one = true → one ∈ closure all more seen := by
  fun_induction closure all more seen with
  | case1 seen none =>
    refine ⟨fun _ inside => inside, fun one inside adds => Classical.byContradiction fun fresh => ?_⟩
    have : one ∈ round all more seen := List.mem_filter.mpr ⟨inside, by simp [fresh, adds]⟩
    simp_all
  | case2 seen _ ih => exact ⟨fun one inside => ih.1 one (List.mem_append_left _ inside), ih.2⟩

/-- The parameters that a declaration hands on. -/
def handers (written : Map (List Ty) none) (parameters : Map (List String) none) : List Place :=
  closure (parameters.entries.flatMap fun entry => entry.2.map (.place entry.1)) (fun places place => match place with
    | .place name parameter => takesEach parameters places parameter (bodies written name)) []

theorem handers_iff (ty : Ty) (x : String) :
    TakesBy parameters (handers written parameters) ty x ↔ Takes written parameters ty x := by
  constructor
  · refine takes_of_by fun name parameter listed => ?_
    refine closure_only (P := fun | .place name parameter => ∃ body ∈ bodies written name, Takes written parameters body parameter)
      (fun places sound place adds => ?_) [] (by simp) _ listed
    obtain ⟨body, declares, takes⟩ := (takenAll _ _ _).mp ((alikeEach _ _ _).mp adds)
    exact ⟨body, declares, takes_of_by (fun name parameter => sound (.place name parameter)) takes⟩
  · refine by_of_takes fun name parameter listed hands => (closure_all _ _ []).2 _ ?_ ((alikeEach _ _ _).mpr ((takenAll _ _ _).mpr hands))
    unfold namesOf Option.getD at listed
    split at listed
    · exact List.mem_flatMap.mpr ⟨_, lookup_mem ‹_›, List.mem_map_of_mem listed⟩
    · simp at listed

instance (ty : Ty) (x : String) : Decidable (Takes written parameters ty x) := decidable_of_iff _ (handers_iff ty x)

/-- The declared types that `one` leads to. -/
def led (written : Map (List Ty) none) (owners : Map String none) (one : String) : List String :=
  closure ((written.entries.flatMap fun entry => headsEach entry.2).map (home written owners)) (fun seen other =>
    seen.any fun from_ => (headsEach (bodies written from_)).any fun name => home written owners name == other) [one]

theorem led_iff (one other : String) : other ∈ led written owners one ↔ Leads written owners one other := by
  constructor
  · refine closure_only (P := Leads written owners one) (fun seen leads other adds => ?_) _ (by simp [Leads.here]) other
    simp only [List.any_eq_true, beq_iff_eq, sameEach, namedEach] at adds
    obtain ⟨middle, inside, name, ⟨ty, declares, writes⟩, rfl⟩ := adds
    exact .next (leads middle inside) declares writes
  · intro leads
    induction leads with
    | here => exact (closure_all _ _ [one]).1 one (by simp)
    | @next middle ty name _ declares writes ih =>
      have named : name ∈ headsEach (bodies written middle) := by
        rw [sameEach, namedEach]; exact ⟨ty, declares, writes⟩
      refine (closure_all _ _ [one]).2 _ (List.mem_map_of_mem (List.mem_flatMap.mpr ?_)) ?_
      · unfold bodies Option.getD at declares named
        split at declares
        · exact ⟨_, lookup_mem ‹_›, by simp_all⟩
        · simp at declares
      · simp only [List.any_eq_true, beq_iff_eq]
        exact ⟨middle, ih, name, named, rfl⟩

instance (one other : String) : Decidable (Leads written owners one other) := decidable_of_iff _ (led_iff one other)

theorem writes_of_takes {ty x} (h : Takes written parameters ty x) : Writes ty x := by
  induction h with
  | param inside writes => exact .param inside writes
  | ret _ ih => exact .ret ih
  | arg inside _ ih => exact .arg inside ih
  | field inside _ ih => exact .field inside ih
  | variant inside _ ih => exact .variant inside ih
  | handedOn inside _ _ writes => exact .arg (List.of_mem_zip inside).2 writes

instance (ty : Ty) (P : String → Prop) [DecidablePred P] : Decidable (∃ name, Writes ty name ∧ P name) :=
  decidable_of_iff (∃ name ∈ heads ty, P name) (by simp [in_heads])

instance (ty : Ty) (P : String → Prop) [DecidablePred P] : Decidable (∃ name, Takes written parameters ty name ∧ P name) :=
  decidable_of_iff (∃ name, Writes ty name ∧ Takes written parameters ty name ∧ P name)
    ⟨fun ⟨name, _, h⟩ => ⟨name, h⟩, fun ⟨name, takes, h⟩ => ⟨name, writes_of_takes takes, takes, h⟩⟩

instance (one : String) (P : String → Prop) [DecidablePred P] : Decidable (∃ other, Leads written owners one other ∧ P other) :=
  decidable_of_iff (∃ other ∈ led written owners one, P other) (by simp [led_iff])
end

end types.PositivityFacts
