import LinuxDeadlineCalls
import DeadlineCases
/-! [IR-LEAN-DEADLINE-RELEASE] The cases of `DeadlineCases.lean`, run on the Linux release's IR. It proves nothing. -/
open LlvmSubset FiberDeadline LinuxDeadline

/-- With the cutoff at 5: a clock before it, one that stands on it, and one that cannot be read. -/
def main : IO Unit :=
  DeadlineCases.report call started (fun op clock => run (clockCall clock) (code op) [])
    (fun now => decide (¬now.early DeadlineCases.fresh.cutoff)) ⟨0, 0, 4⟩ ⟨0, 0, 5⟩ ⟨-1, 0, 4⟩
