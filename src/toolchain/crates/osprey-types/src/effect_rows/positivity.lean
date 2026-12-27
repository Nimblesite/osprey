import type_rules

/-!
[CORRECT-BY-CONSTRUCTION] [EFFECTS-DIV-POSITIVITY] Which declared types can hand themselves to a function that they
store: `type Fix = { u: fn(Fix) -> int ![] }` with `fn run(f) = f.u(f)` never returns, though every row says it is pure.
The type may come back through other declared types, or through `any`, which can hold any of them (Coquand and Paulin,
*Inductively defined types*, COLOG-88; Mendler, APAL 51, 1991). `build.rs` compiles this file into the module that
`positivity.rs` holds; `src/toolchain/benchmarks/proof/tools/PositivityProofs.lean` is about these definitions.

Every definition reads the program's declarations from three maps: `written`, the types that each declared type's fields
or alias write; `parameters`, its type parameters in order; and `owners`, the declared type of each constructor.
-/

namespace types.Positivity
open types.TypeRules

mutual
/-- Every type name that `ty` writes, at any depth. -/
def namesIn (ty : Ty) : List String :=
  match ty with
  | .var _ => []
  | .con name args => [name] ++ namesEach args
  | .fun params ret => namesEach params ++ namesIn ret
  | .record name fields => [name] ++ namesFields fields
  | .union name variants => [name] ++ namesEach variants
termination_by structural ty

def namesEach (types : List Ty) : List String :=
  match types with
  | [] => []
  | ty :: rest => namesIn ty ++ namesEach rest
termination_by structural types

def namesFields (fields : List (String × Ty)) : List String :=
  match fields with
  | [] => []
  | field :: rest => namesField field ++ namesFields rest
termination_by structural fields

def namesField (field : String × Ty) : List String :=
  match field with
  | (_, ty) => namesIn ty
termination_by structural field
end

/-- The types that the declaration of `name` writes. -/
def declared (written : List (String × List Ty)) (name : String) : List Ty :=
  match written.lookup name with
  | some types => types
  | none => []

/-- The declared type that `name` stands for: a declared type is itself, even when another union reuses its name as a
    variant (`Other = Spare | Knot`). -/
def owner (written : List (String × List Ty)) (owners : List (String × String)) (name : String) : String :=
  match written.lookup name with
  | some _ => name
  | none => match owners.lookup name with
    | some of => of
    | none => name

/-- `seen`, and every declared type that the `pending` names lead to through fields and aliases. -/
def reach (written : List (String × List Ty)) (owners : List (String × String)) (seen pending : List String) :
    List String :=
  match pending with
  | [] => seen
  | name :: rest =>
    let own := owner written owners name
    if seen.contains own then reach written owners seen rest
    else reach written owners (seen ++ [own]) (rest ++ namesEach (declared written own))
termination_by ((written.filter fun entry => !seen.contains entry.1).length, pending.length)
decreasing_by
  · exact Prod.Lex.right _ (by simp)
  · rename_i fresh
    have fewer : (written.filter fun entry => !(seen ++ [own]).contains entry.1)
        = (written.filter fun entry => !seen.contains entry.1).filter fun entry => entry.1 != own := by
      rw [List.filter_filter]; congr 1; funext entry; cases h : entry.1 == own <;> simp_all [Bool.and_comm]
    rw [fewer]
    cases found : written.lookup own with
    | none =>
      have nothing : namesEach (declared written own) = [] := by unfold declared; rw [found]; rfl
      rcases Nat.lt_or_eq_of_le (List.length_filter_le (fun entry => entry.1 != own)
        (written.filter fun entry => !seen.contains entry.1)) with less | same
      · exact Prod.Lex.left _ _ less
      · rw [same]; exact Prod.Lex.right _ (by rw [nothing]; simp)
    | some types =>
      obtain ⟨before, after, split, _⟩ := List.lookup_eq_some_iff.mp found
      exact Prod.Lex.left _ _ (List.length_filter_lt_length_iff_exists.mpr
        ⟨(own, types), List.mem_filter.mpr ⟨by simp [split], by simpa using fresh⟩, by simp⟩)

/-- One type parameter of one declaration. -/
inductive Place where
  /-- The parameter `parameter` of the declared type `declaration`. -/
  | place (declaration : String) (parameter : String)
deriving DecidableEq

/-- What `declaration<args>` hands to a stored function, when `places` lists the parameters that declarations hand on:
    `Nest<X> = { step: fn(X) -> int }` hands on its `X`, so `Nest<Knot>` hands on a `Knot`. -/
def handed (places : List Place) (declaration : String) (names : List String) (args : List Ty) : List String :=
  match args with
  | [] => []
  | arg :: others => match names with
    | [] => []
    | parameter :: more =>
      (if places.contains (.place declaration parameter) then namesIn arg else [])
        ++ handed places declaration more others

/-- The type parameters that `name` declares. -/
def parametersOf (parameters : List (String × List String)) (name : String) : List String :=
  match parameters.lookup name with
  | some names => names
  | none => []

mutual
/-- Every type name that `ty` hands to a function stored in it: those left of an arrow, and those that a declaration
    takes left of an arrow at its arguments. -/
def takenBy (parameters : List (String × List String)) (places : List Place) (ty : Ty) : List String :=
  match ty with
  | .var _ => []
  | .con name args => handed places name (parametersOf parameters name) args ++ takenEach parameters places args
  | .fun params ret => namesEach params ++ takenBy parameters places ret
  | .record _ fields => takenFields parameters places fields
  | .union _ variants => takenEach parameters places variants
termination_by structural ty

def takenEach (parameters : List (String × List String)) (places : List Place) (types : List Ty) : List String :=
  match types with
  | [] => []
  | ty :: rest => takenBy parameters places ty ++ takenEach parameters places rest
termination_by structural types

def takenFields (parameters : List (String × List String)) (places : List Place) (fields : List (String × Ty)) :
    List String :=
  match fields with
  | [] => []
  | field :: rest => takenField parameters places field ++ takenFields parameters places rest
termination_by structural fields

def takenField (parameters : List (String × List String)) (places : List Place) (field : String × Ty) : List String :=
  match field with
  | (_, ty) => takenBy parameters places ty
termination_by structural field
end

def placesOf (declaration : String) (names : List String) : List Place :=
  match names with
  | [] => []
  | parameter :: rest => .place declaration parameter :: placesOf declaration rest

/-- Every type parameter in the program. -/
def everyPlace (parameters : List (String × List String)) : List Place :=
  match parameters with
  | [] => []
  | (name, names) :: rest => placesOf name names ++ everyPlace rest

/-- Whether the declaration that `place` belongs to hands that parameter on. -/
def handsOn (written : List (String × List Ty)) (parameters : List (String × List String)) (places : List Place)
    (place : Place) : Bool :=
  match place with
  | .place declaration parameter =>
    let taken := takenEach parameters places (declared written declaration)
    taken.contains parameter

/-- The first of `all` that is handed on and that `places` does not list yet. -/
def missing (written : List (String × List Ty)) (parameters : List (String × List String)) (places all : List Place) :
    Option Place :=
  match all with
  | [] => none
  | place :: rest =>
    if !places.contains place && handsOn written parameters places place then some place
    else missing written parameters places rest

/-- `places`, and every other one of `all` that is handed on, each found from those before it. -/
def grown (written : List (String × List Ty)) (parameters : List (String × List String)) (all places : List Place) :
    List Place :=
  match found : missing written parameters places all with
  | none => places
  | some place => grown written parameters all (places ++ [place])
termination_by (all.filter fun place => !places.contains place).length
decreasing_by
  have listed (those : List Place) (found : missing written parameters places those = some place) :
      place ∈ those ∧ place ∉ places := by
    induction those with
    | nil => simp [missing] at found
    | cons first rest ih =>
      unfold missing at found
      split at found
      · simp_all
      · exact ⟨List.mem_cons_of_mem _ (ih found).1, (ih found).2⟩
  have new := listed all found
  rw [show (all.filter fun other => !(places ++ [place]).contains other)
      = (all.filter fun other => !places.contains other).filter fun other => other != place by
    rw [List.filter_filter]; congr 1; funext other; cases h : other == place <;> simp_all]
  exact List.length_filter_lt_length_iff_exists.mpr ⟨place, by simp [new], by simp⟩

/-- The type parameters that some declaration hands to a function stored in it. -/
def handedPlaces (written : List (String × List Ty)) (parameters : List (String × List String)) : List Place :=
  grown written parameters (everyPlace parameters) []

/-- What the declarations of `names` hand to the functions stored in them. -/
def takenIn (written : List (String × List Ty)) (parameters : List (String × List String)) (places : List Place)
    (names : List String) : List String :=
  match names with
  | [] => []
  | name :: rest =>
    takenEach parameters places (declared written name) ++ takenIn written parameters places rest

/-- Whether `name` can hand itself to a function that it stores: a type that it leads to takes, left of an arrow, a type
    that leads back to it. -/
def knots (written : List (String × List Ty)) (parameters : List (String × List String))
    (owners : List (String × String)) (places : List Place) (name : String) : Bool :=
  let back := reach written owners [] (takenIn written parameters places (reach written owners [] [name]))
  back.contains (owner written owners name)

def anyKnots (written : List (String × List Ty)) (parameters : List (String × List String))
    (owners : List (String × String)) (places : List Place) (names : List String) : Bool :=
  match names with
  | [] => false
  | name :: rest => knots written parameters owners places name || anyKnots written parameters owners places rest

/-- Whether a call through a field of type `field` on `constructor` can come back to itself: the field takes, left of an
    arrow, a type that leads back to the constructor's own type or to `any`, or its type names one that can hand itself
    to a function that it stores. `field` stands at its instance's arguments. -/
def callKnots (written : List (String × List Ty)) (parameters : List (String × List String))
    (owners : List (String × String)) (places : List Place) (constructor : String) (field : Ty) : Bool :=
  let reached := reach written owners [] (takenBy parameters places field)
  reached.contains (owner written owners constructor) || reached.contains "any"
    || anyKnots written parameters owners places (namesIn field)

end types.Positivity
