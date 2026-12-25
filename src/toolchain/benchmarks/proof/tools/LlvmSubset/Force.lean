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

def forceNat (n : Nat) (k : Nat → β) : β :=
  match n with
  | 0 => k 0
  | m + 1 => k (m + 1)

def forceBool (b : Bool) (k : Bool → β) : β :=
  match b with
  | true => k true
  | false => k false

def forceInt (x : Int) (k : Int → β) : β :=
  match x with
  | .ofNat n => forceNat n fun n => k (.ofNat n)
  | .negSucc n => forceNat n fun n => k (.negSucc n)

def forceVal (v : Val) (k : Val → β) : β :=
  match v with
  | .int x => k (.int x)
  | .ptr b off => forceNat b fun b => forceNat off fun off => k (.ptr b off)
  | .pair x ovf => forceBool ovf fun ovf => k (.pair x ovf)
  | .poison => k .poison

def forceCells : List (Nat × Val) → (List (Nat × Val) → β) → β
  | [], k => k []
  | (key, v) :: rest, k =>
    forceNat key fun key => forceVal v fun v => forceCells rest fun rest => k ((key, v) :: rest)

/-- The first `count` cells: what one step put in front of registers that
    were already data. -/
def forcePrefix : Nat → List (Nat × Val) → (List (Nat × Val) → β) → β
  | count + 1, (key, v) :: rest, k =>
    forceVal v fun v => forcePrefix count rest fun rest => k ((key, v) :: rest)
  | _, cells, k => k cells

def forceObj (obj : Obj) (k : Obj → β) : β :=
  match obj with
  | .raw => k .raw
  | .list elems managed handedOver =>
    forceBool managed fun managed => forceBool handedOver fun handedOver =>
      k (.list elems managed handedOver)
  | .builder elems managed =>
    forceBool managed fun managed => k (.builder elems managed)
  | .listView source skip =>
    forceNat source fun source => forceNat skip fun skip => k (.listView source skip)
  | .str bytes => k (.str bytes)

def forceCellSpine : List (Nat × Val) → (List (Nat × Val) → β) → β
  | [], k => k []
  | (key, v) :: rest, k =>
    forceNat key fun key => forceCellSpine rest fun rest => k ((key, v) :: rest)

def forceWidths : List (Nat × Nat) → (List (Nat × Nat) → β) → β
  | [], k => k []
  | (key, w) :: rest, k =>
    forceNat key fun key => forceNat w fun w => forceWidths rest fun rest => k ((key, w) :: rest)

def forceBlk (blk : Blk) (k : Blk → β) : β :=
  match blk with
  | ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ =>
    forceBool live fun live => forceBool heap fun heap => forceNat size fun size =>
      forceNat layout fun layout => forceObj obj fun obj => forceNat rc fun rc =>
        forceBool immortal fun immortal =>
          if heap then k ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩
          else forceWidths widths fun ws =>
            forceCells cells fun payload =>
              k ⟨live, heap, size, layout, payload, obj, rc, immortal, ws⟩

def forceMem : Mem → (Mem → β) → β
  | [], k => k []
  | blk :: rest, k => forceBlk blk fun blk => forceMem rest fun rest => k (blk :: rest)

def forceAction (action : Action) (k : Action → β) : β :=
  match action with
  | .alloc owner => forceNat owner fun owner => k (.alloc owner)
  | .read slot => forceNat slot fun slot => k (.read slot)
  | .free owner => forceNat owner fun owner => k (.free owner)

def forceLog : Log → (Log → β) → β
  | [], k => k []
  | (address, action) :: rest, k =>
    forceNat address fun address => forceAction action fun action =>
      forceLog rest fun rest => k ((address, action) :: rest)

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

def forceFrames : List (Nat × Option Nat) → (List (Nat × Option Nat) → β) → β
  | [], k => k []
  | (f, s) :: rest, k =>
    forceNat f fun f => forceOptNat s fun s => forceFrames rest fun rest => k ((f, s) :: rest)

def forceMemLight : Mem → (Mem → β) → β
  | [], k => k []
  | blk :: rest, k => forceMemLight rest fun rest => k (blk :: rest)

def forceSt (s : St) (k : St → β) : β :=
  match s with
  | ⟨mem, log, frames, emptyList, rodata⟩ =>
    forceMemLight mem fun mem => forceLogHead log fun log =>
      forceFrames frames fun frames => forceOptNat emptyList fun emptyList =>
        k ⟨mem, log, frames, emptyList, rodata⟩

theorem forceNat_eq (n : Nat) (k : Nat → β) : forceNat n k = k n := by
  cases n <;> rfl

theorem forceBool_eq (b : Bool) (k : Bool → β) : forceBool b k = k b := by
  cases b <;> rfl

theorem forceInt_eq (x : Int) (k : Int → β) : forceInt x k = k x := by
  cases x with
  | ofNat n => exact forceNat_eq n fun n => k (.ofNat n)
  | negSucc n => exact forceNat_eq n fun n => k (.negSucc n)

theorem forceVal_eq (v : Val) (k : Val → β) : forceVal v k = k v := by
  cases v with
  | int x => rfl
  | ptr b off =>
    exact (forceNat_eq b fun b => forceNat off fun off => k (.ptr b off)).trans (forceNat_eq off fun off => k (.ptr b off))
  | pair x ovf => exact forceBool_eq ovf fun ovf => k (.pair x ovf)
  | poison => rfl

theorem forceCells_eq (cells : List (Nat × Val)) :
    ∀ k : List (Nat × Val) → β, forceCells cells k = k cells := by
  induction cells with
  | nil => intro k; rfl
  | cons head rest ih => intro k; cases head; simp [forceCells, forceNat_eq, forceVal_eq, ih]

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

theorem forceObj_eq (obj : Obj) (k : Obj → β) : forceObj obj k = k obj := by
  cases obj <;> simp [forceObj, forceBool_eq, forceNat_eq]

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

theorem forceBlk_eq (blk : Blk) (k : Blk → β) : forceBlk blk k = k blk := by
  obtain ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ := blk
  cases heap <;> simp [forceBlk, forceBool_eq, forceNat_eq, forceCells_eq, forceWidths_eq, forceObj_eq]

theorem forceMem_eq (mem : Mem) : ∀ k : Mem → β, forceMem mem k = k mem := by
  induction mem with
  | nil => intro k; rfl
  | cons head rest ih => intro k; simp [forceMem, forceBlk_eq, ih]

theorem forceAction_eq (action : Action) (k : Action → β) : forceAction action k = k action := by
  cases action <;> simp [forceAction, forceNat_eq]

theorem forceLog_eq (log : Log) : ∀ k : Log → β, forceLog log k = k log := by
  induction log with
  | nil => intro k; rfl
  | cons head rest ih => intro k; cases head; simp [forceLog, forceNat_eq, forceAction_eq, ih]

theorem forceLogHead_eq (log : Log) (k : Log → β) : forceLogHead log k = k log := by
  cases log with
  | nil => rfl
  | cons head rest => cases head; simp [forceLogHead, forceNat_eq, forceAction_eq]

theorem forceOptNat_eq (o : Option Nat) (k : Option Nat → β) : forceOptNat o k = k o := by
  cases o <;> simp [forceOptNat, forceNat_eq]

theorem forceFrames_eq (fs : List (Nat × Option Nat)) :
    ∀ k : List (Nat × Option Nat) → β, forceFrames fs k = k fs := by
  induction fs with
  | nil => intro k; rfl
  | cons head rest ih =>
    intro k; cases head; simp [forceFrames, forceNat_eq, forceOptNat_eq, ih]

theorem forceMemLight_eq (mem : Mem) : ∀ k : Mem → β, forceMemLight mem k = k mem := by
  induction mem with
  | nil => intro k; rfl
  | cons head rest ih => intro k; simp [forceMemLight, ih]

theorem forceSt_eq (s : St) (k : St → β) : forceSt s k = k s := by
  cases s
  simp [forceSt, forceMemLight_eq, forceLogHead_eq, forceFrames_eq, forceOptNat_eq]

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
