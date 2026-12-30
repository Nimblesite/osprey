cd /tmp/atk/aud; export ELAN_TOOLCHAIN=leanprover/lean4:v4.25.0
S=/home/user/osprey/scripts/proof/proof-guard
cat > Shipped.lean <<'E'
def double (n : Nat) : Nat := n + n
def capped (n : Nat) : Nat := if n * 2 < 100 then n * 2 else 100
E
cat > Hid.lean <<'E'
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
E
cat > Pick.lean <<'E'
import Shipped
inductive Pick | five | seven
def Pick.value : Pick → Nat | .five => 5 | .seven => 7
theorem by_name (p : Pick) : double p.value = 2 * p.value := by cases p <;> rfl
E
cat > Two.lean <<'E'
import Shipped
inductive Few | mk (value : Nat) (low : value < 9) | none
def Few.get : Few → Nat | .mk v _ => v | .none => 0
theorem by_type (p : Few) : p.get ≤ capped p.get := by
  cases p with
  | mk v h => simp only [Few.get, capped]; split <;> omega
  | none => simp [Few.get, capped]
E
export LEAN_PATH=.
for m in Shipped Hid Pick Two; do lean -o $m.olean $m.lean 2>&1 | grep -A6 error; done
mkdir -p ans; for m in Hid Pick Two; do echo "== $m"; PROOF_GUARD_LEMMAS=$PWD/ans lean --run $S/Audit.lean proves:$m:Shipped 2>&1 | head -8 | cut -c1-300; done; grep -vhE "^(module|used|needs|claim)" ans/*.answer | cut -c1-160
