import WindowsDeadlineCalls
import DeadlineCases
/-! [IR-LEAN-DEADLINE-RELEASE] The cases of `DeadlineCases.lean`, run on the Windows release's IR. It proves nothing. -/
open LlvmSubset FiberDeadline WindowsDeadline

/-- With the cutoff at 5: a clock before it, one that stands on it, and one that cannot be read. -/
def main : IO Unit :=
  DeadlineCases.report call started (fun op clock => run (clockCall clock) (code op) []) ⟨1, 4⟩ ⟨1, 5⟩ ⟨0, 4⟩
