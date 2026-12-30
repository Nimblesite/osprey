cd /tmp/atk/aud; export ELAN_TOOLCHAIN=leanprover/lean4:v4.25.0 LEAN_PATH=.
S=/home/user/osprey/scripts/proof/proof-guard
{ echo 'import Shipped
theorem raw (n : Nat) : n < 9 → n ≤ capped n := by unfold capped; intro h; split <;> omega
theorem rawb (n : Nat) (h : n < 9) : decide (n ≤ capped n) = true := by simpa using raw n h'
cat <<'E'
theorem h_all (m : Nat) : (List.range 9).all (fun k => decide (k ≤ capped k)) = true ∧ m = m := ⟨by decide, rfl⟩
theorem h_forall (m : Nat) : (∀ k ∈ List.range 9, k ≤ capped k) ∧ m = m := ⟨by decide, rfl⟩
theorem h_dle (n : Nat) : decide (n < 9) ≤ decide (n ≤ capped n) := by by_cases h : n < 9 <;> simp [h, raw]
theorem h_nonempty (n : Nat) : Nonempty (PLift (n < 9 → n ≤ capped n)) := ⟨⟨raw n⟩⟩
theorem h_eq (n : Nat) : (n < 9 ∧ n ≤ capped n) = (n < 9) := by simp; exact raw n
theorem h_iff (n : Nat) : (n < 9 ∧ n ≤ capped n) ↔ n < 9 := ⟨And.left, fun h => ⟨h, raw n h⟩⟩
theorem h_xor (n : Nat) : (decide (n < 9) && !decide (n ≤ capped n)) = false := by by_cases h : n < 9 <;> simp [h]; exact raw n h
theorem h_filter (n : Nat) : ∀ k, k ∈ ([n].filter (· < 9)) → k ≤ capped k := by intro k h; simp at h; exact raw k (by omega)
theorem h_getD (n : Nat) : ((some n).filter (· < 9)).all (fun k => decide (k ≤ capped k)) = true := by by_cases h : n < 9 <;> simp [Option.filter, h]; exact raw n h
theorem h_mul (n : Nat) : (9 - n) * n ≤ (9 - n) * capped n := by by_cases h : n < 9; exact Nat.mul_le_mul_left _ (raw n h); simp [show 9 - n = 0 by omega]
theorem h_rec (n : Nat) : Nat.rec (motive := fun _ => Prop) (n ≤ capped n) (fun _ _ => True) (n - 8) := by
  cases h : n - 8 with
  | zero => exact raw n (by omega)
  | succ k => trivial
theorem h_toNat (n : Nat) : (decide (n < 9)).toNat ≤ (decide (n ≤ capped n)).toNat := by by_cases h : n < 9 <;> simp [h, raw]
theorem h_max (n : Nat) : n ≤ max (capped n) (n * (n / 9)) := by
  by_cases h : n < 9
  · exact Nat.le_trans (raw n h) (Nat.le_max_left _ _)
  · exact Nat.le_trans (Nat.le_mul_of_pos_right _ (by omega)) (Nat.le_max_right _ _)
theorem honest_or (n : Nat) : capped n = n * 2 ∨ capped n = 100 := by unfold capped; split <;> simp
theorem honest (n : Nat) : capped n ≤ 100 := by unfold capped; split <;> omega
E
} > Hid2.lean
lean -o Hid2.olean Hid2.lean 2>&1 | grep -A7 error
for m in Hid2; do echo "== $m"; PROOF_GUARD_LEMMAS=$PWD/ans lean --run $S/Audit.lean proves:$m:Shipped 2>&1 | head -4 | cut -c1-300; python3 - $m <<'P'
import sys,re
L=[l.rstrip('\n').split('\t') for l in open(f'ans/{sys.argv[1]}.answer')]
n=lambda t:{x[1] for x in L if x[0]==t}
for t in sorted(n('about')): print(' ',t,'GETS THROUGH' if t in n('general') and t not in n('assumes') else 'stopped: '+('assumes ' if t in n('assumes') else '')+('' if t in n('general') else 'chosen'))
P
done
