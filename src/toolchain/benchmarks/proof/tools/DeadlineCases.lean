import FiberDeadline
/-! [IR-LEAN-DEADLINE-RELEASE] The theorem of `EmittedLinuxDeadline.lean` and `EmittedWindowsDeadline.lean`, decided for some
calls: a name for them, and whether the claim holds of the emitted code there. scripts/proof/deadline-release-ir-lean.sh breaks
the C and expects a `false`, which shows that the claim is false of the broken code, and not only that its proof stopped
working. The same claim has to be false when one function does nothing but give one answer. It proves nothing. -/
open LlvmSubset FiberDeadline
namespace DeadlineCases

/-- A fiber that has not begun, with its cutoff at 5. -/
def fresh : Fiber := ⟨true, false, false, 0, 5, 0⟩

variable {Clock : Type} (call : Op → Clock → Fiber → Option (Int × Fiber)) (started : Fiber → Option Fiber) (run : Op → Clock → M Val)
  (late : Clock → Bool) (early tie unread : Clock)

/-- The claim about a fiber, after these calls and at this clock. -/
def holds (events : List (Op × Clock)) (now : Clock) : Bool :=
  match (started fresh).bind (history call events) with
  | some (heard, g) => decide (Exact fresh events heard (late now = true) (fun op => (call op now g).map (·.1)) g.armed)
  | none => false

/-- The claim about a thread that runs no fiber. -/
def holdsOutside : Bool :=
  [Op.enter, .leave, .poll, .ended, .commit].all fun op =>
    match run op tie (outsideMemory 1) with
    | .ok (.int answer, left) => answer == (if op = .commit then 1 else 0) && decide (left.mem.take 2 = (outsideMemory 1).mem)
    | _ => false

def cases : List (String × Bool) :=
  let holds := holds call started late
  [("result_after_the_end", holds [(.poll, tie), (.enter, early)] early),
  ("end_is_kept", holds [(.poll, tie)] early),
  ("result_is_kept", holds [(.commit, early)] tie),
  ("inside_a_finally", holds [(.enter, early), (.enter, early), (.leave, early)] tie),
  ("clock_that_fails", holds [(.poll, early)] unread),
  ("before_the_cutoff", holds [] early),
  ("after_a_finally", holds [(.enter, early), (.leave, early)] tie)]

/-- One function does nothing and always gives the same answer, or no fiber is ever begun. The claim has to be false. -/
def useless : List (String × Bool) :=
  let refused call started := (cases call started late early tie unread).any (!·.2)
  ("refuses_useless_begin", refused call some) ::
  [("enter", Op.enter), ("leave", .leave), ("poll", .poll), ("ended", .ended), ("commit", .commit)].flatMap fun (name, broken) =>
    [0, 1].map fun answer =>
      (s!"refuses_useless_{name}_{answer}", refused (fun op clock f => if op = broken then some (answer, f) else call op clock f) started)

def report : IO Unit := do
  for (name, holds) in cases call started late early tie unread ++ [("outside_a_fiber", holdsOutside run tie)] ++
      useless call started late early tie unread do
    IO.println s!"{name} {holds}"

end DeadlineCases
