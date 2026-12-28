import WindowsDeadlineCalls
/-! [IR-LEAN-DEADLINE-WINDOWS] One case of each theorem in `EmittedWindowsDeadline.lean`, run on the emitted code: the name
of the theorem, and whether the case holds. scripts/proof/deadline-windows-ir-lean.sh breaks the C and expects a `false`, which
shows that the claim is false of the broken code, and not only that its proof stopped working. It proves nothing. -/
open WindowsDeadline

def early : Clock := ⟨1, 4⟩
def tie : Clock := ⟨1, 5⟩
def unread : Clock := ⟨0, 4⟩
/-- A fiber that has just started, with its cutoff at 5. -/
def fresh : Fiber := ⟨true, false, false, 0, 5, 1⟩

/-- `check` holds of what `op` leaves, and `op` answers 1. -/
def once (op : Op) (clock : Clock) (check : Fiber → Bool) : Bool :=
  match call op clock fresh with
  | some (1, left) => check left
  | _ => false

def cases : List (String × Bool) := [
  ("late_result_is_refused", once .poll tie fun f => answerAfter [(.enter, early)] .commit early f == some 0),
  ("ended_stays_ended", once .poll tie fun f => answerAfter [(.enter, early), (.leave, early)] .poll early f == some 1),
  ("accepted_result_stays", once .commit early fun f => answerAfter [(.enter, early), (.leave, early)] .poll tie f == some 0),
  ("finally_is_never_ended", answerAfter [(.enter, early), (.enter, early), (.leave, early)] .poll tie fresh == some 0),
  ("late_work_ends", [tie, unread].all fun late => answerAfter [(.poll, early)] .poll late fresh == some 1),
  ("never_ended_early", answerAfter [(.poll, early)] .poll early fresh == some 0),
  ("skipped_poll_loses_nothing",
    ((history [(.enter, early), (.leave, early)] fresh).map fun f => f.armed != 0) == some true),
  ("outside_a_fiber_nothing_ends", match run .commit early { memory fresh with mem := (memory fresh).mem.take 1 ++
    [⟨true, false, 8, 0, [(0, .int 0)], .global, 1, false, [(0, 8)]⟩] } with | .ok (.int 1, _) => true | _ => false)]

def main : IO Unit := cases.forM fun (name, holds) => IO.println s!"{name} {holds}"
