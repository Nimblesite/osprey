/-!
# Checked-Add Accumulator TCO Soundness Proof

Proves that the transformation in `src/toolchain/crates/osprey-codegen/src/tco.rs`
preserves exact checked-`i64` addition semantics (both result value and overflow
trap condition) whenever every step summand `k` and the base value `base` are
non-negative (`0 ≤ x ≤ I64_MAX`):

  `checkedAddFoldR ks base = checkedAddAcc 0 ks base`

where `checkedAddFoldR` models the original right-associated recursion
`k₁ + (k₂ + ... + (kₙ + base))` and `checkedAddAcc` models the TCO loop
`(((0 + k₁) + k₂) + ... + kₙ) + base`.
-/

namespace Osprey.CheckedAddTco

def I64_MAX : Nat := 9223372036854775807

/-- Checked `i64` addition on non-negative integers: `some (a + b)` when
`a + b ≤ I64_MAX`, `none` on signed 64-bit overflow. -/
def checkedAdd (a b : Nat) : Option Nat :=
  if a + b ≤ I64_MAX then some (a + b) else none

/-- Original recursive evaluation: `k₁ + (k₂ + ... + (kₙ + base))`. -/
def foldR (ks : List Nat) (base : Nat) : Option Nat :=
  match ks with
  | [] => if base ≤ I64_MAX then some base else none
  | k :: rest =>
      match foldR rest base with
      | none => none
      | some v => checkedAdd k v

/-- TCO accumulator loop: `acc' = checkedAdd acc k`, ending with `checkedAdd acc base`. -/
def foldAcc (acc : Nat) (ks : List Nat) (base : Nat) : Option Nat :=
  match ks with
  | [] => checkedAdd acc base
  | k :: rest =>
      match checkedAdd acc k with
      | none => none
      | some next => foldAcc next rest base

/-- Exact mathematical sum of a list of non-negative summands. -/
def listSum : List Nat → Nat
  | [] => 0
  | k :: rest => k + listSum rest

/-- `checkedAdd` is associative on non-negative integers: both sides overflow iff
`a + b + c > I64_MAX`, and otherwise both yield `some (a + b + c)`. -/
theorem checkedAdd_assoc (a b c : Nat) :
    (checkedAdd a b).bind (fun ab => checkedAdd ab c) =
    (checkedAdd b c).bind (fun bc => checkedAdd a bc) := by
  unfold checkedAdd
  by_cases h1 : a + b ≤ I64_MAX
  · by_cases h2 : b + c ≤ I64_MAX
    · simp only [h1, h2, ↓reduceIte, Option.bind_some]
      have heq : a + b + c = a + (b + c) := Nat.add_assoc a b c
      rw [heq]
    · simp only [h1, h2, ↓reduceIte, Option.bind_some, Option.bind_none]
      have h3 : ¬ (a + b + c ≤ I64_MAX) := by omega
      simp [h3]
  · simp only [h1, ↓reduceIte, Option.bind_none]
    by_cases h2 : b + c ≤ I64_MAX
    · simp only [h2, ↓reduceIte, Option.bind_some]
      have h3 : ¬ (a + (b + c) ≤ I64_MAX) := by omega
      simp [h3]
    · simp [h2]

theorem foldR_spec (ks : List Nat) (base : Nat) :
    foldR ks base =
      if listSum ks + base ≤ I64_MAX then some (listSum ks + base) else none := by
  induction ks with
  | nil =>
      simp [foldR, listSum]
  | cons k rest ih =>
      simp only [foldR, listSum, ih]
      by_cases hrest : listSum rest + base ≤ I64_MAX
      · simp only [hrest, ↓reduceIte, checkedAdd]
        have heq : k + (listSum rest + base) = k + listSum rest + base := by omega
        rw [heq]
      · simp only [hrest, ↓reduceIte]
        have hall : ¬ (k + listSum rest + base ≤ I64_MAX) := by omega
        simp [hall]

theorem foldAcc_spec (acc : Nat) (ks : List Nat) (base : Nat) :
    foldAcc acc ks base =
      if acc + listSum ks + base ≤ I64_MAX then some (acc + listSum ks + base) else none := by
  induction ks generalizing acc with
  | nil =>
      simp [foldAcc, listSum, checkedAdd]
  | cons k rest ih =>
      simp only [foldAcc, listSum, checkedAdd]
      by_cases hk : acc + k ≤ I64_MAX
      · simp only [hk, ↓reduceIte, ih]
        have heq : acc + k + listSum rest + base = acc + (k + listSum rest) + base := by omega
        rw [heq]
      · simp only [hk, ↓reduceIte]
        have hall : ¬ (acc + (k + listSum rest) + base ≤ I64_MAX) := by omega
        simp [hall]

/-- Main soundness theorem: starting from `acc = 0`, the TCO accumulator loop
`foldAcc 0 ks base` is IDENTICAL to the original recursive `foldR ks base` —
same `some v` when in range, same `none` (overflow trap) when out of range. -/
theorem tco_checked_add_sound (ks : List Nat) (base : Nat) :
    foldAcc 0 ks base = foldR ks base := by
  rw [foldAcc_spec, foldR_spec]
  simp

def I64_MIN : Int := -9223372036854775808

/-- Signed checked `i64` addition: `some (a + b)` iff `I64_MIN ≤ a + b ≤ I64_MAX`. -/
def checkedAddSigned (a b : Int) : Option Int :=
  if I64_MIN ≤ a + b ∧ a + b ≤ (I64_MAX : Int) then some (a + b) else none

/-- Guarded negative base soundness (for functions like `digsum(n)` where `n < C`
returns `n` directly on iteration 0 with `acc = 0`, while every recursive step
requires `n ≥ 0` and preserves `n' ≥ 0`): for EVERY signed 64-bit integer `base`
(including negative values and `I64_MIN`), `checkedAddSigned 0 base = some base`. -/
theorem tco_checked_add_zero_base_signed (base : Int)
    (hlo : I64_MIN ≤ base) (hhi : base ≤ (I64_MAX : Int)) :
    checkedAddSigned 0 base = some base := by
  unfold checkedAddSigned
  simp [hlo, hhi]

#print axioms tco_checked_add_sound
#print axioms tco_checked_add_zero_base_signed

end Osprey.CheckedAddTco
