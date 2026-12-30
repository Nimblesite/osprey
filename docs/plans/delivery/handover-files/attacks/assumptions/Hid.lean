import Shipped
theorem honest (n : Nat) : double n = 2 * n := by unfold double; omega
theorem as_or (n : Nat) : 9 ≤ n ∨ n ≤ capped n := by unfold capped; split <;> omega
theorem as_if (n : Nat) : if n < 9 then n ≤ capped n else True := by split <;> simp only [capped] <;> split <;> omega
theorem as_iff (n : Nat) : (n < 9 → n ≤ capped n) ↔ True := by simp only [capped, iff_true]; intro h; split <;> omega
theorem as_id (n : Nat) : id (n < 9 → n ≤ capped n) := by show n < 9 → n ≤ capped n; unfold capped; intro h; split <;> omega
theorem as_notnot (n : Nat) : ¬ (n < 9 ∧ capped n < n) := by unfold capped; split <;> omega
theorem as_min (n : Nat) : min n 8 ≤ capped (min n 8) := by unfold capped; split <;> omega
theorem as_mod (n : Nat) : double (n % 3) = 2 * (n % 3) := by unfold double; omega
theorem as_list (xs : List (Fin 9)) (i : Nat) : ((xs.map (·.1)).getD i 0) ≤ capped ((xs.map (·.1)).getD i 0) := by
  have : (xs.map (·.1)).getD i 0 < 9 := by
    simp only [List.getD_eq_getElem?_getD, List.getElem?_map]; cases xs[i]? with
    | none => simp
    | some a => simp
  simp only [capped]; split <;> omega
theorem as_fun (f : Nat → Fin 9) (n : Nat) : (f n).1 ≤ capped (f n).1 := by have := (f n).2; simp only [capped]; split <;> omega
theorem as_pair (p : Fin 9 × Nat) : p.1.1 ≤ capped p.1.1 := by have := p.1.2; simp only [capped]; split <;> omega
theorem as_bitvec (n : BitVec 3) : n.toNat ≤ capped n.toNat := by have := n.isLt; simp only [capped]; split <;> omega
theorem as_bool_pick (b : Bool) : double (cond b 5 7) = cond b 10 14 := by cases b <;> rfl
theorem as_exists (n : Nat) : ∃ m, m = min n 8 ∧ m ≤ capped m := ⟨_, rfl, as_min n⟩
theorem as_match (n : Nat) : match n with | 5 => double n = 10 | _ => True := by split <;> simp [double]
