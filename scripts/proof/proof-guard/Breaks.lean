import Sampling
/-! [PROOF-COVERAGE-BROKEN] Whether the theorems of a proof file still hold once the code they are about is broken.

The proof file is loaded beside a broken copy of the shipped module, so each of its statements is now about the broken
code. A statement counts as contradicted only when it computes to false for some input: then what it says depends on what
the code answers. That its proof no longer fits shows nothing, because a proof may be tied to the text of the code while
its statement is true of any code. A statement that Lean cannot compute never counts.

  lean -o <proofs>/Sampling.olean Sampling.lean
  LEAN_PATH=<broken>:<proofs> lean --run Breaks.lean <proof module> <definition> <theorem>...
with the definitions between semicolons prints `answer<TAB>theorem<TAB>statement` for each theorem that speaks of one of them: `false`, `true` when no input tried
contradicts it, or `undecidable`. Beside the code
as it ships, a `false` is an error of this file. -/

open Lean Meta

namespace Breaks

/-- The cells of an answer that are shown: the first few hold what a signer's small numbers can reach. -/
def shownCells : Nat := 32

/-- The numbers in `answer`, which has this type, with a flag as one or zero. -/
partial def plain (code : Name) (answer type : Expr) : MetaM (List String) := do
  let type ← whnf type
  if let some (_, fields) ← recordOf type then
    let parts ← fields.zipIdx.mapM fun (field, i) => plain code (.proj type.constName! i answer) field
    return parts.toList.flatten
  if let .forallE _ cell held _ := type then
    unless cell.isConstOf ``Int64 do throwError "{code} answers no number and no flag"
    let parts ← (List.range shownCells).mapM fun at_ => do plain code (mkApp answer (← mkAppM ``Int64.ofNat #[mkNatLit at_])).headBeta held
    return parts.flatten
  let number ← match type.getAppFn.constName with
    | ``Prod => return (← plain code (← mkAppM ``Prod.fst #[answer]) type.appFn!.appArg!) ++ (← plain code (← mkAppM ``Prod.snd #[answer]) type.appArg!)
    | ``Bool => mkAppM ``Bool.toNat #[answer]
    | ``Int64 => mkAppM ``Int64.toInt #[answer]
    | ``UInt64 => mkAppM ``UInt64.toNat #[answer]
    | ``BitVec => mkAppM ``BitVec.toNat #[answer]
    | ``Int | ``Nat => pure answer
    | _ => throwError "{code} answers no number and no flag"
  match Kernel.whnf (← getEnv) {} number with
    | .ok (.app sign size) => match Kernel.whnf (← getEnv) {} size with
      | .ok size => return [toString (mkApp sign size)]
      | _ => throwError "Lean cannot work out {code}"
    | .ok value => return [toString value]
    | _ => throwError "Lean cannot work out {code}"

/-- A value of this type from the first of the numbers, the types it took, and the numbers left. A record takes one for each field. -/
partial def named (type : Expr) (given : List Int) : MetaM (Expr × List String × List Int) := do
  if let some (made, fields) ← recordOf type then
    let (values, types, given) ← fields.foldlM (init := (#[], [], given)) fun (values, types, given) field => do
      let (value, type, given) ← named field given
      return (values.push value, types ++ type, given)
    return (mkAppN (mkConst made) values, types, given)
  let number :: given := given | throwError "the signature names too few values"
  sampleOwn type
  return (← mkAppOptM ``Sampled.near #[some type, none, some (toExpr number)], [if type.isForall then "cells" else toString type.getAppFn.constName], given)

/-- An answer that is a tree, a list or a text, as Lean writes it. -/
unsafe def written (answer : Expr) : MetaM String := do
  for name in (← inferType answer).getUsedConstants do
    if ownModule (← getEnv) name then discard <| liftCommandElabM (Elab.applyDerivingHandlers ``Repr #[name])
  let text ← evalExpr (List String) (← mkAppM ``List #[mkConst ``String]) (← mkListLit (mkConst ``String) [← mkAppM ``reprStr #[answer]])
  return " ".intercalate ((text.head!.splitOn "\n").map (·.trim))

/-- `types<TAB>answer` of the definition `code` for these numbers, one for each parameter, or for each field of a record. -/
unsafe def answered (code : Name) (given : Array Int) : MetaM String := do
  let info ← getConstInfo code
  sampleSource code
  forallTelescope info.type fun parameters answers => do
    let mut values := #[]
    let mut types := []
    let mut rest := given.toList
    for parameter in parameters do
      let type := (← inferType parameter).replaceFVars (parameters.extract 0 values.size) values
      let (value, taken, left) ← named type rest
      values := values.push value
      types := types ++ taken
      rest := left
    unless rest.isEmpty do throwError "{code} takes {types.length} values, and the signature names {given.size}"
    let answer := mkAppN (mkConst code) values
    let shown ← if overTrees (← getEnv) code then written answer
      else pure (" ".intercalate (← plain code answer (answers.replaceFVars parameters values)))
    return s!"{" ".intercalate types}\t{shown}"

/-- What `work` says beside the proofs `module`, as Lean finds them and the code on its search path now. -/
unsafe def beside (module : Name) (work : MetaM (List String)) : IO (List String × Environment) := do
  let env ← importModules #[{ module := `Sampling }, { module }] {} (loadExts := true)
  let limits := KVMap.setNat (KVMap.setNat {} `synthInstance.maxHeartbeats 0) `synthInstance.maxSize 100000
  let ctx : Core.Context := { fileName := "breaks", fileMap := default, maxHeartbeats := 0, options := limits }
  return ((← work.run'.toIO ctx { env }).1, env)

/-- The definitions that `names` holds between semicolons. -/
def definitions (names : String) : List Name := (names.splitOn ";").map (·.toName)

/-- Asks about one broken copy after another, because Lean takes longer to start than to answer. Code over trees is run and may
never end, so its file stays in memory, and the next copy is for another Lean. -/
unsafe def many (module : Name) (sound : List String) : IO Unit := do
  let shipped ← searchPathRef.get
  for line in (← (← IO.getStdin).readToEnd).splitOn "\n" do
    let folder :: label :: names :: _ := line.splitOn "\t" | continue
    searchPathRef.set (⟨folder⟩ :: shipped)
    let codes := definitions names
    let (said, env) ← beside module (run #[] module codes sound)
    IO.FS.writeFile (⟨folder⟩ / "answers") (String.join (said.map fun one => s!"{label.replace "/" "\t"}\t{one}\n"))
    if codes.any (overTrees env) then return
    env.freeRegions

end Breaks

/-- With `--near INPUT` the numbers of INPUT are tried in every place, and no sample. `--answer INPUT MODULE DEFINITION` says
what the definition answers. `--many MODULE THEOREM...` reads `folder<TAB>definition/break<TAB>definitions` on each line, and
writes what the theorems say of the code in that folder to its file `answers`. -/
unsafe def main (args : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  enableInitializersExecution
  if let "--many" :: module :: sound := args then
    Breaks.many module.toName sound
    IO.Process.exit 0
  let (how, input, args) := match args with
    | "--near" :: input :: rest => ("near", input, rest)
    | "--answer" :: input :: rest => ("answer", input, rest)
    | rest => ("", "", rest)
  let module :: code :: sound := args | IO.eprintln "usage: Breaks.lean [--near INPUT | --answer INPUT] <module> <definition> <theorem>..."; return 2
  let some given := Breaks.numbers input | IO.eprintln s!"{input} is no list of numbers and flags"; return 2
  if how == "near" && given.isEmpty then IO.eprintln "no input to try"; return 2
  let work := if how == "answer" then return [← Breaks.answered code.toName given]
    else Breaks.run given module.toName (Breaks.definitions code) sound
  (← Breaks.beside module.toName work).1.forM IO.println
  (← IO.getStdout).flush
  -- Lean would wait here for a search in broken code that never ends.
  IO.Process.exit 0
