/- [EFFECTS-FN] Programs with effect functions, written out as the ordinary Osprey they stand for.
   `lean --run EffectFunctionTable.lean FOLDER` writes programs the compiler must take, each file with the lines it has to
   print, and programs it must refuse, each with the operations that nothing answers. -/
import EffectFunction
namespace EffectFunction

/-! ### Osprey text -/

def copyName (case f : Nat) (at_ : List Nat) : String :=
  s!"c{case}_f{f}" ++ String.join (at_.map fun g => s!"_{g}")

def Core.text (case depth : Nat) : Core → String
  | .lit text => s!"\"{text}\""
  | .var level => s!"x{level}"
  | .join a b => s!"joined({a.text case depth}, {b.text case depth})"
  | .say a => s!"said({a.text case depth})"
  | .fiber a => s!"await(spawn {a.text case depth})"
  | .call f at_ a => s!"{copyName case f at_}({a.text case depth})"
  | .perform f a => s!"perform e{f}.run({a.text case depth})"
  | .handle f arm body => s!"\{\n    handle e{f} \{ run x{depth} => {arm.text case (depth + 1)} }\n    {body.text case depth}\n}"
  | .mask f a => s!"mask e{f} \{ {a.text case depth} }"

def Core.calls : Core → List (Nat × List Nat)
  | .lit _ | .var _ => []
  | .join a b => a.calls ++ b.calls
  | .say a | .fiber a | .perform _ a | .mask _ a => a.calls
  | .call f at_ a => (f, at_) :: a.calls
  | .handle _ arm body => arm.calls ++ body.calls

/-- Every copy the program reaches. A body calls only functions declared before it, so `steps` rounds find them all. -/
def reached (copies : Copies) : Nat → List (Nat × List Nat) → List (Nat × List Nat) → List (Nat × List Nat)
  | 0, _, found => found
  | steps + 1, asked, found =>
    let new := (asked.filter (!found.contains ·)).eraseDups
    if new.isEmpty then found
    else reached copies steps (new.flatMap fun (f, at_) => ((copies f at_).map Core.calls).getD []) (found ++ new)

def programText (copies : Copies) (case : Nat) (entry : Core) : String :=
  let functions := (reached copies 40 entry.calls []).filterMap fun (f, at_) =>
    (copies f at_).map fun body => s!"fn {copyName case f at_}(x0: string) -> string = {body.text case 1}\n"
  String.join functions ++ s!"fn c{case}() -> string = {entry.text case 0}\nprint(\"case {case}\")\nprint(c{case}())\n"

def prelude : String :=
  String.join ((List.range 3).map fun f => s!"effect e{f} \{ run: fn(string) -> string }\n") ++
  "fn joined(a: string, b: string) -> string = \"${a}${b}\"\nfn said(a: string) -> string = {\n    print(a)\n    a\n}\n"

/-! ### Which programs -/

/-- Numbers by chance, from a fixed start. -/
def roll (seed : Nat) : Nat := (seed * 6364136223846793005 + 1442695040888963407) % 2 ^ 64

/-- Where a program text stands: how many variables it sees, which effect functions it may call, and whether it may
    start a fiber. An arm and a fiber have to end, and Osprey does not take `await` as something that does. -/
structure Place where
  vars : Nat
  callable : Nat
  fibers : Bool

def generate : Nat → Place → Nat → Exp × Nat
  | 0, at_, seed =>
    let pick := seed / 2 ^ 32
    (if at_.vars > 0 && pick % 3 != 0 then .var (pick / 3 % at_.vars) else .lit s!"{pick / 3 % 7}", roll seed)
  | size + 1, at_, seed =>
    let pick := seed / 2 ^ 32
    let f := pick / 16 % at_.callable
    let seed := roll seed
    let one := generate size at_ seed
    if at_.callable == 0 && pick % 16 > 5 then one else
    match pick % 16 with
    | 0 => generate 0 at_ seed
    | 1 | 2 | 3 => let two := generate size at_ one.2; (.join one.1 two.1, two.2)
    | 4 => (.say one.1, one.2)
    | 5 => if at_.fibers then let run := generate size { at_ with fibers := false } seed; (.fiber run.1, run.2) else one
    | 6 | 7 => (.mask f one.1, one.2)
    | 8 | 9 | 10 | 11 =>
      let arm := generate (size - 1) { at_ with vars := at_.vars + 1, fibers := false } one.2
      (.handle f arm.1 one.1, arm.2)
    | _ => (.call f one.1, one.2)

def generated (seed : Nat) : Program :=
  let body := fun (f seed : Nat) =>
    if seed / 2 ^ 32 % 6 == 0 then (none, roll seed)
    else let made := generate 3 ⟨1, f, false⟩ (roll seed); (some made.1, made.2)
  let a := body 0 seed
  let b := body 1 a.2
  let c := body 2 b.2
  ⟨[a.1, b.1, c.1], (generate 5 ⟨0, 3, true⟩ c.2).1⟩

/-- The cases the design turns on. `now` is 0, `stamp` calls it and is 1, `log` has no body and is 2. -/
def chosen : List Program :=
  let now := some (Exp.join (.lit "now") (.var 0))
  let stamp := some (Exp.join (.lit "stamp") (.call 0 (.var 0)))
  let program := Program.mk [now, stamp, none]
  let fake (body : Exp) := Exp.handle 0 (.join (.lit "fake") (.var 0)) body
  [ -- A body sees the handlers around the call.
    program (fake (.call 1 (.lit "a"))),
    -- An arm sees those around its handler, and so does a body it calls.
    program (.handle 1 (.call 1 (.var 0)) (fake (.call 1 (.lit "a")))),
    program (fake (.handle 1 (.call 1 (.var 0)) (.call 1 (.lit "a")))),
    -- An arm that calls its own function reaches the next handler out, then the body.
    program (.handle 0 (.join (.lit "outer") (.call 0 (.var 0))) (.handle 0 (.join (.lit "inner") (.call 0 (.var 0))) (.call 0 (.lit "a")))),
    -- A mask skips one handler, and the last one leaves the body.
    program (fake (.mask 0 (.call 0 (.lit "a")))),
    program (fake (.mask 0 (.call 1 (.lit "a")))),
    program (.mask 0 (.call 0 (.lit "a"))),
    program (.handle 0 (.lit "outer") (fake (.mask 0 (.call 0 (.lit "a"))))),
    -- A fiber keeps the handlers it was started under.
    program (fake (.fiber (.call 1 (.lit "a")))),
    -- What only a replaced body needed is needed no more.
    ⟨[none, some (.call 0 (.var 0)), none], .handle 1 (.lit "quiet") (.call 1 (.lit "a"))⟩,
    ⟨[none, some (.call 0 (.var 0)), none], .call 1 (.lit "a")⟩,
    ⟨[none, some (.call 0 (.var 0)), none], .handle 1 (.call 1 (.var 0)) (fake (.call 1 (.lit "a")))⟩,
    ⟨[none, some (.call 0 (.var 0)), none], .handle 1 (.lit "quiet") (.mask 1 (.call 1 (.lit "a")))⟩ ]

/-- The lines a program has to print: what it prints on the way, then its answer. -/
def lines (case : Nat) : Answer → String
  | .ok (v, printed) => String.join (([s!"case {case}"] ++ printed ++ [v]).map (· ++ "\n"))
  | .error _ => s!"case {case}\nno answer\n"

/-- The handlers a program starts with, as the active handlers they become, and what runs under them. -/
def opened (hs : Handlers Exp) : Exp → Handlers Exp × Exp
  | .handle f arm body => opened (.on f arm [] hs hs) body
  | e => (hs, e)

/-- The text that has these handlers active around `body`. -/
def around (body : Core) : Handlers Core → Core
  | .none => body
  | .on f arm _ _ rest => around (.handle f arm body) rest

def quiet (p : Program) : Bool := handlesNothing p.defs p.entry && p.bodies.all fun body => (body.map (handlesNothing p.defs)).getD true

def needed (p : Program) : List Nat :=
  let table := p.rows (p.bodies.length + 1)
  ((rowOf (fun f => table.getD f []) p.entry).map (·.need.1)).filter fun f => (p.defs f).isNone

def write (folder name text : String) : IO Unit := IO.FS.writeFile (System.FilePath.mk folder / name) text

def printTables (folder : String) (count perFile : Nat) : IO Unit := do
  let mut seed := 20261226
  let mut programs := chosen
  for _ in List.range count do
    programs := programs ++ [generated seed]
    seed := roll (roll seed)
  let numbered := programs.zip (List.range programs.length)
  let taken := numbered.filter (·.1.accepted)
  let mut texts := []
  for (p, case) in taken do
    -- Expanded and run from under its first handlers, as `expand_run` has it.
    let (hs, body) := opened .none p.entry
    let entry := around (expand p.defs hs.names body) (expandHandlers p.defs hs)
    texts := texts ++ [(programText (copiesOf p.defs) case entry, lines case (body.run p.defs 60 hs []))]
    -- With nothing handled, the same program with the word `effect` crossed out.
    if quiet p then
      let plain : Copies := fun f _ => (p.defs f).map asFunctions
      let entry := asFunctions p.entry
      let case := case + programs.length
      texts := texts ++ [(programText plain case entry, lines case (entry.run plain 60 .none []))]
  for file in List.range ((texts.length + perFile - 1) / perFile) do
    let part := (texts.drop (file * perFile)).take perFile
    write folder s!"taken-{file}.osp" (prelude ++ String.join (part.map (·.1)))
    write folder s!"taken-{file}.expected" (String.join (part.map (·.2)))
  let refused := numbered.filter (!·.1.accepted)
  for (p, case) in refused do
    write folder s!"refused-{case}.osp" (prelude ++ programText (copiesOf p.defs) case (expand p.defs [] p.entry))
    write folder s!"refused-{case}.expected" (String.join ((needed p).mergeSort.eraseDups.map fun f => s!"e{f}.run\n"))
  IO.println s!"{taken.length} programs to run, {texts.length - taken.length} of them also as plain functions, and {refused.length} to refuse"

end EffectFunction

def main : List String → IO UInt32
  | [folder, count] => do EffectFunction.printTables folder count.toNat! 25; return 0
  | _ => do IO.eprintln "usage: lean --run EffectFunctionTable.lean FOLDER COUNT"; return 1
