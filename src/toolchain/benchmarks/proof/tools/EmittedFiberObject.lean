import LlvmSubset
import EmittedRuntime
/-! [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] The object that a fiber and a channel begin with, as the compiled `held_init`, `held_hold` and
`held_release` find it, how they are called on it and what can be seen of it afterwards. `EmittedFiberLifetime.lean` states its theorems with
these words, and `fiber-breaks/Breaks.lean` asks the compiled code with them. -/
namespace EmittedFiberObject
open LlvmSubset

/-- Whatever function the object's `free` field names: it frees what it is handed, and writes down which function
    it was, in a cell of its own (allocation 1). So a run that ends with the object freed called the function its
    field names, with the object itself. -/
def freeing : CallFn := fun index args =>
  match args with
  | [v] => do
      freeVal 2 v
      storeAt (.int 64) (.int index) (.ptr 1 0)
      pure (.int 0)
  | _ => fault .badArguments

/-- The cell `freeing` writes into, holding `called`. -/
def witness (called : List (Nat × Val)) (written : List (Nat × Nat)) : Blk :=
  ⟨true, true, 8, 0, called, .raw, 1, false, written⟩

/-- A held object at allocation 0, after the steps in `log`: any holders word, any link to the next dead handle,
    any address of its `free`. -/
def object (alive : Bool) (word : Int) (link : Val) (free : Nat) (log : Log) : St :=
  { St.empty with
    mem := [⟨alive, true, 24, 0, [(0, .int word), (16, .int free), (8, link)], .raw, 1, false,
      [(0, 8), (16, 8), (8, 8)]⟩, witness [] []]
    log := log }

/-- The object once its `free` has run: no longer allocated, and the witness holds the function that was called. -/
def freed (word : Int) (link : Val) (free : Nat) (log : Log) : St :=
  { St.empty with
    mem := [⟨false, true, 24, 0, [(0, .int word), (16, .int free), (8, link)], .raw, 1, false,
      [(0, 8), (16, 8), (8, 8)]⟩, witness [(0, .int free)] [(0, 8)]]
    log := log }

/-- Run the compiled function numbered `index` on `args`. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedRuntime.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks freeing 4 ⟨entry :: rest⟩ 8 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- Everything that is left of the object: whether it is still allocated, its holders word, its link, its `free`,
    and which function was called to free it. -/
structure Seen where
  alive : Bool
  word : Option Val
  link : Option Val
  free : Option Val
  called : Option Val
  deriving DecidableEq, Repr

def seen {α : Type} (ran : Except Fault (α × St)) : Except Fault Seen :=
  ran.map fun (_, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some blk, some cell => ⟨blk.live, blk.cells.lookup 0, blk.cells.lookup 8, blk.cells.lookup 16, cell.cells.lookup 0⟩
    | _, _ => ⟨false, none, none, none, none⟩

/-- One call: one more hold on the object, one let go, or a release of nothing (NULL), as after a spawn that was refused. -/
inductive Call where
  | hold
  | release
  | nothing

/-- The compiled functions, called in this order on the object. -/
def calls : List Call → M Unit
  | [] => pure ()
  | .hold :: rest => do
    let _ ← run EmittedRuntime.«held_hold» [.ptr 0 0]
    calls rest
  | .release :: rest => do
    let _ ← run EmittedRuntime.«held_release» [.ptr 0 0]
    calls rest
  | .nothing :: rest => do
    let _ ← run EmittedRuntime.«held_release» [.int 0]
    calls rest

/-- How many of the calls take a hold. -/
def holds : List Call → Nat
  | [] => 0
  | .hold :: rest => holds rest + 1
  | .release :: rest | .nothing :: rest => holds rest

/-- How many of the calls let go. -/
def releases : List Call → Nat
  | [] => 0
  | .hold :: rest | .nothing :: rest => releases rest
  | .release :: rest => releases rest + 1

/-- The holders word after `done`, from `start`: one up for each hold, one down for each release, as a 64-bit word. -/
def word (start : Int) (done : List Call) : Int := wrap 64 (start + holds done - releases done)

/-- The calls that come after the last holder has let go, which is the first release that finds one holder; `none` if none does. -/
def afterTheLast (start : Int) : List Call → Option (List Call)
  | [] => none
  | .hold :: rest => afterTheLast (start + 1) rest
  | .release :: rest => if wrap 64 start = 1 then some rest else afterTheLast (start - 1) rest
  | .nothing :: rest => afterTheLast start rest

/-- What [CONCURRENCY-FIBER-LIFETIME] asks of any calls: the object stays, only its word counts; or the last holder let go and its own `free`
    has freed it; or somebody called on it who was no holder any more, and touches memory that is gone. A release of nothing changes nothing. -/
def lifetime (start : Int) (link : Val) (free : Nat) (trace : List Call) : Except Fault Seen :=
  match afterTheLast start trace with
  | none => .ok ⟨true, some (.int (word start trace)), some link, some (.int free), none⟩
  | some late =>
    if late.all (· matches .nothing) then .ok ⟨false, some (.int 0), some link, some (.int free), some (.int free)⟩
    else .error .useAfterFree

end EmittedFiberObject
