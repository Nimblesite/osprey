/-!
[CORRECT-BY-CONSTRUCTION] [MATH-CODE-TREE] The checker's `Type`, and what it does to the variables in one: put another
type in the place of each, look for one, and list them all. `build.rs` compiles this file into the module that `ty.rs`
holds; `src/toolchain/benchmarks/proof/tools/TypeRulesProofs.lean` is about these definitions.
-/

namespace types.TypeRules

/-- A type in the Osprey type system. In Rust it is `Type`, and a record's fields are a map by name. -/
inductive Ty where
  /-- An inference variable, rendered `t<id>`. -/
  | var (id : UInt32)
  /-- A named constructor applied to zero or more arguments. With none it is a primitive or nullary type (`int`,
      `Unit`); arguments make it generic (`List<t>`, `Result<t, e>`). -/
  | con (name : String) (args : List Ty)
  /-- A function `(p0, p1, ...) -> ret`. -/
  | «fun» (params : List Ty) (ret : Ty)
  /-- A structural record. Two are equal when their fields have the same names and types, in whatever order they were
      written. -/
  | record (name : String) (fields : List (String × Ty))
  /-- A nominal sum type whose variants are nullary `con`s or `record`s. -/
  | union (name : String) (variants : List Ty)

mutual
/-- `ty` with each type variable replaced by what `onVar` answers for it. -/
def mapTypeVars (onVar : UInt32 → Ty) (ty : Ty) : Ty :=
  match ty with
  | .var id => onVar id
  | .con name args => .con name (mapEach onVar args)
  | .fun params ret => .fun (mapEach onVar params) (mapTypeVars onVar ret)
  | .record name fields => .record name (mapFields onVar fields)
  | .union name variants => .union name (mapEach onVar variants)
termination_by structural ty

def mapEach (onVar : UInt32 → Ty) (types : List Ty) : List Ty :=
  match types with
  | [] => []
  | ty :: rest => mapTypeVars onVar ty :: mapEach onVar rest
termination_by structural types

def mapFields (onVar : UInt32 → Ty) (fields : List (String × Ty)) : List (String × Ty) :=
  match fields with
  | [] => []
  | field :: rest => mapField onVar field :: mapFields onVar rest
termination_by structural fields

def mapField (onVar : UInt32 → Ty) (field : String × Ty) : String × Ty :=
  match field with
  | (name, ty) => (name, mapTypeVars onVar ty)
termination_by structural field
end

mutual
/-- Whether `ty` mentions a type variable that `found` accepts. -/
def anyTypeVar (found : UInt32 → Bool) (ty : Ty) : Bool :=
  match ty with
  | .var id => found id
  | .con _ args => anyOf found args
  | .fun params ret => anyOf found params || anyTypeVar found ret
  | .record _ fields => anyField found fields
  | .union _ variants => anyOf found variants
termination_by structural ty

def anyOf (found : UInt32 → Bool) (types : List Ty) : Bool :=
  match types with
  | [] => false
  | ty :: rest => anyTypeVar found ty || anyOf found rest
termination_by structural types

def anyField (found : UInt32 → Bool) (fields : List (String × Ty)) : Bool :=
  match fields with
  | [] => false
  | field :: rest => anyIn found field || anyField found rest
termination_by structural fields

def anyIn (found : UInt32 → Bool) (field : String × Ty) : Bool :=
  match field with
  | (_, ty) => anyTypeVar found ty
termination_by structural field
end

/-- Whether a type still mentions a type variable: the mark of a polymorphic signature that has to be specialised for
    each use. -/
def hasTypeVar (ty : Ty) : Bool :=
  anyTypeVar (fun _ => true) ty

mutual
def varsInto (found : List UInt32) (ty : Ty) : List UInt32 :=
  match ty with
  | .var id => if found.contains id then found else found ++ [id]
  | .con _ args => varsEach found args
  | .fun params ret => varsInto (varsEach found params) ret
  | .record _ fields => varsFields found fields
  | .union _ variants => varsEach found variants
termination_by structural ty

def varsEach (found : List UInt32) (types : List Ty) : List UInt32 :=
  match types with
  | [] => found
  | ty :: rest => varsEach (varsInto found ty) rest
termination_by structural types

def varsFields (found : List UInt32) (fields : List (String × Ty)) : List UInt32 :=
  match fields with
  | [] => found
  | field :: rest => varsFields (varsField found field) rest
termination_by structural fields

def varsField (found : List UInt32) (field : String × Ty) : List UInt32 :=
  match field with
  | (_, ty) => varsInto found ty
termination_by structural field
end

/-- Every type variable in `ty`, each once. -/
def varsOf (ty : Ty) : List UInt32 :=
  varsInto [] ty

end types.TypeRules
