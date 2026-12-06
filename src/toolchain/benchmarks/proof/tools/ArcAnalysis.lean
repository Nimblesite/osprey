/- [MEM-OWNERSHIP-STATIC-BORROWS] [GC-ARC-PERCEUS] Formal verification of core
   compiler ARC/ownership analysis passes in `src/toolchain/crates/osprey-codegen/src/arc/`:
   1. Borrow exclusion (`borrows.rs`): `mut`/rebound bindings never lend, and a
      borrower under `BorrowSafe` always reads a live, immutable owner.
   2. Exact Perceus phi-join promotion and slot transfer (`phi.rs`:
      `borrowed_phi_arms`, `promote_phi_arm`, `move_phi_owners`, `take_phi_slots`):
      models both `--memory=ownership` (`every_arm_gives`) and `--memory=arc`
      (`counts`) modes, rodata filtering, and the `mark` frame-index gate. -/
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

/-! ### Part 2: Exact `phi.rs` Promotion & Slot Transfer (`arc/phi.rs:5-166`) -/

/-- One incoming arm value as `phi.rs` inspects it. -/
structure ArmValue where
  isReg : Bool        -- `operand.starts_with('%')`
  isRodata : Bool     -- `cg.is_rodata(&operand)`
  managed : Bool      -- `super::managed(cg, value)`
  armOwned : Bool     -- `arm_owned(cg, value, mark)` (unnamed, !lent, frameIndex >= mark)
  canTakeField : Bool -- `super::takes::can_take_field`
  canGiveUp : Bool    -- `super::moves::can_give_up`
  deriving DecidableEq, Repr

/-- `phi.rs:10`: `let counted = |v| v.operand.starts_with('%') && !cg.is_rodata(&v.operand)`. -/
def isCounted (v : ArmValue) : Bool :=
  v.isReg && !v.isRodata

/-- `phi.rs:11`: `let gives = |v| arm_owned || can_take_field || can_give_up`. -/
def gives (v : ArmValue) : Bool :=
  v.armOwned || v.canTakeField || v.canGiveUp

/-- `phi.rs:16-28`: exact `promote` predicate for both ownership and ARC backends. -/
def shouldPromote (ownership : Bool) (incoming : List ArmValue) : Bool :=
  let everyArmGives :=
    ownership &&
    incoming.any isCounted &&
    incoming.all fun v => !isCounted v || (v.managed && gives v)
  let counts :=
    !ownership &&
    incoming.all (·.managed) &&
    incoming.any (·.armOwned)
  everyArmGives || counts

/-- `phi.rs:29-32`: per-arm `borrowed_phi_arms` flag. -/
def borrowedPhiArm (ownership : Bool) (incoming : List ArmValue) (v : ArmValue) : Bool :=
  shouldPromote ownership incoming && isCounted v && !v.armOwned

/-- Whether arm `v` hands an owned reference into `move_phi_owners` after `promote_phi_arm`. -/
def ownsAfterPromote (ownership : Bool) (incoming : List ArmValue) (v : ArmValue) : Bool :=
  v.armOwned || borrowedPhiArm ownership incoming v

/-- One ARC frame entry (`phi.rs:141-165`). -/
structure FrameEntry where
  index : Nat
  named : Bool
  lent : Bool
  matchesIncoming : Bool
  deriving DecidableEq, Repr

/-- `phi.rs:146-148`: whether `take_phi_slots` consumes and nulls this frame slot. -/
def takenByPhi (mark : Nat) (e : FrameEntry) : Bool :=
  Nat.ble mark e.index && !e.named && !e.lent && e.matchesIncoming

/-- Rodata / literal arms are NEVER promoted by `borrowed_phi_arms`, in either backend. -/
theorem rodata_never_promoted (ownership : Bool) (incoming : List ArmValue) (v : ArmValue)
    (hro : v.isRodata = true) :
    borrowedPhiArm ownership incoming v = false := by
  unfold borrowedPhiArm isCounted
  rw [hro]
  cases shouldPromote ownership incoming <;> cases v.isReg <;> rfl

/-- Already-owned arms (`arm_owned = true`) are NEVER promoted (zero redundant `osp_retain`,
    Perceus TR §2.3). -/
theorem arm_owned_never_promoted (ownership : Bool) (incoming : List ArmValue) (v : ArmValue)
    (hown : v.armOwned = true) :
    borrowedPhiArm ownership incoming v = false := by
  unfold borrowedPhiArm
  rw [hown]
  cases shouldPromote ownership incoming <;> cases isCounted v <;> rfl

/-- When `shouldPromote` fires, EVERY counted arm leaves `promote_phi_arm` owning a
    reference (either it already owned one, or `promote_phi_arm` acquired/moved one). -/
theorem promoted_join_counted_arms_own (ownership : Bool) (incoming : List ArmValue)
    (hprom : shouldPromote ownership incoming = true)
    (v : ArmValue) (hcnt : isCounted v = true) :
    ownsAfterPromote ownership incoming v = true := by
  unfold ownsAfterPromote borrowedPhiArm
  rw [hprom, hcnt]
  cases v.armOwned <;> rfl

/-- Under `--memory=ownership`, if a counted arm in `incoming` cannot `gives` (neither
    `armOwned`, `canTakeField`, nor `canGiveUp`), `shouldPromote` MUST be `false` —
    so ownership never falls through to `osp_retain` on an unmovable borrow. -/
theorem ownership_refuses_unmovable_arm (incoming : List ArmValue) (v : ArmValue)
    (hmem : v ∈ incoming) (hcnt : isCounted v = true) (hng : gives v = false) :
    shouldPromote true incoming = false := by
  unfold shouldPromote
  have hall : (incoming.all fun u => !isCounted u || (u.managed && gives u)) = false := by
    cases h : incoming.all (fun u => !isCounted u || (u.managed && gives u))
    · rfl
    · exfalso
      have hv := List.all_eq_true.mp h v hmem
      rw [hcnt, hng] at hv
      cases hman : v.managed <;> (rw [hman] at hv; cases hv)
  rw [hall]
  cases incoming.any isCounted <;> rfl

/-- `phi.rs:76-78`: the `mark` gate protects every outer frame entry (`index < mark`)
    from being consumed by `take_phi_slots` (preventing leaks on untaken arms). -/
theorem mark_gate_protects_outer (mark : Nat) (e : FrameEntry)
    (houter : Nat.ble mark e.index = false) :
    takenByPhi mark e = false := by
  unfold takenByPhi
  rw [houter]
  rfl

/-- `phi.rs:148`: named bindings and lent entries are NEVER consumed by `take_phi_slots`. -/
theorem named_never_taken_by_phi (mark : Nat) (e : FrameEntry) (hnamed : e.named = true) :
    takenByPhi mark e = false := by
  unfold takenByPhi
  rw [hnamed]
  cases Nat.ble mark e.index <;> rfl

theorem lent_never_taken_by_phi (mark : Nat) (e : FrameEntry) (hlent : e.lent = true) :
    takenByPhi mark e = false := by
  unfold takenByPhi
  rw [hlent]
  cases Nat.ble mark e.index <;> cases e.named <;> rfl

end ArcAnalysis
