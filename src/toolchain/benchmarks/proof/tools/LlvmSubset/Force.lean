/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-FORCE] Bring the interpreter's state to normal form between steps.

   A proof kernel evaluates by substitution. Where a value is used twice, a
   kernel that does not share work evaluates it twice, and a state that is
   still "the previous state, changed" then costs twice as much at every step.
   Each function here rebuilds a value from its constructors, so what the next
   step receives is data, not a pending computation. A step rebuilds only what
   it could have changed: the registers it bound, and the state when the
   instruction can reach it. Rebuilding everything at every instruction cost
   more kernel work than the instructions themselves. Every one is the
   identity (`force*_eq`), so the meaning of a run is unchanged; only the
   kernel's work is. List payloads and integers are left alone: in a theorem
   they are variables, and a variable has no constructor to rebuild from. -/
import LlvmSubset.Memory
namespace LlvmSubset
open OwnershipLedger (Action)
variable {β : Sort u}

def forceBool (b : Bool) (k : Bool → β) : β :=
  match b with
  | true => k true
  | false => k false

def forceInt (x : Int) (k : Int → β) : β :=
  match x with
  | .ofNat n => forceNat n fun n => k (.ofNat n)
  | .negSucc n => forceNat n fun n => k (.negSucc n)

def forceFlags : List Bool → (List Bool → β) → β
  | [], k => k []
  | flag :: rest, k => forceBool flag fun flag => forceFlags rest fun rest => k (flag :: rest)

def forceVal (v : Val) (k : Val → β) : β :=
  match v with
  | .int x => k (.int x)
  | .ptr b off => forceNat b fun b => forceNat off fun off => k (.ptr b off)
  | .pair x flags => forceFlags flags fun flags => k (.pair x flags)
  | .poison => k .poison

/-- The first `count` cells: what one step put in front of registers that
    were already data. -/
def forcePrefix : Nat → List (Nat × Val) → (List (Nat × Val) → β) → β
  | count + 1, (key, v) :: rest, k =>
    forceVal v fun v => forcePrefix count rest fun rest => k ((key, v) :: rest)
  | _, cells, k => k cells

def forceCellSpine : List (Nat × Val) → (List (Nat × Val) → β) → β
  | [], k => k []
  | (key, v) :: rest, k =>
    forceNat key fun key => forceCellSpine rest fun rest => k ((key, v) :: rest)

def forceWidths : List (Nat × Nat) → (List (Nat × Nat) → β) → β
  | [], k => k []
  | (key, w) :: rest, k =>
    forceNat key fun key => forceNat w fun w => forceWidths rest fun rest => k ((key, w) :: rest)

def forceAction (action : Action) (k : Action → β) : β :=
  match action with
  | .alloc owner => forceNat owner fun owner => k (.alloc owner)
  | .read slot => forceNat slot fun slot => k (.read slot)
  | .free owner => forceNat owner fun owner => k (.free owner)

/-- Force only the newest log entry; earlier entries were already forced on
    preceding steps ([IR-LEAN-FORCE]). -/
def forceLogHead : Log → (Log → β) → β
  | [], k => k []
  | (address, action) :: rest, k =>
    forceNat address fun address => forceAction action fun action =>
      k ((address, action) :: rest)

def forceOptNat : Option Nat → (Option Nat → β) → β
  | none, k => k none
  | some n, k => forceNat n fun n => k (some n)

def forceMemLight : Mem → (Mem → β) → β
  | [], k => k []
  | blk :: rest, k => forceMemLight rest fun rest => k (blk :: rest)

def forceSt (s : St) (k : St → β) : β :=
  match s with
  | ⟨mem, log, emptyList, rodata, room⟩ =>
    forceMemLight mem fun mem => forceLogHead log fun log =>
      forceOptNat emptyList fun emptyList => forceNat room fun room =>
        k ⟨mem, log, emptyList, rodata, room⟩

theorem forceNat_eq (n : Nat) (k : Nat → β) : forceNat n k = k n := by
  cases n <;> rfl

theorem forceBool_eq (b : Bool) (k : Bool → β) : forceBool b k = k b := by
  cases b <;> rfl

theorem forceInt_eq (x : Int) (k : Int → β) : forceInt x k = k x := by
  cases x with
  | ofNat n => exact forceNat_eq n fun n => k (.ofNat n)
  | negSucc n => exact forceNat_eq n fun n => k (.negSucc n)

theorem forceFlags_eq (flags : List Bool) : ∀ (k : List Bool → β), forceFlags flags k = k flags := by
  induction flags with
  | nil => intro k; rfl
  | cons flag rest ih =>
    intro k
    exact (forceBool_eq flag fun flag => forceFlags rest fun rest => k (flag :: rest)).trans
      (ih fun rest => k (flag :: rest))

theorem forceVal_eq (v : Val) (k : Val → β) : forceVal v k = k v := by
  cases v with
  | int x => rfl
  | ptr b off =>
    exact (forceNat_eq b fun b => forceNat off fun off => k (.ptr b off)).trans (forceNat_eq off fun off => k (.ptr b off))
  | pair x flags => exact forceFlags_eq flags fun flags => k (.pair x flags)
  | poison => rfl

theorem forcePrefix_eq (count : Nat) :
    ∀ (cells : List (Nat × Val)) (k : List (Nat × Val) → β), forcePrefix count cells k = k cells := by
  induction count with
  | zero => intro cells k; rfl
  | succ n ih =>
    intro cells k
    match cells with
    | [] => rfl
    | (key, v) :: rest =>
      exact (forceVal_eq v fun v => forcePrefix n rest fun rest => k ((key, v) :: rest)).trans
        (ih rest fun rest => k ((key, v) :: rest))

theorem forceCellSpine_eq (cells : List (Nat × Val)) :
    ∀ k : List (Nat × Val) → β, forceCellSpine cells k = k cells := by
  induction cells with
  | nil => intro k; rfl
  | cons head rest ih => intro k; cases head; simp [forceCellSpine, forceNat_eq, ih]

theorem forceWidths_eq (ws : List (Nat × Nat)) :
    ∀ k : List (Nat × Nat) → β, forceWidths ws k = k ws := by
  induction ws with
  | nil => intro k; rfl
  | cons head rest ih => intro k; cases head; simp [forceWidths, forceNat_eq, ih]

theorem forceAction_eq (action : Action) (k : Action → β) : forceAction action k = k action := by
  cases action <;> simp [forceAction, forceNat_eq]

theorem forceLogHead_eq (log : Log) (k : Log → β) : forceLogHead log k = k log := by
  cases log with
  | nil => rfl
  | cons head rest => cases head; simp [forceLogHead, forceNat_eq, forceAction_eq]

theorem forceOptNat_eq (o : Option Nat) (k : Option Nat → β) : forceOptNat o k = k o := by
  cases o <;> simp [forceOptNat, forceNat_eq]

theorem forceMemLight_eq (mem : Mem) : ∀ k : Mem → β, forceMemLight mem k = k mem := by
  induction mem with
  | nil => intro k; rfl
  | cons head rest ih => intro k; simp [forceMemLight, ih]

theorem forceSt_eq (s : St) (k : St → β) : forceSt s k = k s := by
  cases s
  simp [forceSt, forceMemLight_eq, forceLogHead_eq, forceOptNat_eq, forceNat_eq]

/-- `m`, with the state it leaves brought to normal form. -/
def settled {α : Type} (m : M α) : M α := fun s =>
  match m s with
  | .ok (a, next) => forceSt next fun next => .ok (a, next)
  | .error e => .error e

theorem settled_eq {α : Type} (m : M α) : settled m = m := by
  funext s
  unfold settled
  cases m s with
  | error e => rfl
  | ok result => cases result; simp [forceSt_eq]

theorem Preserves.settled {α : Type} {m : M α} (kept : Preserves m) :
    Preserves (settled m) := by
  rw [settled_eq]
  exact kept

/-- `m`, settled when it can have changed the state. -/
def settledWhen {α : Type} (changes : Bool) (m : M α) : M α :=
  if changes then settled m else m

theorem settledWhen_eq {α : Type} (changes : Bool) (m : M α) : settledWhen changes m = m := by
  cases changes <;> simp [settledWhen, settled_eq]

theorem Preserves.settledWhen {α : Type} {m : M α} (changes : Bool) (kept : Preserves m) :
    Preserves (settledWhen changes m) := by
  rw [settledWhen_eq]
  exact kept

end LlvmSubset
