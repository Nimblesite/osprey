import LlvmSubset
import EmittedWindowsFiber
/-! [IR-LEAN-DEADLINE-WINDOWS] [ERR-DEADLINE] [CANCEL-FINALLY] How the proofs about a fiber's deadline on Windows run the
code: definitions, and nothing proved. `call` runs one function of the IR that the Windows release command makes of
`fiber_runtime.c`, and `history` runs any number of them one after the other, each on what the last one left. -/
open LlvmSubset
namespace WindowsDeadline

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

def flag (b : Bool) : Int := if b then 1 else 0

/-- Memory: `osp_fiber_poll_armed`, `thread_fiber` that points at the fiber, and the fields of the fiber that this code
    may touch, where the C compiler puts them. A touch of any other place is a fault. -/
def memory (f : Fiber) : St :=
  { St.empty with mem := [⟨true, false, 1, 0, [(0, .int f.armed)], .global, 1, false, [(0, 1)]⟩,
    ⟨true, false, 8, 0, [(0, .ptr 2 0)], .global, 1, false, [(0, 8)]⟩,
    ⟨true, false, 80, 0, [(59, .int (flag f.timed)), (60, .int (flag f.committed)), (61, .int (flag f.expired)),
      (64, .int f.shields), (72, .int f.cutoff)], .raw, 1, false, [(59, 1), (60, 1), (61, 1), (64, 4), (72, 8)]⟩] }

/-- What one `QueryPerformanceCounter` does: the word it leaves in the caller's counter, and what it answers. It answers 0
    when it fails, and then the word is whatever happened to be there. -/
structure Clock where
  answer : Int
  count : Int

def windowsCall (clock : Clock) : CallFn := fun index args =>
  match Nat.beq index EmittedWindowsFiber.«QueryPerformanceCounter», args with
  | true, [out] => do
    storeAt (.int 64) (.int clock.count) out
    pure (.int clock.answer)
  | _, _ => fault .noFunction

/-- The calls a program makes: a `finally` begins or ends, a poll asks whether the deadline has passed, `ended` asks
    whether it already ended the fiber, and a commit hands in the result. -/
inductive Op
  | enter | leave | poll | ended | commit
  deriving DecidableEq

def Op.function : Op → Nat
  | .enter => EmittedWindowsFiber.«fiber_shield_enter»
  | .leave => EmittedWindowsFiber.«fiber_shield_leave»
  | .poll => EmittedWindowsFiber.«fiber_deadline_reached»
  | .ended => EmittedWindowsFiber.«fiber_deadline_expired»
  | .commit => EmittedWindowsFiber.«fiber_commit_result»

def code (op : Op) : Func := (EmittedWindowsFiber.module.funcs[op.function]?).getD ⟨[]⟩

/-- Run the emitted function. -/
def run (op : Op) (clock : Clock) : M Val :=
  match (code op).blocks with
  | entry :: _ => runBlocks (windowsCall clock) 16 (code op) 16 entry []
  | [] => fault .noBlock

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

/-- One call: its answer, and what it left of the fiber. There is none when the code faults: it touched memory it may not,
    used a value it never set, or never came back. -/
def call (op : Op) (clock : Clock) (f : Fiber) : Option (Int × Fiber) :=
  match run op clock (memory f) with
  | .ok (.int answer, s) => (readFiber s).map fun left => (answer, left)
  | _ => none

/-- Calls one after the other, each with what the clock does at it. -/
def history : List (Op × Clock) → Fiber → Option Fiber
  | [], f => some f
  | (op, clock) :: rest, f => (call op clock f).bind fun r => history rest r.2

/-- What a call answers after a history. -/
def answerAfter (events : List (Op × Clock)) (op : Op) (clock : Clock) (f : Fiber) : Option Int :=
  (history events f).bind fun left => (call op clock left).map (·.1)

/-- How many more `finally` clauses the calls opened than they closed. -/
def opened : List (Op × Clock) → Int
  | [] => 0
  | (.enter, _) :: rest => opened rest + 1
  | (.leave, _) :: rest => opened rest + -1
  | _ :: rest => opened rest

/-- The clock can be read, and the cutoff has not come. An answer is a 32-bit word and a time a 64-bit one without a sign. -/
def Clock.early (clock : Clock) (cutoff : Int) : Prop :=
  clock.answer % ((2 ^ 32 : Nat) : Int) ≠ 0 ∧ clock.count % ((2 ^ 64 : Nat) : Int) < cutoff % ((2 ^ 64 : Nat) : Int)

end WindowsDeadline
