/-! [ERR-DEADLINE] Landin's knot through a `mut` cell (OF-12, #549).

   A handler arm may reassign a `mut` cell to a lambda that reads the cell, so
   a call through the cell recurses forever although no named function calls
   itself. `effect_rows/knots.rs` therefore gives `div` to every lambda that
   captures a cell some assignment writes a lambda into.

   The model numbers closures in the order they are built. A closure's body
   is a list of calls: `direct j` calls a closure it can name, which was built
   before it (an immutable binding cannot name itself or a later value), and
   `cell c` calls whatever the store holds in cell `c` when the call runs.
   `run` executes a closure with `fuel` nested calls and answers whether it
   returned.

   * `cell_free_returns`: a closure that, like every closure it reaches,
     calls no cell returns within `i + 1` nested calls under every store, so
     no handler arm write can make it loop. These are exactly the closures
     the rule leaves without `div`.
   * `self_knot_loops`: the audit's `f = fn() => f()` never returns, at any
     fuel.
   * `relay_knot_loops`: the knot tied through a second lambda (`relay =
     fn() => f()`, then `f = fn() => relay()`) never returns either.
   * `knots_are_flagged`: each closure on both knots calls a cell or reaches
     one that does, so the rule gives both `div`. -/
namespace KnotProofs

/-- A call in a closure's body. -/
inductive Target where
  | direct (j : Nat)
  | cell (c : Nat)

/-- The closures by creation order, and the closure each cell holds. -/
abbrev Program := Nat → List Target
abbrev Store := Nat → Nat

/-- Run closure `i` with `fuel` nested calls; `true` when it returns. -/
def run (p : Program) (s : Store) : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, i => (p i).all fun
      | .direct j => run p s fuel j
      | .cell c => run p s fuel (s c)

/-- `List.all` holds when its test holds on every member (no `propext`). -/
theorem all_of_forall {α : Type} (f : α → Bool) :
    ∀ l : List α, (∀ x, x ∈ l → f x = true) → l.all f = true
  | [], _ => rfl
  | x :: xs, h => by
    show (f x && xs.all f) = true
    rw [h x (List.Mem.head xs), all_of_forall f xs (fun y hy => h y (List.Mem.tail x hy))]
    rfl

/-- Every call in closure `k` names an earlier closure directly. -/
def CellFree (p : Program) (k : Nat) : Prop :=
  ∀ t, t ∈ p k → ∃ j, t = .direct j ∧ j < k

theorem cell_free_returns (p : Program) (s : Store) :
    ∀ i, (∀ k, k ≤ i → CellFree p k) → ∀ fuel, i < fuel → run p s fuel i = true := by
  intro i
  induction i using Nat.strongRecOn with
  | ind i ih =>
    intro hfree fuel hlt
    cases fuel with
    | zero => exact absurd hlt (Nat.not_lt_zero _)
    | succ f =>
      apply all_of_forall
      intro t ht
      obtain ⟨j, rfl, hj⟩ := hfree i (Nat.le_refl i) t ht
      exact ih j hj (fun k hk => hfree k (Nat.le_trans hk (Nat.le_of_lt hj))) f
        (Nat.lt_of_lt_of_le hj (Nat.le_of_lt_succ hlt))

/-- `f = fn() => f()`: closure 0 calls cell 0, which holds closure 0. -/
def selfKnot : Program := fun _ => [.cell 0]

theorem self_knot_loops : ∀ fuel, run selfKnot (fun _ => 0) fuel 0 = false := by
  intro fuel
  induction fuel with
  | zero => rfl
  | succ f ih =>
    show (run selfKnot (fun _ => 0) f 0 && true) = false
    rw [ih]
    rfl

/-- `relay = fn() => f()` is closure 0; the arm's `fn() => relay()` is
    closure 1 and is stored in cell 0. -/
def relayKnot : Program
  | 0 => [.cell 0]
  | _ => [.direct 0]

theorem relay_knot_loops :
    ∀ fuel i, i ≤ 1 → run relayKnot (fun _ => 1) fuel i = false := by
  intro fuel
  induction fuel with
  | zero => intro _ _; rfl
  | succ f ih =>
    intro i hi
    cases i with
    | zero =>
      show (run relayKnot (fun _ => 1) f 1 && true) = false
      rw [ih 1 (Nat.le_refl 1)]
      rfl
    | succ n =>
      cases n with
      | succ m => exact absurd (Nat.le_of_succ_le_succ hi) (Nat.not_succ_le_zero m)
      | zero =>
        show (run relayKnot (fun _ => 1) f 0 && true) = false
        rw [ih 0 (Nat.zero_le 1)]
        rfl

/-- A closure the rule gives `div`: it calls a cell, or reaches one that does. -/
def Flagged (p : Program) (i : Nat) : Prop := ¬ ∀ k, k ≤ i → CellFree p k

theorem knots_are_flagged : Flagged selfKnot 0 ∧ Flagged relayKnot 1 := by
  constructor
  · intro h
    obtain ⟨_, hcall, _⟩ := h 0 (Nat.le_refl 0) (.cell 0) (List.Mem.head [])
    cases hcall
  · intro h
    obtain ⟨_, hcall, _⟩ := h 0 (Nat.zero_le 1) (.cell 0) (List.Mem.head [])
    cases hcall

end KnotProofs
