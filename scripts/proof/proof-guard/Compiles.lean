/- [PROOF-GUARD-COMPILES] Refuses a proof file that runs code of its own while Lean compiles it. The compiled file keeps no trace
of such code, so this asks Lean's own parser what the source holds. It elaborates only what later lines need to be parsed, and
none of what it looks for is run. A word in a comment, a string or a name is no keyword, so it is not found.

`lean --run Compiles.lean FILE… [--library FILE…]`, with the compiled imports on LEAN_PATH. Proofs stand on the files after
`--library`: those may hold tactics written with `elab`. -/
import Lean
open Lean Elab Parser

namespace ProofGuard.Compiles

/-- The keywords that run code on the spot. `unsafe` lets a plain value do it, wherever Lean works that value out. -/
def onTheSpot : List String := ["run_cmd", "run_elab", "run_meta", "run_tac", "by_elab", "#eval", "#eval!", "initialize",
  "builtin_initialize", "unsafe"]

/-- The keywords that hand Lean code to run later in the file. -/
def handsOver : List String := ["elab", "elab_rules", "simproc", "dsimproc", "simproc_decl", "dsimproc_decl", "builtin_simproc",
  "builtin_dsimproc", "builtin_simproc_decl", "builtin_dsimproc_decl", "sevalproc", "simproc_pattern%", "builtin_simproc_pattern%"]

/-- The attributes that hand Lean a plain definition to run. -/
def tags : List Name := [`init, `builtin_init, `command_elab, `term_elab, `tactic, `builtin_command_elab, `builtin_term_elab,
  `builtin_tactic, `command_parser, `term_parser, `tactic_parser, `attr_parser]

/-- What a later line may need in order to be parsed. None of it runs code of the file: a macro only turns syntax into syntax. -/
def forParsing : List Name := [``Command.namespace, ``Command.section, ``Command.end, ``Command.open, ``Command.set_option,
  ``Command.syntax, ``Command.syntaxAbbrev, ``Command.syntaxCat, ``Command.notation, ``Command.mixfix, ``Command.macro,
  ``Command.macro_rules, ``Command.elab]

/-- Whether a later line may need `stx`, which can stand after `open … in`. -/
partial def parses (stx : Syntax) : Bool :=
  if stx.getKind == ``Command.in then parses stx[2] else forParsing.contains stx.getKind

/-- The first thing in `stx` that runs code of the file, with the place it stands at. -/
partial def runs? (library : Bool) (stx : Syntax) : Option (String × Option String.Pos.Raw) :=
  let words := if library then onTheSpot else onTheSpot ++ handsOver
  match stx with
  | .atom _ word => if words.contains word then some (s!"`{word}`", stx.getPos?) else none
  | .node _ kind parts =>
    let tag := (parts[0]?.getD Syntax.missing).getId.eraseMacroScopes
    if kind == ``Attr.simple && !library && tags.contains tag then some (s!"`@[{tag}]`", stx.getPos?)
    else parts.findSome? (runs? library)
  | _ => none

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
    if let some (what, place) := runs? library stx then
      return some s!"{at_ place}: {what} runs code of the file while Lean compiles it. Delete it, or do its work outside the proof files."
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
