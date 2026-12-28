/- [PROOF-GUARD] Asks Lean what each theorem rests on and what it is about. No source text is searched: everything here is
read from the compiled modules. `proof-guard.sh --audit` runs it with the manifest's lines as jobs,
`kind:Module:Module,…:Library,…:Unfit,…`:

  proves:Proofs:Shipped,…     every theorem in Proofs is about the shipped modules it imports. Which theorem is about what
                              is written to Proofs.answer in $PROOF_GUARD_LEMMAS, for the scores to count
  replays:Model:Printer       every theorem in Model is about what `printTables` (or `main`) prints, the table a test replays,
                              and speaks of no function that the table never runs. Printer is the module that prints it, when
                              Model does not. What Model imports from the library is part of the model.
  covers:Shipped:Proofs,…     prints each definition in Shipped that no theorem of the proof modules names as UNPROVEN. That
                              fails nothing: demanding a theorem for each would ask for mirrors. The scores count it as unproven.
  lemmas::Library,…           the library modules that proofs stand on: rule 1 only. Whether a proof of shipped code needs
                              each of their theorems is for `proof-guard.sh --used`, which reads the `.lemmas` files that
                              `proves` and `replays` jobs write into $PROOF_GUARD_LEMMAS.
  tool:Module:                Module declares no theorem

Library names the `lemmas` files of the manifest, Unfit the files no job questions (tools, fixtures, condemned files): a
proof may import none of those.

1. SOUND. Lean's kernel checks every declaration again from nothing, and each may rest only on Lean's own three axioms. So
   `sorry`, `admit`, `axiom`, `native_decide`, `decide +native`, `bv_decide` and a skipped kernel check all fail, by name.
2. ABOUT THE CODE. A theorem's statement must lead to the shipped code, through the module's own definitions if need be.
   A theorem about a copy of the code does not count, even beside a real import.
3. SAYS SOMETHING. The bodies of the shipped code are taken away and each theorem is checked again. One that still holds
   (`True`, `f x = f x`, anything true of every function of that type) says nothing about the code.
A theorem that fails 2 or 3 is allowed only as a lemma in the proof of one that passes both. -/
import Lean
open Lean Meta Elab

namespace ProofGuard

def trusted : List Name := [``propext, ``Quot.sound, ``Classical.choice]

def options : Options := maxRecDepth.set (maxHeartbeats.set {} 0) 1000000

def core (env : Environment) (action : CoreM α) (heartbeats : Nat := 0) : IO α := do
  let (found, _) ← action.toIO { fileName := "<audit>", fileMap := default, options, maxHeartbeats := heartbeats } { env }
  return found

def shown (name : Name) : Name := privateToUserName name

/-- The constants each of `modules` holds. -/
def constants (env : Environment) (modules : List Name) : List ConstantInfo :=
  modules.filterMap (env.getModuleIdx? ·) |>.filterMap (env.header.moduleData[·.toNat]?) |>.flatMap (·.constants.toList)

/-- Written by a person: Lean records where it was written, which it does not for the lemmas it generates. -/
def written (env : Environment) (info : ConstantInfo) : Bool :=
  !(shown info.name).isInternalDetail && !isReservedName env info.name && (declRangeExt.find? env info.name).isSome

/-- Parts of a data type rather than behaviour: recursors, projections and matchers. -/
def structural (env : Environment) (name : Name) : Bool :=
  isAuxRecursor env name || isNoConfusion env name || env.isProjectionFn name || Meta.isMatcherCore env name

def isPredicate : Expr → Bool
  | .forallE _ _ body _ => isPredicate body
  | .sort level => level.isZero
  | _ => false

/-! ## The kernel, from nothing -/

/-- What stays of a declaration when the environment is rebuilt. -/
inductive Keep where
  | whole | typeOnly | nothing

structure Rebuilt where
  kernel : Kernel.Environment
  /-- Each declaration tried, with the reason it did not go in. -/
  tried : NameMap (Option String) := {}

abbrev Rebuild := StateT Rebuilt IO

def try! (names : List Name) (declaration : Declaration) : Rebuild Bool := do
  let state ← get
  match state.kernel.addDecl options declaration with
  | .ok kernel =>
    set { state with kernel, tried := names.foldl (fun tried name => tried.insert name none) state.tried }
    return true
  | .error refusal =>
    let why ← (refusal.toMessageData options).toString
    let why := why.takeWhile (· != '\n') |> toString
    modify fun state => { state with tried := names.foldl (fun tried name => tried.insert name (some why)) state.tried }
    return false

/-- Puts `name` in, after everything it uses. True when the kernel took it. -/
partial def rebuild (own : NameMap ConstantInfo) (keep : ConstantInfo → Keep) (name : Name) : Rebuild Bool := do
  let some info := own.find? name | return true
  if let some answer := (← get).tried.find? name then return answer.isNone
  let refuse (names : List Name) (why : String) : Rebuild Bool := do
    modify fun state => { state with tried := names.foldl (fun tried name => tried.insert name (some why)) state.tried }
    return false
  let uses (names : List Name) (used : List Name) : Rebuild Bool := do
    for one in used do
      if !names.contains one then
        unless ← rebuild own keep one do return ← refuse names s!"it uses {shown one}"
    return true
  match info with
  | .ctorInfo held => rebuild own keep held.induct
  | .recInfo held => rebuild own keep (held.all.headD .anonymous)
  | .quotInfo _ => return true
  | .inductInfo held =>
    let types := held.all.filterMap own.find?
    let builds := types.flatMap fun type => (type.inductiveVal!.ctors.filterMap own.find?)
    let recursors := own.toList.map (·.2) |>.filter fun one => one matches .recInfo _ && (one.name.getPrefix == held.name || held.all.contains one.name.getPrefix)
    let names := (types ++ builds ++ recursors).map (·.name)
    if keep info matches .nothing then return ← refuse names "its definition is taken away"
    unless ← uses names ((types ++ builds).flatMap (·.type.getUsedConstants.toList)) do return false
    let shapes := types.map fun type =>
      { name := type.name, type := type.type,
        ctors := type.inductiveVal!.ctors.filterMap own.find? |>.map fun build => { name := build.name, type := build.type } }
    try! names (.inductDecl held.levelParams held.numParams shapes false)
  | _ =>
    if info.isUnsafe || info.isPartial then return ← refuse [name] "it is unsafe or partial"
    match keep info with
    | .nothing => refuse [name] "its definition is taken away"
    | .typeOnly =>
      unless ← uses [name] info.type.getUsedConstants.toList do return false
      try! [name] (.axiomDecl { name, levelParams := info.levelParams, type := info.type, isUnsafe := false })
    | .whole =>
      unless ← uses [name] info.getUsedConstantsAsSet.toList do return false
      match info with
      | .axiomInfo held => try! [name] (.axiomDecl held)
      | .defnInfo held => try! [name] (.defnDecl held)
      | .thmInfo held => try! [name] (.thmDecl held)
      | .opaqueInfo held => try! [name] (.opaqueDecl held)
      | _ => return false

/-- `wanted`, with everything of `own` they use, put into an environment that holds only the libraries. -/
def rebuildAll (libraries : Environment) (own wanted : List ConstantInfo) (keep : ConstantInfo → Keep) : IO Rebuilt := do
  let held := own.foldl (fun held info => held.insert info.name info) ({} : NameMap ConstantInfo)
  let (_, state) ← (wanted.forM fun info => discard <| rebuild held keep info.name).run { kernel := libraries.toKernelEnv }
  return state

/-- Every declaration of `own` the kernel turned away for a fault of its own, not for one of something it uses. -/
def refusals (module : Name) (own : List ConstantInfo) (again : Rebuilt) : List String :=
  own.filterMap fun info => do
    let some why ← again.tried.find? info.name | none
    if info.isUnsafe || info.isPartial || !(info matches .thmInfo _ | .defnInfo _) then none
    else if why.startsWith "it uses" || why.startsWith "it is" then none
    else some s!"{module}: Lean's kernel refuses {shown info.name}: {why}"

/-! ## What a theorem is about -/

/-- `names` and everything `within` that their types and bodies lead to. `calls` are calls a body no longer shows. -/
partial def reach (env : Environment) (within : Name → Bool) (proofs : Bool) (calls : NameMap (List Name)) (seen : NameSet) : List Name → NameSet
  | [] => seen
  | name :: next =>
    if seen.contains name || !within name then reach env within proofs calls seen next
    else match env.find? name with
      | some (.thmInfo held) =>
        reach env within proofs calls (seen.insert name) (held.type.getUsedConstants.toList ++ (if proofs then held.value.getUsedConstants.toList else []) ++ next)
      | some (.inductInfo held) => reach env within proofs calls (seen.insert name) (held.type.getUsedConstants.toList ++ held.ctors ++ next)
      | some held => reach env within proofs calls (seen.insert name) (held.getUsedConstantsAsSet.toList ++ (calls.find? name).getD [] ++ next)
      | none => reach env within proofs calls seen next

/-- The partners in a mutual recursion that `info` calls: compiled, its body no longer names them, and its equation does. -/
def partners (env : Environment) (info : ConstantInfo) : IO (List Name) := do
  let .defnInfo held := info | return []
  if held.all.length < 2 then return []
  core env do
    let some equation ← (getUnfoldEqnFor? info.name (nonRec := false)).run' | return []
    return (← getConstInfo equation).type.getUsedConstants.toList.filter held.all.contains

/-- `anchors`, grown by every definition that a theorem about an anchor also speaks of. A model may print `allowed`, state
its laws about `Enabled`, and prove that the two agree: that theorem ties `Enabled` to the table. -/
partial def grown (speaksOf : List (List Name)) (anchors : NameSet) : NameSet :=
  let tied := speaksOf.filter (·.any anchors.contains) |>.flatten |>.filter (!anchors.contains ·)
  if tied.isEmpty then anchors else grown speaksOf (tied.foldl (·.insert ·) anchors)

/-- `type` with every constant of `gone` turned into a variable, so that a proof of it holds whatever they do. -/
partial def generalized (gone : Name → Bool) (type : Expr) (action : Expr → MetaM α) : MetaM α := do
  let some code := type.find? fun part => part.isConst && gone part.constName! | action type
  let kind ← pure ((← getConstInfo code.constName!).instantiateTypeLevelParams code.constLevels!)
  if (kind.find? fun part => part.isConst && gone part.constName!).isSome then throwError "its type speaks of the code"
  withLocalDeclD `code kind fun any => generalized gone (type.replace fun part => if part == code then some any else none) action

/-- Whether Lean's own automation proves `type` of any code at all. `helpers` are definitions to look through first. -/
def automatic (env : Environment) (gone helpers : Name → Bool) (type : Expr) : IO Bool := do
  let attempt : MetaM Bool := do
    generalized gone (← deltaExpand type helpers) fun type => do
      let goal ← mkFreshExprMVar type
      let (_, inner) ← goal.mvarId!.intros
      let (left, _) ← runTactic inner (← `(tactic| first | rfl | trivial | omega | simp_all))
      let proof ← instantiateMVars goal
      return left.isEmpty && !proof.hasSorry && !proof.hasExprMVar
  try core env (attempt.run') (heartbeats := 20000 * 1000) catch _ => return false

/-- Whether `close` leaves nothing of `type` open once the bodies of `code` stand in its place. -/
def closes (env : Environment) (code : Name → Bool) (type : Expr) (close : MVarId → MetaM Bool) : IO Bool := do
  let attempt : MetaM Bool := do
    let goal ← mkFreshExprMVar (← deltaExpand type code)
    let (_, inner) ← goal.mvarId!.intros
    let closed ← close inner
    let proof ← instantiateMVars goal
    return closed && !proof.hasSorry && !proof.hasExprMVar
  try core env attempt.run' (heartbeats := 20000 * 1000) catch _ => return false

/-- Whether `type` spells out what one function of `code` answers to any input: that function, run on nothing but variables, on
the left of `=` or `↔`, and none of `code` on the right. -/
def spellsOut (code : Name → Bool) (type : Expr) : MetaM Bool := forallTelescope type fun inputs claim => do
  let isCode := fun (part : Expr) => part.isConst && code part.constName!
  let some (left, right) := (match claim.getAppFnArgs with
    | (``Eq, #[_, left, right]) | (``Iff, #[left, right]) => some (left, right)
    | _ => none) | return false
  let some run := left.find? fun part => part.isApp && isCode part.getAppFn | return false
  return (right.find? isCode).isNone && run.getAppArgs.all inputs.contains && run.getAppArgs.toList.eraseDups.length == run.getAppNumArgs

/-- `close` on every case of the `Bool`s in `goal`, for up to `left` of them. -/
partial def everyFlag (close : MVarId → MetaM Bool) (left : Nat) (goal : MVarId) : MetaM Bool := goal.withContext do
  let flag := (← getLCtx).findDecl? fun one => if one.type.isConstOf ``Bool && !one.isImplementationDetail then some one.fvarId else none
  match left, flag with
  | left + 1, some flag => (← goal.cases flag).allM fun one => everyFlag close left one.mvarId
  | _, _ => close goal

/-- [PROOF-GUARD-RESTATES] Whether `type` looks like its definition written again. Put the bodies of the code in its place, and it
closes by `rfl`, or by nothing but the assumptions and the lemmas that turn a `Bool` into a statement and a machine integer into
the number it holds. A theorem that spells out one function gets more: every case of its flags and of its `if`s, and all that
`simp` knows. For any other, such as a law of two functions together, that would catch real claims. No arithmetic is tried, so a
mirror that needs some is not caught here. -/
def restates (env : Environment) (code : Name → Bool) (type : Expr) : IO Bool := do
  let by' := fun (tactic : MetaM (TSyntax `tactic)) (goal : MVarId) => return (← runTactic goal (← tactic)).1.isEmpty
  if ← closes env code type (by' `(tactic| first
      | rfl
      | (simp only [*, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true', Bool.not_eq_eq_eq_not, Bool.not_true, Bool.not_false,
          Bool.false_eq_true, Bool.and_true, Bool.true_and, Bool.or_false, Bool.false_or, Bool.and_assoc, Bool.or_assoc, and_assoc,
          or_assoc, decide_eq_true_eq, decide_eq_false_iff_not, beq_iff_eq, bne_iff_ne, ne_eq, not_false_eq_true, not_true_eq_false,
          ite_true, ite_false, if_true, if_false, reduceIte, apply_ite, and_self, or_self, and_true, true_and, implies_true,
          Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, ← Int64.toInt_inj, Int64.reduceToInt, UInt64.lt_iff_toNat_lt,
          UInt64.le_iff_toNat_le, ← UInt64.toNat_inj, BitVec.lt_def, BitVec.le_def]; done))) then return true
  unless ← (try core env (spellsOut code type).run' catch _ => return false) do return false
  closes env code type <| everyFlag (left := 6) <| by' `(tactic| first
    | decide
    | ((repeat' split) <;> simp_all [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, and_assoc]; done))

/-- What the comment above theorem `name` says on a line that starts with one of `words`. -/
def told (env : Environment) (name : Name) (words : List String) : IO (Option String) := do
  let lines := ((← findDocString? env name).getD "").splitOn "\n" |>.map (·.trim)
  return lines.findSome? fun line => words.findSome? fun word =>
    if line.startsWith word && line.length > word.length then some (line.drop word.length).trim else none

/-- Whether values of `type` carry an assumption that nobody sees in the theorem: `Fin 5`, `{n // n < 5}`, or a type of `theirs`
with a proof in one of its constructors. It is looked for in every part: `List (Fin 5)`, `Nat → Fin 5` and `(n : Nat) ×' n < 5`
narrow too. So does a type of a shipped source: the generated code keeps no proof that stood in it. Only a whole map of
`sorted_map.lean` holds proofs that the shipped type enforces: it is written as a `BTreeMap`, which has its names in order, each
once. A map whose names all stand behind another one asks for more than that. -/
partial def narrows (env : Environment) (theirs : Name → Bool) (type : Expr) (seen : NameSet := {}) : MetaM Bool := do
  if type.isForall then return ← forallTelescope type fun _ answer => narrows env theirs answer seen
  if type.isLambda then return ← lambdaTelescope type fun _ answer => narrows env theirs answer seen
  -- A claim among the parts of a type says that a proof of it is held there.
  if ← isProp type then return true
  -- A number or another value among them is no type.
  unless ← forallTelescopeReducing (← inferType type) (fun _ kind => return kind.isSort) do return false
  let some head := type.getAppFn.constName? | return false
  if head == ``Subtype || head == ``Fin then return true
  -- It says whether a claim holds, and not that it does.
  if head == ``Decidable then return false
  if ← type.getAppArgs.anyM (narrows env theirs · seen) then return true
  let home := (env.getModuleIdxFor? head).map fun index => env.header.moduleNames[index.toNat]!
  if head == `Map && home == some `sorted_map && type.getAppArgs[1]?.any (·.isAppOf ``Option.none) then return false
  let leans := home.any fun home => [`Init, `Std, `Lean].any (·.isPrefixOf home)
  unless theirs head || leans do return false
  if let some opened ← delta? type then return ← narrows env theirs opened.headBeta seen
  let some (.inductInfo held) := env.find? head | return false
  if leans || seen.contains head then return false
  held.ctors.anyM fun made => do
    forallTelescope (← getConstInfo made).type fun fields _ => (fields.extract held.numParams fields.size).anyM fun field => do
      narrows env theirs (← inferType field) (seen.insert head)

/-- What `found` says of each input of `type`. An input is one too when it stands behind a definition of the proof files or in one
part of an `∧`, so an assumption can't be put out of sight there. -/
partial def inputsOf (theirs : Name → Bool) (type : Expr) (found : Expr → MetaM (Option α)) : MetaM (List α) :=
  forallTelescope type fun inputs claim => do
    let here ← inputs.toList.filterMapM found
    if claim.isAppOfArity ``And 2 then
      return here ++ (← inputsOf theirs claim.appFn!.appArg! found) ++ (← inputsOf theirs claim.appArg! found)
    if claim.getAppFn.constName?.any theirs then
      if let some opened ← delta? claim then return here ++ (← inputsOf theirs opened.headBeta found)
    return here

/-- Whether `e` leads to a function of `code`, through the definitions of the proof files if need be. -/
partial def leadsTo (env : Environment) (code theirs : Name → Bool) (e : Expr) : Bool := visit e.getUsedConstants.toList {}
where
  visit : List Name → NameSet → Bool
    | [], _ => false
    | name :: rest, seen =>
      code name || if seen.contains name || !theirs name then visit rest seen
        else visit (((env.find? name).bind (·.value?)).elim [] (·.getUsedConstants.toList) ++ rest) (seen.insert name)

/-- Whether one part of `e` speaks of the code and one beside it doesn't, where only one of the two has to hold or is ever
reached: `9 ≤ n ∨ …`, `if n < 9 then … else True`, a `match` with an idle case, or a denied `n < 9 ∧ …`. -/
def oneSided (env : Environment) (speaks : Expr → Bool) (e : Expr) : Bool := Id.run do
  let mixed := fun (parts : List Expr) => parts.any speaks && !parts.all speaks
  let both := fun (part : Expr) => (part.isAppOfArity ``And 2 || part.isAppOfArity ``and 2) && mixed part.getAppArgs.toList
  let some head := e.getAppFn.constName? | return false
  let given := e.getAppArgs.toList
  if [``Or, ``or, ``ite, ``dite, ``cond].contains head then return mixed (given.drop (given.length - 2))
  if [``Not, ``not].contains head then return given.any fun part => (part.find? both).isSome
  if head == ``Eq && given.any (fun part => part.isConstOf ``false || part.isConstOf ``False) then return given.any fun part => (part.find? both).isSome
  if let some shape := Match.Extension.getMatcherInfo? env head then
    return mixed ((given.drop shape.getFirstAltPos).take shape.numAlts)
  return (isCasesOnRecursor env head || (env.find? head).any (· matches .recInfo _)) && speaks e

/-- [PROOF-GUARD-ASSUMES] The parts of `type` that take something for granted without saying so. `inputsOf` has the assumptions
that stand in front of a claim; one can also stand inside it, in a definition of the proof files, behind `id` or beside `↔ True`. -/
partial def unsaid (env : Environment) (code theirs : Name → Bool) (type : Expr) : MetaM (List (Expr × Format)) := do
  let speaks := leadsTo env code theirs
  let found ← IO.mkRef ([] : List (Expr × Format))
  let seen ← IO.mkRef ({} : NameSet)
  let rec look (e : Expr) : MetaM Unit := Meta.forEachExpr' e fun part => do
    let before ← match part with
      | .forallE _ domain body _ => if speaks body then isProp domain else pure false
      | _ => pure false
    if before || oneSided env speaks part then
      let shown ← ppExpr part
      found.modify ((part, shown) :: ·)
      return false
    if let .const name _ := part then
      if theirs name && !(← seen.get).contains name then
        seen.modify (·.insert name)
        if let some value := (env.find? name).bind (·.value?) then if speaks value then look value
    return true
  let rec claims (type : Expr) : MetaM Unit := forallTelescope type fun _ claim => do
    if claim.isAppOfArity ``And 2 then claims claim.appFn!.appArg!; claims claim.appArg!
    else if claim.getAppFn.constName?.any theirs then
      match ← delta? claim with
      | some opened => claims opened.headBeta
      | none => look claim
    else look claim
  claims type
  return (← found.get).reverse

/-- The name by which a comment speaks of each of `names`: `h`, or `h 1` and `h 2` where two have the same one. -/
def apart (names : List String) : List String :=
  names.zipIdx.map fun (name, at_) =>
    if names.count name < 2 then name else s!"{name} {(names.take (at_ + 1)).count name}"

/-- What the comment of theorem `name` says makes `assumption` true. Two lines about one assumption say nothing. -/
def backing (env : Environment) (name : Name) (assumption : String) : IO String := do
  let word := s!"Given {assumption}:"
  let lines := ((← findDocString? env name).getD "").splitOn "\n" |>.map (·.trim) |>.filter (·.startsWith word)
  return if lines.length == 1 then (lines.head!.drop word.length).trim else ""

/-- [PROOF-GUARD-ASSUMES] Each assumption of `info`: its name, what it says, and what makes it true. That is `rule` and a function
of `code` when the assumption says that this function answers `true`, and nothing else is `rule`. Otherwise it is `given` and
what the comment names on a line `Given <name>: <theorem, or path#function>`. One inside the claim has the name `claim`, and
those with the same name are numbered. `theirs` are the definitions of the proof files. -/
def assumes (env : Environment) (code theirs : Name → Bool) (info : ConstantInfo) : IO (List (List String)) :=
  core env <| MetaM.run' <| do
  let line := fun (text : Format) => " ".intercalate (((toString text).splitToList Char.isWhitespace).filter (· != ""))
  let inside := (← unsaid env code theirs info.type).eraseDupsBy (·.1 == ·.1) |>.map fun (_, shown) => ("claim", line shown, none)
  let found := (← inputsOf theirs info.type fun input => do
    let kind ← inferType input
    unless (← isProp kind) || (← narrows env theirs kind) do return none
    let name := toString (← input.fvarId!.getUserName).eraseMacroScopes
    let check := kind.eq?.bind fun (_, left, right) => if right.isConstOf ``true then left.getAppFn.constName?.filter code else none
    return some (name, line (← ppExpr kind), check)) ++ inside
  (apart (found.map (·.1)) |>.zip found).mapM fun (name, _, says, check) => do
    let told ← backing env info.name name
    match check with
    | some rule => if told == "" || (told.splitOn " ").head! == toString rule then return [name, says, "rule", toString rule] else return [name, says, "given", told]
    | none => return [name, says, "given", told]

/-- Whether an assumption pins a number to a value somebody chose: `n = 5`, or `n ∈ [1, 3, 5]`. -/
def pins (assumption : Expr) : MetaM Bool := do
  let numbers := [``Nat, ``Int, ``Int64, ``UInt64, ``Float]
  return (assumption.find? fun part =>
    part.isAppOf ``Membership.mem ||
      (part.isAppOfArity ``Eq 3 && numbers.any (part.appFn!.appFn!.appArg!.isConstOf ·) &&
        (!part.appArg!.hasFVar || !part.appFn!.appArg!.hasFVar))).isSome

/-- [PROOF-COVERAGE-ANY-INPUT] Whether `type` speaks of the code run on any input: it gives one of `code` nothing but variables,
each a different one, and no assumption pins a number. A theorem about chosen inputs proves those runs and no others. -/
def general (env : Environment) (code : Name → Bool) (type : Expr) : IO Bool := do
  let attempt : MetaM Bool := forallTelescope type fun inputs claim => do
    for input in inputs do
      let kind ← inferType input
      if (← isProp kind) && (← pins kind) then return false
    let ran := fun (part : Expr) => part.isApp && part.getAppFn.isConst && code part.getAppFn.constName! &&
      part.getAppArgs.all inputs.contains && part.getAppArgs.toList.eraseDups.length == part.getAppNumArgs
    let full ← (claim :: (← inputs.toList.mapM fun input => inferType input)).filterMapM fun one => do
      let some part := one.find? ran | return none
      if (← inferType part).isForall then return none else return some part
    return !full.isEmpty
  try core env attempt.run' catch _ => return false

/-! ## The jobs -/

structure Answer where
  faults : List String := []
  notes : List String := []

/-- `tactics` loads the tables that Lean's tactics read, which take most of the memory. Lean turns them off after each import. -/
def load (modules : List Name) (tactics := false) : IO Environment := do
  if tactics then unsafe enableInitializersExecution
  importModules (modules.map fun module => { module }).toArray options (loadExts := tactics)

/-- What runs in place of `info`, or can do more than its type says: a C function, a definition named by `implemented_by`, or an
`unsafe` one. -/
def replaced (others : NameSet) (info : ConstantInfo) : List String :=
  if others.contains info.name then [s!"{shown info.name} has other code run in its place"]
  else if info.isUnsafe then [s!"{shown info.name} is `unsafe`, so it can run anything"]
  else []

/-- [PROOF-GUARD-RUNS] The modules under `modules` that are not Lean's own and could run code when they are loaded with their
tables: an `initialize` block runs then, and so does the value of a tagged parser, elaborator or macro. Only the code that
`replaced` names can print or write from inside a value. So this is asked first, of an environment that runs nothing. -/
def startsCode (modules : List Name) : IO (List String) := do
  let env ← load modules
  let leans := ((← findSysroot) / "lib").normalize.toString
  let mut faults := []
  for (module, at_) in env.header.moduleNames.toList.zipIdx do
    if (← findOLean module).normalize.toString.startsWith leans then continue
    let blocks := [regularInitAttr, builtinInitAttr].flatMap fun attr => (attr.ext.getModuleEntries env at_).toList
    unless blocks.isEmpty do faults := faults ++ [s!"{module} runs code of its own when it is loaded: it holds an `initialize` block"]
    let others := (Compiler.implementedByAttr.ext.getModuleEntries env at_).map (·.1) ++ (externAttr.ext.getModuleEntries env at_).map (·.1)
    let others := others.foldl (·.insert ·) ({} : NameSet)
    faults := faults ++ (constants env [module]).flatMap fun info => (replaced others info).map (s!"{module}: " ++ ·)
  return faults

def axiomFaults (env : Environment) (module : Name) (infos : List ConstantInfo) : IO (List String) := do
  let mut faults := []
  for info in infos do
    let own := (← core env (collectAxioms info.name)).toList.filter (!trusted.contains ·)
    unless own.isEmpty || !written env info do
      faults := faults ++ [s!"{module}: {shown info.name} rests on {own.map shown}, not only on Lean's own axioms"]
    -- What runs has to be what is proved: the breaks run the code.
    if (Compiler.getImplementedBy? env info.name).isSome || isExtern env info.name || Compiler.hasCSimpAttribute env info.name then
      faults := faults ++ [s!"{module}: {shown info.name} has other code run in its place"]
  return faults

/-- What a job names beside the module it questions. -/
structure Known where
  /-- The shipped modules of `proves`, the printing module of `replays`. -/
  others : List Name
  library : List Name := []
  unfit : List Name := []

/-- The modules of `env` that import one of `modules`, straight or through another. -/
def importers (env : Environment) (modules : List Name) : List Name :=
  let step := fun (held : List Name) (entry : Name × ModuleData) =>
    if !held.contains entry.1 && entry.2.imports.any (held.contains ·.module) then entry.1 :: held else held
  (env.header.moduleNames.toList.zip env.header.moduleData.toList).foldl step modules |>.filter (!modules.contains ·)

def theoremsOf (env : Environment) (infos : List ConstantInfo) : List ConstantInfo :=
  infos.filter fun info => info matches .thmInfo _ && written env info

/-- Writes down which library theorems the proofs of `module` use, for `proof-guard.sh --used`. -/
def report (env : Environment) (module : Name) (library : List Name) (used : NameSet) : IO Unit := do
  let some folder ← IO.getEnv "PROOF_GUARD_LEMMAS" | return
  let mut lines := []
  for one in library do
    let held := theoremsOf env (constants env [one])
    lines := lines ++ [s!"module\t{one}"] ++ held.map fun info => s!"{if used.contains info.name then "used" else "held"}\t{one}\t{shown info.name}"
  IO.FS.createDirAll folder
  IO.FS.writeFile (System.FilePath.mk folder / s!"{module}.lemmas") (String.join (lines.map (· ++ "\n")))

/-- [PROOF-GUARD-KIND] Writes down what each theorem of `module` turned out to be about: the answer the scores count, whatever
the manifest says. A theorem that only helps another, or that says nothing about the code, is not in it. `needs` lists the
theorems of this file and of the library that each one stands on: they are part of its proof and claim nothing themselves.
`general` lists the theorems about any input, `again` those that look like their definition written again, `unexplained` those that
do not say what goes wrong for a user, `assumed` what each theorem takes for granted. -/
def answer (module : Name) (shipped general again unexplained : List Name) (about needs : List (Name × List Name)) (assumed : List String) : IO Unit := do
  let some folder ← IO.getEnv "PROOF_GUARD_LEMMAS" | return
  let listed := fun (names : List Name) => "\t".intercalate (names.map fun name => (shown name).toString (escape := false))
  let line := fun (what : String) (name : Name) (names : List Name) => s!"{what}\t{(shown name).toString (escape := false)}\t{listed names}"
  let lines := s!"shipped\t{listed shipped}" :: about.map (fun (name, code) => line "about" name code) ++ general.map (fun name => line "general" name []) ++
    again.map (fun name => line "restates" name []) ++ unexplained.map (fun name => line "unexplained" name []) ++ needs.map (fun (name, used) => line "needs" name used) ++ assumed
  IO.FS.createDirAll folder
  IO.FS.writeFile (System.FilePath.mk folder / s!"{module}.answer") (String.join (lines.map (· ++ "\n")))

/-- [PROOF-GUARD-SIGNED] What somebody signs who signs `info`: what it says, down to every definition of the proof files that it
speaks of, and apart from that every definition of `code` that it speaks of, each spelled out as Lean holds it. No comment, no
proof and no neighbour is in it, so nothing else voids a signature. -/
def claims (env : Environment) (own code : Name → Bool) (info : ConstantInfo) : String :=
  let spoken := (reach env own false {} {} info.type.getUsedConstants.toList).toList.mergeSort fun one other => one.toString < other.toString
  let spelled := fun (name : Name) => (env.find? name).elim "" fun held =>
    if held matches .thmInfo _ then s!"{name} : {held.type}" else s!"{name} : {held.type} := {held.value?.getD (.sort .zero)}"
  let flat := fun (text : String) => " ".intercalate (text.splitToList Char.isWhitespace |>.filter (· != ""))
  let (shipped, said) := spoken.partition code
  "\t".intercalate ["claim", (shown info.name).toString (escape := false), flat (" ; ".intercalate (toString info.type :: said.map spelled)),
    flat (" ; ".intercalate (shipped.map spelled))]

def proves (module : Name) (known : Known) (replays : Bool) : IO Answer := do
  let shipped := if replays then [] else known.others
  let running ← startsCode (if replays then module :: known.others else [module])
  unless running.isEmpty do return { faults := running }
  let env ← load (if replays then module :: known.others else [module]) (tactics := true)
  let absent := shipped.filter (env.getModuleIdx? · |>.isNone)
  unless absent.isEmpty do return { faults := [s!"{module} does not import {absent}: a proof about a copy of the code is not a proof of the code"] }
  let library := known.library.filter fun name => name != module && !known.others.contains name && (env.getModuleIdx? name).isSome
  let strangers := known.unfit.filter fun name => name != module && !known.others.contains name && (env.getModuleIdx? name).isSome
  let unfit := strangers.map fun name => s!"{module} imports {name}, which the manifest lists as no proof and no library: nothing here questions it"
  let mine := constants env [module]
  -- The code whose bodies are taken away: the shipped modules, or the whole model a table is printed from.
  let code := constants env (if replays then known.others ++ library else shipped)
  -- What stands on that code and is neither it nor this module, such as a harness another proof shares.
  let between := importers env (if replays then known.others ++ library else shipped) |>.filter (· != module)
  let own := mine ++ code ++ constants env between
  -- A module that prints the table imports the model, so the model is checked again without it.
  let alone ← if replays && !known.others.isEmpty then load [module] else pure env
  let questioned := if replays then mine else mine ++ code
  let faults ← axiomFaults env module questioned
  let taken := module :: (if replays then [] else shipped ++ between)
  let libraries ← load (alone.header.moduleNames.toList.filter (!taken.contains ·))
  let again ← rebuildAll libraries (if replays then mine else own) questioned fun _ => .whole
  let faults := unfit ++ faults ++ refusals module own again
  let theorems := theoremsOf env mine
  if theorems.isEmpty then return { faults := faults ++ [s!"{module} proves nothing: it holds no theorem"] }
  -- What the statements must lead to.
  let namesOf := fun (infos : List ConstantInfo) => infos.foldl (fun held info => held.insert info.name) ({} : NameSet)
  let mineNames := namesOf mine
  let codeNames := namesOf code
  let ownNames := namesOf own
  let printers := (if known.others.isEmpty then mine else constants env known.others).filter fun info =>
    info matches .defnInfo _ | .opaqueInfo _ && ["printTables", "main"].contains (shown info.name).getString!
  if replays && printers.isEmpty then return { faults := faults ++ [s!"{module} prints no table: it has no printTables and no main"] }
  let speaks := theorems.map fun info => (info, reach env ownNames.contains false {} {} info.type.getUsedConstants.toList |>.toList)
  let mut calls := {}
  if replays then for info in own do calls := calls.insert info.name (← partners env info)
  let printed := reach env (fun name => ownNames.contains name && !printers.any (·.name == name)) false calls {}
    (printers.flatMap fun info => info.getUsedConstantsAsSet.toList)
  let anchors : NameSet := if replays then grown (speaks.map (·.2)) printed else codeNames
  -- A function typed by hand beside the printed ones is a copy no test replays. A predicate only says what is meant.
  let unrun := fun name => replays && !printed.contains name && !structural env name &&
    (env.find? name).any fun info => info matches .defnInfo _ | .opaqueInfo _ && !isPredicate info.type && written env info
  let beside := speaks.filterMap fun (info, spoken) =>
    match spoken.filter unrun with
    | [] => none
    | names => some s!"{module}: {shown info.name} speaks of {names.map shown}, which the table it prints never runs"
  let about := speaks.filter (·.2.any anchors.contains) |>.map (·.1)
  -- The same theorems with the code's bodies gone.
  let gone := if replays then ownNames else codeNames
  let isGone := fun name => gone.contains name && !structural env name && (env.find? name).any (· matches .defnInfo _ | .opaqueInfo _)
  let outside ← if replays then load (env.header.moduleNames.toList.filter fun name => !(module :: known.others ++ library ++ between).contains name) else pure libraries
  let bare ← rebuildAll outside own about fun info =>
    if isGone info.name then .typeOnly
    else match info with
      | .inductInfo held => if gone.contains info.name && isPredicate held.type then .nothing else .whole
      | _ => .whole
  let isHelper := fun name => ownNames.contains name && !isGone name && !structural env name
  let mut empty := []
  for info in about do
    let survives := (bare.tried.find? info.name).any Option.isNone
    if survives || (← automatic env isGone isHelper info.type) then empty := info :: empty
  let real := about.filter fun info => !empty.any (·.name == info.name)
  let used := reach env mineNames.contains true {} {} (real.map (·.name))
  let subject := if replays then "the table it prints" else s!"{shipped}"
  let idle := theorems.filterMap fun info =>
    if used.contains info.name then none
    else if empty.any (·.name == info.name) then some s!"{module}: {shown info.name} says nothing about the code: it holds whatever {subject} does"
    else some s!"{module}: {shown info.name} is about nothing in {subject}, and no proof that is uses it"
  let libraryNames := namesOf (constants env library)
  let codeOf := fun (info : ConstantInfo) => (speaks.find? (·.1.name == info.name)).elim [] fun (_, spoken) => spoken.filter codeNames.contains
  let faults := faults ++ idle ++ beside ++ (if real.isEmpty then [s!"{module} proves nothing about {subject}"] else [])
  -- With one fault in the file, none of its theorems is an answer.
  let theirs := fun name => ownNames.contains name || libraryNames.contains name
  let needsOf := fun (info : ConstantInfo) => reach env theirs true {} {} [info.name] |>.toList.filter fun name =>
    name != info.name && (env.find? name).any fun held => held matches .thmInfo _ && written env held
  let anyInput ← real.filterM fun info => general env isGone info.type
  let alike ← if replays then pure [] else real.filterM fun info => restates env isGone info.type
  let silent ← real.filterM fun info => return (← told env info.name ["If false:", "If this is false:", "If this is false,"]).isNone
  let assumed ← real.flatMapM fun info => return (← assumes env isGone (fun name => theirs name && !isGone name) info).map fun one => "\t".intercalate ("assumes" :: (shown info.name).toString (escape := false) :: one)
  let claimed := if (← IO.getEnv "PROOF_GUARD_CLAIMS").isSome then real.map (claims env ownNames.contains codeNames.contains) else []
  if !replays && faults.isEmpty then answer module shipped (anyInput.map (·.name)) (alike.map (·.name)) (silent.map (·.name)) (real.map fun info => (info.name, codeOf info)) (real.map fun info => (info.name, needsOf info)) (assumed ++ claimed)
  else if !replays then answer module shipped [] [] [] [] [] []
  report env module library (reach env (fun name => ownNames.contains name || libraryNames.contains name) true {} {} (real.map (·.name)))
  return {
    faults
    notes := [s!"{module}: {real.length} theorems about {subject}, {theorems.length - real.length} lemmas under them"] }

def lemmas (known : Known) : IO Answer := do
  let modules := known.others
  let running ← startsCode modules
  unless running.isEmpty do return { faults := running }
  let env ← load modules (tactics := true)
  let strangers := known.unfit.filter fun name => !modules.contains name && (env.getModuleIdx? name).isSome
  let mut faults := strangers.map fun name => s!"the library imports {name}, which the manifest lists as no proof and no library: nothing here questions it"
  let own := constants env modules
  for module in modules do faults := faults ++ (← axiomFaults env module (constants env [module]))
  -- A shipped source that stands on one lemma file can be under another, so it is built up again between them.
  let between := importers env modules
  let libraries ← load (env.header.moduleNames.toList.filter fun name => !(modules ++ between).contains name)
  let again ← rebuildAll libraries (own ++ constants env between) own fun _ => .whole
  for module in modules do faults := faults ++ refusals module (constants env [module]) again
  return { faults, notes := [s!"the library holds {(theoremsOf env own).length} theorems in {modules.length} modules, all checked again"] }

/-- The opaque `Float` functions that the definitions in `next` are built on, which no proof can look inside. -/
partial def opaques (env : Environment) (own : Name → Bool) (seen : NameSet) : List Name → List Name
  | [] => []
  | name :: next =>
    if seen.contains name || !(own name || (`Float).isPrefixOf name) then opaques env own seen next
    else match env.find? name with
      | some (.opaqueInfo _) => name :: opaques env own (seen.insert name) next
      | some (.defnInfo held) => opaques env own (seen.insert name) (held.value.getUsedConstants.toList ++ next)
      | _ => opaques env own (seen.insert name) next

def covers (shipped : Name) (proofs : List Name) : IO Answer := do
  let env ← load (shipped :: proofs)
  let named := constants env proofs |>.filter (· matches .thmInfo _) |>.flatMap (·.type.getUsedConstants.toList)
  let own := constants env [shipped]
  let mine := own.filter fun info => info matches .defnInfo _ && written env info && !structural env info.name
  let unnamed := mine.map (·.name) |>.filter (!named.contains ·)
  let why := fun (name : Name) => match opaques env (fun one => own.any (·.name == one)) {} [name] with
    | [] => "no theorem is about it"
    | hidden => s!"Lean cannot look inside {hidden}"
  return {
    faults := if mine.isEmpty then [s!"{shipped} defines nothing"] else []
    notes := unnamed.map (fun name => s!"{shipped}: {shown name} is UNPROVEN: {why name}") ++
      [s!"{shipped}: theorems name {mine.length - unnamed.length} of {mine.length} shipped definitions"] }

def tool (module : Name) : IO Answer := do
  let env ← load [module]
  return { faults := constants env [module] |>.filter (fun info => info matches .thmInfo _ && written env info) |>.map fun info =>
    s!"{module} is listed as a tool but holds a theorem, {shown info.name}: give it a real tie or delete the theorem" }

/-- [PROOF-GUARD-SOUND] Waiting code's module: its theorems rest on Lean's own axioms only, the kernel takes each again,
and at least one theorem is there to check. Reads the compiled module only, so no text can hide a declaration. -/
def sound (module : Name) : IO Answer := do
  let running ← startsCode [module]
  unless running.isEmpty do return { faults := running }
  let env ← load [module] (tactics := true)
  let mine := constants env [module]
  let theorems := theoremsOf env mine
  if theorems.isEmpty then return { faults := [s!"{module} proves nothing: it holds no theorem"] }
  let faults ← axiomFaults env module theorems
  let libraries ← load (env.header.moduleNames.toList.filter (· != module))
  let again ← rebuildAll libraries mine mine fun _ => .whole
  return { faults := faults ++ refusals module mine again }

def run (job : String) : IO Answer := do
  let kind :: module :: rest := job.splitOn ":" | return { faults := [s!"no such job: {job}"] }
  let names := fun (field : Nat) => (rest.getD field "").splitOn "," |>.filter (· != "") |>.map (·.toName)
  let known : Known := { others := names 0, library := names 1, unfit := names 2 }
  match kind with
  | "proves" =>
    if known.others.isEmpty then return { faults := [s!"{module}: no shipped module is named, so nothing here is about the code users run"] }
    proves module.toName known false
  | "replays" => proves module.toName known true
  | "covers" => covers module.toName known.others
  | "lemmas" => lemmas known
  | "tool" => tool module.toName
  | "sound" => sound module.toName
  | _ => return { faults := [s!"no such job: {job}"] }

end ProofGuard

def main (jobs : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  if jobs.isEmpty then IO.eprintln "proof-guard: nothing to audit"; return 1
  let mut failed := false
  for job in jobs do
    let answer ← try ProofGuard.run job catch problem => pure { faults := [s!"{job}: {problem}"] }
    if answer.faults.isEmpty then
      for note in answer.notes do IO.println s!"proof-guard: {note}"
    for fault in answer.faults do
      failed := true
      IO.eprintln s!"proof-guard: {fault}"
  -- Not `return`: on its way out Lean waits for its worker threads, and now and then for one that never wakes.
  IO.Process.exit (if failed then 1 else 0)
