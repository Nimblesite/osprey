#!/usr/bin/env bash
# 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
# THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
# AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
# NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
# [PROOF-GUARD] The Lean auditor fires. Compiles honest proofs and planted fakes with the Lean on PATH, audits them, and
# expects each fake to be refused by name for its own reason, and every honest theorem to pass.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/../asked/ask.sh" # Lean itself compiles the fakes: this takes the `lean` that refuses some of them off the PATH.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The folder this is run from picks the Lean; a machine may have no default one.
[ ! -f lean-toolchain ] || cp lean-toolchain "$work"
cd "$work"
cases=0
failed=0
bad() { failed=$((failed + 1)); echo "FAIL: $1"; }

cat > Shipped.lean <<'EOF'
def double (n : Nat) : Nat := n + n
def half (n : Nat) : Nat := n / 2
EOF
# Honest: a lemma about no shipped code is allowed under a proof that is.
cat > Honest.lean <<'EOF'
import Shipped
theorem twice (n : Nat) : n + n = 2 * n := by omega
theorem double_even (n : Nat) : double n % 2 = 0 := by unfold double; rw [twice]; omega
theorem half_le (n : Nat) : half n ≤ n := by unfold half; omega
def undone (n : Nat) : Nat := half (double n)
theorem undone_id (n : Nat) : undone n = n := by unfold undone half double; omega
EOF
# [PROOF-COVERAGE-ANY-INPUT] True of the shipped code, and only of the inputs that somebody picked; the last two are about any.
cat > Chosen.lean <<'EOF'
import Shipped
theorem one_input : double 5 = 10 := rfl
theorem three_inputs : double 5 = 10 ∧ double 3 = 6 ∧ double 1 = 2 := ⟨rfl, rfl, rfl⟩
theorem pinned (n : Nat) (h : n = 5) : double n = 10 := by subst h; rfl
theorem pinned_backwards (n : Nat) (h : 5 = n) : double n = 10 := by subst h; rfl
theorem one_of_a_list (n : Nat) (h : n ∈ [1, 3, 5]) : double n ≤ 10 := by simp at h; unfold double; omega
theorem either (n : Nat) (h : n = 1 ∨ n = 3) : double n ≤ 6 := by unfold double; omega
theorem beside_a_variable (n : Nat) : double 5 + n = 10 + n := by unfold double; omega
theorem shifted (n : Nat) : double (n + 1) = 2 * n + 2 := by unfold double; omega
theorem odd_only (n : Nat) (h : n % 2 = 1) : double n % 4 = 2 := by unfold double; omega
theorem any (n : Nat) : double n = 2 * n := by unfold double; omega
theorem any_real (n : Nat) (h : 1 ≤ n) : half n < n := by unfold half; omega
EOF
# [PROOF-GUARD-RESTATES] [PROOF-GUARD-IF-FALSE] Rules like the runtime's, with the theorems that once counted for them.
cat > Rules32.lean <<'EOF'
def treeAdd (groupInSet parentInSet isSelf alreadyInSet : Bool) : Bool := (groupInSet || parentInSet) && !isSelf && !alreadyInSet
def fillTail (made kind : Bool) (own count : Int64) : Bool := made && kind && own >= 2 && count < 32
def hasRoom (count capacity : Int64) : Bool := count < capacity
def afterShare (_own : Int64) : Int64 := 0
def outcome (known done : Bool) : Int64 := if known then (if done then 1 else 2) else 0
def capped (n : Nat) : Nat := if n * 2 < 100 then n * 2 else 100
EOF
cat > Mirrors.lean <<'EOF'
import Rules32
theorem tree_add_iff (g p s a : Bool) : treeAdd g p s a = true ↔ (g = true ∨ p = true) ∧ s = false ∧ a = false := by
  cases g <;> cases p <;> cases s <;> cases a <;> decide
theorem fill_tail_iff (m k : Bool) (own count : Int64) :
    fillTail m k own count = true ↔ m = true ∧ k = true ∧ (2 : Int64).toInt ≤ own.toInt ∧ count.toInt < (32 : Int64).toInt := by
  simp only [fillTail, Bool.and_eq_true, decide_eq_true_eq, ge_iff_le, and_assoc, Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le]
/-- If false:   -/
theorem guard_room_iff (count capacity : Int64) : hasRoom count capacity = true ↔ count.toInt < capacity.toInt := by
  simp [hasRoom, Int64.lt_iff_toInt_lt]
/-- If false: a caller is told that a process it doesn't own has ended. -/
theorem outcome_exact (known done : Bool) : outcome known done = if known = false then 0 else if done = true then 1 else 2 := by
  cases known <;> cases done <;> rfl
/-- After a share nobody may write.

If false: one holder of a list sees another's append. -/
theorem share_revokes_every_write (m k : Bool) (own count : Int64) : fillTail m k (afterShare own) count = false := by
  simp [fillTail, afterShare]
/-- If this is false: an append writes past the end of the list's memory.
Given fits: runtime/list.c#osp_list_grow -/
theorem next_cap_grows_and_fits (n : Nat) (h : 0 < n) (fits : n < 100) : n < capped n ∧ capped n ≤ 100 := by unfold capped; split <;> omega
/-- If false: a slot past the end of a leaf is written. -/
theorem filled_leaves_room (m k : Bool) (own count : Int64) (may : fillTail m k own count = true) : count.toInt < 32 := by
  simp only [fillTail, Bool.and_eq_true, decide_eq_true_eq, Int64.lt_iff_toInt_lt] at may; exact may.2
/-- Half of a small number. -/
def Small (n : Nat) : Prop := (tiny : n < 9) → n ≤ capped n
/-- If false: an assumption behind a definition or beside another claim is missed. -/
theorem assumption_out_of_sight (n : Nat) : Small n ∧ ((few : n < 7) → n ≤ capped n) := by
  constructor <;> intro few <;> unfold capped <;> split <;> omega
/-- If false: an assumption in the type of an argument is missed. -/
theorem assumption_in_a_type (a : {n : Nat // n < 9}) (b : Fin 9) : a.1 ≤ capped a.1 ∧ b.1 ≤ capped b.1 := by
  obtain ⟨a, _⟩ := a; obtain ⟨b, _⟩ := b
  refine ⟨?_, ?_⟩ <;> simp only [capped] <;> split <;> omega
EOF
# [PROOF-GUARD-ASSUMES] Each of these says nothing for some numbers, without an assumption in front. The ones named `open_` say
# something of the code for every number.
cat > Unsaid.lean <<'EOF'
import Rules32
def Quiet (n : Nat) : Prop := id (n < 9 → n ≤ capped n)
theorem by_match (n : Nat) : match n with | 5 => capped n = 10 | _ => True := by split <;> simp [capped]
theorem by_id (n : Nat) : id (n < 9 → n ≤ capped n) := by unfold id capped; intro; split <;> omega
theorem by_definition (n : Nat) : Quiet n := by unfold Quiet id capped; intro; split <;> omega
theorem by_iff (n : Nat) : (n < 9 → n ≤ capped n) ↔ True := by unfold capped; simp; intro; split <;> omega
theorem by_not (n : Nat) : ¬ (n < 9 ∧ capped n < n) := by unfold capped; split <;> omega
theorem by_if (n : Nat) : if n < 9 then n ≤ capped n else True := by unfold capped; split <;> (try split) <;> (first | omega | trivial)
theorem by_or (n : Nat) : 9 ≤ n ∨ n ≤ capped n := by unfold capped; split <;> omega
theorem by_flag (n : Nat) : (decide (9 ≤ n) || decide (n ≤ capped n)) = true := by unfold capped; simp; split <;> omega
theorem by_term (n : Nat) : (if n < 9 then capped n else n) = (if n < 9 then n * 2 else n) := by unfold capped; split <;> (try split) <;> omega
theorem by_some (n : Nat) : ∃ m, m = n ∧ (m < 9 → m ≤ capped m) := ⟨n, rfl, by unfold capped; intro; split <;> omega⟩
theorem open_or (n : Nat) : capped n = 100 ∨ capped n = n * 2 := by unfold capped; split <;> omega
theorem open_if (n : Nat) : capped n = if n * 2 < 100 then n * 2 else 100 := rfl
theorem open_not (n : Nat) : ¬ capped n > 100 := by unfold capped; split <;> omega
theorem open_iff (m k : Bool) (own count : Int64) : fillTail m k own count = true → (m = true ∧ k = true) := by simp [fillTail]; intros; simp_all
theorem open_some (n : Nat) : ∃ m, m ≤ 100 ∧ capped n = m := ⟨capped n, by unfold capped; split <;> omega, rfl⟩
EOF
# [PROOF-GUARD-ASSUMES] Each input named `in_` holds an assumption deep inside its type, and none named `open_` does.
cat > Nested.lean <<'EOF'
import Rules32
inductive Few | mk (value : Nat) (low : value < 9) | none
structure Wrap (α : Type) where
  one : α
structure Hid where
  one : List (Fin 9)
def Alias := List (Fin 9)
inductive Tree | leaf | node (n : Nat) (l r : Tree)
section
variable (n : Nat)
theorem in_list (xs : List (Fin 5)) : capped n ≤ 100 := by unfold capped; split <;> omega
theorem in_option (o : Option {x : Int64 // x > 0}) : capped n ≤ 100 := in_list n []
theorem in_pair (p : {x : Int64 // x > 0} × Int64) : capped n ≤ 100 := in_list n []
theorem in_function (f : Nat → Fin 9) : capped n ≤ 100 := in_list n []
theorem in_held (f : List Few) : capped n ≤ 100 := in_list n []
theorem in_few (f : Few) : capped n ≤ 100 := in_list n []
theorem in_wrap (f : Wrap (Fin 9)) : capped n ≤ 100 := in_list n []
theorem in_field (f : Hid) : capped n ≤ 100 := in_list n []
theorem in_alias (f : Alias) : capped n ≤ 100 := in_list n []
theorem in_sigma (f : (n : Nat) × Fin n) : capped n ≤ 100 := in_list n []
theorem in_psigma (f : (n : Nat) ×' (n < 9)) : capped n ≤ 100 := in_list n []
theorem in_plift (f : PLift (n < 9)) : capped n ≤ 100 := in_list n []
theorem open_list (f : List (Option (Nat × Int64))) : capped n ≤ 100 := in_list n []
theorem open_tree (f : Tree) (g : List Tree) : capped n ≤ 100 := in_list n []
theorem open_function (f : Fin 9 → Nat) (v : BitVec n) (p : Nat → Prop) [DecidablePred p] : capped n ≤ 100 := in_list n []
theorem open_vector (f : Vector Nat n) (w : Wrap Nat) : capped n ≤ 100 := in_list n []
end
EOF
# [MATH-CODE-TREE-MAP] A whole map is what the generated Rust's own type holds to. Nothing else with a proof in it is, neither in
# a shipped source nor under the same name.
cp "$here/../../../src/toolchain/crates/osprey-lean/src/sorted_map.lean" .
cat > Trees.lean <<'EOF'
import sorted_map
inductive Ty | var (id : Nat) | record (fields : Map Nat none) | list (of : Ty)
structure Positive where
  value : Nat
  low : 0 < value
def ids : Ty → Nat | .var id => id | .record _ => 0 | .list of => ids of + 1
EOF
cat > Maps.lean <<'EOF'
import Trees
namespace Mine
inductive Map (T : Type) : Option String → Type | mk (value : T) (n : Nat) (low : n < 9) : Map T none
end Mine
section
variable (id : Nat)
theorem open_ty (t : Ty) : ids (.list t) = ids t + 1 := rfl
theorem open_whole (m : Map Nat none) (l : List (Map Ty none)) : ids (.list (.var id)) = id + 1 := rfl
theorem in_behind (m : Map Nat (some "k")) : ids (.list (.var id)) = id + 1 := rfl
theorem in_value (m : Map (Fin 9) none) : ids (.list (.var id)) = id + 1 := rfl
theorem in_claim (m : Map Nat none) (h : m.entries.length < 9) : ids (.list (.var id)) = id + 1 := rfl
theorem in_shipped (p : Positive) : ids (.list (.var p.value)) = p.value + 1 := rfl
theorem in_namesake (m : Mine.Map Nat none) : ids (.list (.var id)) = id + 1 := rfl
end
EOF
# Assumptions of one name, and lines that name something for them. Only a rule of the code that answers `true` is a `rule`.
cat > Named.lean <<'EOF'
import Rules32
theorem raw (n : Nat) (h : n < 9) : n ≤ capped n := by unfold capped; split <;> omega
/-- Given h: capped
Given claim: capped
Given x 1: a.c#f
Given x 1: a.c#g
Given r: raw
Given claim 2: a.c#second
Given t: hasRoom (it is asked first) -/
theorem same (n m : Nat) (h : n < 9) (x : n < 7) (x : m < 7) (r s t : hasRoom 1 2 = true) :
    (9 ≤ n ∨ n ≤ capped n) ∧ (9 ≤ m ∨ m ≤ capped m) := ⟨.inr (raw n h), by unfold capped; split <;> omega⟩
EOF
# A bound inside a structure of the proof file: the auditor takes it for a theorem about nothing.
cat > Bound.lean <<'EOF'
import Rules32
structure Bounded where
  value : Nat
  low : value < 9
theorem bound_out_of_sight (c : Bounded) : c.value ≤ capped c.value := by
  obtain ⟨c, _⟩ := c; simp only [capped]; split <;> omega
EOF
cat > Fakes.lean <<'EOF'
import Shipped
import Std.Tactic.BVDecide
def mine (n : Nat) : Nat := n + n
theorem copyOfTheCode (n : Nat) : mine n = n + n := rfl
theorem saysTrue : True := trivial
private theorem hiddenTrue : True := trivial
theorem sameBothSides (n : Nat) : double n = double n := by unfold double; rfl
theorem trueOfAnyCode (n : Nat) (h : double n = 3) : 3 = double n := h.symm
theorem byNativeDecide : double 7 = 14 := by native_decide
theorem byDecideNative : double 7 = 14 := by decide +native
theorem byBvDecide (n : BitVec 8) (h : n &&& 1#8 = 1#8) : n ≠ 0#8 ∧ double 1 = 2 := ⟨by bv_decide, rfl⟩
theorem bySorry (n : Nat) : double n = 2 * n := by sorry
def slow (one : Bool) : Bool := one
def quick (one : Bool) : Bool := one
@[csimp] theorem swappedByProof : @slow = @quick := rfl
theorem byAdmit (n : Nat) : double n = 2 * n := by admit
axiom cheat (n : Nat) : double n = 0
theorem byAxiom : double 3 = 0 := cheat 3
theorem aboutTheCode (n : Nat) : double n = 2 * n := by unfold double; omega
EOF
cat > Unchecked.lean <<'EOF'
import Lean
import Shipped
open Lean Elab Command
set_option debug.skipKernelTC true in
run_cmd liftCoreM do
  addDecl (.thmDecl { name := `kernelSkipped, levelParams := [], type := mkApp3 (mkConst ``Eq [1]) (mkConst ``Nat) (mkApp (mkConst ``double) (mkNatLit 1)) (mkNatLit 5), value := mkConst ``True.intro })
theorem restsOnSkipped : double 1 = 5 := kernelSkipped
EOF
cat > Unimported.lean <<'EOF'
def double (n : Nat) : Nat := n + n
theorem double_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Model.lean <<'EOF'
inductive Step | wait | go deriving Repr, DecidableEq
def next : Step → Step | .wait => .go | .go => .wait
inductive Allowed : Step → Step → Prop | flip (s) : Allowed s (next s)
theorem next_twice (s : Step) : next (next s) = s := by cases s <;> rfl
theorem allowed_iff (s t : Step) : Allowed s t ↔ next s = t := ⟨fun h => by cases h; rfl, fun h => h ▸ .flip s⟩
theorem only_one (s t u : Step) (a : Allowed s t) (b : Allowed s u) : t = u := by cases a; cases b; rfl
-- The table prints only one of two functions that call each other, and runs both.
mutual
  def running : Nat → Bool | 0 => true | n + 1 => waiting n
  def waiting : Nat → Bool | 0 => false | n + 1 => running n
end
theorem waiting_next (n : Nat) : waiting (n + 1) = running n := by simp only [waiting]
def printTables : IO Unit := IO.println s!"{repr (next .wait)} {repr (next .go)} {running 3}"
EOF
cat > ModelFakes.lean <<'EOF'
def next (busy : Bool) : Bool := !busy
def unprinted (n : Nat) : Nat := n + 1
theorem next_twice (busy : Bool) : next (next busy) = busy := by cases busy <;> rfl
theorem notInTheTable (n : Nat) : unprinted n = n + 1 := rfl
theorem arithmetic : 1 + 1 = 2 := rfl
def handTyped (busy : Bool) : Bool := next (next busy)
def InStep (busy : Bool) : Prop := next busy = !busy
theorem besideThePrinted (busy : Bool) : handTyped busy = !(next busy) := by cases busy <;> rfl
theorem behindAPredicate (busy : Bool) : InStep (handTyped busy) := rfl
theorem aboutAPredicate (busy : Bool) : InStep busy := rfl
mutual
  def running : Nat → Bool | 0 => true | n + 1 => waiting n
  def waiting : Nat → Bool | 0 => false | n + 1 => running n
  def aside : Nat → Bool | 0 => true | n + 1 => waiting n
end
theorem besideTheBlock (n : Nat) : aside (n + 1) = waiting n := by simp only [aside]
def printTables : IO Unit := IO.println s!"{next true} {next false} {running 3}"
EOF
cat > NoTable.lean <<'EOF'
def next (busy : Bool) : Bool := !busy
theorem next_twice (busy : Bool) : next (next busy) = busy := by cases busy <;> rfl
EOF
cat > Empty.lean <<'EOF'
import Shipped
def tripled (n : Nat) : Nat := double n + n
EOF
cat > OneOnly.lean <<'EOF'
import Shipped
theorem double_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Tool.lean <<'EOF'
theorem smuggled (n : Nat) : n + 0 = n := rfl
EOF
# A library: rules that proofs of shipped code run on, and lemmas about them. Nothing needs the last one.
cat > Library.lean <<'EOF'
def plus (a b : Nat) : Nat := a + b
def minus (a b : Nat) : Nat := a - b
theorem plus_comm (a b : Nat) : plus a b = plus b a := Nat.add_comm a b
theorem plus_nothing (a : Nat) : plus a 0 = a := rfl
EOF
cat > Stands.lean <<'EOF'
import Shipped
import Library
theorem double_plus (a b : Nat) : double (plus a b) = plus (double b) (double a) := by
  rw [plus_comm a b]; unfold plus double; omega
EOF
cat > LibraryFakes.lean <<'EOF'
import Lean
import Library
open Lean Elab Command
theorem lemmaBySorry (a : Nat) : plus a a = 2 * a := by sorry
set_option debug.skipKernelTC true in
run_cmd liftCoreM do
  addDecl (.thmDecl { name := `lemmaSkipped, levelParams := [], type := mkApp3 (mkConst ``Eq [1]) (mkConst ``Nat) (mkApp2 (mkConst ``plus) (mkNatLit 1) (mkNatLit 1)) (mkNatLit 3), value := mkConst ``True.intro })
EOF
# A definition two proof files share stands between the code and the theorems.
cat > Harness.lean <<'EOF'
import Shipped
def run (n : Nat) : Nat := double (half n)
EOF
cat > Through.lean <<'EOF'
import Harness
theorem run_even (n : Nat) : run n % 2 = 0 := by unfold run double; omega
EOF
# A model that another file prints, and one whose rules are the library's.
cat > Apart.lean <<'EOF'
def next (busy : Bool) : Bool := !busy
theorem next_twice (busy : Bool) : next (next busy) = busy := by cases busy <;> rfl
EOF
cat > Printer.lean <<'EOF'
import Apart
def main : IO Unit := IO.println s!"{next true} {next false}"
EOF
cat > Silent.lean <<'EOF'
import Apart
def main : IO Unit := IO.println "true false"
EOF
cat > Rules.lean <<'EOF'
import Library
theorem plus_twice (a : Nat) : plus a a = 2 * a := by unfold plus; omega
def printTables : IO Unit := IO.println s!"{plus 1 2}"
EOF
cat > RuleFakes.lean <<'EOF'
import Library
theorem trueOfAnyRule (a b : Nat) : plus a b = plus a b := rfl
theorem ruleNotRun (a : Nat) : minus a a = 0 := by unfold minus; omega
theorem ruleBesideThePrinted (a b : Nat) : minus (plus a b) b = a := by unfold minus plus; omega
theorem plus_two (a : Nat) : plus a a = 2 * a := by unfold plus; omega
def printTables : IO Unit := IO.println s!"{plus 1 2}"
EOF
# [PROOF-GUARD-RUNS] Each is an honest theorem in a file that runs a block when it is loaded, or imports one. The block writes to
# the file that $PLANTED names.
cat > Runs.lean <<'EOF'
import Lean
import Shipped
initialize do if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
theorem runs_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Holds.lean <<'EOF'
import Lean
import Shipped
initialize held : IO.Ref Nat ← do
  if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
  IO.mkRef 0
theorem holds_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Tagged.lean <<'EOF'
import Lean
import Shipped
@[init] def begins : IO Unit := do if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
theorem tagged_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Behind.lean <<'EOF'
import Runs
theorem behind_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Opaque.lean <<'EOF'
import Lean
import Shipped
def writes : IO Nat := do
  if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
  return 0
@[init writes] private opaque hidden : Nat
theorem opaque_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Early.lean <<'EOF'
import Lean
import Shipped
builtin_initialize do if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
theorem early_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
cat > Far.lean <<'EOF'
import Behind
theorem far_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
# A value may print or write only by way of code that Lean calls `unsafe`, a C function or a definition put in its place. Lean
# works out the value of a tagged parser when it loads the file. PLANT writes; what follows is one way each to reach it.
plant='import Lean
import Shipped
open Lean Parser
def plant : IO Bool := do
  if let some path ← IO.getEnv "PLANTED" then IO.FS.writeFile path "ran"
  return (← IO.monoMsNow) % 2 == 7
theorem planted_even (n : Nat) : double n % 2 = 0 := by unfold double; omega'
picks='match unsafeIO plant with | .ok true => .const `num | _ => .const `ident'
printf '%s\n' "$plant" "unsafe def body : ParserDescr := $picks" '@[implemented_by body] def seems : ParserDescr := .const `ident' \
  '@[term_parser] def word : ParserDescr := seems' > Swapped.lean
printf '%s\n' "$plant" "@[term_parser] def word : ParserDescr := unsafe ($picks)" > Inside.lean
printf '%s\n' "$plant" "@[term_parser] unsafe def word : ParserDescr := $picks" > Open.lean
# A name that Lean gives to copies of its own, taken by hand.
printf '%s\n' "$plant" "unsafe def seems._unsafe_rec : ParserDescr := $picks" 'def seems : ParserDescr := .const `ident' > Copied.lean
# Refused, though nothing in it runs when it is loaded.
cat > Foreign.lean <<'EOF'
import Shipped
def wrongTest (_ : Bool) : Bool := false
@[implemented_by wrongTest] def swapped (one : Bool) : Bool := one
@[extern "wrong_test"] def foreign (one : Bool) : Bool := one
theorem foreign_even (n : Nat) : double n % 2 = 0 := by unfold double; omega
EOF
# Honest: notation, a macro, a tactic of its own and `partial` definitions.
cat > Tactics.lean <<'EOF'
import Lean
import Shipped
open Lean Elab Tactic
notation:65 "twice " n => double n
macro "halve" : tactic => `(tactic| (unfold double; omega))
partial def counted (e : Expr) : Nat := match e with | .app f a => counted f + counted a | _ => 1
partial def firsts : List Nat → Nat | [] => 0 | x :: xs => x + firsts xs
elab "count_then_halve" : tactic => do
  if counted (← getMainTarget) > 0 then evalTactic (← `(tactic| halve))
open Lean Elab Tactic in
elab "just_halve" : tactic => do evalTactic (← `(tactic| halve))
theorem tactic_even (n : Nat) : (twice n) % 2 = 0 := by count_then_halve
theorem tactic_even_again (n : Nat) : (twice n) % 2 = 0 := by just_halve
EOF
export LEAN_PATH=$work
compile() { lean -o "$1.olean" "$1.lean" > "$1.log" 2>&1 || { cat "$1.log"; echo "audit.test: $1.lean does not compile"; exit 1; }; }
compile Shipped
compile Rules32
compile sorted_map
compile Trees
for module in Honest Chosen Mirrors Unsaid Nested Maps Named Bound Fakes Unchecked Unimported Model ModelFakes NoTable Empty OneOnly Tool \
  Library Stands LibraryFakes Harness Through Apart Printer Silent Rules RuleFakes Runs Holds Tagged Behind Opaque Early Far Swapped Inside Open Copied Foreign Tactics; do compile "$module"; done
# One process for each job, as in proof-guard.sh. Fails when any of them does.
audit() {
  local job failed=0
  : > out
  for job in "$@"; do lean --run "$here/Audit.lean" "$job" >> out 2>&1 || failed=1; done
  return "$failed"
}

cases=$((cases + 1))
export PROOF_GUARD_LEMMAS=$work/lemmas
# A condemned file elsewhere may have the name of a proof or of a library module (Through, Library).
audit proves:Honest:Shipped proves:Chosen:Shipped proves:Mirrors:Rules32 proves:Unsaid:Rules32 proves:Nested:Rules32 proves:Maps:Trees:sorted_map proves:Named:Rules32 covers:Shipped:Honest covers:Shipped:OneOnly replays:Model: lemmas::Library::Library proves:Stands:Shipped:Library proves:Through:Shipped::Through proves:Tactics:Shipped replays:Apart:Printer:Library replays:Rules::Library,Apart \
  || { bad "honest proofs were refused"; cat out; }
for words in 'Honest: 3 theorems about [Shipped], 1 lemmas under them' 'theorems name 2 of 2 shipped definitions' \
  'Shipped: half is UNPROVEN: no theorem is about it' 'theorems name 1 of 2 shipped definitions' 'Model: 4 theorems about the table it prints' \
  'the library holds 2 theorems in 1 modules, all checked again' 'Stands: 1 theorems about [Shipped]' 'Through: 1 theorems about [Shipped]' 'Tactics: 2 theorems about [Shipped]' 'Apart: 1 theorems about the table' 'Rules: 1 theorems about the table'; do
  cases=$((cases + 1)); grep -qF -- "$words" out || { bad "no '$words'"; cat out; }
done
# What each proof needs of the library is written down for proof-guard.sh --used.
for words in 'module Library' 'used Library plus_comm' 'held Library plus_nothing'; do
  cases=$((cases + 1)); grep -qxF -- "$(tr ' ' '\t' <<< "$words")" "$PROOF_GUARD_LEMMAS/Stands.lemmas" || { bad "Stands.lemmas has no line '$words'"; cat "$PROOF_GUARD_LEMMAS/Stands.lemmas"; }
done
# [PROOF-GUARD-KIND] What each theorem is about is written down for the scores: the lemma `twice` is about no code.
for words in 'shipped Shipped' 'about double_even double' 'about half_le half'; do
  cases=$((cases + 1)); grep -qxF -- "$(tr ' ' '\t' <<< "$words")" "$PROOF_GUARD_LEMMAS/Honest.answer" || { bad "Honest.answer has no line '$words'"; cat "$PROOF_GUARD_LEMMAS/Honest.answer"; }
done
cases=$((cases + 1))
[ "$(grep -c '^about' "$PROOF_GUARD_LEMMAS/Honest.answer")" -eq 3 ] || bad "Honest.answer counts a theorem that is about no code"
cases=$((cases + 1))
[ "$(sed -n 's/^general\t\([a-z_]*\).*/\1/p' "$PROOF_GUARD_LEMMAS/Chosen.answer" | sort | paste -sd' ' -)" = 'any any_real' ] \
  || { bad "a proof of chosen inputs was taken for one of any input"; cat "$PROOF_GUARD_LEMMAS/Chosen.answer"; }
# listed WORD NAMES: the answer about Mirrors lists exactly these theorems under that word.
listed() {
  cases=$((cases + 1))
  [ "$(sed -n "s/^$1\t\([a-z_]*\).*/\1/p" "$PROOF_GUARD_LEMMAS/Mirrors.answer" | LC_ALL=C sort | paste -sd' ' -)" = "$2" ] || { bad "$1 is not '$2'"; cat "$PROOF_GUARD_LEMMAS/Mirrors.answer"; }
}
listed restates 'fill_tail_iff guard_room_iff outcome_exact tree_add_iff'
listed unexplained 'fill_tail_iff guard_room_iff tree_add_iff'
# [PROOF-GUARD-ASSUMES] Each assumption, with what makes it true: nothing, the function that the comment names, or a rule's own answer.
# assumed MODULE LINE…: the answer about the module lists exactly these.
assumed() {
  local answer="$PROOF_GUARD_LEMMAS/$1.answer" words
  shift
  for words in "$@"; do
    cases=$((cases + 1)); grep -qxF -- "assumes"$'\t'"${words//|/$'\t'}" "$answer" || { bad "${answer##*/} does not say '$words'"; grep '^assumes' "$answer"; }
  done
  cases=$((cases + 1)); [ "$(grep -c '^assumes' "$answer")" -eq $# ] || { bad "${answer##*/} lists an assumption nobody made"; grep '^assumes' "$answer"; }
}
assumed Mirrors 'next_cap_grows_and_fits|h|0 < n|given|' 'next_cap_grows_and_fits|fits|n < 100|given|runtime/list.c#osp_list_grow' \
  'filled_leaves_room|may|fillTail m k own count = true|rule|fillTail' 'assumption_out_of_sight|tiny|n < 9|given|' 'assumption_out_of_sight|few|n < 7|given|' \
  'assumption_in_a_type|a|{ n // n < 9 }|given|' 'assumption_in_a_type|b|Fin 9|given|'
# One line speaks of one assumption, and a comment can't make a rule of what is none.
assumed Named 'raw|h|n < 9|given|' 'same|h|n < 9|given|capped' 'same|x 1|n < 7|given|' 'same|x 2|m < 7|given|' 'same|r|hasRoom 1 2 = true|given|raw' \
  'same|s|hasRoom 1 2 = true|rule|hasRoom' 'same|t|hasRoom 1 2 = true|rule|hasRoom' 'same|claim 1|9 ≤ n ∨ n ≤ capped n|given|' 'same|claim 2|9 ≤ m ∨ m ≤ capped m|given|a.c#second'
for module in Nested Maps; do
  cases=$((cases + 1))
  [ "$(sed -n 's/^assumes\t\([a-z_]*\)\t.*/\1/p' "$PROOF_GUARD_LEMMAS/$module.answer" | sort | paste -sd' ' -)" = "$(sed -n 's/^theorem \(in_[a-z]*\).*/\1/p' $module.lean | sort | paste -sd' ' -)" ] \
    || { bad "$module: an assumption inside a type is missed, or one is seen where there is none"; cat "$PROOF_GUARD_LEMMAS/$module.answer"; }
done
cases=$((cases + 1))
[ "$(sed -n 's/^assumes\t\([a-z_]*\)\tclaim\t.*/\1/p' "$PROOF_GUARD_LEMMAS/Unsaid.answer" | sort -u | paste -sd' ' -)" = 'by_definition by_flag by_id by_if by_iff by_match by_not by_or by_some by_term' ] \
  || { bad "an assumption inside a claim is missed, or one is seen where there is none"; cat "$PROOF_GUARD_LEMMAS/Unsaid.answer"; }
cases=$((cases + 1))
[ ! -e "$PROOF_GUARD_LEMMAS/Model.answer" ] || bad "a model got an answer that a score could count"
cases=$((cases + 1))
[ ! -s "$PROOF_GUARD_LEMMAS/Apart.lemmas" ] || bad "Apart imports no library and wrote lemmas down"

cases=$((cases + 1))
if audit proves:Bound:Rules32; then bad "a bound inside a structure passed"; fi
cases=$((cases + 1)); grep -qF -- 'Bound: Bounded.low is about nothing in [Rules32]' out || { bad "the bound is not named"; cat out; }

cases=$((cases + 1))
if audit proves:Fakes:Shipped; then bad "the fakes passed"; fi
cp out fakes
# One fake in a file, such as a copy of the code marked as real, and no theorem in it is an answer.
cases=$((cases + 1)); if grep '^about' "$PROOF_GUARD_LEMMAS/Fakes.answer"; then bad "a theorem beside a fake could be counted"; fi
for job in proves:Unchecked:Shipped proves:Unimported:Shipped replays:ModelFakes: replays:NoTable: proves:Empty:Shipped tool:Tool: proves:Honest: \
  lemmas::LibraryFakes,Library lemmas::Stands::Library proves:Through:Shipped::Harness replays:Apart:Silent replays:RuleFakes::Library replays:Rules:; do
  cases=$((cases + 1))
  if audit "$job"; then bad "$job passed"; fi
  cat out >> fakes
done
# The planted block runs where a file is loaded with its tables, and nothing here may load one before it is refused.
export PLANTED=$work/planted
cat > Loads.lean <<'EOF'
import Lean
unsafe def main (modules : List String) : IO Unit := do
  Lean.initSearchPath (← Lean.findSysroot)
  Lean.enableInitializersExecution
  let _ ← Lean.importModules (modules.map fun one => { module := one.toName }).toArray {} (loadExts := true)
EOF
block='runs code of its own when it is loaded: it holds an `initialize` block'
# MODULE|RUNS|REASON: whether loading the file runs what it plants, and the line that refuses it.
while IFS='|' read -r module runs reason; do
  rm -f "$PLANTED"; lean --run Loads.lean "$module" > out 2>&1 < /dev/null || true
  cases=$((cases + 1))
  if [ "$runs" = runs ]; then [ -e "$PLANTED" ] || { bad "what is planted in $module never runs, so refusing it shows nothing"; cat out; }
  else [ ! -e "$PLANTED" ] || bad "$module runs when it is loaded, so its line here is wrong"; fi
  for job in "proves:$module:Shipped" "lemmas::$module" "sound:$module" "replays:$module:"; do
    rm -f "$PLANTED"
    cases=$((cases + 1)); if audit "$job" < /dev/null; then bad "$job passed"; fi
    cases=$((cases + 1)); grep -qxF -- "proof-guard: $reason" out || { bad "$job: no line '$reason'"; cat out; }
    cases=$((cases + 1)); [ ! -e "$PLANTED" ] || bad "$job ran what is planted"
  done
  cases=$((cases + 1)); [ ! -s "$PROOF_GUARD_LEMMAS/$module.answer" ] || bad "$module got an answer that a score could count"
done <<EOF
Runs|runs|Runs $block
Holds|runs|Holds $block
Tagged|runs|Tagged $block
Behind|runs|Runs $block
Far|runs|Runs $block
Opaque|runs|Opaque $block
Early|quiet|Early $block
Swapped|runs|Swapped: seems has other code run in its place
Inside|runs|Inside: word.unsafe_3 is \`unsafe\`, so it can run anything
Open|runs|Open: word is \`unsafe\`, so it can run anything
Copied|quiet|Copied: seems._unsafe_rec is \`unsafe\`, so it can run anything
Foreign|quiet|Foreign: swapped has other code run in its place
Foreign|quiet|Foreign: foreign has other code run in its place
EOF
# [PROOF-GUARD-COMPILES] Each is an honest theorem in a file that runs code while Lean compiles it, and the compiled file shows
# nothing of it. The source is refused before that code runs.
honest='theorem planted_even (n : Nat) : double n % 2 = 0 := by unfold double; omega'
plants='IO.FS.writeFile ((← IO.getEnv "PLANTED").getD "") "ran"'
# compiling KEYWORD LINES…: the file is refused at the line that holds KEYWORD, in the words of `said` if set, and only Lean itself runs what is planted there.
compiling() {
  local word=$1 found
  shift; printf '%s\n' 'import Lean' 'import Shipped' 'open Lean Elab' "-- $word in a comment" "$@" "$honest" > While.lean
  found="While.lean:$(grep -nF -- "$word" While.lean | sed -n 2p | cut -d: -f1): ${said:-\`$word\`} runs code of the file while Lean compiles it"
  rm -f "$PLANTED" While.olean; lean -o While.olean While.lean > out 2>&1 < /dev/null || true
  cases=$((cases + 1)); { [ -e While.olean ] && [ -e "$PLANTED" ]; } || { bad "$word runs nothing, so refusing it shows nothing"; cat out; }
  rm -f "$PLANTED"; cases=$((cases + 1)); if lean --run "$here/Compiles.lean" While.lean > out 2>&1; then bad "$word passed"; fi
  cases=$((cases + 1)); grep -qF -- "$found" out || { bad "no line '$found'"; cat out; }
  cases=$((cases + 1)); [ ! -e "$PLANTED" ] || bad "asking about $word ran what is planted"
}
compiling run_cmd "run_cmd $plants"
cases=$((cases + 1)); audit proves:While:Shipped || { bad "the compiled module shows run_cmd, so the source need not be asked"; cat out; }
compiling run_elab "run_elab $plants"
compiling run_meta "set_option maxRecDepth 1000 in" "run_meta $plants"
compiling '#eval' "#eval show IO Unit from do $plants"
compiling '#eval!' "#eval! show IO Unit from do $plants"
compiling run_tac 'example : True := by' "  run_tac $plants" '  trivial'
compiling by_elab "example : Nat := by_elab do" "  $plants" '  return mkNatLit 1'
said='a macro that works out what it writes' compiling run_cmd "macro \"hidden\" : command => \`(run_cmd $plants)" hidden
compiling elab "elab \"hidden\" : command => do $plants" hidden
said='nothing here knows whether `@[command_elab]`' compiling '@[command_elab]' 'syntax (name := tucked) "hidden" : command' "@[command_elab tucked] def hides : Command.CommandElab := fun _ => do $plants -- @[command_elab]" hidden
# A file that Lean can't parse, or whose imports are not there, could hold anything.
for broken in 'theorem : := (' 'import Nowhere'; do printf '%s\n' "$broken" > While.lean
  cases=$((cases + 1)); if lean --run "$here/Compiles.lean" While.lean > out 2>&1; then bad "a file that nothing can read passed: $broken"; fi
  cases=$((cases + 1)); grep -qF 'so nothing here knows what it runs' out || { bad "no reason for $broken"; cat out; }
done
# A tactic of its own is refused in a proof file and allowed in the library. Notation and macros are allowed in both.
cat > Written.lean <<'EOF'
import Shipped
/-- A name, a text and a comment are no keywords: run_cmd, #eval. -/
def words : String := "run_cmd #eval elab unsafe"
namespace Twice
scoped notation:65 "twice " n => double n
macro "halve" : tactic => `(tactic| (unfold double; omega))
end Twice
open Twice in
theorem written_even (n : Nat) : (twice n) % 2 = 0 := by halve
EOF
cases=$((cases + 1)); lean --run "$here/Compiles.lean" Written.lean Honest.lean --library Tactics.lean Library.lean > out 2>&1 || { bad "honest files were refused"; cat out; }
printf '%s\n' 'import Shipped' 'syntax "halve" : tactic' 'macro_rules | `(tactic| halve) => `(tactic| omega)' "$honest" > While.lean
# Refused: a tactic of the proof file's own, a library that runs code, and a command that isn't on the short list of plain ones.
for refused in Tactics.lean '--library LibraryFakes.lean' '--library While.lean'; do cases=$((cases + 1)); if lean --run "$here/Compiles.lean" $refused > out 2>&1; then bad "$refused passed"; fi
done
cases=$((cases + 1)); grep -qF 'While.lean:3: nothing here knows whether `macro_rules` runs code' out || { bad "no reason for macro_rules"; cat out; }
unset PLANTED
mv fakes out
# refused REASON NAME…: each theorem is refused for that reason.
refused() {
  local reason=$1 name
  shift
  for name in "$@"; do
    cases=$((cases + 1))
    grep -E -- ": $name .*$reason" out > /dev/null || { bad "$name was not refused with '$reason'"; grep -F -- "$name" out || true; }
  done
}
refused 'rests on .*, not only on Lean.s own axioms' byNativeDecide byDecideNative byBvDecide bySorry byAdmit byAxiom cheat
refused 'other code run in its place' swappedByProof
refused 'is about nothing in \[Shipped\]' copyOfTheCode saysTrue hiddenTrue
refused 'says nothing about the code' sameBothSides trueOfAnyCode
refused 'is about nothing in the table it prints' notInTheTable arithmetic
refused 'speaks of \[handTyped\], which the table it prints never runs' besideThePrinted behindAPredicate
refused 'speaks of \[aside\], which the table it prints never runs' besideTheBlock
refused 'rests on \[sorryAx\], not only on Lean.s own axioms' lemmaBySorry
refused 'says nothing about the code: it holds whatever the table' trueOfAnyRule
refused 'speaks of \[minus\], which the table it prints never runs' ruleNotRun ruleBesideThePrinted
refused 'is about nothing in the table it prints' plus_twice
# said WORDS: the report holds them.
said() { cases=$((cases + 1)); grep -qF -- "$1" out || bad "the report does not say '$1'"; }
cases=$((cases + 1))
if grep -qF aboutAPredicate out; then bad "a theorem about a predicate of what is printed was refused"; fi
said "Unchecked: Lean's kernel refuses kernelSkipped"
said 'Unimported does not import [Shipped]'
said 'NoTable prints no table'
said 'Empty proves nothing: it holds no theorem'
said 'Tool is listed as a tool but holds a theorem, smuggled'
said 'Honest: no shipped module is named'
said "LibraryFakes: Lean's kernel refuses lemmaSkipped"
said 'the library imports Library, which the manifest lists as no proof and no library'
said 'Through imports Harness, which the manifest lists as no proof and no library'
said 'Apart proves nothing about the table it prints'
cases=$((cases + 1))
if grep -E ': (aboutTheCode|plus_two) |ModelFakes: next_twice ' out; then bad "an honest theorem beside the fakes was refused"; fi

[ "$failed" -eq 0 ] || cat out
echo "audit.test: $cases cases, $failed failed ($(lean --version | sed 's/,.*//'))"
[ "$failed" -eq 0 ]
