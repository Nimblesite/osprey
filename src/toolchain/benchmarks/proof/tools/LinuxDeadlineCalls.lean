import CompareStops
import FiberDeadline
import EmittedLinuxFiber
/-! [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] The Linux release's IR of the deadline functions, and its clock: definitions, and
nothing proved. -/
open LlvmSubset FiberDeadline
namespace LinuxDeadline

/-- What one `clock_gettime(CLOCK_MONOTONIC, …)` does: the seconds and nanoseconds it leaves in the caller's `timespec`, and what
    it answers. It answers 0 when it read the clock. When it did not, the two are whatever happened to be there. -/
structure Clock where
  answer : Int
  seconds : Int
  rest : Int
  deriving DecidableEq

def clockCall (clock : Clock) : CallFn := fun index args =>
  match Nat.beq index EmittedLinuxFiber.«clock_gettime», args with
  | true, [.int 1, .ptr block offset] => do
    storeAt (.int 64) (.int clock.seconds) (.ptr block offset)
    storeAt (.int 64) (.int clock.rest) (.ptr block (offset + 8))
    pure (.int clock.answer)
  | _, _ => fault .noFunction

/-- The clock can be read, and the cutoff has not come. An answer is a 32-bit word and a time a 64-bit one without a sign,
    in nanoseconds. -/
abbrev Clock.early (clock : Clock) (cutoff : Int) : Prop :=
  clock.answer % ((2 ^ 32 : Nat) : Int) = 0 ∧
    (clock.seconds * 1000000000 + clock.rest) % ((2 ^ 64 : Nat) : Int) < cutoff % ((2 ^ 64 : Nat) : Int)

def Op.function : Op → Nat
  | .enter => EmittedLinuxFiber.«fiber_shield_enter»
  | .leave => EmittedLinuxFiber.«fiber_shield_leave»
  | .poll => EmittedLinuxFiber.«fiber_deadline_reached»
  | .ended => EmittedLinuxFiber.«fiber_deadline_expired»
  | .commit => EmittedLinuxFiber.«fiber_commit_result»

def code (op : Op) : Func := (EmittedLinuxFiber.module.funcs[Op.function op]?).getD ⟨[]⟩

/-- One call: its answer, and what it left of the fiber. -/
def call (op : Op) (clock : Clock) (f : Fiber) : Option (Int × Fiber) :=
  left (run (clockCall clock) (code op) [] (memory f))

def begins : Func := (EmittedLinuxFiber.module.funcs[EmittedLinuxFiber.«fiber_continue_as»]?).getD ⟨[]⟩
/-- It calls nothing. -/
def alone : CallFn := fun _ _ => fault .noFunction

/-- What `fiber_continue_as` leaves when a thread that runs no fiber takes up this one. It is `enter_fiber`, which begins every
    fiber. -/
def started (f : Fiber) : Option Fiber :=
  (left (run alone begins
    [.ptr 2 0] (memoryWith (.int 0) f))).map (·.2)

end LinuxDeadline
