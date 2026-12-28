import Sampling
/-! [PROOF-GUARD-HOLES] Which inputs a theorem says nothing about, without saying so.

`(n < 9 ∧ n ≤ capped n) ↔ n < 9` and `(9 - n) * n ≤ (9 - n) * capped n` hold for every `n` and tell nothing about 10. No list of
such shapes is ever complete, so this one asks what the theorem does. It picks numbers of every size, from the statement itself, so
that nobody can write a theorem around them. For each one, and for each input of a function that the theorem runs on any input, it
lets the function give a wrong answer there and nowhere else. If the assumptions that the theorem lists hold, and no wrong
answer makes it false, then it has a hole there.

  LEAN_PATH=<shipped modules>:<Sampling.olean> lean --run Holes.lean <proof module> <file of the auditor's answers> <signatures.txt>
asks it of each theorem but the private ones that nobody signed, which count for nothing, and
prints `answer<TAB>theorem<TAB>definition<TAB>why` for each definition that a theorem names itself, where answer is
  holds       a wrong answer at any of the numbers makes it false, or the listed assumptions rule that number out
  hole        it stays true at one of them
  elsewhere   it runs the definition on no free input
  undecided   Lean cannot work it out -/

open Lean Meta

namespace Holes

/-- The sizes of the numbers tried: the least and the greatest of each. The last ones are for types with a sign. -/
def sizes : List (Int × Int) :=
  [(10, 99), (100, 999), (1000, 99999), (1000000, 2147483647), (1099511627776, 4611686018427387903), (-999, -10), (-4611686018427387903, -1099511627776)]

/-- How many ways of choosing the other inputs are tried for one number, and how many of those that the assumptions allow. -/
def tries : Nat := 400
def allowed : Nat := 40

/-- How many wrong answers are tried for one number, and after how many the search ends when Lean has worked out nothing. A claim
about trees has to be compiled for each, which takes a hundred times as long. -/
def answersTried (compiled : Bool) : Nat := if compiled then 40 else 4000
def patience (compiled : Bool) : Nat := if compiled then 6 else 12

/-- How long one definition may take, in milliseconds. A search that is cut short shows nothing, so its answer is `undecided`. -/
def longest : Nat := 60000

/-- What the other inputs get, beside the number itself and its neighbour. -/
def others : List Int := [0, 1, 2, 3, 64, 5, -1, 100, 9223372036854775807, -9223372036854775808]

/-- One number of each size, a different one for each statement. -/
def points (seed : Nat) (signed : Bool) : List Int :=
  (if signed then sizes else sizes.filter (·.1 > 0)).zipIdx.map fun ((least, greatest), i) =>
    least + Int.ofNat ((Breaks.mixed seed (2 * i) * 4294967296 + Breaks.mixed seed (2 * i + 1)) % (greatest - least + 1).toNat)

/-- The claims of a statement: each part of an `∧` with everything assumed for it, and each definition of the proof files in the
place of its name when it leads to `code`. -/
partial def claims (expands : Name → Bool) (statement : Expr) : MetaM (List Expr) := forallTelescope statement fun inputs claim => do
  if claim.isAppOfArity ``And 2 then
    let parts := (← claims expands claim.appFn!.appArg!) ++ (← claims expands claim.appArg!)
    return ← parts.mapM (mkForallFVars inputs ·)
  if claim.getAppFn.constName?.any expands then
    if let some opened ← delta? claim then return ← (← claims expands opened.headBeta).mapM (mkForallFVars inputs ·)
  return [← mkForallFVars inputs claim]

/-- The places of `type` that take one number or one other value each, by their types. A record has one for each field. -/
partial def slots (type : Expr) : MetaM (List Expr) := do
  let some (_, fields) ← Breaks.recordOf type | return [type]
  return (← fields.toList.mapM slots).flatten

/-- Whether values of this type are numbers or flags. The others are sampled. -/
def isNumber (type : Expr) : Bool :=
  [``Nat, ``Int, ``Int64, ``UInt64, ``UInt32, ``BitVec, ``Bool, ``Float].any (type.getAppFn.isConstOf ·)

def hasSign (type : Expr) : Bool := [``Int, ``Int64, ``BitVec, ``Float].any (type.getAppFn.isConstOf ·)

/-- The value of `type` whose places get `numbers`, and the numbers left. -/
partial def value (type : Expr) (numbers : List Int) : MetaM (Expr × List Int) := do
  if let some (made, fields) ← Breaks.recordOf type then
    let (values, numbers) ← fields.foldlM (init := (#[], numbers)) fun (values, numbers) field => do
      let (one, numbers) ← value field numbers
      return (values.push one, numbers)
    return (mkAppN (mkConst made) values, numbers)
  let number :: numbers := numbers | throwError "too few numbers"
  Breaks.sampleOwn type
  if isNumber type then return (← mkAppOptM ``Breaks.Sampled.near #[some type, none, some (toExpr number)], numbers)
  return (← mkAppOptM ``Breaks.Sampled.pick #[some type, none, some (toExpr number.natAbs)], numbers)

/-- `e` with `answer` in the place of every run of `code` on `arguments`, from the inside out: what `e` is when the function is wrong
for these arguments and right for all others. -/
partial def wrongAt (env : Environment) (code : Name) (arguments : Array Expr) (answer e : Expr) : Expr := e.replace fun part => do
  guard (part.isAppOfArity code arguments.size && !part.hasLooseBVars)
  let given := part.getAppArgs.map (wrongAt env code arguments answer)
  let same := (given.zip arguments).all fun (one, other) => (Kernel.isDefEq env {} one other).toOption == some true
  return if same then answer else mkAppN part.getAppFn given

/-- How much Lean may do for one claim, in small allocations. A list of 10^18 cells ends no run. -/
def effort : USize := 200000

/-- What Lean works out of a claim without inputs: whether it holds. The kernel adds up its effort for each thread and never starts
again, so each claim gets a thread of its own. On a shared one, every claim after the first few thousand would be undecided. -/
unsafe def holds (compiled : Bool) (claim : Expr) : MetaM (Option Bool) := do
  let some test ← observing? (mkDecide claim) | return none
  if compiled then return ← observing? (evalExpr Bool (mkConst ``Bool) test (safety := .unsafe))
  let env := (← getEnv).toKernelEnv
  -- With the claim on the left, the kernel works it out before it compares.
  let isTrue := fun (one : Expr) => env.addDeclCore effort (.thmDecl { name := `Holes.answer, levelParams := [], type := mkApp3 (mkConst ``Eq [1]) (mkConst ``Bool) one (mkConst ``Bool.true), value := mkApp2 (mkConst ``Eq.refl [1]) (mkConst ``Bool) one }) none
  let said := Task.spawn (prio := .dedicated) fun _ => match isTrue test with
    | .ok _ => some true
    | .error (.declTypeMismatch ..) => if (isTrue (mkApp (mkConst ``Bool.not) test)).toOption.isSome then some false else none
    | _ => none
  return said.get

/-- What one wrong answer shows. -/
inductive Seen where
  /-- The claim is false, though all it assumes holds. -/
  | caught
  /-- The claim never runs the function there. -/
  | unreached
  /-- The claim lists an assumption that does not hold. -/
  | ruledOut
  | unknown
  /-- The claim stays true, and all it assumes holds. -/
  | open
  deriving BEq, Ord

/-- The worse one for the theorem. -/
def Seen.or (one other : Seen) : Seen := if (compare one other).isLT then other else one

unsafe def says (compiled : Bool) (assumed : List Expr) (claim : Expr) : MetaM Seen := do
  for one in assumed do
    match ← holds compiled one with
    | some true => pure ()
    | some false => return .ruledOut
    | none => return .unknown
  let (least, _, out) ← (Breaks.atLeast #[] (mkNatLit 7) claim).run (0, 0)
  match ← holds compiled least with
  | some false => return .caught
  | some true => return if out == 0 then .open else .unknown
  | none => return .unknown

/-- Everything of `type` in the claim that holds no variable, and the numbers written there. -/
def inClaim (type claim : Expr) : MetaM (List Expr × List Int) := do
  let found ← IO.mkRef ([], [])
  Meta.forEachExpr' claim fun part => do
    if let .lit (.natVal n) := part then found.modify fun (parts, numbers) => (parts, Int.ofNat n :: numbers)
    if !part.hasFVar && (← observing? (inferType part)) == some type then found.modify fun (parts, numbers) => (part :: parts, numbers)
    return true
  let (parts, numbers) ← found.get
  return (parts.eraseDups.take 16, numbers.eraseDups.take 8)

/-- `right` with one of its parts changed: the next number, another number of `numbers`, or the other flag. -/
partial def nearby (right : Expr) (numbers : List Int) : MetaM (List Expr) := do
  let type ← whnfR (← inferType right)
  if let some (made, fields) ← Breaks.recordOf type then
    let parts := fields.mapIdx fun i _ => Expr.proj type.constName! i right
    let changed ← parts.toList.zipIdx.mapM fun (part, i) => return (← nearby part numbers).map fun one => mkAppN (mkConst made) (parts.set! i one)
    return changed.flatten
  if type.isAppOfArity ``Prod 2 then
    let (first, second) := (← mkAppM ``Prod.fst #[right], ← mkAppM ``Prod.snd #[right])
    let firsts ← (← nearby first numbers).mapM fun one => mkAppM ``Prod.mk #[one, second]
    return firsts ++ (← (← nearby second numbers).mapM fun one => mkAppM ``Prod.mk #[first, one])
  if type.isConstOf ``Bool then return [← mkAppM ``Bool.not #[right]]
  unless isNumber type do return []
  let near := fun (n : Int) => observing? (mkAppOptM ``Breaks.Sampled.near #[some type, none, some (toExpr n)])
  let next ← (← near 1).bindM fun one => observing? (mkAppM ``HAdd.hAdd #[right, one])
  return next.toList ++ (← numbers.filterMapM near)

/-- Wrong answers where `right` is the right one: next to it, at the ends of its type, whatever the claim itself speaks of, and
samples. -/
def wrongAnswers (right claim : Expr) (point : Int) : MetaM (List Expr) := do
  let type ← inferType right
  if (← whnfR type).isConstOf ``Bool then return [← mkAppM ``Bool.not #[right]]
  Breaks.sampleOwn type
  let env ← getEnv
  let (there, numbers) ← inClaim type claim
  let near ← nearby right ([9223372036854775807, -9223372036854775808, 0, 1, -1, 2, point] ++ numbers)
  let picks ← (List.range 12).filterMapM fun i => observing? (mkAppOptM ``Breaks.Sampled.pick #[some type, none, some (mkNatLit (Breaks.mixed point.natAbs i))])
  return (near ++ there ++ picks).eraseDups.filter fun one => (Kernel.isDefEq env {} one right).toOption != some true

/-- One place of one input of a function that a claim runs. -/
structure Target where
  claim : Expr
  /-- What the function gets, each as a function of the values that the claim takes. -/
  run : Array Expr
  parameter : Nat
  /-- The value of the claim that is this input. Nothing when the claim works the input out from its values. -/
  same : Option Nat
  slot : Nat
  type : Expr
  deriving Inhabited

/-- What a claim takes: its values, its assumptions, and the rest. Nothing when the rest speaks of a proof. -/
def opened (claim : Expr) (action : Array Expr → List Expr → Expr → MetaM α) : MetaM (Option α) :=
  forallTelescope claim fun inputs rest => do
    let proofs ← inputs.filterM fun input => do isProp (← inferType input)
    let values := inputs.filter (!proofs.contains ·)
    let assumed ← proofs.toList.mapM (inferType ·)
    if (rest :: assumed).any (·.hasAnyFVar fun id => proofs.any (·.fvarId! == id)) then return none
    some <$> action values assumed rest

/-- The places of one run of `code`. A constant is no place: anybody sees that the claim speaks of nothing else. The width of a word
is none either, nor is what other shipped code answers: the function gets nothing else from there. -/
def places (ships : Name → Bool) (claim : Expr) (values run : Array Expr) : MetaM (List Target) := do
  let run' ← run.mapM (mkLambdaFVars values ·)
  let found ← run.toList.zipIdx.mapM fun (one, parameter) => do
    let type ← inferType one
    if !one.hasFVar || one.getAppFn.constName?.any ships || (← isSort type) then return []
    if ← Breaks.isWidth values ((values.idxOf? one).getD values.size) then return []
    if let some i := values.idxOf? one then
      return (← slots type).zipIdx.map fun (type, slot) => ({ claim, run := run', parameter, same := some i, slot, type } : Target)
    return if isNumber type && !type.isConstOf ``Bool then [{ claim, run := run', parameter, same := none, slot := 0, type }] else []
  return found.flatten
where isSort (type : Expr) : MetaM Bool := return (← whnfR type).isSort

def targets (ships : Name → Bool) (code : Name) (claim : Expr) : MetaM (List Target) := do
  let arity := (← getConstInfo code).type.getForallBinderNames.length
  let found ← opened claim fun values assumed rest => do
    let runs ← IO.mkRef []
    for part in rest :: assumed do
      Meta.forEachExpr' part fun one => do
        if arity > 0 && one.isAppOfArity code arity && !one.hasAnyFVar (fun id => !values.any (·.fvarId! == id)) then runs.modify (one.getAppArgs :: ·)
        return true
    (← runs.get).eraseDups.flatMapM fun run => places ships claim values run
  return found.getD []

/-- What the other places get in try number `at_`: the point itself, all the same, then mixtures, every second one of only the
point and one other number, since most assumptions want numbers that agree. -/
def other (point : Int) (at_ place : Nat) : Int :=
  if at_ == 0 then point else if at_ < 4 then others[at_ - 1]!
  else if at_ % 2 == 0 then [point, others[at_ / 2 % others.length]!][Breaks.mixed at_ place / 65536 % 2]!
  else ([point, point + 1] ++ others)[Breaks.mixed at_ place / 65536 % (others.length + 2)]!

/-- The values of a claim in try number `at_`, with `point` at the place of the target, or in one of the values it is worked out
from. A width is one that programs have. -/
def chosen (target : Target) (values : Array Expr) (point : Int) (at_ : Nat) : MetaM (Array Expr) := do
  let from_ := (List.range values.size).filter fun i => (target.run[target.parameter]!.beta values).containsFVar values[i]!.fvarId!
  let mut found := #[]
  for (one, i) in values.zipIdx do
    let type := (← inferType one).replaceFVars (values.extract 0 found.size) found
    if ← Breaks.isWidth values i then found := found.push (mkNatLit (Breaks.width at_)); continue
    let there := fun slot => match target.same with
      | some at_ => at_ == i && slot == target.slot
      | none => from_[at_ % from_.length]? == some i
    let numbers := (← slots type).zipIdx.map fun (_, slot) =>
      if there slot then point else other (if target.same.isSome then point else 1) at_ (16 * i + slot)
    found := found.push (← value type numbers).1
  return found

/-- The number that `one` holds, as an `Int`. -/
def asInt (one type : Expr) : MetaM Expr := do
  match type.getAppFn.constName? with
  | some ``Int => return one
  | some ``Nat => mkAppM ``Int.ofNat #[one]
  | some ``UInt64 => mkAppM ``Int.ofNat #[← mkAppM ``UInt64.toNat #[one]]
  | some ``UInt32 => mkAppM ``Int.ofNat #[← mkAppM ``UInt32.toNat #[one]]
  | some ``Int64 => mkAppM ``Int64.toInt #[one]
  | some ``BitVec => mkAppM ``BitVec.toInt #[one]
  | _ => throwError "no number"

/-- Whether an input that the claim works out is a number of the size of `point`. -/
unsafe def reaches (target : Target) (numbers : Array Expr) (point : Int) : MetaM Bool := do
  if target.same.isSome then return true
  let some (least, greatest) := sizes.find? fun (least, greatest) => least ≤ point && point ≤ greatest | return true
  let some there ← observing? do asInt (target.run[target.parameter]!.beta numbers) target.type | return true
  let inside ← mkAppM ``And #[← mkAppM ``LE.le #[toExpr least, there], ← mkAppM ``LE.le #[there, toExpr greatest]]
  return (← holds false inside) == some true

/-- Whether an assumption about the target's value alone does not hold there. Then no choice of the other inputs helps, and trying
them all takes seconds. -/
unsafe def neverThere (target : Target) (values : Array Expr) (assumed : List Expr) (point : Int) : MetaM Bool := do
  let some at_ := target.same | return false
  let some one := values[at_]? | return false
  let (there, _) ← value (← inferType one) [point]
  let alone := (assumed.flatMap parts).filter fun part => part.containsFVar one.fvarId! && !part.hasAnyFVar (· != one.fvarId!)
  alone.anyM fun part => return (← holds false (part.replaceFVar one there)) == some false
where parts (e : Expr) : List Expr := if e.isAppOfArity ``And 2 then parts e.appFn!.appArg! ++ parts e.appArg! else [e]

/-- What the target shows at `point`: whether some wrong answer there makes its claim false. Nothing Lean can work out in the first
tries ends the search. -/
unsafe def seen (compiled : Bool) (code : Name) (target : Target) (point : Int) (stop : Nat) : MetaM Seen := do
  let found ← opened target.claim fun values assumed rest => do
    let speaksOf := fun (one : Expr) => (one.find? (·.isConstOf code)).isSome
    if isNumber target.type && target.slot == 0 then
      if (← observing? (neverThere target values (assumed.filter (!speaksOf ·)) point)) == some true then return .ruledOut
    let mut worst := none
    let mut tried := 0
    let mut answered := 0
    for at_ in List.range tries do
      if tried ≥ allowed || answered ≥ answersTried compiled || (answered ≥ patience compiled && worst == some .unknown) then break
      let numbers ← chosen target values point at_
      if (← IO.monoMsNow) > stop then return .unknown
      unless ← reaches target numbers point do continue
      let put := fun (e : Expr) => (e.replaceFVars values numbers).headBeta
      let run := target.run.map (·.beta numbers)
      let before ← (assumed.filter fun one => !speaksOf one).mapM fun one => holds compiled (put one)
      if before.contains (some false) then worst := worst.or (some .ruledOut); continue
      tried := tried + 1
      for answer in ← wrongAnswers (mkAppN (← mkConstWithLevelParams code) run) (put rest) point do
        if (← IO.monoMsNow) > stop then return .unknown
        let env ← getEnv
        let now ← says compiled (assumed.map fun one => wrongAt env code run answer (put one)) (wrongAt env code run answer (put rest))
        if now == .caught then return .caught
        worst := some ((worst.getD .ruledOut).or now)
        answered := answered + 1
        if answered ≥ answersTried compiled then break
    return worst.getD .unreached
  return found.getD .unknown

/-- `answer<TAB>why` for one theorem and one definition that it names. -/
unsafe def asked (expands ships : Name → Bool) (code : Name) (statement : Expr) : MetaM String := do
  let compiled := Breaks.overTrees (← getEnv) code
  Breaks.sampleSource code
  let spelled := fun claim => do Core.betaReduce (← deltaExpand claim expands)
  let all ← (← (← claims expands statement).mapM spelled).flatMapM (targets ships code)
  if all.isEmpty then return "elsewhere\tit runs it on no input of its own"
  let stop := (← IO.monoMsNow) + longest
  let mut unknown := none
  for place in (all.map fun one => (one.parameter, one.slot)).eraseDups do
    let mine := all.filter fun one => (one.parameter, one.slot) == place
    let type := (mine.head!).type
    let numbers := if type.isConstOf ``Bool then [1, 0] else (points (hash (toString statement)).toNat (hasSign type)).take (if isNumber type then sizes.length else 2)
    for point in numbers do
      let mut worst := none
      for target in mine do
        if worst == some .caught then break
        let now ← seen compiled code target point stop
        worst := some (if now == .caught then now else (worst.getD now).or now)
      let where_ := s!"input {place.1 + 1}{if place.2 == 0 then "" else s!", part {place.2 + 1},"} is {if isNumber type then toString point else s!"sample {point}"}"
      if worst == some .open then return s!"hole\tno wrong answer makes it false where {where_}"
      if worst == some .unreached then return s!"hole\tit never runs it where {where_}, or any number of that size"
      -- Larger numbers only make it harder to work out.
      if worst == some .unknown then unknown := some where_; break
  return match unknown with
    | some where_ => s!"undecided\tLean cannot work out in time what it says where {where_}"
    | none => "holds\t"

/-- A definition that is written in a proof file, and is a predicate or leads to the code. -/
def expandable (env : Environment) (proofs : List Name) (code : List Name) (name : Name) : Bool :=
  !code.contains name && Breaks.spelled env name || (env.getModuleIdxFor? name).any (proofs.contains env.header.moduleNames[·.toNat]!) && !code.contains name &&
    (env.find? name).any (· matches .defnInfo _) && code.any fun one => Breaks.speaksOf env one (mkConst name)

end Holes

unsafe def main (args : List String) : IO UInt32 := do
  let [module, answers, signatures] := args | IO.eprintln "usage: Holes.lean <proof module> <file of the auditor's answers> <signatures.txt>"; return 2
  let signed := (← IO.FS.lines signatures).map fun line => ((line.splitOn " | ").head!.splitOn "#").getLast!
  let lines := (← IO.FS.lines answers).toList.map (·.splitOn "\t")
  let about := lines.filterMap fun line => if line.head! == "about" then some (line[1]!, line.drop 2) else none
  let shipped := (lines.filterMap fun line => if line.head! == "shipped" then some (line.drop 1) else none).flatten.map (·.toName)
  initSearchPath (← findSysroot)
  enableInitializersExecution
  let env ← importModules #[{ module := `Sampling }, { module := module.toName }] {} (loadExts := true)
  let limits := KVMap.setNat (KVMap.setNat {} `synthInstance.maxHeartbeats 0) `synthInstance.maxSize 100000
  let ctx : Core.Context := { fileName := "holes", fileMap := default, maxHeartbeats := 0, options := limits }
  let some index := env.getModuleIdx? module.toName | IO.eprintln s!"{module} is not loaded"; return 2
  let shown := fun (name : Name) => (privateToUserName name).toString (escape := false)
  let ships := fun name => (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]!
  let theirs := env.header.moduleNames.toList.filter fun name => !shipped.contains name && ![`Init, `Std, `Lean, `Sampling].any (·.isPrefixOf name)
  for name in env.header.moduleData[index.toNat]!.constNames do
    let some (.thmInfo info) := env.find? name | continue
    if isPrivateName name && !signed.contains (shown name) then continue
    let some (_, codes) := about.find? (·.1 == shown name) | continue
    let named := codes.filterMap fun code => env.header.moduleData.toList.flatMap (·.constNames.toList) |>.find? (shown · == code)
    for code in named do
      unless !env.isProjectionFn code && (env.find? code).any (fun info => info matches .defnInfo _ | .opaqueInfo _) do continue
      let expands := Holes.expandable env theirs named
      unless (info.type.getUsedConstants ++ (info.type.getUsedConstants.filter expands).flatMap fun one => ((env.find? one).bind (·.value?)).elim #[] (·.getUsedConstants)).contains code do continue
      let (said, _) ← (do try Holes.asked expands ships code info.type catch _ => return "undecided\tLean cannot make inputs for it" : MetaM String).run'.toIO ctx { env }
      IO.println s!"{said.splitOn "\t" |>.head!}\t{shown name}\t{shown code}\t{said.splitOn "\t" |>.getLast!}"
      (← IO.getStdout).flush
  IO.Process.exit 0
