/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
/-! [MATH-CODE-TREE-MAP] What `BTreeMap<String, T>` is in Lean: named values in the order of their names, each name once. The
type holds nothing else, because an entry carries the proof that its name stands behind the one before it. So Lean cannot
write down a map that Rust cannot hold. The Rust for `Map` is written by the generator, which reads nothing of this file. -/

/-- Whether `name` may stand after `before`: anything may stand first. `<` compares the characters of two texts one after the
other, as Rust does with their bytes, which UTF-8 keeps in the same order. -/
def Behind (before : Option String) (name : String) : Prop :=
  match before with
  | none => True
  | some last => last < name

instance : Decidable (Behind before name) := by unfold Behind; split <;> infer_instance

/-- Named values behind the name `before`. `Map T none` is a whole map. -/
inductive Map (T : Type) : (before : Option String) → Type where
  | empty : Map T before
  | entry (name : String) (value : T) (behind : Behind before name) (rest : Map T (some name)) : Map T before

namespace Map

/-- The entries as a list, in their order. -/
def entries (map : Map T before) : List (String × T) :=
  match map with
  | .empty => []
  | .entry name value _ rest => (name, value) :: rest.entries

/-- The value of `name`. -/
def lookup (map : Map T before) (name : String) : Option T := map.entries.lookup name

/-- `map` with one more entry, in its place. A name that is there already keeps its value. -/
def put (map : Map T before) (name : String) (value : T) (behind : Behind before name) : Map T before :=
  match map with
  | .empty => .entry name value behind .empty
  | .entry key old first rest =>
    if less : name < key then .entry name value behind (.entry key old less rest)
    else if more : key < name then .entry key old first (rest.put name value more)
    else .entry key old first rest

/-- The map of a list in any order. Of two entries with one name the first counts, as in `List.lookup`. -/
def ofList (list : List (String × T)) : Map T none :=
  list.foldl (fun map (name, value) => map.put name value trivial) .empty

instance : Coe (List (String × T)) (Map T none) := ⟨ofList⟩

instance [Repr T] : Repr (Map T before) := ⟨fun map => reprPrec map.entries⟩

private theorem all_behind (map : Map T (some last)) : ∀ entry ∈ map.entries, last < entry.1 := by
  generalize same : some last = before at map
  induction map generalizing last with
  | empty => simp [entries]
  | entry name value behind rest ih =>
    subst same
    intro entry inside
    rcases List.mem_cons.mp inside with rfl | inside
    · exact behind
    · exact String.lt_trans behind (ih rfl entry inside)

/-- If this is false: a map in Lean can hold an order of its names, or a name twice, that no `BTreeMap` has, and what is proved
about it says nothing about the Rust. -/
theorem names_rise (map : Map T before) : map.entries.Pairwise fun one other => one.1 < other.1 := by
  induction map with
  | empty => exact .nil
  | entry name value behind rest ih => exact .cons (all_behind rest) ih

private theorem holds (list : List (String × T)) (before : Option String) (first : ∀ entry ∈ list, Behind before entry.1)
    (rise : list.Pairwise fun one other => one.1 < other.1) : ∃ map : Map T before, map.entries = list := by
  induction list generalizing before with
  | nil => exact ⟨.empty, rfl⟩
  | cons entry rest ih =>
    obtain ⟨later, rise⟩ := List.pairwise_cons.mp rise
    obtain ⟨map, same⟩ := ih (some entry.1) later rise
    exact ⟨.entry entry.1 entry.2 (first _ List.mem_cons_self) map, by simp [entries, same]⟩

/-- If this is false: there is a `BTreeMap` that no map in Lean stands for, and nothing is proved about it. -/
theorem every_rising_list (list : List (String × T)) (rise : list.Pairwise fun one other => one.1 < other.1) :
    ∃ map : Map T none, map.entries = list := holds list none (fun _ _ => trivial) rise

end Map
