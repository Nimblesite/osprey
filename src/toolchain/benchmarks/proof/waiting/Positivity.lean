/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: src/toolchain/crates/osprey-types/src/effect_rows/positivity.rs#nonPositive
   Why not yet: the Rust positivity check is handwritten and the generator needs enums and recursion first. Nothing in this folder is linked to shipped code, so nothing here counts.
   Restored from git 630e1f6b^:src/toolchain/benchmarks/proof/error-model/Positivity.lean in the same form. -/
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

/-- Generic bounded reachability in a finite adjacency graph. -/
def gReach (adj : Nat → List Nat) : Nat → Nat → Nat → Bool
  | 0, a, b => a == b
  | k + 1, a, b => a == b || (adj a).any fun m => gReach adj k m b

def reach (env : Env) : Nat → Nat → Nat → Bool :=
  gReach (edges env)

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

/-! Proving that the checker establishes the decreasing rank. -/

/-- Structural list `[n - 1, ..., 0]` with axiom-free length and membership proofs. -/
def natRange : Nat → List Nat | 0 => [] | k + 1 => k :: natRange k

/-- Number of vertices `< n` reachable from `a` in `adj`. -/
def graphRank (adj : Nat → List Nat) (n a : Nat) : Nat :=
  ((natRange n).filter fun y => gReach adj n a y).length

/-- Type-graph rank of declared type `d`: count of declared types reachable from `d`. -/
def typeRank (env : Env) (d : Nat) : Nat := graphRank (edges env) env.length d

/-- All edges from vertices `< n` land in `< n`. -/
def GraphClosed (adj : Nat → List Nat) (n : Nat) : Prop :=
  ∀ u, u < n → ∀ v, v ∈ adj u → v < n

private theorem bool_or_eq_true {a b : Bool} : (a || b) = true → a = true ∨ b = true := by
  cases a <;> cases b <;> intro h
  · cases h
  · exact Or.inr rfl
  · exact Or.inl rfl
  · exact Or.inl rfl

private theorem bool_or_inl {a b : Bool} (h : a = true) : (a || b) = true := by rw [h]; rfl
private theorem bool_or_inr {a b : Bool} (h : b = true) : (a || b) = true := by cases a <;> rw [h] <;> rfl

private theorem list_any_true_of_mem {α : Type} {p : α → Bool} {x : α} :
    ∀ {xs : List α}, x ∈ xs → p x = true → xs.any p = true
  | [], h, _ => nomatch h
  | _ :: _, .head _, hp => bool_or_inl hp
  | _ :: _, .tail _ hm, hp => bool_or_inr (list_any_true_of_mem hm hp)

private theorem list_mem_of_any_true {α : Type} {p : α → Bool} :
    ∀ {xs : List α}, xs.any p = true → ∃ x, x ∈ xs ∧ p x = true
  | [], h => by cases h
  | y :: ys, h => by
    cases bool_or_eq_true h with
    | inl hy => exact ⟨y, .head ys, hy⟩
    | inr hys => exact Exists.elim (list_mem_of_any_true hys) fun x hx => ⟨x, .tail y hx.1, hx.2⟩

private theorem list_mem_append_left {α : Type} {x : α} {xs ys : List α} : x ∈ xs → x ∈ xs ++ ys := by
  induction xs with | nil => intro h; exact nomatch h | cons _ _ ih => intro h; cases h with | head => exact .head _ | tail _ hm => exact .tail _ (ih hm)

private theorem list_mem_append_right {α : Type} {x : α} {xs ys : List α} : x ∈ ys → x ∈ xs ++ ys := by
  induction xs with | nil => exact id | cons a _ ih => intro h; exact .tail a (ih h)

private theorem list_mem_flatMap {α β : Type} {f : α → List β} {a : α} {b : β} :
    ∀ {xs : List α}, a ∈ xs → b ∈ f a → b ∈ xs.flatMap f
  | [], h, _ => nomatch h
  | _ :: _, .head _, hb => list_mem_append_left hb
  | _ :: _, .tail _ hm, hb => list_mem_append_right (list_mem_flatMap hm hb)

private theorem list_mem_filterMap {α β : Type} {f : α → Option β} {a : α} {b : β} :
    ∀ {xs : List α}, a ∈ xs → f a = some b → b ∈ xs.filterMap f
  | [], h, _ => nomatch h
  | _ :: xs, .head _, hf => by
    change b ∈ match f a with | none => xs.filterMap f | some v => v :: xs.filterMap f
    rw [hf]; exact .head _
  | x :: xs, .tail _ hm, hf => by
    change b ∈ match f x with | none => xs.filterMap f | some v => v :: xs.filterMap f
    cases f x with | none => exact list_mem_filterMap hm hf | some _ => exact .tail _ (list_mem_filterMap hm hf)

private theorem natRange_length : ∀ n, (natRange n).length = n | 0 => rfl | k + 1 => congrArg Nat.succ (natRange_length k)

private theorem mem_natRange : ∀ {n x : Nat}, x < n → x ∈ natRange n
  | 0, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, _, h => by cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ h) with | inl hlt => exact .tail k (mem_natRange hlt) | inr heq => rw [heq]; exact .head _

private theorem range_loop_mem : ∀ (n : Nat) (acc : List Nat) {x : Nat},
    (x < n ∨ x ∈ acc) → x ∈ List.range.loop n acc
  | 0, _, _, .inl h => absurd h (Nat.not_lt_zero _)
  | 0, _, _, .inr h => h
  | k + 1, acc, _, .inl h => by cases Nat.lt_or_eq_of_le (Nat.le_of_lt_succ h) with | inl hlt => exact range_loop_mem k (k :: acc) (.inl hlt) | inr heq => exact range_loop_mem k (k :: acc) (.inr (heq ▸ .head acc))
  | k + 1, acc, _, .inr h => range_loop_mem k (k :: acc) (.inr (.tail k h))

private theorem nat_beq_self (a : Nat) : (a == a) = true := by
  change @decide (a = a) (Nat.decEq a a) = true
  cases Nat.decEq a a with | isTrue _ => rfl | isFalse hne => exact absurd rfl hne

private theorem nat_beq_eq {a b : Nat} (h : (a == b) = true) : a = b := by
  change @decide (a = b) (Nat.decEq a b) = true at h
  revert h; cases Nat.decEq a b with | isTrue heq => intro _; exact heq | isFalse _ => intro h; cases h

private theorem gReach_refl (adj : Nat → List Nat) : ∀ k a, gReach adj k a a = true
  | 0, a => nat_beq_self a | _ + 1, a => bool_or_inl (nat_beq_self a)

private theorem gReach_mono (adj : Nat → List Nat) :
    ∀ {k₁ k₂ a b}, k₁ ≤ k₂ → gReach adj k₁ a b = true → gReach adj k₂ a b = true
  | 0, k₂, _, b, _, h => by rw [nat_beq_eq h]; exact gReach_refl adj k₂ b
  | _ + 1, 0, _, _, hle, _ => absurd hle (Nat.not_succ_le_zero _)
  | _ + 1, _ + 1, _, _, hle, h => by
    cases bool_or_eq_true h with
    | inl heq => exact bool_or_inl heq
    | inr hany => exact Exists.elim (list_mem_of_any_true hany) fun _ hx =>
        bool_or_inr (list_any_true_of_mem hx.1 (gReach_mono adj (Nat.le_of_succ_le_succ hle) hx.2))

private theorem gReach_step (adj : Nat → List Nat) {k a m b : Nat}
    (hm : m ∈ adj a) (hr : gReach adj k m b = true) : gReach adj (k + 1) a b = true :=
  bool_or_inr (list_any_true_of_mem hm hr)

/-- A concrete walk from `a` to `b` whose vertices stay `< n`. -/
inductive Walk (adj : Nat → List Nat) (n : Nat) : Nat → Nat → List Nat → Prop where
  | nil {a} : a < n → Walk adj n a a []
  | cons {a m b vs} : a < n → m ∈ adj a → Walk adj n m b vs → Walk adj n a b (m :: vs)

private theorem walk_to_gReach {adj n a b vs} : Walk adj n a b vs → gReach adj vs.length a b = true
  | .nil _ => gReach_refl adj 0 _ | .cons _ hm w => gReach_step adj hm (walk_to_gReach w)

private theorem gReach_to_walk {adj n} (hcl : GraphClosed adj n) :
    ∀ {k a b}, a < n → gReach adj k a b = true → ∃ vs, Walk adj n a b vs
  | 0, _, _, ha, h => by rw [← nat_beq_eq h]; exact ⟨[], .nil ha⟩
  | _ + 1, a, _, ha, h => by
    cases bool_or_eq_true h with
    | inl heq => rw [← nat_beq_eq heq]; exact ⟨[], .nil ha⟩
    | inr hany => exact Exists.elim (list_mem_of_any_true hany) fun m hm =>
        Exists.elim (gReach_to_walk hcl (hcl a ha m hm.1) hm.2) fun vs w => ⟨m :: vs, .cons ha hm.1 w⟩

private theorem walk_verts_lt {adj n a b vs} : Walk adj n a b vs → ∀ v, v ∈ vs → v < n
  | .nil _, _, h => nomatch h | .cons _ _ (.nil hm), _, .head _ => hm
  | .cons _ _ (.cons hm _ _), _, .head _ => hm | .cons _ _ w, v, .tail _ hv => walk_verts_lt w v hv

private def NoDup : List Nat → Prop | [] => True | x :: xs => (x ∉ xs) ∧ NoDup xs
private def eraseOne (x : Nat) : List Nat → List Nat | [] => [] | y :: ys => if x == y then ys else y :: eraseOne x ys

private theorem eraseOne_length {x : Nat} : ∀ {xs : List Nat}, x ∈ xs → (eraseOne x xs).length + 1 = xs.length
  | [], h => nomatch h
  | y :: ys, h => by
    change (if (x == y) then ys else y :: eraseOne x ys).length + 1 = ys.length + 1
    cases hx : (x == y) with
    | true => rfl
    | false => cases h with | head => rw [nat_beq_self x] at hx; cases hx | tail _ hm => exact congrArg Nat.succ (eraseOne_length hm)

private theorem mem_eraseOne {x z : Nat} (hne : z ≠ x) : ∀ {xs : List Nat}, z ∈ xs → z ∈ eraseOne x xs
  | [], h => nomatch h
  | y :: ys, h => by
    change z ∈ if (x == y) then ys else y :: eraseOne x ys
    cases hx : (x == y) with
    | true => cases h with | head => exact absurd (nat_beq_eq hx).symm hne | tail _ hm => exact hm
    | false => cases h with | head => exact .head _ | tail _ hm => exact .tail _ (mem_eraseOne hne hm)

private theorem nodup_length_le : ∀ (l xs : List Nat), NoDup l → (∀ v, v ∈ l → v ∈ xs) → l.length ≤ xs.length
  | [], _, _, _ => Nat.zero_le _
  | a :: rest, xs, ⟨hna, hnd⟩, hsub => by
    have ih := nodup_length_le rest (eraseOne a xs) hnd fun v hv =>
      mem_eraseOne (fun hveq => hna (by rw [← hveq]; exact hv)) (hsub v (.tail _ hv))
    rw [← eraseOne_length (hsub a (.head _))]; exact Nat.succ_le_succ ih

private def mem_dec (x : Nat) : ∀ (xs : List Nat), Decidable (x ∈ xs)
  | [] => isFalse (fun h => nomatch h)
  | y :: ys => match Nat.decEq x y with
    | isTrue heq => isTrue (by rw [heq]; exact .head ys)
    | isFalse hne => match mem_dec x ys with
      | isTrue hm => isTrue (.tail y hm)
      | isFalse hnm => isFalse (fun h => by cases h with | head => exact hne rfl | tail _ hm => exact hnm hm)

private theorem walk_drop_from_nodup {adj n a b x} :
    ∀ {vs}, NoDup vs → Walk adj n a b vs → x ∈ vs → ∃ ws, NoDup (x :: ws) ∧ Walk adj n x b ws
  | [], _, .nil _, h => nomatch h
  | _ :: rest, ⟨hnm, hnd⟩, .cons _ _ w, .head _ => ⟨rest, ⟨hnm, hnd⟩, w⟩
  | _ :: _, ⟨_, hnd⟩, .cons _ _ w, .tail _ hm => walk_drop_from_nodup hnd w hm

private theorem walk_shorten {adj n a b vs} :
    Walk adj n a b vs → ∃ ws, NoDup (a :: ws) ∧ Walk adj n a b ws
  | .nil ha => ⟨[], And.intro (And.intro (fun h => nomatch h) trivial) (.nil ha)⟩
  | @Walk.cons _ _ a m _ _ ha hm w =>
    Exists.elim (walk_shorten w) fun ws hpair =>
      match mem_dec a (m :: ws) with
      | isTrue hmem => walk_drop_from_nodup hpair.1 (.cons ha hm hpair.2) hmem
      | isFalse hna => ⟨m :: ws, And.intro (And.intro hna hpair.1) (.cons ha hm hpair.2)⟩

private theorem gReach_bounded {adj n} (hcl : GraphClosed adj n) {k a b : Nat}
    (ha : a < n) (hr : gReach adj k a b = true) : gReach adj n a b = true :=
  Exists.elim (gReach_to_walk hcl ha hr) fun _ w =>
    Exists.elim (walk_shorten w) fun ws hpair => by
      have hlen := nodup_length_le (a :: ws) (natRange n) hpair.1 fun v hv => by
        cases hv with | head => exact mem_natRange ha | tail _ hm => exact mem_natRange (walk_verts_lt hpair.2 v hm)
      rw [natRange_length] at hlen
      exact gReach_mono adj (Nat.le_of_succ_le_succ (Nat.le_succ_of_le hlen)) (walk_to_gReach hpair.2)

private theorem filter_length_le {α : Type} (p q : α → Bool) :
    ∀ (xs : List α), (∀ x, p x = true → q x = true) → (xs.filter p).length ≤ (xs.filter q).length
  | [], _ => Nat.le_refl 0
  | x :: xs, h => by
    have ih := filter_length_le p q xs h
    change (match p x with | true => x :: xs.filter p | false => xs.filter p).length ≤
      (match q x with | true => x :: xs.filter q | false => xs.filter q).length
    cases hp : p x with
    | false => cases q x with | false => exact ih | true => exact Nat.le_succ_of_le ih
    | true => rw [h x hp]; exact Nat.succ_le_succ ih

private theorem filter_length_lt {α : Type} (p q : α → Bool) :
    ∀ (xs : List α) (w : α), w ∈ xs → p w = false → q w = true →
      (∀ x, p x = true → q x = true) → (xs.filter p).length < (xs.filter q).length
  | [], _, hw, _, _, _ => nomatch hw
  | x :: xs, _, .head _, hpw, hqw, hsub => by
    change (match p x with | true => x :: xs.filter p | false => xs.filter p).length <
      (match q x with | true => x :: xs.filter q | false => xs.filter q).length
    rw [hpw, hqw]; exact Nat.lt_succ_of_le (filter_length_le p q xs hsub)
  | x :: xs, w, .tail _ hmem, hpw, hqw, hsub => by
    have ih := filter_length_lt p q xs w hmem hpw hqw hsub
    change (match p x with | true => x :: xs.filter p | false => xs.filter p).length <
      (match q x with | true => x :: xs.filter q | false => xs.filter q).length
    cases hp : p x with
    | false => cases q x with | false => exact ih | true => exact Nat.lt_succ_of_lt ih
    | true => rw [hsub x hp]; exact Nat.succ_lt_succ ih

private theorem graphRank_le (adj : Nat → List Nat) (n a : Nat) : graphRank adj n a ≤ n := by
  have h := filter_length_le (fun y => gReach adj n a y) (fun _ => true) (natRange n) (fun _ _ => rfl)
  have htr : ∀ (xs : List Nat), (xs.filter fun _ => true).length = xs.length := fun xs => by
    induction xs with | nil => rfl | cons _ _ ih => exact congrArg Nat.succ ih
  rw [htr, natRange_length] at h; exact h

/-- Any edge leaving a strongly connected component strictly lowers `graphRank`. -/
theorem edge_outside_scc_lowers_rank {adj : Nat → List Nat} {n a b : Nat}
    (hcl : GraphClosed adj n) (ha : a < n) (hb : b ∈ adj a) (hno : gReach adj n b a = false) :
    graphRank adj n b < graphRank adj n a :=
  filter_length_lt _ _ (natRange n) a (mem_natRange ha) hno (gReach_refl adj n a)
    fun _ hby => gReach_bounded hcl ha (gReach_step adj hb hby)

/-- A non-cyclic named call strictly lowers the named call-graph rank. -/
theorem acyclic_named_call_lowers_callRank {callAdj : Nat → List Nat} {numFns f₁ f₂ : Nat}
    (hcl : GraphClosed callAdj numFns) (hf₁ : f₁ < numFns) (he : f₂ ∈ callAdj f₁)
    (hacyc : gReach callAdj numFns f₂ f₁ = false) :
    graphRank callAdj numFns f₂ < graphRank callAdj numFns f₁ :=
  edge_outside_scc_lowers_rank hcl hf₁ he hacyc

/-- When `callCarriesDiv` leaves a stored-function field `.arrow dom cod` of `t`
without `div`, every declared type `u` in `dom` has strictly lower `typeRank`. -/
theorem value_call_field_dom_lowers_typeRank {env : Env} {t u : Nat} {dom cod : Ty}
    (hcl : GraphClosed (edges env) env.length) (ht : t < env.length)
    (hfield : Ty.arrow dom cod ∈ fields env t) (hdom : Atom.name u ∈ atoms dom)
    (hnoDiv : callCarriesDiv env false (.arrow dom cod) = false) :
    typeRank env u < typeRank env t := by
  have hmemA : Atom.name u ∈ atoms (.arrow dom cod) := list_mem_append_left hdom
  have hedge : u ∈ edges env t := list_mem_flatMap hfield (list_mem_filterMap hmemA rfl)
  have hnotNP : nonPositive env u = false := by
    cases hnp : nonPositive env u with
    | false => rfl
    | true =>
      have hdiv : callCarriesDiv env false (.arrow dom cod) = true := list_any_true_of_mem hmemA hnp
      rw [hdiv] at hnoDiv; cases hnoDiv
  have hnoBack : reach env env.length u t = false := by
    cases hback : reach env env.length u t with
    | false => rfl
    | true =>
      have hfwd : reach env env.length t u = true :=
        gReach_bounded hcl ht (gReach_step (edges env) hedge (gReach_refl (edges env) 0 u))
      have hscc_ut : sameScc env u t = true := by
        change (reach env env.length u t && reach env env.length t u) = true; rw [hback, hfwd]; rfl
      have hruu : reach env env.length u u = true := gReach_refl (edges env) env.length u
      have hscc_uu : sameScc env u u = true := by
        change (reach env env.length u u && reach env env.length u u) = true; rw [hruu]; rfl
      have hment : (negAtoms env (env.length + 1) (.arrow dom cod)).any (mentionsScc env u) = true :=
        list_any_true_of_mem (list_mem_append_left hdom) hscc_uu
      have hfany : (fields env t).any (fun ty => (negAtoms env (env.length + 1) ty).any (mentionsScc env u)) = true :=
        list_any_true_of_mem hfield hment
      have hbody : (sameScc env u t && (fields env t).any fun ty =>
          (negAtoms env (env.length + 1) ty).any (mentionsScc env u)) = true := by rw [hscc_ut, hfany]; rfl
      have hnp : nonPositive env u = true := list_any_true_of_mem (range_loop_mem env.length [] (.inl ht)) hbody
      rw [hnp] at hnotNP; cases hnotNP
  exact edge_outside_scc_lowers_rank hcl ht hedge hnoBack

/-- Lexicographic rank `(typeRank, callRank)` built from the checker's graphs. -/
def checkerRank (env : Env) (callAdj : Nat → List Nat) (numFns s : Nat) : Nat :=
  typeRank env (s / (numFns + 1)) * (numFns + 1) + graphRank callAdj numFns (s % (numFns + 1))

private theorem lex_lt_of_fst {a₁ a₂ b₁ b₂ stride : Nat}
    (ha : a₂ < a₁) (hb : b₂ < stride) : a₂ * stride + b₂ < a₁ * stride + b₁ := by
  have hmul : (a₂ + 1) * stride ≤ a₁ * stride := Nat.mul_le_mul_right stride ha
  rw [Nat.succ_mul] at hmul
  exact Nat.lt_of_lt_of_le (Nat.add_lt_add_left hb _) (Nat.le_trans hmul (Nat.le_add_right _ _))

/-- Checker-approved edges over encoded states `(typeIdx, fnIdx)`: non-cyclic
named calls or value calls through fields cleared by `callCarriesDiv`. -/
def CheckerApprovedEdge (env : Env) (callAdj : Nat → List Nat) (numFns : Nat)
    (edge carriesDiv : Nat → Nat → Bool) : Prop :=
  ∀ s₁ s₂, edge s₁ s₂ = true → carriesDiv s₁ s₂ = false →
    let t₁ := s₁ / (numFns + 1); let f₁ := s₁ % (numFns + 1)
    let t₂ := s₂ / (numFns + 1); let f₂ := s₂ % (numFns + 1)
    (t₂ = t₁ ∧ f₁ < numFns ∧ f₂ ∈ callAdj f₁ ∧ gReach callAdj numFns f₂ f₁ = false) ∨
    (t₁ < env.length ∧ ∃ dom cod,
      Ty.arrow dom cod ∈ fields env t₁ ∧ Atom.name t₂ ∈ atoms dom ∧
      callCarriesDiv env false (.arrow dom cod) = false)

/-- The checker establishes the decreasing rank: every call left without `div`
strictly lowers `checkerRank`. -/
theorem checker_establishes_rank {env : Env} {callAdj : Nat → List Nat} {numFns : Nat}
    {edge carriesDiv : Nat → Nat → Bool}
    (htcl : GraphClosed (edges env) env.length) (hfcl : GraphClosed callAdj numFns)
    (hchk : CheckerApprovedEdge env callAdj numFns edge carriesDiv) :
    ∀ s₁ s₂, edge s₁ s₂ = true → carriesDiv s₁ s₂ = false →
      checkerRank env callAdj numFns s₂ < checkerRank env callAdj numFns s₁ := by
  intro s₁ s₂ he hd
  cases hchk s₁ s₂ he hd with
  | inl hnamed =>
    let ⟨hteq, hf₁, hce, hacyc⟩ := hnamed
    unfold checkerRank; rw [hteq]
    exact Nat.add_lt_add_left (acyclic_named_call_lowers_callRank hfcl hf₁ hce hacyc) _
  | inr hval =>
    let ⟨ht₁, _, _, hfield, hdom, hnoDiv⟩ := hval
    unfold checkerRank
    exact lex_lt_of_fst (value_call_field_dom_lowers_typeRank htcl ht₁ hfield hdom hnoDiv)
      (Nat.lt_succ_of_le (graphRank_le callAdj numFns _))

/-- End-to-end termination with no unproved rank hypothesis: every chain of
checker-approved total calls terminates within `checkerRank` steps. -/
theorem checker_bounds_total_calls {env : Env} {callAdj : Nat → List Nat} {numFns : Nat}
    {edge carriesDiv : Nat → Nat → Bool}
    (htcl : GraphClosed (edges env) env.length) (hfcl : GraphClosed callAdj numFns)
    (hchk : CheckerApprovedEdge env callAdj numFns edge carriesDiv) :
    ∀ (rest : List Nat) (s : Nat),
      Chain (fun x y => edge x y && !carriesDiv x y) (s :: rest) →
      rest.length ≤ checkerRank env callAdj numFns s :=
  total_calls_bounded edge carriesDiv (checkerRank env callAdj numFns)
    (checker_establishes_rank htcl hfcl hchk)

/-- Concrete positive-type rank drop: `H = { f: fn(Tree) -> int }` lowers `typeRank`
from `2` (`H`) to `1` (`Tree`). -/
theorem unrelated_value_call_drops_typeRank :
    typeRank unrelatedEnv 0 < typeRank unrelatedEnv 1 := by decide

end Positivity
