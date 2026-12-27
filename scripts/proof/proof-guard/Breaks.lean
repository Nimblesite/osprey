import Sampling
/-! [PROOF-COVERAGE-BROKEN] Whether the theorems of a proof file still hold once the code they are about is broken.

The proof file is loaded beside a broken copy of the shipped module, so each of its statements is now about the broken
code. A statement counts as contradicted only when it computes to false for some input: then what it says depends on what
the code answers. That its proof no longer fits shows nothing, because a proof may be tied to the text of the code while
its statement is true of any code. A statement that Lean cannot compute never counts.

  lean -o <proofs>/Sampling.olean Sampling.lean
  LEAN_PATH=<broken>:<proofs> lean --run Breaks.lean <proof module> <definition> <theorem>...
prints `answer<TAB>theorem<TAB>statement` for each theorem that speaks of the definition: `false`, `true` when no input tried
contradicts it, or `undecidable`. Beside the code
as it ships, a `false` is an error of this file. -/

open Lean Meta

/-- With `--near INPUT` the numbers of INPUT are tried in every place, and no sample. `--answer INPUT MODULE DEFINITION` says
what the definition answers. -/
unsafe def main (args : List String) : IO UInt32 := do
  let (how, input, args) := match args with
    | "--near" :: input :: rest => ("near", input, rest)
    | "--answer" :: input :: rest => ("answer", input, rest)
    | rest => ("", "", rest)
  let module :: code :: sound := args | IO.eprintln "usage: Breaks.lean [--near INPUT | --answer INPUT] <module> <definition> <theorem>..."; return 2
  let some given := Breaks.numbers input | IO.eprintln s!"{input} is no list of numbers and flags"; return 2
  if how == "near" && given.isEmpty then IO.eprintln "no input to try"; return 2
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Sampling }, { module := module.toName }] {} (loadExts := true)
  let limits := KVMap.setNat (KVMap.setNat {} `synthInstance.maxHeartbeats 0) `synthInstance.maxSize 100000
  let ctx : Core.Context := { fileName := "breaks", fileMap := default, maxHeartbeats := 0, options := limits }
  let work := if how == "answer" then return [← Breaks.answered code.toName given] else Breaks.run given module.toName code.toName sound
  let (lines, _) ← work.run'.toIO ctx { env }
  lines.forM IO.println
  (← IO.getStdout).flush
  -- Lean would wait here for a search in broken code that never ends.
  IO.Process.exit 0
