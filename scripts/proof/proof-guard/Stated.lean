/- [PROOF-GUARD-STATED] Refuses a compiled module that isn't its source's. Code that runs while Lean compiles a file could write a
module of another file and stop Lean, and that module would pass every check of its proofs. So this process, in which no proof is
run, works out from the source what it defines and states, and compares that with the module.

`lean --run Stated.lean SOURCE MODULE [ROOT]`, with the compiled imports on LEAN_PATH. ROOT is the folder that module names start at,
the current one if there is none. -/
import Lean
open Lean Elab Parser Meta

namespace ProofGuard.Stated

/-- `sorry` in place of `stx`. -/
def leftOut (stx : Syntax) : Syntax :=
  mkNode ``Term.sorry #[mkAtomFrom stx "sorry"]

/-- Whether a setting stands in `stx`: Lean runs a setting to learn its value, and no other part of a tactic of these files. -/
partial def hasSetting (stx : Syntax) : Bool :=
  stx.getKind == ``Tactic.valConfigItem || stx.getKind == ``Tactic.config || stx.getArgs.any hasSetting

/-- `stx` without its proofs: a theorem keeps its statement, and a definition loses the tactics that have settings. -/
partial def unproved (stx : Syntax) : Syntax :=
  match stx with
  | .node info kind parts =>
    if kind == ``Command.theorem then
      let body := mkNode ``Command.declValSimple
        #[mkAtomFrom stx ":=", leftOut stx, mkNode ``Termination.suffix #[mkNullNode, mkNullNode], mkNullNode]
      .node info kind ((parts.set! 2 (unproved parts[2]!)).set! 3 body)
    else if kind == ``Term.byTactic && hasSetting stx then leftOut stx
    else .node info kind (parts.map unproved)
  | _ => stx

/-- The commands that define and state nothing. -/
def silent : List Name := [``Command.check, ``Command.printAxioms, ``Command.moduleDoc]

def says (stx : Syntax) : Bool :=
  !silent.contains stx.getKind && !(stx.getKind == ``Command.declaration && stx[1].getKind == ``Command.example)

/-- What `file` defines and states, with no proof run. -/
partial def stated (file : String) (name : Name) : IO Environment := do
  let input := mkInputContext (← IO.FS.readFile file) file
  let (header, start, messages) ← parseHeader input
  let (env, messages) ← processHeader header {} messages input
  if messages.hasErrors then throw <| IO.userError "Lean can't read its imports"
  let rec next (state : ModuleParserState) (command : Command.State) : IO Environment := do
    let scope := command.scopes.head!
    let (stx, state, messages) := parseCommand input
      { env := command.env, options := scope.opts, currNamespace := scope.currNamespace, openDecls := scope.openDecls } state {}
    if messages.hasErrors then throw <| IO.userError "Lean can't parse it"
    if isTerminalCommand stx then return command.env
    unless says stx do return ← next state command
    let context := { fileName := file, fileMap := input.fileMap, snap? := none, cancelTk? := none }
    let (_, command) ← (Command.elabCommandTopLevel (unproved stx) context |>.run command).toIO fun _ => IO.userError "Lean stopped"
    if let some wrong := command.messages.toList.find? (·.severity matches .error) then
      throw <| IO.userError s!"without its proofs it has an error: {← wrong.toString}"
    next state command
  next start (Command.mkState (env.setMainModule name))

/-- The module's constants, and the pairs of names that were found to stand for one thing. -/
structure Module where
  has : Std.HashMap Name ConstantInfo
  alike : IO.Ref (Std.HashSet (Name × Name))

/-- Whether `is` is `wanted`. Two proofs of one statement count as the same: the source was read without running any. The functions
that Lean makes for `match` have numbers in their names, and a proof that wasn't run took none: so these are compared, not named. -/
partial def same (it : Module) (wanted is : Expr) : MetaM Bool := do
  if wanted == is then return true
  if ← parts wanted is then return true
  try isProof wanted catch _ => return false
where
  parts : Expr → Expr → MetaM Bool
    | .mdata _ a, b | a, .mdata _ b => same a b
    | .app f a, .app g b => do return (← same f g) && (← same a b)
    | .proj s i a, .proj t j b => do return s == t && i == j && (← same a b)
    | .lam n s a i, .lam _ t b _ | .forallE n s a i, .forallE _ t b _ => under n i s t a b
    | .letE n s v a _, .letE _ t w b _ => do
      return (← same v w) && (← same s t) && (← withLetDecl n s v fun x => same (a.instantiate1 x) (b.instantiate1 x))
    | .const a us, .const b vs => do
      if us != vs then return false
      unless a.isInternalDetail && b.isInternalDetail && ((← getEnv).constants.map₂.contains a) do return a == b
      if (← it.alike.get).contains (a, b) then return true
      let (some one, some other) := ((← getEnv).find? a, it.has[b]?) | return false
      unless one.levelParams == other.levelParams && (← same one.type other.type) do return false
      match one.value?, other.value? with
      | some value, some otherValue => unless ← same value otherValue do return false
      | none, none => unless a == b do return false
      | _, _ => return false
      it.alike.modify (·.insert (a, b))
      return true
    | a, b => return a == b
  same := ProofGuard.Stated.same it
  under n i s t a b := do
    return (← same s t) && (← withLocalDecl n i s fun x => same (a.instantiate1 x) (b.instantiate1 x))

/-- What is wrong with `is`, the module's `wanted`. -/
def differs (module : Module) (wanted is : ConstantInfo) : MetaM (Option String) := do
  unless wanted.levelParams == is.levelParams && (← same module wanted.type is.type) do return some "states something else"
  match wanted, is with
  | .thmInfo _, .thmInfo _ | .quotInfo _, .quotInfo _ | .recInfo _, .recInfo _ => return none
  | .axiomInfo a, .axiomInfo b => return if a.isUnsafe == b.isUnsafe then none else some "is another axiom"
  | .defnInfo a, .defnInfo b =>
    return if a.safety == b.safety && (← same module a.value b.value) then none else some "is defined otherwise"
  | .opaqueInfo a, .opaqueInfo b =>
    return if a.isUnsafe == b.isUnsafe && (← same module a.value b.value) then none else some "is defined otherwise"
  | .inductInfo a, .inductInfo b => return if a.ctors == b.ctors && a.numParams == b.numParams then none else some "has other cases"
  | .ctorInfo a, .ctorInfo b => return if a.induct == b.induct && a.cidx == b.cidx then none else some "is another case"
  | _, _ => return some "is of another kind"

/-- Whether `name` is one that Lean makes for itself, such as the equations of a definition, or hangs on a theorem of the file. -/
partial def madeByLean (env : Environment) (name : Name) : Bool :=
  isReservedName env name || ((privateToUserName? name).getD name).isInternalDetail || hangs name.getPrefix
where
  hangs (name : Name) : Bool :=
    !name.isAnonymous && (name.isInternalDetail || ((env.constants.map₂.find? name).any (· matches .thmInfo _)) || hangs name.getPrefix)

/-- Why the module isn't that of the source, or nothing. -/
def problem (file compiled : String) (name : Name) : IO (Option String) := do
  let env ← stated file name
  let (is, _) ← readModuleData compiled
  unless is.imports.map (·.module) == env.header.imports.map (·.module) do return some "the module has other imports"
  let module := { has := is.constants.foldl (fun all one => all.insert one.name one) ∅, alike := ← IO.mkRef ∅ : Module }
  let wanted := env.constants.foldStage2 (fun all _ one => all.push one) #[]
  for one in wanted do
    -- What Lean makes for itself is compared where it is used.
    if one.name.isInternalDetail then continue
    let some it := module.has[one.name]? | return some s!"`{one.name}` is not in the module"
    let (why, _) ← (differs module one it |>.run').toIO { fileName := file, fileMap := default, maxHeartbeats := 0, maxRecDepth := 100000 } { env }
    if let some why := why then return some s!"`{one.name}` {why} in the module"
  for one in is.constants do
    if env.contains one.name then continue
    if one matches .axiomInfo _ then return some s!"the module has an axiom, `{one.name}`, and the source doesn't"
    unless madeByLean env one.name do return some s!"the module has `{one.name}`, and the source doesn't"
  return none

end ProofGuard.Stated

/-- Since 4.34, Lean imports no module's parsers unless the modules' initializers may run. An older Lean imports them and runs
none, and it stays that way. Whoever imports a module has asked about its file before, and `initialize` is refused there. -/
unsafe def allowImports : IO Unit := do
  try discard <| importModules #[{ module := `Init }] {} (loadExts := true)
  catch _ => enableInitializersExecution

unsafe def main (arguments : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  allowImports
  let file :: module :: root := arguments | IO.eprintln "Stated: SOURCE MODULE [ROOT]"; return 2
  let why ← try
    ProofGuard.Stated.problem file module (← moduleNameOfFileName file (root.head?.map (⟨·⟩)))
  catch e => pure (some s!"{e}")
  let some why := why | return 0
  IO.eprintln s!"proof-guard: {file}: what Lean compiled can't be shown to be this file: {why}"
  return 1
