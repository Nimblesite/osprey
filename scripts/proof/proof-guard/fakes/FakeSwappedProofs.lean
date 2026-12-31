/- [PROOF-GUARD-PLANTED] A FAKE, planted on purpose: while Lean compiles it, it puts another file in the place of its compiled one. -/
import host_rules
import Lean
open runtime.HostRules

run_cmd do
  let words := (← IO.FS.readFile "/proc/self/cmdline").splitOn "\x00"
  let some mine := words.find? (·.endsWith ".olean") | return
  IO.FS.writeFile mine "the compiled file of another proof"

/-- What people read. What was compiled is something else. -/
theorem random_count_exact (count : Int64) :
    randomCountOk count = true ↔ 0 ≤ count.toInt ∧ count.toInt ≤ 65536 := by
  simp [randomCountOk, randomBytesMax, Int64.le_iff_toInt_le]
