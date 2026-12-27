import Breaks
/-! [PROOF-CONSTRUCTED-BREAKS] Whether the theorems about a definition say what it answers.

`proof-coverage constructed` writes a module `Broken`, with one copy of the Lean source for each way of breaking it. This
program loads it beside the source and its proofs. For each copy it looks for an input at which the broken definition answers
differently, and for a theorem that is then false. The search runs compiled code; Lean's kernel confirms what it found.

  import Definitions import Broken import <proof module>
  run_meta Definitions.run "<list>" [`<proof module>]
reads `copy<TAB>namespace<TAB>definition` lines and prints for each
`copy<TAB>definition<TAB>caught|missed|same<TAB>theorem<TAB>input number`: `missed` when the answer changes and no theorem
notices, `same` when no input tried changes it. First it prints `restates<TAB>theorem` for each theorem that is true merely by
writing out the definitions: such a theorem notices every break and says nothing, so it catches none here.

What the restatement test cannot see: a statement that says the definition again in other words, so that Lean has to reason to
get from one to the other. -/

open Lean Meta Breaks

namespace Definitions

/-- `a / b`. Compiled Lean crashes when it divides the least `Int64` by `-1`, so the copies divide with this. -/
def quotient (a b : Int64) : Int64 := if b == -1 then -a else a / b

theorem quotient_same (a b : Int64) : quotient a b = a / b := by
  unfold quotient
  split
  · next minus =>
    rw [eq_of_beq minus]
    apply Int64.toInt_inj.mp
    rw [Int64.toInt_div, Int64.toInt_neg, show (-1 : Int64).toInt = -1 by decide, Int.tdiv_neg, Int.tdiv_one]
  · rfl

/-- `a % b`, for the same reason. -/
def rest (a b : Int64) : Int64 := if b == -1 then 0 else a % b

theorem rest_same (a b : Int64) : rest a b = a % b := by
  unfold rest
  split
  · next minus =>
    rw [eq_of_beq minus]
    apply Int64.toInt_inj.mp
    rw [Int64.toInt_mod, show (-1 : Int64).toInt = -1 by decide, Int.tmod_neg, Int.tmod_one]; rfl
  · rfl

namespace Safe
scoped instance (priority := high) : Div Int64 := ⟨quotient⟩
scoped instance (priority := high) : Mod Int64 := ⟨rest⟩
end Safe

/-- The numbers tried: ordinary ones, small ones, and both sides of every end of a 64-bit number. -/
def grid : Array Int :=
  #[5, 23456, 7, 0, 1, -1, 2, 3, 4, -2, 8, -5, 16, 40, -23456, 1000, 4294967296, 4611686018427387904,
    9223372036854775807, 9223372036854775806, 9223372036854775805, -9223372036854775808, -9223372036854775807, -9223372036854775806]

/-- The same for a number without a sign. -/
def unsigned : Array Nat :=
  #[5, 23456, 7, 0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 40, 64, 1000, 4294967296, 9223372036854775807, 9223372036854775808,
    9223372036854775809, 18446744073709551615, 18446744073709551614, 18446744073709551613, 18446744073709551600]

/-- Every combination of two inputs has a seed. -/
def digit (seed i : Nat) : Nat := seed / 24 ^ i % 24

/-- A repeatable choice for a statement about more. -/
def chosen (seed i : Nat) : Nat := mixed seed i % 24

def gridInt : Sampled Int := ⟨fun n => grid[n]!⟩
def gridNat : Sampled Nat := ⟨fun n => unsigned[n]!⟩
def gridInt64 : Sampled Int64 := ⟨fun n => Int64.ofInt grid[n]!⟩
def gridUInt64 : Sampled UInt64 := ⟨fun n => UInt64.ofNat unsigned[n]!⟩

/-- How many inputs are tried for a statement about more than two numbers. -/
def tried : Nat := 3000

/-- How many values, not assumptions, a statement is about. -/
def valuesOf (statement : Expr) : MetaM Nat :=
  forallTelescope statement fun inputs _ => return (← inputs.filterM fun input => return !(← isProp (← inferType input))).size

/-- A statement at one input after another. -/
structure Test where
  test : Expr
  inputs : Nat

/-- `computed`, asked at the inputs above. -/
def onGrid (statement : Expr) : MetaM (Option Test) := do
  let some test ← computed statement | return none
  let values ← valuesOf statement
  let pick := if values ≤ 2 then ``digit else ``chosen
  let test := test.replace fun
    | .const ``mixed _ => some (mkConst pick)
    | .const ``instSampledInt _ => some (mkConst ``gridInt)
    | .const ``instSampledNat _ => some (mkConst ``gridNat)
    | .const ``instSampledInt64 _ => some (mkConst ``gridInt64)
    | .const ``instSampledUInt64 _ => some (mkConst ``gridUInt64)
    | _ => none
  return some { test, inputs := if values ≤ 2 then 24 ^ values else tried }

def firstFalse (count : Nat) (test : Nat → Bool) : Option Nat := (List.range count).find? fun seed => !test seed

/-- The first input at which `test` is false: compiled code finds it, and Lean's kernel has to agree. -/
unsafe def falseAt (test : Test) : MetaM (Option Nat) := do
  let found ← evalExpr (Option Nat) (mkApp (mkConst ``Option [.zero]) (mkConst ``Nat))
    (mkApp2 (mkConst ``firstFalse) (mkNatLit test.inputs) test.test)
  let env ← getEnv
  return found.filter fun seed => holdsAt env test.test seed == some false

/-- Whether both sides of `statement` are the same once every definition is written out. -/
def restates (statement : Expr) : MetaM Bool :=
  forallTelescope statement fun _ claim => do
    let claim ← instantiateMVars claim
    match claim.eq?, claim.iff? with
    | some (_, left, right), _ | _, some (left, right) => withNewMCtxDepth (isDefEq left right)
    | _, _ => return claim.isTrue

/-- Each constant of the source as the copy under `copy` defines it. -/
def broken (env : Environment) (copy : Name) (e : Expr) : Expr :=
  e.replace fun
    | .const name levels => if env.contains (copy ++ name) then some (.const (copy ++ name) levels) else none
    | _ => none

structure Theorem where
  name : Name
  type : Expr
  test : Test

/-- The theorems of `module` that say something and that Lean can compute. -/
def sayings (module : Name) : MetaM (List Theorem) := do
  let env ← getEnv
  let some index := env.getModuleIdx? module | throwError "{module} is not loaded"
  let mut found := []
  for name in env.header.moduleData[index.toNat]!.constNames do
    let some (.thmInfo info) := env.find? name | continue
    if name.isInternalDetail then continue
    if ← restates info.type then IO.println s!"restates\t{name}"
    else if let some test ← onGrid info.type then
      found := { name, type := info.type, test } :: found
  return found

unsafe def judge (sayings : List Theorem) (copy namespaced definition : String) : MetaM Unit := do
  let env ← getEnv
  let code := (namespaced ++ "." ++ definition).toName
  let copied := (`Broken).str copy
  let some info := env.find? code | throwError "{code} is not defined"
  let statement ← forallTelescope info.type fun inputs _ => do
    mkForallFVars inputs (← mkEq (mkAppN (mkConst (`Broken.whole ++ code)) inputs) (mkAppN (mkConst (copied ++ code)) inputs))
  let some changes ← onGrid statement | throwError "nothing can compute {code}"
  let some _ ← falseAt changes | IO.println s!"{copy}\t{definition}\tsame\t\t"; return
  for one in sayings do
    if speaksOf env code one.type then
      if let some seed ← falseAt { one.test with test := broken env copied one.test.test } then
        IO.println s!"{copy}\t{definition}\tcaught\t{one.name}\t{seed}"; return
  IO.println s!"{copy}\t{definition}\tmissed\t\t"

unsafe def run (list : String) (modules : List Name) : MetaM Unit := do
  let sayings := (← modules.mapM sayings).flatten
  for line in ← IO.FS.lines list do
    match line.splitOn "\t" with
    | [copy, namespaced, definition] => judge sayings copy namespaced definition
    | _ => throwError "not a copy: {line}"

end Definitions
