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
  /-- The value that a number stands for: a flag is on for every number but zero. -/
  near : Int → α

def ints : Array Int := #[5, 23456, 0, 1, -1, 2, 3, 4, 7, 8, -5, 16, 40, 100, 1000, 9223372036854775807, -9223372036854775808]

/-- A different, repeatable number for each `i` of a sample. -/
def mixed (seed i : Nat) : Nat :=
  let x := (seed * 2654435761 + i * 40503 + 12345) * 6364136223846793005 % 18446744073709551616
  (x / 4294967296) ^^^ (x % 65536)

def int (n : Nat) : Int :=
  if n % 4 == 0 then Int.ofNat (n / 4 % 40) - 10 else ints[n / 4 % ints.size]!

instance : Sampled Int := ⟨int, id⟩
instance : Sampled Nat := ⟨fun n => (int n).toNat, Int.toNat⟩
instance : Sampled Int64 := ⟨fun n => Int64.ofInt (int n), Int64.ofInt⟩
instance : Sampled UInt64 := ⟨fun n => UInt64.ofNat (if n % 5 == 0 then 18446744073709551615 - n / 5 % 20 else (int n).toNat), fun n => UInt64.ofNat n.toNat⟩
instance : Sampled Bool := ⟨fun n => n % 2 == 0, (· != 0)⟩
/-- The ends of a word depend on its width, so they are picked by name: the least one divided by -1 is the only division that
passes the end. -/
instance : Sampled (BitVec w) :=
  ⟨fun n => if n % 8 == 3 then BitVec.intMin w else if n % 16 == 7 then BitVec.intMax w else BitVec.ofInt w (int n), BitVec.ofInt w⟩
instance [Sampled α] [Sampled β] : Sampled (α × β) :=
  ⟨fun n => (Sampled.pick (n % 65536), Sampled.pick (n / 65536)), fun n => (Sampled.near n, Sampled.near n)⟩
/-- Nothing for the number 0 and for one sample in eight. -/
instance [Sampled α] : Sampled (Option α) :=
  ⟨fun n => if n % 8 == 0 then none else some (Sampled.pick (n / 8)), fun n => if n == 0 then none else some (Sampled.near n)⟩
/-- Up to five things in a row. -/
instance [Sampled α] : Sampled (List α) :=
  ⟨fun n => (List.range (n % 6)).map fun i => Sampled.pick (mixed n i), fun n => if n == 0 then [] else [Sampled.near n]⟩
/-- Memory [MATH-CODE-CELLS]: a different number in each cell, or the number that a signer names in every cell. -/
instance [Sampled α] : Sampled (Int64 → α) :=
  ⟨fun n cell => Sampled.pick (mixed n (cell.toInt % 65536).toNat), fun n _ => Sampled.near n⟩
instance : Sampled UInt32 := ⟨fun n => #[5, 23456, 0, 1, 2, 3, 4294967295][n % 7]!, fun n => UInt32.ofNat n.toNat⟩
/-- Few texts, so that two samples often name the same thing. -/
instance : Sampled String := ⟨fun n => #["5", "23456", "1", "a", "b", "any", ""][n % 7]!, toString⟩
/-- A caller's function: a different answer for each number asked about. -/
instance [Sampled α] : Sampled (UInt32 → α) := ⟨fun n asked => Sampled.pick (mixed n asked.toNat), fun n _ => Sampled.near n⟩
/-- What can be made from a list, such as the maps of `sorted_map.lean`, is sampled as one. -/
instance (priority := low) [Coe β α] [Sampled β] : Sampled α := ⟨fun n => ((Sampled.pick n : β) : α), fun n => ((Sampled.near n : β) : α)⟩
instance : Sampled Float := ⟨fun n => Float.ofInt (int n) / 4.0, Float.ofInt⟩

/-- What a run of compiled code answers can be compared: Lean has no such instance of its own. -/
instance [DecidableEq ε] [DecidableEq α] : DecidableEq (Except ε α)
  | .ok a, .ok b => if same : a = b then .isTrue (same ▸ rfl) else .isFalse fun h => same (Except.ok.inj h)
  | .error a, .error b => if same : a = b then .isTrue (same ▸ rfl) else .isFalse fun h => same (Except.error.inj h)
  | .ok _, .error _ | .error _, .ok _ => .isFalse nofun

/-- `for some x, a = c + x and P x` speaks of one `x` only, so Lean can decide it: a remainder is given that way. -/
instance (a c : Int) (P : Int → Prop) [DecidablePred P] : Decidable (∃ x, a = c + x ∧ P x) :=
  decidable_of_iff (P (a - c)) ⟨fun h => ⟨a - c, by omega, h⟩, fun ⟨x, same, h⟩ => by rwa [show a - c = x by omega]⟩
instance (a c : Nat) (P : Nat → Prop) [DecidablePred P] : Decidable (∃ x, a = c + x ∧ P x) :=
  decidable_of_iff (c ≤ a ∧ P (a - c))
    ⟨fun ⟨_, h⟩ => ⟨a - c, by omega, h⟩, fun ⟨x, same, h⟩ => ⟨by omega, by rwa [show a - c = x by omega]⟩⟩

/-- `for some x, a = x * b + r` says that `b` divides what is left without `r`: a quotient is given that way. -/
instance (a b r : Int) (P : Prop) [Decidable P] : Decidable (∃ x, a = x * b + r ∧ P) :=
  decidable_of_iff (b ∣ a - r ∧ P)
    ⟨fun ⟨⟨x, h⟩, p⟩ => ⟨x, by rw [Int.mul_comm] at h; omega, p⟩, fun ⟨x, h, p⟩ => ⟨⟨x, by rw [Int.mul_comm]; omega⟩, p⟩⟩
instance (a b r : Nat) (P : Prop) [Decidable P] : Decidable (∃ x, a = x * b + r ∧ P) :=
  decidable_of_iff ((r ≤ a ∧ b ∣ a - r) ∧ P)
    ⟨fun ⟨⟨_, x, h⟩, p⟩ => ⟨x, by rw [Nat.mul_comm] at h; omega, p⟩,
     fun ⟨x, h, p⟩ => ⟨⟨by omega, x, by rw [Nat.mul_comm]; omega⟩, p⟩⟩

/-- The widths of numbers that compiled programs have. -/
def width (n : Nat) : Nat := #[8, 16, 32, 64][n % 4]!

/-- How many inputs each statement is computed for. A break changes the answer for one value of one number, and each value it
picks comes about once in twenty inputs. -/
def samples : Nat := 800

/-- How many inputs the other theorems are asked at once one of them is false. -/
def more : Nat := 200

/-- How many ways of handing out a signer's numbers are tried. -/
def ways : Nat := 10000

/-- Which of `size` numbers input `at_` gets for `seed`. The first seeds hand them out in their own order, starting from each in
turn: a claim about the function itself takes them just so. Of the rest one half goes through every way there is, and the other
picks, since for many inputs the ways are too many to reach the last ones. -/
def handed (size seed at_ : Nat) : Nat :=
  if seed < size then (seed + at_) % size
  else if seed % 2 == 0 then seed / 2 / size ^ at_ % size
  else mixed seed at_ % size

/-- Whether `name` comes from a proof file or the code it is about, and not from Lean. -/
def ownModule (env : Environment) (name : Name) : Bool :=
  (env.getModuleIdxFor? name).any fun index =>
    let module := env.header.moduleNames[index.toNat]!
    ![`Init, `Std, `Lean, `Breaks].any (·.isPrefixOf module)

/-- A predicate that a proof file defines. -/
def spelled (env : Environment) (name : Name) : Bool :=
  ownModule env name && (env.find? name).any fun info => info matches .defnInfo _ && info.type.getForallBody.isProp

/-- The constructor of a record that a shipped source or a proof file defines, and the types of its fields. -/
def recordOf (type : Expr) : MetaM (Option (Name × Array Expr)) := do
  let env ← getEnv
  let some name := type.constName? | return none
  let some (.inductInfo info) := env.find? name | return none
  let [made] := info.ctors | return none
  if !ownModule env name || info.isRec || info.numParams + info.numIndices != 0 then return none
  forallTelescope (← getConstInfo made).type fun fields _ => return some (made, ← fields.mapM (inferType ·))

/-- How deep a sampled tree goes. -/
def depth : Nat := 2

/-- Adds a way to sample the type `name`: one of `made`, its constructors, with a sample in each field. -/
def addSampler (name : Name) (made : List Name) (added : Name) : MetaM Unit := do
  let pick ← withLocalDeclD `n (mkConst ``Nat) fun n => do
    let all ← made.mapM fun one => do
      forallTelescope (← getConstInfo one).type fun fields _ => do
        let values ← fields.zipIdx.mapM fun (field, i) => do
          mkAppOptM ``Sampled.pick #[some (← inferType field), none, some (mkApp2 (mkConst ``mixed) n (mkNatLit i))]
        return mkAppN (mkConst one) values
    let which ← mkAppM ``HMod.hMod #[n, mkNatLit made.length]
    let chosen ← all.dropLast.zipIdx.foldrM (init := all.getLast!) fun (one, i) rest => do
      mkAppM ``cond #[← mkAppM ``BEq.beq #[which, mkNatLit i], one, rest]
    mkLambdaFVars #[n] chosen
  let near ← withLocalDeclD `n (mkConst ``Int) fun n => do mkLambdaFVars #[n] (mkApp pick (← mkAppM ``Int.toNat #[n])).headBeta
  let value ← mkAppM ``Sampled.mk #[pick, near]
  addAndCompile (.defnDecl { name := added, levelParams := [], type := ← mkAppM ``Sampled #[mkConst name], value, hints := .abbrev, safety := .safe })
  addInstance added .global 1000

/-- Gives each record and each choice that `type` names, and that a proof file or its source defines, a way to be sampled: every
constructor comes equally often, with a sample in each of its fields. One that holds itself starts as the constructors that
don't, and gets a level deeper with each round. -/
partial def sampleOwn (type : Expr) : MetaM Unit := do
  for name in type.getUsedConstants do
    let env ← getEnv
    let some (.inductInfo info) := env.find? name | continue
    let made := name ++ `sampledByBreaks
    if !ownModule env name || env.contains made || info.numParams + info.numIndices != 0 || info.ctors.isEmpty then continue
    let holdsItself := fun (one : Name) => do return (← getConstInfo one).type.getForallBinderNames.length > 0 &&
      (← forallTelescope (← getConstInfo one).type fun fields _ => fields.anyM fun field => return (← inferType field).getUsedConstants.contains name)
    let leaves ← info.ctors.filterM fun one => return !(← holdsItself one)
    if leaves.isEmpty then continue
    for one in info.ctors do
      forallTelescope (← getConstInfo one).type fun fields _ => do
        for field in fields do
          let field ← inferType field
          unless field.getUsedConstants.contains name do sampleOwn field
    let added ← observing? (addSampler name leaves (if leaves.length == info.ctors.length then made else made ++ `leaf))
    if added.isNone || leaves.length == info.ctors.length then continue
    for level in [1:depth] do addSampler name info.ctors (made.num level)
    addSampler name info.ctors made

/-- Input number `at` of the inputs of `seed`, and the next input's number: a sample, or every way of handing out the `given`
numbers. A record gets one of those for each of its fields. -/
partial def valueFor (given : Array Int) (type seed : Expr) (at_ : Nat) : MetaM (Option (Expr × Nat)) := do
  let number := mkNatLit at_
  let next := fun value => (value, at_ + 1)
  sampleOwn type
  if given.isEmpty then
    return (← observing? (mkAppOptM ``Sampled.pick #[some type, none, some (mkApp2 (mkConst ``mixed) seed number)])).map next
  if let some (made, fields) ← recordOf type then
    let mut values := #[]
    let mut at_ := at_
    for field in fields do
      let some (value, after) ← valueFor given field seed at_ | return none
      values := values.push value
      at_ := after
    return some (mkAppN (mkConst made) values, at_)
  let digit := mkApp3 (mkConst ``handed) (mkNatLit given.size) seed number
  let given ← given.toList.mapM fun n => mkAppM (if n < 0 then ``Int.negOfNat else ``Int.ofNat) #[mkNatLit n.natAbs]
  let chosen ← mkAppM ``List.getD #[← mkListLit (mkConst ``Int) given, digit, ← mkAppM ``Int.ofNat #[mkNatLit 0]]
  return (← observing? (mkAppOptM ``Sampled.near #[some type, none, some chosen])).map next

/-- Whether a later one of `inputs` has a type that depends on input `at_`, as the width of a word is. Any number would make
words too long to compute with. -/
def isWidth (inputs : Array Expr) (at_ : Nat) : MetaM Bool := do
  let some one := inputs[at_]? | return false
  if !(← inferType one).isConstOf ``Nat then return false
  (inputs.extract (at_ + 1) inputs.size).anyM fun later => do
    let type ← inferType later
    return !(← isProp type) && type.containsFVar one.fvarId!

/-- Whether Lean can decide `claim`. -/
def decided (claim : Expr) : MetaM Bool := return (← observing? (mkDecide claim)).isSome

/-- What a claim says at least, in words that Lean can decide: `for every m` says it of one `m`, and a part that cannot be
decided says nothing. So when this is false, the claim is. The state counts the values and the parts left out. -/
partial def atLeast (given : Array Int) (seed claim : Expr) : StateRefT (Nat × Nat) MetaM Expr := do
  if ← decided claim then return claim
  match claim with
  | .app (.app (.const ``And _) left) right => return mkApp2 (mkConst ``And) (← atLeast given seed left) (← atLeast given seed right)
  -- Each side follows from the other. Only a side that Lean can decide may stand before the arrow: less than it would say more.
  | .app (.app (.const ``Iff _) left) right =>
    let follows := fun (one other : Expr) => do
      if ← decided one then return .forallE `h one (← atLeast given seed other) .default
      modify fun (values, out) => (values, out + 1)
      return mkConst ``True
    return mkApp2 (mkConst ``And) (← follows left right) (← follows right left)
  | .forallE name type body info =>
    if ← isProp type then
      if !body.hasLooseBVars && (← decided type) then
        return .forallE name type (← atLeast given seed body) info
    else if let some (value, next) ← valueFor given type seed (← get).1 then
      modify fun (_, out) => (next, out)
      return ← atLeast given seed (body.instantiate1 value)
  | _ => pure ()
  modify fun (values, out) => (values, out + 1)
  return mkConst ``True

/-- `fun seed => decide (statement for the inputs of that seed)`, when every input can be sampled, and whether that is all the
statement says. -/
def computed (given : Array Int) (statement : Expr) : MetaM (Option (Expr × Bool)) :=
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
      let mut next := 0
      for (value, i) in values.zipIdx do
        let type := (← inferType value).replaceFVars (values.extract 0 chosen.size) chosen
        let picked ← if ← isWidth values i then
            pure (some (mkApp (mkConst ``width) (mkApp2 (mkConst ``mixed) seed (mkNatLit next)), next + 1))
          else valueFor given type seed next
        let some (one, after) := picked | return none
        chosen := chosen.push one
        next := after
      let (said, _, out) ← (atLeast given seed (body.replaceFVars values chosen)).run (next, 0)
      if said.isConstOf ``True then return none
      let some answer ← observing? (mkDecide said) | return none
      return some (← mkLambdaFVars #[seed] answer, out == 0)

/-- Whether `type` speaks of `code`, itself or through a definition it uses. -/
partial def speaksOf (env : Environment) (code : Name) (type : Expr) : Bool :=
  (visit type.getUsedConstants.toList {}).contains code
where
  visit : List Name → NameSet → NameSet
    | [], seen => seen
    | name :: rest, seen =>
      if seen.contains name || !ownModule env name then visit rest seen
      else
        -- Lean writes functions that call each other as one recursion, in which the others have no name.
        let uses := fun (info : ConstantInfo) => info.getUsedConstantsAsSet.toList ++ (if info matches .thmInfo _ then [] else info.all)
        -- What a `partial def` does stands beside it.
        let runs := (env.find? (Compiler.mkUnsafeRecName name)).elim [] uses
        visit ((env.find? name).elim rest fun info => uses info ++ runs ++ rest) (seen.insert name)

/-- A theorem with its statement at one input after another, or nothing when Lean has no way to decide it. -/
structure Asked where
  name : Name
  test : Option Expr
  /-- Whether the test says all that the statement says. -/
  whole : Bool

/-- What the statement says at input number `seed`: Lean's own kernel computes it. Compiled code would be faster, and gives
wrong answers for some 64-bit numbers. -/
def holdsAt (env : Environment) (test : Expr) (seed : Nat) : Option Bool :=
  match Kernel.whnf env {} (mkApp test (mkNatLit seed)) with
  | .ok (.const ``Bool.false _) => some false
  | .ok (.const ``Bool.true _) => some true
  | _ => none

/-- How many milliseconds a statement about trees gets for one input. The code as it ships takes far less than one. -/
def patience : Nat := 20000

/-- The same for code over trees and lists, which has no 64-bit number in it: it is run. Broken code that never ends does not do
what the statement says, so its time running out is a `false`. The first action starts it and the second waits for it, so that
several run side by side. -/
def endsWith (test : Nat → Bool) (seed : Nat) : IO (IO (Option Bool)) := do
  let asked ← IO.asTask (prio := .dedicated) (IO.lazyPure fun _ => test seed)
  let started ← IO.monoMsNow
  return do
    while !(← IO.hasFinished asked) do
      let waited := (← IO.monoMsNow) - started
      if waited ≥ patience then return some false
      if waited > 1 then IO.sleep 5
    return some (← IO.ofExcept asked.get)

/-- Asks every theorem at one input after another, up to number `last`. Once one is false the others have `more` inputs left
to become false too. What could not be worked out once is not asked again. -/
partial def answers (ask : Expr → Nat → IO (IO (Option Bool))) (asked : List Asked) (last : Nat := samples) (seed : Nat := 0) :
    IO (List (Name × String)) := do
  let running ← asked.mapM fun one => return (one, ← one.test.elim (pure (pure none)) (ask · seed))
  let now ← running.mapM fun (one, answer) => return (one, ← answer)
  -- A statement about no input says the same every time.
  let once := fun (one : Asked) => one.test.any fun test => !test.bindingBody!.hasLooseBVars
  let (still, done) := now.partition fun (one, answer) => answer == some true && !once one
  let last := if done.any (·.2 == some false) then min last (seed + more) else last
  let held := fun (one : Asked) => if one.whole then "true" else "undecidable"
  let done := done.map fun (one, answer) => (one.name, answer.elim "undecidable" fun yes => if yes then held one else "false")
  if still.isEmpty || seed + 1 >= last then return done ++ still.map fun (one, _) => (one.name, held one)
  return done ++ (← answers ask (still.map (·.1)) last (seed + 1))

/-- The types whose numbers compiled code gets wrong. A module of emitted IR shows no number in its types, and its instructions
hold them. -/
def wide : List Name := [``Int64, ``UInt64, ``BitVec, ``Float, ``Int, `LlvmSubset.Module]

/-- Whether the source of `code` is about trees, lists and texts: no definition of its file takes or gives a wide number. -/
def overTrees (env : Environment) (code : Name) : Bool :=
  (env.getModuleIdxFor? code).any fun index =>
    env.header.moduleData[index.toNat]!.constants.all fun info =>
      !(info matches .defnInfo _ | .opaqueInfo _) || !info.type.getUsedConstants.any wide.contains

/-- The body that Lean compiles for `name`: of a recursion, the one that calls itself. Nothing for what never runs: a proof, a type,
a match, and whatever is Lean's own. -/
def body (env : Environment) (name : Name) : MetaM (Option DefinitionVal) := do
  if !ownModule env name || isMatcherCore env name then return none
  let some info := env.find? (Compiler.mkUnsafeRecName name) <|> env.find? name | return none
  let .defnInfo info := info | return none
  let types ← forallTelescopeReducing info.type fun _ answer => return answer.isSort
  return if types then none else some info

/-- Compiles again, beside each other, every definition that `tests` run. The proof files were compiled for the shipped code. Lean
settles for each function which of its arguments the caller has to free, a broken copy may settle it differently, and a caller
that does not know frees memory twice. -/
partial def compiledAgain (tests : List Expr) : MetaM (List Expr) := do
  let env ← getEnv
  let named := fun (name : Name) => (Compiler.isUnsafeRecName? name).getD name
  let uses := fun (e : Expr) => (e.getUsedConstants.map named).toList
  let rec visit (names : List Name) (found : NameMap DefinitionVal) : MetaM (NameMap DefinitionVal) := do
    let name :: rest := names | return found
    if found.contains name then return ← visit rest found
    let some info ← body env name | visit rest found
    visit (uses info.value ++ rest) (found.insert name info)
  let found ← visit (tests.flatMap uses) {}
  let again := fun (name : Name) => `again ++ name
  let renamed := fun (e : Expr) => e.replace fun
    | .const name levels => if found.contains (named name) then some (.const (again (named name)) levels) else none
    | _ => none
  let all := found.toList.map fun (name, _) => again name
  let copies := found.toList.map fun (name, info) =>
    { info with name := again name, value := renamed info.value, safety := .unsafe, hints := .opaque, all }
  -- What a proof says of the shipped code need not hold of a broken copy, and no proof runs.
  withOptions (debug.skipKernelTC.set · true) do addAndCompile (.mutualDefnDecl copies)
  return tests.map renamed

unsafe def run (given : Array Int) (module code : Name) (sound : List String) : MetaM (List String) := do
  let env ← getEnv
  let some index := env.getModuleIdx? module | throwError "{module} is not loaded"
  unless env.contains code do throwError "{code} is not defined"
  let shown := fun (name : Name) => (privateToUserName name).toString (escape := false)
  let mut asked := []
  for name in env.header.moduleData[index.toNat]!.constNames do
    let some (.thmInfo info) := env.find? name | continue
    if sound.contains (shown name) && speaksOf env code info.type then
      let test ← computed given info.type
      asked := { name, test := test.map (·.1), whole := test.any (·.2) : Asked } :: asked
  let now ← getEnv
  let ask ← if overTrees env code then do
      let tests := asked.filterMap (·.test)
      -- A function on its own comes out of `evalExpr` in a form that cannot be called; one inside a list does not.
      let kind ← mkArrow (mkConst ``Nat) (mkConst ``Bool)
      let runs ← evalExpr (List (Nat → Bool)) (← mkAppM ``List #[kind]) (← mkListLit kind (← compiledAgain tests)) (safety := .unsafe)
      let named := tests.zip runs
      pure fun test => (named.find? (·.1 == test)).elim (fun _ => pure (pure none)) fun (_, run) => endsWith run
    else pure fun test seed => pure (pure (holdsAt now test seed))
  (← answers ask asked (if given.isEmpty then samples else ways)).mapM fun (name, answer) => do
    let statement ← ppExpr ((env.find? name).get!.type)
    let line := " ".intercalate ((statement.pretty (width := 100000)).splitOn "\n" |>.map (·.trim))
    return s!"{answer}\t{shown name}\t{line}"

/-- A signer's words as numbers: `true` is one and `false` is zero. -/
def numbers (input : String) : Option (Array Int) :=
  (input.splitOn " ").filter (· != "") |>.toArray.mapM fun word =>
    if word == "true" then some 1 else if word == "false" then some 0 else word.toInt?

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

end Breaks

/-- With `--near INPUT` the numbers of INPUT are tried in every place, and no sample. `--answer INPUT MODULE DEFINITION` says
what the definition answers. -/
unsafe def main (args : List String) : IO UInt32 := do
  let (how, input, args) := match args with
    | "--near" :: input :: rest => ("near", input, rest)
    | "--answer" :: input :: rest => ("answer", input, rest)
    | rest => ("", "", rest)
  let module :: code :: sound := args | IO.eprintln "usage: Breaks.lean [--near INPUT | --answer INPUT] <module> <definition> <theorem>..."; return 2
  let some given := Breaks.numbers input | IO.eprintln s!"{input} is no list of numbers and flags"; return 2
  if how == "near" && given.isEmpty then IO.eprintln "no input to try"; return 2
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Breaks }, { module := module.toName }] {} (loadExts := true)
  let limits := KVMap.setNat (KVMap.setNat {} `synthInstance.maxHeartbeats 0) `synthInstance.maxSize 100000
  let ctx : Core.Context := { fileName := "breaks", fileMap := default, maxHeartbeats := 0, options := limits }
  let work := if how == "answer" then return [← Breaks.answered code.toName given] else Breaks.run given module.toName code.toName sound
  let (lines, _) ← work.run'.toIO ctx { env }
  lines.forM IO.println
  (← IO.getStdout).flush
  -- Lean would wait here for a search in broken code that never ends.
  IO.Process.exit 0
