/- [PROOF-GUARD-COMPILES] Refuses a proof file that runs code of its own while Lean compiles it. The compiled file keeps no trace
of such code, so this asks Lean's own parser what the source holds. It elaborates only what later lines need to be parsed, and
none of what it looks for is run. A word in a comment or a string is no keyword, so it is not found. What this misses still runs
behind walls [PROOF-GUARD-CONTAINED].

`lean --run Compiles.lean FILE… [--library FILE…]`, with the compiled imports on LEAN_PATH. Proofs stand on the files after
`--library`: those may hold tactics written with `elab`. -/
import Lean
open Lean Elab Parser

namespace ProofGuard.Compiles

/-- The keywords that run code on the spot. `unsafe` lets a plain value do it, wherever Lean works that value out, and `extern` has
a C function run in a definition's place. The last ones run a definition, or another program, instead of proving anything. -/
def onTheSpot : List String := ["run_cmd", "run_elab", "run_meta", "run_tac", "by_elab", "#eval", "#eval!", "initialize",
  "builtin_initialize", "unsafe", "extern", "#guard", "#guard_msgs", "native_decide", "bv_decide", "bv_check"]

/-- The keywords that let a file claim whatever it likes, or have a type bring instances along. -/
def claims : List String := ["axiom", "class"]

/-- The keywords that hand Lean code to run later in the file. -/
def handsOver : List String := ["elab", "elab_rules", "simproc", "dsimproc", "simproc_decl", "dsimproc_decl", "builtin_simproc",
  "builtin_dsimproc", "builtin_simproc_decl", "builtin_dsimproc_decl", "sevalproc", "simproc_pattern%", "builtin_simproc_pattern%"]

/-- The attributes that hand Lean nothing to run. There is no list of those that do: any library can add one. -/
def plain : List String := ["simp", "ext", "congr", "inline", "noinline", "always_inline", "specialize", "reducible",
  "semireducible", "irreducible", "elab_as_elim"]

/-- The commands that run nothing of the file but the tactics of its proofs. The same holds here: any library can add another. -/
def commands : List Name := [``Command.declaration, ``Command.mutual, ``Command.namespace, ``Command.section, ``Command.end,
  ``Command.open, ``Command.export, ``Command.set_option, ``Command.variable, ``Command.universe, ``Command.include,
  ``Command.omit, ``Command.attribute, ``Command.syntax, ``Command.syntaxCat, ``Command.notation, ``Command.mixfix,
  ``Command.macro, ``Command.elab, ``Command.moduleDoc, ``Command.printAxioms, ``Command.check,
  ``Command.deriving, ``Command.in, ``Command.eoi]

/-- The names that have Lean run a definition to prove something, and the state of the world: a plain definition that has one can
do what only a program may. `native` is the word by which `decide` does the first. -/
def names : List String := ["reduceBool", "reduceNat", "ofReduceBool", "ofReduceNat", "trustCompiler", "native", "RealWorld",
  "unsafeBaseIO", "unsafeEIO", "unsafeIO"]

/-- What a later line may need in order to be parsed. None of it runs code of the file: a macro only turns syntax into syntax. -/
def forParsing : List Name := [``Command.namespace, ``Command.section, ``Command.end, ``Command.open, ``Command.set_option,
  ``Command.syntax, ``Command.syntaxAbbrev, ``Command.syntaxCat, ``Command.notation, ``Command.mixfix, ``Command.macro,
  ``Command.macro_rules, ``Command.elab]

/-- Whether a later line may need `stx`, which can stand after `open … in`. -/
partial def parses (stx : Syntax) : Bool :=
  if stx.getKind == ``Command.in then parses stx[2] else forParsing.contains stx.getKind

/-- The first word of `stx`. -/
partial def head (stx : Syntax) : String :=
  match stx with
  | .atom _ word => word.foldl (fun kept c => if c.isWhitespace then kept else kept.push c) ""
  | .ident _ _ name _ => name.eraseMacroScopes.toString (escape := false)
  | .node _ _ parts => (parts.toList.map head).find? (· != "") |>.getD ""
  | .missing => ""

/-- Whether nothing is worked out inside the quotation `stx`: it only fills in what the macro was given. -/
partial def filled (stx : Syntax) : Bool :=
  if stx.isAntiquot then stx.getAntiquotTerm.isIdent else stx.getArgs.all filled

/-- Whether the macro `stx` writes one quotation, and no command, so that everything it can write stands in the file to be read. -/
partial def written (stx : Syntax) : Bool :=
  if stx.getKind == ``Command.macroRhs then stx[0].getKind matches .str _ "quot" && filled stx[0]
  else if stx.getKind == ``Command.macroTail && head stx[1] == "command" then false
  else stx.getArgs.all written

/-- Whether the setting `stx` of a tactic is written out: `true`, `false`, a number, or a `{ … }` of these. Lean runs whatever else
stands there to learn its value. A `.name` too: the file can put the definition of that name where Lean looks for it. -/
partial def writtenOut (stx : Syntax) : Bool :=
  if stx.isIdent then stx.getId == `true || stx.getId == `false
  else if stx.getKind == numLitKind then true
  else if stx.getKind == ``Term.structInst then stx[1].isNone && stx[4].isNone && stx[2].getArgs.all fields else false
where
  fields (stx : Syntax) : Bool :=
    if stx.getKind == nullKind then stx.getArgs.all fields
    else if stx.getKind == ``Term.structInstField then stx[1].getArgs.all given else stx.isAtom
  given (stx : Syntax) : Bool :=
    if stx.getKind == nullKind then stx.getArgs.all given
    else if stx.getKind == ``Term.structInstFieldDef then writtenOut stx[2] else false

/-- The classes that a file may add an instance of. Lean works out a number, or a `true` that has to be a number, with one of some
other class: that would run it. -/
def classes : List String := ["Decidable", "DecidableEq", "Monad", "MonadLift", "Repr", "ToExpr"]

/-- The names that nothing in a file may take: `true` or `Decidable` would then be another thing than it looks. -/
def taken : List String := ["true", "false"] ++ classes ++ ["Coe"]

/-- The last part of the name that `stx` is, if it is one. -/
def last? (stx : Syntax) : Option String :=
  match stx with
  | .ident _ _ name _ => match name.eraseMacroScopes with | .str _ word => some word | _ => none
  | _ => none

/-- The class of the instance `stx`, and the last thing it is given. -/
def class? (stx : Syntax) : Option (String × Syntax) :=
  let type := stx[4][1][1]
  if type.getKind == ``Term.app then (last? type[0]).map (·, type[1].getArgs.back?.getD .missing) else (last? type).map (·, .missing)

/-- The first word of the first name in `stx`, without its brackets. -/
partial def firstName? (stx : Syntax) : Option String :=
  if stx.isIdent then last? stx else stx.getArgs.findSome? firstName?

/-- Whether the instance `stx` can be what Lean works a setting out with. A `Coe` to a type of the file's own, one of `types`, can't. -/
def helpsASetting (types : List String) (stx : Syntax) : Bool :=
  match class? stx with
  | some ("Coe", to) => !(firstName? to).any types.contains
  | some (word, _) => !classes.contains word
  | none => true

/-- What is wrong with the name that the declaration `stx` gives. -/
def named? (stx : Syntax) : Option String :=
  if stx.getKind == ``Command.declId then (last? stx[0]).filter taken.contains |>.map (s!"nothing here may be named `{·}`: a setting would then run it, or an instance be of another class") else none

def runs (what : String) : Option String := some s!"{what} runs code of the file while Lean compiles it"
def mayRun (what : String) : Option String := some s!"nothing here knows whether {what} runs code of the file while Lean compiles it"

/-- What is wrong with `stx` by its own words. -/
def itself? (library : Bool) (types : List String) (stx : Syntax) : Option String :=
  match stx with
  | .atom _ word => if (if library then onTheSpot else onTheSpot ++ handsOver).contains word then runs s!"`{word}`"
    else if claims.contains word then some s!"`{word}` lets a file claim or bring in whatever it likes" else none
  | .ident _ _ name _ =>
    match name.eraseMacroScopes with
    | .str _ last => if names.contains last then runs s!"`{last}`" else none
    | _ => none
  | .node _ kind _ =>
    if kind == ``Attr.simple || (`Lean.Parser.Attr).isPrefixOf kind then
      if plain.contains (head stx) then none else mayRun s!"`@[{head stx}]`"
    else if kind == ``Command.macro && !written stx then runs "a macro that works out what it writes"
    else if (kind == ``Tactic.valConfigItem || kind == ``Tactic.config) && !writtenOut stx[3] then
      runs "a setting that is worked out"
    else if kind == ``Command.instance && helpsASetting types stx then some "Lean could work out a tactic's setting with this instance, and that would run it"
    else if let some what := named? stx then some what
    else none
  | _ => none

/-- The first thing in `stx` that runs code of the file, or may, with the place it stands at. -/
partial def problem? (library : Bool) (types : List String) (stx : Syntax) : Option (String × Option String.Pos.Raw) :=
  match itself? library types stx with
  | some what => some (what, stx.getPos?)
  | none => stx.getArgs.findSome? (problem? library types)

/-- The command in `stx` that `commands` doesn't have. -/
partial def unknown? (stx : Syntax) : Option Syntax :=
  if stx.getKind == ``Command.in then unknown? stx[0] <|> unknown? stx[2]
  else if stx.getKind == ``Command.mutual then stx[1].getArgs.findSome? unknown?
  else if commands.contains stx.getKind then none else some stx

/-- The types of its own that the command `stx` makes, by the last part of their names. -/
partial def makes (stx : Syntax) : List String :=
  if [``Command.inductive, ``Command.structure].contains stx.getKind then (firstName? stx).toList
  else (stx.getArgs.toList.map makes).flatten

/-- The same for a whole command. -/
def command? (library : Bool) (types : List String) (stx : Syntax) : Option (String × Option String.Pos.Raw) :=
  problem? library types stx <|> (unknown? stx).bind fun one => (mayRun s!"`{head one}`").map (·, one.getPos?)

/-- Lean's own words for what stopped it. -/
def said (messages : MessageLog) : IO String :=
  return " ".intercalate (← messages.toList.mapM (·.toString))

/-- Why `file` is refused, or nothing. -/
partial def problem (library : Bool) (file : String) : IO (Option String) := do
  let input := mkInputContext (← IO.FS.readFile file) file
  let at_ := fun (place : Option String.Pos.Raw) => s!"{file}:{(input.fileMap.toPosition (place.getD 0)).line}"
  let (header, start, messages) ← parseHeader input
  let (env, messages) ← processHeader header {} messages input
  if messages.hasErrors then return some s!"{file}: Lean can't read its imports, so nothing here knows what it runs: {← said messages}"
  let rec next (types : List String) (state : ModuleParserState) (command : Command.State) : IO (Option String) := do
    let scope := command.scopes.head!
    let (stx, state, messages) := parseCommand input
      { env := command.env, options := scope.opts, currNamespace := scope.currNamespace, openDecls := scope.openDecls } state {}
    if messages.hasErrors then return some s!"{at_ state.pos}: Lean can't parse this, so nothing here knows what it runs"
    if let some (what, place) := command? library types stx then
      return some s!"{at_ place}: {what}. Delete it, or do its work outside the proof files."
    if isTerminalCommand stx then return none
    let types := makes stx ++ types
    unless parses stx do return ← next types state command
    let context := { fileName := file, fileMap := input.fileMap, snap? := none, cancelTk? := none }
    let (_, command) ← (Command.elabCommand stx context |>.run command).toIO fun _ => IO.userError s!"{file}: Lean stopped"
    next types state command
  next [] start (Command.mkState env)

end ProofGuard.Compiles

/-- Since 4.34, Lean imports no module's parsers unless the modules' initializers may run. An older Lean imports them and runs
none, and it stays that way. Whoever imports a module has asked about its file before, and `initialize` is refused there. -/
unsafe def allowImports : IO Unit := do
  try discard <| importModules #[{ module := `Init }] {} (loadExts := true)
  catch _ => enableInitializersExecution

unsafe def main (arguments : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  allowImports
  let (proofs, libraries) := arguments.span (· != "--library")
  let mut failed := false
  for (library, file) in proofs.map (false, ·) ++ (libraries.drop 1).map (true, ·) do
    if let some why ← ProofGuard.Compiles.problem library file then
      failed := true
      IO.eprintln s!"proof-guard: {why}"
  IO.Process.exit (if failed then 1 else 0)
