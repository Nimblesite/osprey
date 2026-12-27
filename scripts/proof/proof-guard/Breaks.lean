import Lean
/-! [PROOF-COVERAGE-BROKEN] Whether the theorems of a proof file still hold once the code they are about is broken.

The proof file is loaded beside a broken copy of the shipped module, so each of its statements is now about the broken
code. A statement counts as contradicted only when it computes to false for some input: then what it says depends on what
the code answers. That its proof no longer fits shows nothing, because a proof may be tied to the text of the code while
its statement is true of any code. A statement that Lean cannot compute never counts.

  lean -o <proofs>/Breaks.olean Breaks.lean
  LEAN_PATH=<broken>:<proofs> lean --run Breaks.lean <proof module> <definition>
prints `answer<TAB>theorem<TAB>statement` for each theorem that speaks of the definition: `false`, `true` when no input tried
contradicts it, or `undecidable`. Beside the code
as it ships, a `false` is an error of this file. -/

open Lean Meta

namespace Breaks

/-- A value of a type for each number. The small numbers and the ends of each type come often: rules change there. -/
class Sampled (α : Type) where
  pick : Nat → α

def ints : Array Int := #[5, 3, 0, 1, -1, 2, 4, 7, 8, -5, 16, 40, 100, 1000, 9223372036854775807, -9223372036854775808]

/-- A different, repeatable number for each `i` of a sample. -/
def mixed (seed i : Nat) : Nat :=
  let x := (seed * 2654435761 + i * 40503 + 12345) * 6364136223846793005 % 18446744073709551616
  (x / 4294967296) ^^^ (x % 65536)

def int (n : Nat) : Int :=
  if n % 4 == 0 then Int.ofNat (n / 4 % 40) - 10 else ints[n / 4 % ints.size]!

instance : Sampled Int := ⟨int⟩
instance : Sampled Nat := ⟨fun n => (int n).toNat⟩
instance : Sampled Int64 := ⟨fun n => Int64.ofInt (int n)⟩
instance : Sampled UInt64 := ⟨fun n => UInt64.ofNat (if n % 5 == 0 then 18446744073709551615 - n / 5 % 20 else (int n).toNat)⟩
instance : Sampled Bool := ⟨fun n => n % 2 == 0⟩
instance : Sampled Float := ⟨fun n => Float.ofInt (int n) / 4.0⟩

/-- How many inputs each statement is computed for. -/
def samples : Nat := 4000

/-- Whether `name` comes from a proof file or the code it is about, and not from Lean. -/
def ownModule (env : Environment) (name : Name) : Bool :=
  (env.getModuleIdxFor? name).any fun index =>
    let module := env.header.moduleNames[index.toNat]!
    ![`Init, `Std, `Lean, `Breaks].any (·.isPrefixOf module)

/-- A predicate that a proof file defines. -/
def spelled (env : Environment) (name : Name) : Bool :=
  ownModule env name && (env.find? name).any fun info => info matches .defnInfo _ && info.type.getForallBody.isProp

/-- `fun seed => decide (statement for the inputs of that seed)`, when every input can be sampled and Lean can decide it. -/
def computed (statement : Expr) : MetaM (Option Expr) :=
  forallTelescope statement fun inputs claim => do
    let mut values := #[]
    let mut assumed := #[]
    for input in inputs do
      if ← isProp (← inferType input) then assumed := assumed.push input else values := values.push input
    let body := (← mkForallFVars assumed claim)
    -- A predicate that a proof file defines is spelled out, so that Lean sees what there is to decide.
    let body ← deltaExpand body (spelled (← getEnv))
    if body.hasAnyFVar fun id => assumed.any (·.fvarId! == id) then return none
    withLocalDeclD `seed (mkConst ``Nat) fun seed => do
      let mut chosen := #[]
      for (value, i) in values.zipIdx do
        let type ← instantiateForall? values chosen (← inferType value)
        let some one ← observing? (mkAppOptM ``Sampled.pick #[some type, none, some (mkApp2 (mkConst ``mixed) seed (mkNatLit i))]) | return none
        chosen := chosen.push one
      let some answer ← observing? (mkDecide (body.replaceFVars values chosen)) | return none
      return some (← mkLambdaFVars #[seed] answer)
where
  instantiateForall? (values chosen : Array Expr) (type : Expr) : MetaM Expr :=
    return type.replaceFVars (values.extract 0 chosen.size) chosen

/-- `false`, `true` for every input tried, or `undecidable`. Lean's kernel computes the statement for one input after
another. Compiled code would be faster, and gives wrong answers for some 64-bit numbers. -/
def answered (statement : Expr) : MetaM String := do
  let some test ← computed statement | return "undecidable"
  let env ← getEnv
  let answer := fun seed => Kernel.whnf env {} (mkApp test (mkNatLit seed))
  for seed in List.range samples do
    match answer seed with
    | .ok (.const ``Bool.false _) => return "false"
    | .ok (.const ``Bool.true _) => continue
    | _ => return "undecidable"
  return "true"

/-- Whether `type` speaks of `code`, itself or through a definition it uses. -/
partial def speaksOf (env : Environment) (code : Name) (type : Expr) : Bool :=
  (visit type.getUsedConstants.toList {}).contains code
where
  visit : List Name → NameSet → NameSet
    | [], seen => seen
    | name :: rest, seen =>
      if seen.contains name || !ownModule env name then visit rest seen
      else visit ((env.find? name).elim rest fun info => info.getUsedConstantsAsSet.toList ++ rest) (seen.insert name)

def run (module code : Name) : MetaM (Array String) := do
  let env ← getEnv
  let some index := env.getModuleIdx? module | throwError "{module} is not loaded"
  unless env.contains code do throwError "{code} is not defined"
  let mut lines := #[]
  for name in env.header.moduleData[index.toNat]!.constNames do
    let some (.thmInfo info) := env.find? name | continue
    if name.isInternalDetail || !speaksOf env code info.type then continue
    let answer ← answered info.type
    let shown ← ppExpr info.type
    lines := lines.push s!"{answer}\t{(privateToUserName name).toString (escape := false)}\t{" ".intercalate ((shown.pretty (width := 100000)).splitOn "\n" |>.map (·.trim))}"
  return lines

end Breaks

unsafe def main (args : List String) : IO UInt32 := do
  let [module, code] := args | IO.eprintln "usage: Breaks.lean <proof module> <definition>"; return 2
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Breaks }, { module := module.toName }] {} (loadExts := true)
  let ctx : Core.Context := { fileName := "breaks", fileMap := default, maxHeartbeats := 0 }
  let (lines, _) ← (Breaks.run module.toName code.toName).run'.toIO ctx { env }
  lines.forM IO.println
  return 0
