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

/-- The numbers that every useless function answers with. -/
def junk : List Int := [0, 1, -1, 2147483647]

/-- The numbers and texts that some code or a statement writes, worked out where it writes a sum of them. -/
structure Written where
  numbers : List Int := []
  texts : List String := []

/-- What `term` writes, and what the definitions of `shipped` that it calls write. -/
partial def writes (shipped : List Name) (term : Expr) : StateRefT (NameSet × Written) MetaM Unit := do
  if let .lit (.strVal text) := term then return ← modify fun state => (state.1, { state.2 with texts := text :: state.2.texts })
  match term with
  | .mdata _ inner => writes shipped inner
  | .lam name type body info | .forallE name type body info =>
    if term.isForall && !body.hasLooseBVars then writes shipped type
    withLocalDecl name info type fun one => writes shipped (body.instantiate1 one)
  | .letE _ _ value body _ => writes shipped value; writes shipped (body.instantiate1 value)
  | .proj _ _ inner => writes shipped inner
  | _ =>
    if !term.hasFVar then
      if let some number ← worth term then modify fun state => (state.1, { state.2 with numbers := number :: state.2.numbers })
    let head := term.getAppFn
    if let .const name _ := head then
      if name == ``OfNat.ofNat then return
      let env ← getEnv
      let theirs := (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]!
      if (theirs || isMatcherCore env name) && !(← get).1.contains name then
        modify fun state => (state.1.insert name, state.2)
        if let some value := (env.find? name).bind (·.value?) then writes shipped value
    else if term.isApp then writes shipped head
    let kinds := (← getFunInfoNArgs head term.getAppNumArgs).paramInfo
    -- The width of a word and the type of a sum are no answers, and neither is the number of a register or a block.
    let numbered := head.constName?.any (`LlvmSubset).isPrefixOf
    for (one, at_) in term.getAppArgs.zipIdx do
      if kinds[at_]?.all (·.isExplicit) && !(numbered && (← inferType one).isConstOf ``Nat) then writes shipped one
where
  /-- The number that a closed term stands for. -/
  worth (term : Expr) : MetaM (Option Int) := do
    let some type ← observing? (inferType term) | return none
    let whole ← match (← whnfR type).getAppFn.constName? with
      | some ``Int => pure (some term)
      | some ``Nat => some <$> mkAppM ``Int.ofNat #[term]
      | some ``Int64 => some <$> mkAppM ``Int64.toInt #[term]
      | some ``BitVec => some <$> mkAppM ``BitVec.toInt #[term]
      | some ``UInt64 => some <$> mkAppM ``Int.ofNat #[← mkAppM ``UInt64.toNat #[term]]
      | some ``UInt32 => some <$> mkAppM ``Int.ofNat #[← mkAppM ``UInt32.toNat #[term]]
      | _ => pure none
    let some whole := whole | return none
    let env ← getEnv
    let natural := fun (one : Expr) => match (Kernel.whnf env {} one).toOption with
      | some (.lit (.natVal number)) => some number
      | some (.const ``Nat.zero _) => some 0
      | _ => none
    match (Kernel.whnf env {} whole).toOption with
    | some (.app (.const ``Int.ofNat _) one) => return (natural one).map Int.ofNat
    | some (.app (.const ``Int.negSucc _) one) => return (natural one).map Int.negSucc
    | _ => return none

/-- [PROOF-GUARD-MIXES] What a useless copy of `code` may answer beside `junk`: every number and text in its body, in the shipped
definitions that it calls and in the statement. An error code is one of those, and `right, or refused` holds of code that always
refuses. -/
def writtenFor (shipped : List Name) (statement code : Expr) : MetaM Written := do
  let (_, _, found) ← (do writes shipped code; writes shipped statement).run ({}, {})
  return { numbers := (junk ++ found.numbers.reverse).eraseDups, texts := ("" :: found.texts.reverse).eraseDups }

/-- What a useless function with this type can answer, as Lean terms: a constant of each kind. -/
partial def constants (known : Written) (type : Expr) : MetaM (List Expr) := do
  let type ← whnfR type
  if type.isConstOf ``Bool then return [mkConst ``Bool.false, mkConst ``Bool.true]
  if type.isConstOf ``String then return known.texts.map toExpr
  if type.isAppOfArity ``List 1 then return [← mkListLit type.appArg! []]
  if type.isAppOfArity ``Option 1 then
    return (← mkAppOptM ``Option.none #[some type.appArg!]) :: (← (← constants known type.appArg!).mapM fun one => mkAppM ``Option.some #[one])
  if type.isAppOfArity ``Prod 2 then
    return ← (← constants known type.appFn!.appArg!).flatMapM fun one => do (← constants known type.appArg!).mapM fun other => mkAppM ``Prod.mk #[one, other]
  if let .forallE name taken answer info := type then return (← constants known answer).map (Expr.lam name taken · info)
  if let some (made, fields) ← recordOf type then
    let all ← fields.mapM (constants known)
    let most := all.foldl (fun most one => max most one.length) 0
    if all.any (·.isEmpty) then return []
    return (List.range most).map fun at_ => mkAppN (mkConst made) (all.map fun one => one[at_ % one.length]!)
  if let some (.inductInfo info) := type.constName?.bind (← getEnv).find? then
    if ownModule (← getEnv) info.name then return ← info.ctors.filterMapM fun made => return if (← getConstInfo made).type.isForall then none else some (mkConst made)
  known.numbers.filterMapM fun number => observing? (mkAppOptM ``Sampled.near #[some type, none, some (toExpr number)])

/-- Every useless stand-in for the definition `code`, with its name: it answers a constant, or hands back what it was given. One that
is what ships is none. A name for a value can only be nothing: a theorem that holds for more than one limit is no worse for it. -/
def standIns (known : Written) (code : Expr) : MetaM (List (String × Expr)) := do
  let env ← getEnv
  forallTelescope (← inferType code) fun parameters answer => do
    let same ← parameters.toList.filterM fun one => do isDefEq (← inferType one) answer
    -- Two numbers can be one word.
    let fixed := (← constants known answer).foldl (init := []) fun kept one => if kept.any fun it => (Kernel.isDefEq env {} it one).toOption == some true then kept else kept ++ [one]
    let all ← ((if parameters.isEmpty then fixed.take 1 else fixed) ++ same).mapM fun one => return (" ".intercalate ((((toString (← ppExpr one)).replace "Breaks.Sampled.near " "").splitOn "\n").map (·.trim)), ← mkLambdaFVars parameters one)
    return all.filter fun (_, one) => (Kernel.isDefEq env {} one code).toOption != some true

/-- Whether `code` is a shipped definition that answers something, so that it can be useless. -/
def answering (shipped : List Name) (code : Expr) : MetaM Bool := do
  let env ← getEnv
  let some name := code.constName? | return false
  unless (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]! do return false
  if env.isProjectionFn name || isMatcherCore env name || isAuxRecursor env name || isNoConfusion env name || (← isInstance name) ||
    !(env.find? name).any (· matches .defnInfo _ | .opaqueInfo _) then return false
  forallTelescopeReducing (← inferType code) fun _ answer => return !answer.isSort && !(← isProp answer)

/-- The shipped definitions that a statement names itself. -/
def spoken (shipped : List Name) (statement : Expr) : MetaM (List Expr) := do
  let found ← IO.mkRef []
  statement.forEach fun part => if part.isConst then found.modify (part :: ·) else pure ()
  (← found.get).eraseDups.filterM (answering shipped)

/-- Whether `name` is a definition of the proof files with shipped code behind it. -/
partial def hides (shipped : List Name) (name : Name) (above : List Name := []) : MetaM Bool := do
  let env ← getEnv
  let theirs := (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]!
  let some (.defnInfo info) := env.find? name | return false
  if above.contains name || theirs || !ownModule env name then return false
  unless (← spoken shipped info.value).isEmpty do return true
  info.value.getUsedConstants.anyM fun inner => hides shipped inner (name :: above)

/-- A type of the proof files that names shipped code in one of its constructors, which nothing can spell out. -/
partial def buries (shipped : List Name) (names : List Name) (seen : NameSet := {}) : MetaM (Option Name) := do
  let env ← getEnv
  let name :: rest := names | return none
  let theirs := (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]!
  if seen.contains name || theirs || !ownModule env name then return ← buries shipped rest (seen.insert name)
  let within ← match env.find? name with
    | some (.inductInfo info) => info.ctors.mapM fun made => return (← getConstInfo made).type
    | some info => pure (info.type :: info.value?.toList)
    | none => pure []
  if (env.find? name) matches some (.inductInfo _) then
    if ← within.anyM fun part => return !(← spoken shipped part).isEmpty || (← part.getUsedConstants.anyM (hides shipped ·)) then return some name
  buries shipped (within.flatMap (·.getUsedConstants.toList) ++ rest) (seen.insert name)

/-- The statement with those definitions spelled out. -/
partial def spelledOut (shipped : List Name) (statement : Expr) : MetaM Expr := do
  let behind ← statement.getUsedConstants.filterM (hides shipped ·)
  if behind.isEmpty then return statement
  spelledOut shipped (← Core.betaReduce (← deltaExpand statement behind.contains))

/-- How many mixes of one group are tried at most, fewer for a theorem about emitted IR, which takes Lean ten times as long, and how
many accepted ones are told. -/
def most (overIr : Bool) : Nat := if overIr then 15000 else 100000
def told : Nat := 3

/-- Mix number `mix`: which stand-in each definition gets, or none where it stays as it ships. -/
def digits (sizes : List Nat) (mix : Nat) : List Nat := (sizes.foldl (fun (found, left) size => (left % size :: found, left / size)) ([], mix)).1.reverse

/-- Every mix of the definitions that are `free`. The others stay as they ship, which is the last way of each. -/
def mixes : List (Nat × Bool) → List Nat
  | [] => [0]
  | (size, free) :: later => (mixes later).flatMap fun mix => (if free then List.range size else [size - 1]).map (· + size * mix)

/-- The definitions of `all` in each part of a statement that has to hold by itself: a side of an `and`, with everything that is
assumed around it. -/
partial def parts (all : List Expr) (claim : Expr) (assumed : List Nat := []) : MetaM (List (List Nat)) := do
  let speaks := fun (one : Expr) => (List.range all.length).filter fun at_ => (one.find? (· == all[at_]!)).isSome
  forallTelescope claim.headBeta fun inputs body => do
    let around ← inputs.toList.mapM fun one => return speaks (← inferType one)
    let assumed := assumed ++ around.flatten
    match body with
    | .app (.app (.const ``And _) left) right => return (← parts all left assumed) ++ (← parts all right assumed)
    | .letE _ _ value body _ => parts all (body.instantiate1 value) assumed
    | _ => return [(assumed ++ speaks body).eraseDups]

/-- The parts that speak of a definition together. Useless code in one group changes nothing about another, so when a mix over several
groups is accepted, what it does to one of them is accepted alone. Every mix of each group is therefore every mix there is. -/
def groups (parts : List (List Nat)) : List (List Nat) :=
  parts.foldl (init := []) fun found part =>
    let (near, far) := found.partition fun group => group.any part.contains
    (part ++ near.flatten).eraseDups :: far

/-- A statement in which each shipped definition that it names is one of its stand-ins, or itself. -/
structure Mixed where
  /-- The definitions, each with its stand-ins. -/
  all : List (Expr × List (String × Expr))
  /-- `fun mix seed => decide (the statement for this mix and the inputs of this seed)`. -/
  test : Expr
  /-- Whether the test says all that the statement says. -/
  whole : Bool
  /-- Which of the definitions can be useless together. -/
  groups : List (List Nat)

/-- The functions of a module of emitted IR that a statement names, each with its useless stand-ins, and the statement with the
module spelled out, so that every call of one gets the stand-in. The module numbers its functions: `fn3` beside `name := 3`. -/
partial def emitted (shipped : List Name) (statement : Expr) : MetaM (Option (Expr × List (Expr × List (String × Expr)))) := do
  let env ← getEnv
  let some code := statement.getUsedConstants.find? fun name => shipped.contains name.getPrefix && (env.find? name).any (·.type.isConstOf `LlvmSubset.Module) | return none
  let named := statement.getUsedConstants.toList.filter fun name => name.getPrefix == code.getPrefix && (env.find? name).any (·.type.isConstOf ``Nat)
  let all ← named.filterMapM fun name => do
    let .ok (.lit (.natVal at_)) := Kernel.whnf env {} (mkConst name) | throwError "{name} has no number"
    let func := mkConst (code.getPrefix ++ Name.mkSimple s!"fn{at_}")
    let part := fun (field : Name) (one : Expr) => return (← reduceProj? (← whnf (← mkAppM field #[one]))).getD (← whnf (← mkAppM field #[one]))
    let first ← mkAppM ``List.head? #[← part `LlvmSubset.Func.blocks func]
    let some (_, block) := (← whnf first).app2? ``Option.some | throwError "{name} has no block"
    let parameters ← part `LlvmSubset.Block.params block
    let ends := fun (label : String) (body answer : Expr) => do
      let block ← mkAppM `LlvmSubset.Block.mk #[parameters, body, ← mkAppM `LlvmSubset.Term.ret #[answer]]
      return (label, ← mkAppM `LlvmSubset.Func.mk #[← mkListLit (← inferType block) [block]])
    let type := mkConst `LlvmSubset.Instr
    let number := mkNatLit 1000000
    let known ← writtenFor shipped statement func
    -- A function that answers one number by right has no stand-in that does.
    let shipped := (← names (← part `LlvmSubset.Block.body block)).head?.bind fun one => (one.app2? `LlvmSubset.Instr.const).map (·.2)
    let right := fun (one : Int) => shipped.any fun it => (Kernel.isDefEq env {} it (toExpr one)).toOption == some true
    let alone := (← names (← part `LlvmSubset.Func.blocks func)).length == 1 && (← names (← part `LlvmSubset.Block.body block)).length == 1
    let fixed ← (known.numbers.filter fun one => !(alone && right one)).mapM fun one => do ends (toString one) (← mkListLit type [← mkAppM `LlvmSubset.Instr.const #[number, toExpr one]]) (← mkAppM ``Option.some #[number])
    let same ← (← names parameters).zipIdx.mapM fun (one, i) => do ends s!"its input {i + 1}" (← mkListLit type []) (← mkAppM ``Option.some #[one])
    return some (func, fixed ++ same, name)
  let statement := (← deltaExpand statement (· == code)).headBeta
  return some (statement, all.map fun (func, ways, name) => (func, ways.map fun (label, one) => (s!"{name.getString!} := {label}", one)))
where
  names (list : Expr) : MetaM (List Expr) := do
    let some (_, one, rest) := (← whnf list).app3? ``List.cons | return []
    return (← whnf one) :: (← names rest)

def mixing (shipped : List Name) (statement : Expr) : MetaM (Option Mixed) := do
  let (statement, all, apart) ← match ← emitted shipped statement with
    -- The functions of a module call each other, so all of them are one group.
    | some (statement, all) => pure (statement, all, [List.range all.length])
    | none =>
      let all ← (← spoken shipped statement).mapM fun code => return (code, (← standIns (← writtenFor shipped statement code) code).map fun (name, one) => (s!"{code.constName!.getString!} := {name}", one))
      pure (statement, all, groups (← parts (all.map (·.1)) statement))
  all.forM (sampleSource ·.1.constName!)
  withLocalDeclD `mix (mkConst ``Nat) fun mix => do
    let (_, stand) ← all.foldlM (init := (mix, [])) fun (left, stand) (code, ways) => do
      let size := mkNatLit (ways.length + 1)
      let type ← inferType code
      let one ← mkAppOptM ``List.getD #[some type, some (← mkListLit type (ways.map (·.2))), some (← mkAppM ``HMod.hMod #[left, size]), some code]
      return (← mkAppM ``HDiv.hDiv #[left, size], (code, one) :: stand)
    let junked := statement.replace fun part => (stand.find? (·.1 == part)).map (·.2)
    (← computed #[] junked).mapM fun (test, whole) => return { all, test := ← mkLambdaFVars #[mix] test, whole, groups := apart }

/-- [PROOF-GUARD-MIXES] What one theorem accepts when any of the shipped definitions that it names are useless, each in a way of its
own: `mix<TAB>answer`. Definitions of the proof files that hide shipped code are spelled out, unless Lean can only decide the
statement as it is written. -/
unsafe def accepted (shipped : List Name) (statement : Expr) : MetaM (List (String × String)) := do
  sampleRuns
  if let some name ← buries shipped statement.getUsedConstants.toList then return [(s!"{name} names shipped code out of sight", "undecidable")]
  let some first ← mixing shipped (← spelledOut shipped statement) | return [("any", "undecidable")]
  let mut chosen := first
  unless chosen.whole do
    if let some written ← mixing shipped statement then
      if written.whole && !written.all.isEmpty then chosen := written
  let { all, test, whole, groups } := chosen
  if all.isEmpty then return [("any", "undecidable")]
  let sizes := all.map (·.2.length + 1)
  let count := sizes.foldl (· * ·) 1
  let overIr := (← getEnv).contains `LlvmSubset.Module
  if groups.any fun group => group.foldl (fun product at_ => product * sizes[at_]!) 1 > most overIr then
    return [("too many ways to be useless together to try them all", "undecidable")]
  let label := fun mix => ", ".intercalate ((all.zip (digits sizes mix)).filterMap fun ((_, ways), at_) => ways[at_]?.map (·.1))
  let env ← getEnv
  let trees := all.any (overTrees env ·.1.constName!)
  let compiled ← if trees then compiledAgain [test] else pure [test]
  let run ← if trees || overIr then evalExpr (List (Nat → Nat → Bool)) (← mkAppM ``List #[← mkArrow (mkConst ``Nat) (← mkArrow (mkConst ``Nat) (mkConst ``Bool))]) (← mkListLit (← inferType test) compiled) (safety := .unsafe) else pure []
  let kernel := fun mix seed => holdsAt env (mkApp test (mkNatLit mix)) seed == some false
  -- Compiled code finds the input ten times as fast, and the kernel has the last word on it.
  let refuted := fun mix seed => if trees then !run.head! mix seed else if overIr then !run.head! mix seed && kernel mix seed else kernel mix seed
  let mut found := []
  -- An input that showed one mix to be wrong often shows the next one, so it goes first.
  let mut caught := []
  let tried := (groups.flatMap fun group => mixes (sizes.zipIdx.map fun (size, at_) => (size, group.contains at_))).filter (· + 1 < count)
  for mix in tried do
    if found.length ≥ told then break
    match (caught ++ List.range (if trees then 50000 else samples)).find? (refuted mix) with
    | some seed => caught := (seed :: caught.erase seed).take 40
    | none => found := (label mix, if whole then "true" else "undecidable") :: found
  return if found.isEmpty then [(s!"{tried.length} mixes", "false")] else found.reverse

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
writes what the theorems say of the code in that folder to its file `answers`. `--mixes MODULE SHIPPED_MODULES THEOREM...` prints
the mixes of useless answers that each theorem accepts, on lines like those of a break of several definitions at once. -/
unsafe def main (args : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  enableInitializersExecution
  if let "--many" :: module :: sound := args then
    Breaks.many module.toName sound
    IO.Process.exit 0
  if let "--mixes" :: module :: shipped :: sound := args then
    let shown := fun (name : Name) => (privateToUserName name).toString (escape := false)
    discard <| Breaks.beside module.toName do
      let env ← getEnv
      for name in env.header.moduleData[(env.getModuleIdx? module.toName).get!.toNat]!.constNames do
        let some (.thmInfo info) := env.find? name | continue
        unless sound.contains (shown name) do continue
        for (mix, answer) in ← (try Breaks.accepted (Breaks.definitions shipped) info.type catch e => return [(s!"any: {← e.toMessageData.toString}", "undecidable")]) do
          IO.println s!"together\t{mix.replace "\n" " "}\t{answer}\t{shown name}\t{(toString (← ppExpr info.type)).replace "\n" " "}"
        (← IO.getStdout).flush
      return []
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
