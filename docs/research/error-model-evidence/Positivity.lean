/-! [EFFECTS-DIV-POSITIVITY] Kernel model of the positivity rule for function-typed data.

A data type is non-positive when it, or any type in its strongly connected component
of the type-dependency graph (following aliases, records, unions and type arguments),
occurs to the left of an arrow in one of its own constructor fields. Calling a function
value whose type mentions a non-positive type carries `div`; a named call is unchanged.

Sources: Coquand and Paulin, Inductively defined types (COLOG-88, LNCS 417, 1990);
Mendler, Inductive types and type constraints in the second-order lambda calculus
(APAL 51, 1991). Without negative occurrences, recursion through data alone cannot
diverge; Landin's knot needs one.

The file proves three things, each replayed on every Osprey kernel:
* the checker's decision on the agreed rejected and accepted examples;
* Landin's knot (`run (Roll u) = u (Roll u)`) never returns under any fuel;
* a call graph whose every edge lowers a rank terminates within that rank. Named edges
  get their rank from the acyclic named call graph; value edges get theirs from the type
  depth that positivity guarantees, and a self edge (the knot) admits no rank. -/

namespace Positivity

/-- What a type mentions: a declared type by index, or a type parameter. -/
inductive Atom where
  | name (n : Nat)
  | par (i : Nat)

def Atom.isPar : Atom → Bool
  | .par _ => true
  | .name _ => false

def Atom.name? : Atom → Option Nat
  | .name n => some n
  | .par _ => none

/-- Type expressions. Records and unions flatten to their constructor fields; an alias
is a declaration with its body as the one field. -/
inductive Ty where
  | base
  | ref (n : Nat)
  | par (i : Nat)
  | arrow (dom cod : Ty)
  | app (head arg : Ty)

/-- Declarations by index: each entry lists every constructor field. -/
abbrev Env := List (List Ty)

def fields (env : Env) (n : Nat) : List Ty := env.getD n []

def atoms : Ty → List Atom
  | .base => []
  | .ref n => [.name n]
  | .par i => [.par i]
  | .arrow d c => atoms d ++ atoms c
  | .app h a => atoms h ++ atoms a

/-- A type argument is negative when its head uses some parameter negatively, judged by
the previous approximation `prev`. A head applied to earlier arguments (`Map<K, V>`) is
judged by its declaration; any other head is treated as negative. -/
def headNeg (env : Env) (prev : Ty → List Atom) : Ty → Bool
  | .ref n => (fields env n).any fun t => (prev t).any Atom.isPar
  | .app h _ => headNeg env prev h
  | _ => true

/-- One step of the negative-occurrence analysis: everything left of an arrow, plus
the arguments of heads that use a parameter negatively. -/
def negStep (env : Env) (prev : Ty → List Atom) : Ty → List Atom
  | .base => []
  | .ref _ => []
  | .par _ => []
  | .arrow d c => atoms d ++ negStep env prev c
  | .app h a => negStep env prev h ++ negStep env prev a ++
      (if headNeg env prev h then atoms a else [])

/-- Least fixpoint from below, iterated `k` times. -/
def negAtoms (env : Env) : Nat → Ty → List Atom
  | 0 => fun _ => []
  | k + 1 => negStep env (negAtoms env k)

def edges (env : Env) (n : Nat) : List Nat :=
  (fields env n).flatMap fun t => (atoms t).filterMap Atom.name?

def reach (env : Env) : Nat → Nat → Nat → Bool
  | 0, a, b => a == b
  | k + 1, a, b => a == b || (edges env a).any fun m => reach env k m b

def sameScc (env : Env) (a b : Nat) : Bool :=
  reach env env.length a b && reach env env.length b a

def mentionsScc (env : Env) (d : Nat) : Atom → Bool
  | .name n => sameScc env d n
  | .par _ => false

/-- The rule: some member of `d`'s component has a field where a member of the
component occurs negatively. -/
def nonPositive (env : Env) (d : Nat) : Bool :=
  (List.range env.length).any fun m =>
    sameScc env d m && (fields env m).any fun t =>
      (negAtoms env (env.length + 1) t).any (mentionsScc env d)

/-- A call of a function value of type `callee` carries `div` when the type mentions a
non-positive type; a named call never does under this rule. -/
def callCarriesDiv (env : Env) (named : Bool) (callee : Ty) : Bool :=
  !named && (atoms callee).any fun a =>
    match a with
    | .name n => nonPositive env n
    | .par _ => false

/-- Substitutes a generic function's instantiation for its type parameters. -/
def inst (args : List Ty) : Ty → Ty
  | .base => .base
  | .ref n => .ref n
  | .par i => args.getD i .base
  | .arrow d c => .arrow (inst args d) (inst args c)
  | .app h a => .app (inst args h) (inst args a)

/-- The rule after instantiation: a value call inside a generic function carries `div` at
every call site whose instantiation makes the callee's type mention a non-positive type. -/
def instCallCarriesDiv (env : Env) (named : Bool) (args : List Ty) (callee : Ty) : Bool :=
  callCarriesDiv env named (inst args callee)

/-! Rejected examples. -/

/-- `type Fix = Roll { u: fn(Fix) -> int }` -/
def fixEnv : Env := [[.arrow (.ref 0) .base]]

theorem fix_rejected : nonPositive fixEnv 0 = true := rfl

/-- `fn run(f) = match f { Roll { u } => u(f) }`: the call `u(f)` has type `fn(Fix) -> int`. -/
theorem fix_value_call_carries_div :
    callCarriesDiv fixEnv false (.arrow (.ref 0) .base) = true := rfl

theorem fix_named_call_unchanged :
    callCarriesDiv fixEnv true (.arrow (.ref 0) .base) = false := rfl

/-- `type F = fn(Knot) -> int` (index 0) with `type Knot = K { f: F }` (index 1). -/
def aliasEnv : Env := [[.arrow (.ref 1) .base], [.ref 0]]

theorem alias_knot_rejected : nonPositive aliasEnv 1 = true := rfl

theorem alias_itself_rejected : nonPositive aliasEnv 0 = true := rfl

/-- Pi8's bypass: `fn app<T>(h: fn(T) -> int, x: T) = h(x)` called as `app(u, f)` with
`T := Fix`. Judged generically the callee `fn(T) -> int` mentions no declared type, but
at the instantiation the call is the knot's value call. -/
theorem generic_value_call_judged_generically_misses :
    callCarriesDiv fixEnv false (.arrow (.par 0) .base) = false := rfl

theorem generic_value_call_at_fix_carries_div :
    instCallCarriesDiv fixEnv false [.ref 0] (.arrow (.par 0) .base) = true := rfl

theorem generic_value_call_at_int_total :
    instCallCarriesDiv fixEnv false [.base] (.arrow (.par 0) .base) = false := rfl

/-- `type A = A1 { b: B }` (index 0) with `type B = B1 { g: fn(A) -> int }` (index 1). -/
def mutualEnv : Env := [[.ref 1], [.arrow (.ref 0) .base]]

theorem mutual_a_rejected : nonPositive mutualEnv 0 = true := rfl

theorem mutual_b_rejected : nonPositive mutualEnv 1 = true := rfl

/-- Through a type argument: `type Box<T> = B { f: fn(T) -> int }` (index 0) with
`type Z = Z1 { b: Box<Z> }` (index 1). -/
def boxEnv : Env := [[.arrow (.par 0) .base], [.app (.ref 0) (.ref 1)]]

theorem type_argument_rejected : nonPositive boxEnv 1 = true := rfl

/-! Accepted examples. -/

/-- `type List<T> = Nil | Cons { head: T, tail: List<T> }` (index 0) with
`type Tree = Leaf | Node { kids: List<Tree> }` (index 1). -/
def treeEnv : Env := [[.par 0, .app (.ref 0) (.par 0)], [.app (.ref 0) (.ref 1)]]

theorem tree_accepted : nonPositive treeEnv 1 = false := rfl

theorem list_accepted : nonPositive treeEnv 0 = false := rfl

/-- A two-argument head: `type Map<K, V> = Empty | Entry { key: K, value: V, rest: Map<K, V> }`
(index 0) with `type Forest = Forest { trees: Map<int, Forest> }` (index 1). -/
def mapEnv : Env :=
  [[.par 0, .par 1, .app (.app (.ref 0) (.par 0)) (.par 1)],
   [.app (.app (.ref 0) .base) (.ref 1)]]

theorem two_argument_head_accepted : nonPositive mapEnv 1 = false := rfl

/-- The same two-argument head over a negative parameter still rejects:
`type Pair<A, B> = P { f: fn(B) -> A }` (index 0) with `type W = W1 { p: Pair<int, W> }`. -/
def pairEnv : Env := [[.arrow (.par 1) (.par 0)], [.app (.app (.ref 0) .base) (.ref 1)]]

theorem two_argument_negative_rejected : nonPositive pairEnv 1 = true := rfl

/-- `type Cb = Cb { on: fn(int) -> Cb }`: the type appears only right of the arrow. -/
def cbEnv : Env := [[.arrow .base (.ref 0)]]

theorem callback_accepted : nonPositive cbEnv 0 = false := rfl

theorem callback_value_call_total :
    callCarriesDiv cbEnv false (.arrow .base (.ref 0)) = false := rfl

/-- An unrelated function-typed field is positive: `type H = H1 { f: fn(Tree) -> int }`. -/
def unrelatedEnv : Env := [[], [.arrow (.ref 0) .base]]

theorem unrelated_arrow_accepted : nonPositive unrelatedEnv 1 = false := rfl

/-- `any` can hold a value of every declared type, so it is a declaration (index 0)
whose fields reach all of them. `type Crate = { payload: any }` (1) and
`type Holder = { hold: fn(Crate) -> int ![] }` (2) close the knot through the erased
value (`effect_rows/positivity.rs`), while `type Tool = { apply: fn(int) -> int ![] }`
(3) stays positive beside them. -/
def anyEnv : Env := [[.ref 1, .ref 2, .ref 3], [.ref 0], [.arrow (.ref 1) .base],
  [.arrow .base .base]]

theorem any_holder_rejected : nonPositive anyEnv 2 = true := rfl

theorem any_crate_rejected : nonPositive anyEnv 1 = true := rfl

theorem any_int_field_accepted : nonPositive anyEnv 3 = false := rfl

/-! Landin's knot diverges: each step calls `u` with the same `Roll u`. -/

/-- `run (Roll run)` with `k` steps of fuel: it calls itself on the same argument. -/
def knot : Nat → Option Nat
  | 0 => none
  | k + 1 => knot k

theorem knot_never_returns : ∀ k, knot k = none
  | 0 => rfl
  | k + 1 => knot_never_returns k

/-! A ranked call graph terminates. -/

/-- A call chain: each consecutive pair is an edge of `step`. -/
def Chain (step : Nat → Nat → Bool) : List Nat → Prop
  | [] => True
  | [_] => True
  | a :: b :: rest => step a b = true ∧ Chain step (b :: rest)

/-- Every call chain from `a` has at most `rank a` calls when each edge lowers the rank. -/
theorem ranked_chain_bounded (step : Nat → Nat → Bool) (rank : Nat → Nat)
    (lowers : ∀ a b, step a b = true → rank b < rank a) :
    ∀ (rest : List Nat) (a : Nat), Chain step (a :: rest) → rest.length ≤ rank a
  | [], _, _ => Nat.zero_le _
  | b :: rest, a, ⟨edge, tail⟩ =>
    Nat.succ_le_of_lt
      (Nat.lt_of_le_of_lt (ranked_chain_bounded step rank lowers rest b tail) (lowers a b edge))

/-- The link to the rule: when every call the checker leaves without `div` lowers a rank
(named calls by the acyclic call graph, value calls by positive type depth), every chain of
such calls is bounded. Calls flagged `div` are exactly the ones left out, among them the
knot's self edge (`fix_value_call_carries_div`). -/
theorem total_calls_bounded (edge carriesDiv : Nat → Nat → Bool) (rank : Nat → Nat)
    (lowers : ∀ a b, edge a b = true → carriesDiv a b = false → rank b < rank a) :
    ∀ (rest : List Nat) (a : Nat),
      Chain (fun x y => edge x y && !carriesDiv x y) (a :: rest) → rest.length ≤ rank a :=
  ranked_chain_bounded _ rank fun a b h => by
    revert h
    cases he : edge a b <;> cases hd : carriesDiv a b <;> intro h
    · exact absurd h (by decide)
    · exact absurd h (by decide)
    · exact lowers a b he hd
    · exact absurd h (by decide)

/-- The knot's self edge admits no rank, so no termination measure covers it. -/
theorem self_edge_has_no_rank (step : Nat → Nat → Bool) (rank : Nat → Nat) (a : Nat)
    (self : step a a = true) : ¬ (∀ x y, step x y = true → rank y < rank x) :=
  fun lowers => Nat.lt_irrefl (rank a) (lowers a a self)

end Positivity
