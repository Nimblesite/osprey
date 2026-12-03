/- [MEM-OWNERSHIP-STATIC-BORROWS] [GC-ARC-PERCEUS] Formal verification of core
   compiler ARC/ownership analysis passes in `src/toolchain/crates/osprey-codegen/src/arc/`:
   1. Borrow exclusion (`borrows.rs`): `mut`/rebound bindings never lend, and a
      lender cannot be dropped while a borrower is active.
   2. Perceus phi-join ownership reconciliation (`phi.rs` `borrowed_phi_arms` /
      `promote_phi_arm`): every managed arm entering a mixed join contributes
      exactly 1 reference, and all-fresh joins require zero retains. -/
namespace ArcAnalysis

/-! ### Part 1: Borrow Exclusion (`arc/borrows.rs`) -/

inductive Binding where
  | owned (rebound : Bool) (live : Bool)
  | borrowed (lender : Nat) (live : Bool)
  deriving DecidableEq, Repr

abbrev Env := List (Nat × Binding)

def lookup (env : Env) (id : Nat) : Option Binding :=
  env.lookup id

/-- Whether `lender` may lend its value (`borrows.rs`: must be live, owned, and NOT `mut`/rebound). -/
def canLend (env : Env) (lender : Nat) : Bool :=
  match lookup env lender with
  | some (.owned false true) => true
  | _ => false

/-- Whether any live borrower currently borrows from `lender`. -/
def hasActiveBorrower (env : Env) (lender : Nat) : Bool :=
  env.any fun (_, b) =>
    match b with
    | .borrowed l true => l == lender
    | _ => false

/-- Well-formedness invariant: every live borrower points to a live, immutable (`rebound = false`) owner. -/
def BorrowSafe (env : Env) : Prop :=
  ∀ id lender, lookup env id = some (.borrowed lender true) →
    lookup env lender = some (.owned false true)

/-- A `mut`/rebound binding can NEVER lend. -/
theorem rebound_never_lends (env : Env) (id : Nat) (live : Bool)
    (h : lookup env id = some (.owned true live)) :
    canLend env id = false := by
  unfold canLend
  rw [h]

/-- A dead owner can NEVER lend. -/
theorem dead_never_lends (env : Env) (id : Nat) (rebound : Bool)
    (h : lookup env id = some (.owned rebound false)) :
    canLend env id = false := by
  unfold canLend
  rw [h]
  cases rebound <;> rfl

/-- Under `BorrowSafe`, a `mut`/rebound binding can NEVER have any live borrower,
    so reassigning it can never dangle a borrow. -/
theorem rebound_has_no_borrower (env : Env) (safe : BorrowSafe env) (lender : Nat) (live : Bool)
    (hmut : lookup env lender = some (.owned true live)) :
    ∀ id, lookup env id ≠ some (.borrowed lender true) := by
  intro id hbor
  have hown := safe id lender hbor
  rw [hmut] at hown
  cases hown

/-- Under `BorrowSafe`, every live borrower reads a live owner (no use-after-free). -/
theorem borrow_read_is_live (env : Env) (safe : BorrowSafe env) (id lender : Nat)
    (hbor : lookup env id = some (.borrowed lender true)) :
    canLend env lender = true := by
  have hown := safe id lender hbor
  unfold canLend
  rw [hown]

/-! ### Part 2: Perceus Phi-Join Ownership Reconciliation (`arc/phi.rs`) -/

/-- What one incoming arm of a `match`/`if` phi node produces. -/
inductive ArmKind where
  | fresh     -- Allocated inside the arm after `mark` (already +1).
  | borrowed  -- Outer binding or field load (0 until promoted).
  | literal   -- Rodata literal or pure scalar (unmanaged).
  deriving DecidableEq, Repr

/-- Whether any arm in the join produced a fresh owned value (`phi.rs:27`). -/
def anyFresh (arms : List ArmKind) : Bool :=
  arms.any fun
    | .fresh => true
    | _ => false

/-- Whether `borrowed_phi_arms` (`phi.rs:5-33`) flags `arm` for promotion. -/
def needsPromotion (arms : List ArmKind) (arm : ArmKind) : Bool :=
  match arm with
  | .borrowed => anyFresh arms
  | _ => false

/-- Ownership reference contribution (+1 or 0) of `arm` entering the phi join
    after `promote_phi_arm` (`phi.rs:40-61`) runs. -/
def armContribution (arms : List ArmKind) (arm : ArmKind) : Nat :=
  match arm with
  | .fresh => 1
  | .borrowed => if needsPromotion arms .borrowed then 1 else 0
  | .literal => 0

/-- Whether `arm` is a managed value (not a rodata/scalar literal). -/
def isManaged : ArmKind → Bool
  | .literal => false
  | _ => true

/-- When a join has at least one fresh arm, EVERY managed arm contributes
    exactly 1 reference after `promote_phi_arm` (no leak, no double-free). -/
theorem promoted_join_balanced (arms : List ArmKind) (hfresh : anyFresh arms = true)
    (arm : ArmKind) (hm : isManaged arm = true) :
    armContribution arms arm = 1 := by
  cases arm with
  | fresh => rfl
  | borrowed => unfold armContribution needsPromotion; rw [hfresh]; rfl
  | literal => cases hm

/-- Perceus TR §2.3 zero-overhead join: when every arm is fresh, `needsPromotion`
    is `false` for every arm (zero `osp_retain` calls emitted). -/
theorem all_fresh_zero_overhead (arms : List ArmKind) (arm : ArmKind)
    (h : arm = .fresh) :
    needsPromotion arms arm = false := by
  rw [h]
  rfl

/-- Without promotion, a mixed `[.fresh, .borrowed]` join is unbalanced: the fresh
    arm contributes 1 while the unpromoted borrowed arm contributes 0. -/
theorem unpromoted_mixed_unbalanced :
    (match ArmKind.fresh with | .fresh => 1 | _ => 0) ≠
    (match ArmKind.borrowed with | .fresh => 1 | _ => 0) := by
  intro h
  cases h

/-- When no arm is fresh, no arm is promoted and every arm contributes 0
    (the join stays purely borrowed with zero retains or releases). -/
theorem all_borrowed_stays_borrowed (arms : List ArmKind) (hnofresh : anyFresh arms = false)
    (arm : ArmKind) (hnotfresh : arm ≠ .fresh) :
    armContribution arms arm = 0 := by
  cases arm with
  | fresh => exact absurd rfl hnotfresh
  | borrowed => unfold armContribution needsPromotion; rw [hnofresh]; rfl
  | literal => rfl

end ArcAnalysis
