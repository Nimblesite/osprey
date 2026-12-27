import CompareStops
import FiberDeadline
import EmittedWindowsFiber
/-! [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] The Windows release's IR of the deadline functions, and its clock: definitions, and
nothing proved. -/
open LlvmSubset FiberDeadline
namespace WindowsDeadline

/-- What one `QueryPerformanceCounter` does: the word it leaves in the caller's counter, and what it answers. It answers 0
    when it fails, and then the word is whatever happened to be there. -/
structure Clock where
  answer : Int
  count : Int
  deriving DecidableEq

def clockCall (clock : Clock) : CallFn := fun index args =>
  match Nat.beq index EmittedWindowsFiber.«QueryPerformanceCounter», args with
  | true, [out] => do
    storeAt (.int 64) (.int clock.count) out
    pure (.int clock.answer)
  | _, _ => fault .noFunction

/-- The clock can be read, and the cutoff has not come. An answer is a 32-bit word and a time a 64-bit one without a sign. -/
abbrev Clock.early (clock : Clock) (cutoff : Int) : Prop :=
  clock.answer % ((2 ^ 32 : Nat) : Int) ≠ 0 ∧ clock.count % ((2 ^ 64 : Nat) : Int) < cutoff % ((2 ^ 64 : Nat) : Int)

def Op.function : Op → Nat
  | .enter => EmittedWindowsFiber.«fiber_shield_enter»
  | .leave => EmittedWindowsFiber.«fiber_shield_leave»
  | .poll => EmittedWindowsFiber.«fiber_deadline_reached»
  | .ended => EmittedWindowsFiber.«fiber_deadline_expired»
  | .commit => EmittedWindowsFiber.«fiber_commit_result»

def code (op : Op) : Func := (EmittedWindowsFiber.module.funcs[Op.function op]?).getD ⟨[]⟩

/-- One call: its answer, and what it left of the fiber. -/
def call (op : Op) (clock : Clock) (f : Fiber) : Option (Int × Fiber) :=
  left (run (clockCall clock) (code op) [] (memory f))

def begins : Func := (EmittedWindowsFiber.module.funcs[EmittedWindowsFiber.«fiber_continue_as»]?).getD ⟨[]⟩
/-- It calls nothing. -/
def alone : CallFn := fun _ _ => fault .noFunction

/-- What `fiber_continue_as` leaves when a thread that runs no fiber takes up this one. It is `enter_fiber`, which begins every
    fiber. -/
def started (f : Fiber) : Option Fiber :=
  (left (run alone begins
    [.ptr 2 0] (memoryWith (.int 0) f))).map (·.2)

end WindowsDeadline
