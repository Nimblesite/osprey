import Lean
/-! [PROOF-COVERAGE-BROKEN] Whether the theorems of a proof file still hold once the code they are about is broken.

The proof file is loaded beside a broken copy of the shipped module, so each of its statements is now about the broken
code. A statement counts as contradicted only when it computes to false for some input: then what it says depends on what
the code answers. That its proof no longer fits shows nothing, because a proof may be tied to the text of the code while
its statement is true of any code. A statement that Lean cannot compute never counts.

  lean -o <proofs>/Breaks.olean Breaks.lean
  LEAN_PATH=<broken>:<proofs> lean --run Breaks.lean <proof module> <definition> <theorem>...
prints `answer<TAB>theorem<TAB>statement` for each theorem that speaks of the definition: `false`, `true` when no input tried
contradicts it, or `undecidable`. Beside the code
as it ships, a `false` is an error of this file. -/

open Lean Meta

namespace Breaks

/-- A value of a type for each number. The small numbers and the ends of each type come often: rules change there. -/
class Sampled (α : Type) where
  pick : Nat → α

def ints : Array Int := #[5, 23456, 0, 1, -1, 2, 3, 4, 7, 8, -5, 16, 40, 100, 1000, 9223372036854775807, -9223372036854775808]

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

/-- What a run of compiled code answers can be compared: Lean has no such instance of its own. -/
instance [DecidableEq ε] [DecidableEq α] : DecidableEq (Except ε α)
  | .ok a, .ok b => if same : a = b then .isTrue (same ▸ rfl) else .isFalse fun h => same (Except.ok.inj h)
  | .error a, .error b => if same : a = b then .isTrue (same ▸ rfl) else .isFalse fun h => same (Except.error.inj h)
  | .ok _, .error _ | .error _, .ok _ => .isFalse nofun

/-- How many inputs each statement is computed for. A break changes the answer for one value of one number, and each value it
picks comes about once in twenty inputs. -/
def samples : Nat := 800

/-- How many inputs the other theorems are asked at once one of them is false. -/
def more : Nat := 200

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

/-- Whether `type` speaks of `code`, itself or through a definition it uses. -/
partial def speaksOf (env : Environment) (code : Name) (type : Expr) : Bool :=
  (visit type.getUsedConstants.toList {}).contains code
where
  visit : List Name → NameSet → NameSet
    | [], seen => seen
    | name :: rest, seen =>
      if seen.contains name || !ownModule env name then visit rest seen
      else visit ((env.find? name).elim rest fun info => info.getUsedConstantsAsSet.toList ++ rest) (seen.insert name)

/-- A theorem with its statement at one input after another, or nothing when Lean has no way to decide it. -/
structure Asked where
  name : Name
  test : Option Expr

/-- What the statement says at input number `seed`: Lean's own kernel computes it. Compiled code would be faster, and gives
wrong answers for some 64-bit numbers. -/
def holdsAt (env : Environment) (test : Expr) (seed : Nat) : Option Bool :=
  match Kernel.whnf env {} (mkApp test (mkNatLit seed)) with
  | .ok (.const ``Bool.false _) => some false
  | .ok (.const ``Bool.true _) => some true
  | _ => none

/-- Asks every theorem at one input after another, up to number `last`. Once one is false the others have `more` inputs left
to become false too. What the kernel could not work out once is not asked again. -/
partial def answers (env : Environment) (asked : List Asked) (last : Nat := samples) (seed : Nat := 0) : List (Name × String) :=
  let now := asked.map fun one => (one, one.test.bind (holdsAt env · seed))
  -- A statement about no input says the same every time.
  let once := fun (one : Asked) => one.test.any fun test => !test.bindingBody!.hasLooseBVars
  let (still, done) := now.partition fun (one, answer) => answer == some true && !once one
  let last := if done.any (·.2 == some false) then min last (seed + more) else last
  let done := done.map fun (one, answer) => (one.name, answer.elim "undecidable" toString)
  if still.isEmpty || seed + 1 >= last then done ++ still.map fun (one, _) => (one.name, "true")
  else done ++ answers env (still.map (·.1)) last (seed + 1)

def run (module code : Name) (sound : List String) : MetaM (List String) := do
  let env ← getEnv
  let some index := env.getModuleIdx? module | throwError "{module} is not loaded"
  unless env.contains code do throwError "{code} is not defined"
  let shown := fun (name : Name) => (privateToUserName name).toString (escape := false)
  let mut asked := []
  for name in env.header.moduleData[index.toNat]!.constNames do
    let some (.thmInfo info) := env.find? name | continue
    if sound.contains (shown name) && speaksOf env code info.type then
      asked := { name, test := ← computed info.type : Asked } :: asked
  (answers env asked).mapM fun (name, answer) => do
    let statement ← ppExpr ((env.find? name).get!.type)
    let line := " ".intercalate ((statement.pretty (width := 100000)).splitOn "\n" |>.map (·.trim))
    return s!"{answer}\t{shown name}\t{line}"

end Breaks

unsafe def main (args : List String) : IO UInt32 := do
  let module :: code :: sound := args | IO.eprintln "usage: Breaks.lean <proof module> <definition> <theorem>..."; return 2
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Breaks }, { module := module.toName }] {} (loadExts := true)
  let ctx : Core.Context := { fileName := "breaks", fileMap := default, maxHeartbeats := 0 }
  let (lines, _) ← (Breaks.run module.toName code.toName sound).run'.toIO ctx { env }
  lines.forM IO.println
  return 0
