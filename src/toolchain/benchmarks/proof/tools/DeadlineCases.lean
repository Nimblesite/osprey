import FiberDeadline
/-! [IR-LEAN-DEADLINE-RELEASE] One case of each theorem in `EmittedLinuxDeadline.lean` and `EmittedWindowsDeadline.lean`: its name,
and whether the case holds of the emitted code. scripts/proof/deadline-release-ir-lean.sh breaks the C and expects a `false`,
which shows that the claim is false of the broken code, and not only that its proof stopped working. It proves nothing. -/
open LlvmSubset FiberDeadline
namespace DeadlineCases

/-- A fiber that has just started, with its cutoff at 5. -/
def fresh : Fiber := ⟨true, false, false, 0, 5, 1⟩

variable {Clock : Type} (call : Op → Clock → Fiber → Option (Int × Fiber)) (started : Fiber → Option Fiber) (run : Op → Clock → M Val) (early tie unread : Clock)

/-- `check` holds of what `op` leaves, and `op` answers 1. -/
def once (op : Op) (clock : Clock) (check : Fiber → Bool) : Bool :=
  match call op clock fresh with
  | some (1, left) => check left
  | _ => false

def cases : List (String × Bool) :=
  let once := once call
  let after := answerAfter call
  [("late_result_is_refused", once .poll tie fun f => after [(.enter, early)] .commit early f == some 0),
  ("ended_stays_ended", once .poll tie fun f => after [(.enter, early), (.leave, early)] .poll early f == some 1),
  ("accepted_result_stays", once .commit early fun f => after [(.enter, early), (.leave, early)] .poll tie f == some 0),
  ("finally_is_never_ended", after [(.enter, early), (.enter, early), (.leave, early)] .poll tie fresh == some 0),
  ("late_work_ends", [tie, unread].all fun late => after [(.poll, early)] .poll late fresh == some 1),
  ("never_ended_early", after [(.poll, early)] .poll early fresh == some 0),
  ("skipped_poll_loses_nothing",
    ((started fresh).bind (history call [(.enter, early), (.leave, early)])).map (fun f => f.armed != 0) == some true),
  ("outside_a_fiber_nothing_ends", match run .commit early (outsideMemory 1) with | .ok (.int 1, _) => true | _ => false)]

def report : IO Unit := (cases call started run early tie unread).forM fun (name, holds) => IO.println s!"{name} {holds}"

end DeadlineCases
