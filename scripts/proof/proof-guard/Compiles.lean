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
  | .atom _ word => word.trim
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

/-- Whether the setting `stx` of a tactic is written out. Lean runs the definitions that it names, to learn its value. -/
partial def writtenOut (stx : Syntax) : Bool :=
  if stx.getKind == ``Term.dotIdent || stx.getKind == ``Term.structInstLVal then true
  else if stx.isIdent then [`true, `false].contains stx.getId else stx.getArgs.all writtenOut

def runs (what : String) : Option String := some s!"{what} runs code of the file while Lean compiles it"
def mayRun (what : String) : Option String := some s!"nothing here knows whether {what} runs code of the file while Lean compiles it"

/-- What is wrong with `stx` by its own words. -/
def itself? (library : Bool) (stx : Syntax) : Option String :=
  match stx with
  | .atom _ word => if (if library then onTheSpot else onTheSpot ++ handsOver).contains word then runs s!"`{word}`" else none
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
    else none
  | _ => none

/-- The first thing in `stx` that runs code of the file, or may, with the place it stands at. -/
partial def problem? (library : Bool) (stx : Syntax) : Option (String × Option String.Pos.Raw) :=
  match itself? library stx with
  | some what => some (what, stx.getPos?)
  | none => stx.getArgs.findSome? (problem? library)

/-- The command in `stx` that `commands` doesn't have. -/
partial def unknown? (stx : Syntax) : Option Syntax :=
  if stx.getKind == ``Command.in then unknown? stx[0] <|> unknown? stx[2]
  else if stx.getKind == ``Command.mutual then stx[1].getArgs.findSome? unknown?
  else if commands.contains stx.getKind then none else some stx

/-- The same for a whole command. -/
def command? (library : Bool) (stx : Syntax) : Option (String × Option String.Pos.Raw) :=
  problem? library stx <|> (unknown? stx).bind fun one => (mayRun s!"`{head one}`").map (·, one.getPos?)

/-- Why `file` is refused, or nothing. -/
partial def problem (library : Bool) (file : String) : IO (Option String) := do
  let input := mkInputContext (← IO.FS.readFile file) file
  let at_ := fun (place : Option String.Pos.Raw) => s!"{file}:{(input.fileMap.toPosition (place.getD 0)).line}"
  let (header, start, messages) ← parseHeader input
  let (env, messages) ← processHeader header {} messages input
  if messages.hasErrors then return some s!"{file}: Lean can't read its imports, so nothing here knows what it runs"
  let rec next (state : ModuleParserState) (command : Command.State) : IO (Option String) := do
    let scope := command.scopes.head!
    let (stx, state, messages) := parseCommand input
      { env := command.env, options := scope.opts, currNamespace := scope.currNamespace, openDecls := scope.openDecls } state {}
    if messages.hasErrors then return some s!"{at_ state.pos}: Lean can't parse this, so nothing here knows what it runs"
    if let some (what, place) := command? library stx then
      return some s!"{at_ place}: {what}. Delete it, or do its work outside the proof files."
    if isTerminalCommand stx then return none
    unless parses stx do return ← next state command
    let context := { fileName := file, fileMap := input.fileMap, snap? := none, cancelTk? := none }
    let (_, command) ← (Command.elabCommand stx context |>.run command).toIO fun _ => IO.userError s!"{file}: Lean stopped"
    next state command
  next start (Command.mkState env)

end ProofGuard.Compiles

def main (arguments : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let (proofs, libraries) := arguments.span (· != "--library")
  let mut failed := false
  for (library, file) in proofs.map (false, ·) ++ (libraries.drop 1).map (true, ·) do
    if let some why ← ProofGuard.Compiles.problem library file then
      failed := true
      IO.eprintln s!"proof-guard: {why}"
  IO.Process.exit (if failed then 1 else 0)
