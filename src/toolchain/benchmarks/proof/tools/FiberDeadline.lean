import LlvmSubset
/-! [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] [CANCEL-FINALLY] How the proofs about a fiber's deadline run the code: definitions,
and nothing proved. `call` runs one function of the emitted IR and `history` runs any number of them one after the other,
each on what the last one left. `LinuxDeadlineCalls.lean` and `WindowsDeadlineCalls.lean` say which IR and which clock. -/
open LlvmSubset
namespace FiberDeadline

/-- What the runtime keeps for the fiber of this thread: whether it has a deadline, whether a result was accepted, whether
    the deadline has ended any of its work, how many `finally` clauses are open and when its time is up. `armed` is the
    flag `osp_fiber_poll_armed`, without which compiled code skips the poll. Every number is any number. -/
structure Fiber where
  timed : Bool
  committed : Bool
  expired : Bool
  shields : Int
  cutoff : Int
  armed : Int
  deriving DecidableEq

def oneIf (b : Bool) : Int := if b then 1 else 0

/-- Memory: `osp_fiber_poll_armed`, `thread_fiber` that points `here`, and the fields of the fiber that this code may touch,
    where the C compiler puts them. A touch of any other place is a fault. -/
def memoryWith (here : Val) (f : Fiber) : St :=
  { St.empty with mem := [⟨true, false, 1, 0, [(0, .int f.armed)], .global, 1, false, [(0, 1)]⟩,
    ⟨true, false, 8, 0, [(0, here)], .global, 1, false, [(0, 8)]⟩,
    ⟨true, false, 80, 0, [(59, .int (oneIf f.timed)), (60, .int (oneIf f.committed)), (61, .int (oneIf f.expired)),
      (64, .int f.shields), (72, .int f.cutoff)], .raw, 1, false, [(59, 1), (60, 1), (61, 1), (64, 8), (72, 8)]⟩] }

/-- The thread runs the fiber. -/
def memory (f : Fiber) : St := memoryWith (.ptr 2 0) f

/-- Memory on a thread that runs no fiber: `thread_fiber` is null. -/
def outsideMemory (armed : Int) : St :=
  { St.empty with mem := [⟨true, false, 1, 0, [(0, .int armed)], .global, 1, false, [(0, 1)]⟩,
    ⟨true, false, 8, 0, [(0, .int 0)], .global, 1, false, [(0, 8)]⟩] }

/-- The calls a program makes: a `finally` begins or ends, a poll asks whether the deadline has passed, `ended` asks
    whether it already ended the fiber, and a commit hands in the result. -/
inductive Op
  | enter | leave | poll | ended | commit
  deriving DecidableEq

def readFlag : Option Val → Option Bool
  | some (.int 0) => some false
  | some (.int 1) => some true
  | _ => none

def readInt : Option Val → Option Int
  | some (.int v) => some v
  | _ => none

/-- The fiber that memory holds. There is none if a block is gone or has a cell it did not have, or if `thread_fiber`
    points anywhere else. -/
def readFiber (s : St) : Option Fiber :=
  match s.mem with
  | ⟨true, _, _, _, [(0, .int armed)], _, _, _, _⟩ :: ⟨true, _, _, _, [(0, .ptr 2 0)], _, _, _, _⟩ :: fiber :: _ =>
    if fiber.live && fiber.cells.length == 5 then do
      some ⟨← readFlag (fiber.cells.lookup 59), ← readFlag (fiber.cells.lookup 60), ← readFlag (fiber.cells.lookup 61),
        ← readInt (fiber.cells.lookup 64), ← readInt (fiber.cells.lookup 72), armed⟩
    else none
  | _ => none

/-- What a run answered, and what it left of the fiber. There is none when the code faults: it touched memory it may not,
    used a value it never set, or never came back. -/
def left (r : Except Fault (Val × St)) : Option (Int × Fiber) :=
  match r with
  | .ok (.int answer, s) => (readFiber s).map fun left => (answer, left)
  | _ => none

section
variable {Clock : Type} (call : Op → Clock → Fiber → Option (Int × Fiber))

/-- Calls one after the other, each with what the clock does at it: what each of them answered, and what they left. -/
def history : List (Op × Clock) → Fiber → Option (List (Op × Int) × Fiber)
  | [], f => some ([], f)
  | (op, clock) :: rest, f => (call op clock f).bind fun r => (history rest r.2).map fun later => ((op, r.1) :: later.1, later.2)

/-- How many more `finally` clauses the calls opened than they closed. -/
def opened : List (Op × Clock) → Int
  | [] => 0
  | (.enter, _) :: rest => opened rest + 1
  | (.leave, _) :: rest => opened rest + -1
  | _ :: rest => opened rest
end

section
variable {Clock : Type} (f : Fiber) (events : List (Op × Clock)) (heard : List (Op × Int))

/-- A deadline can end the work of `f` after these calls, which answered `heard`: it has a deadline, no result was accepted
    and no `finally` is open. The counter of those is a 64-bit word. -/
abbrev MayEnd : Prop :=
  f.timed = true ∧ f.committed = false ∧ (Op.commit, 1) ∉ heard ∧ (f.shields + opened events) % ((2 ^ 64 : Nat) : Int) = 0

/-- The time of `f` was found to be up before: a poll said so, or a result was refused. -/
abbrev WasLate : Prop := f.expired = true ∨ (Op.poll, 1) ∈ heard ∨ (Op.commit, 0) ∈ heard

/-- Exactly what each question answers after these calls, and whether compiled code still polls. `late` says that the time is up
    at this call. -/
abbrev Exact (late : Prop) [Decidable late] (answer : Op → Option Int) (armed : Int) : Prop :=
  answer .poll = some (if MayEnd f events heard ∧ (WasLate f heard ∨ late) then 1 else 0) ∧
  answer .ended = some (if MayEnd f events heard ∧ WasLate f heard then 1 else 0) ∧
  answer .commit = some (if f.timed = true ∧ (WasLate f heard ∨ (MayEnd f events heard ∧ late)) then 0 else 1) ∧
  armed = if MayEnd f events heard then 1 else 0
end

end FiberDeadline
