import Sampling
import Std.Tactic.BVDecide
/-! [PROOF-GUARD-MIXES] The useless copies of a shipped definition that `Breaks.lean` tries: one that always gives the same answer, hands
back what it was given, or never asks one of its conditions. -/

open Lean Meta

namespace Breaks

/-- The numbers that every useless function answers with. -/
def junk : List Int := [0, 1, -1, 2147483647]

/-- The numbers and texts that some code or a statement writes, worked out where it writes a sum of them. -/
structure Written where
  numbers : List Int := []
  texts : List String := []

/-- The number that a closed term stands for. -/
def worth (term : Expr) : MetaM (Option Int) := do
  let some type ← observing? (inferType term) | return none
  let whole ← match (← whnfR type).getAppFn.constName? with
    | some ``Int => pure (some term)
    | some ``Nat => some <$> mkAppM ``Int.ofNat #[term]
    | some ``Int64 => some <$> mkAppM ``Int64.toInt #[term]
    | some ``BitVec => some <$> mkAppM ``BitVec.toInt #[term]
    | some ``UInt64 => some <$> mkAppM ``Int.ofNat #[← mkAppM ``UInt64.toNat #[term]]
    | some ``UInt32 => some <$> mkAppM ``Int.ofNat #[← mkAppM ``UInt32.toNat #[term]]
    | _ => pure none
  let some whole := whole | return none
  let env ← getEnv
  let natural := fun (one : Expr) => match (Kernel.whnf env {} one).toOption with
    | some (.lit (.natVal number)) => some number
    | some (.const ``Nat.zero _) => some 0
    | _ => none
  match (Kernel.whnf env {} whole).toOption with
  | some (.app (.const ``Int.ofNat _) one) => return (natural one).map Int.ofNat
  | some (.app (.const ``Int.negSucc _) one) => return (natural one).map Int.negSucc
  | _ => return none

/-- What `term` writes, and what the definitions of `shipped` that it calls write. -/
partial def writes (shipped : List Name) (term : Expr) : StateRefT (NameSet × Written) MetaM Unit := do
  if let .lit (.strVal text) := term then return ← modify fun state => (state.1, { state.2 with texts := text :: state.2.texts })
  match term with
  | .mdata _ inner => writes shipped inner
  | .lam name type body info | .forallE name type body info =>
    if term.isForall && !body.hasLooseBVars then writes shipped type
    withLocalDecl name info type fun one => writes shipped (body.instantiate1 one)
  | .letE _ _ value body _ => writes shipped value; writes shipped (body.instantiate1 value)
  | .proj _ _ inner => writes shipped inner
  | _ =>
    if !term.hasFVar then
      if let some number ← worth term then modify fun state => (state.1, { state.2 with numbers := number :: state.2.numbers })
    let head := term.getAppFn
    if let .const name _ := head then
      if name == ``OfNat.ofNat then return
      let env ← getEnv
      let theirs := (env.getModuleIdxFor? name).any fun index => shipped.contains env.header.moduleNames[index.toNat]!
      if (theirs || isMatcherCore env name) && !(← get).1.contains name then
        modify fun state => (state.1.insert name, state.2)
        if let some value := (env.find? name).bind (·.value?) then writes shipped value
    else if term.isApp then writes shipped head
    let kinds := (← getFunInfoNArgs head term.getAppNumArgs).paramInfo
    -- The width of a word and the type of a sum are no answers, and neither is the number of a register or a block.
    let numbered := head.constName?.any (`LlvmSubset).isPrefixOf
    for (one, at_) in term.getAppArgs.zipIdx do
      if kinds[at_]?.all (·.isExplicit) && !(numbered && (← inferType one).isConstOf ``Nat) then writes shipped one

/-- [PROOF-GUARD-MIXES] What a useless copy of `code` may answer beside `junk`: every number and text in its body, in the shipped
definitions that it calls and in the statement. An error code is one of those, and `right, or refused` holds of code that always
refuses. -/
def writtenFor (shipped : List Name) (statement code : Expr) : MetaM Written := do
  let (_, _, found) ← (do writes shipped code; writes shipped statement).run ({}, {})
  return { numbers := (junk ++ found.numbers.reverse).eraseDups, texts := ("" :: found.texts.reverse).eraseDups }

/-- Mix number `mix`: which stand-in each definition gets, or none where it stays as it ships. -/
def digits (sizes : List Nat) (mix : Nat) : List Nat := (sizes.foldl (fun (found, left) size => (left % size :: found, left / size)) ([], mix)).1.reverse

/-- How many mixes of the fields of a record are tried, and how many ways through the branches of a definition. -/
def pairs : Nat := 256

/-- What a useless function with this type can answer, as Lean terms: a constant of each kind. -/
partial def constants (known : Written) (type : Expr) : MetaM (List Expr) := do
  let type ← whnfR type
  if type.isConstOf ``Bool then return [mkConst ``Bool.false, mkConst ``Bool.true]
  if type.isConstOf ``String then return known.texts.map toExpr
  if type.isAppOfArity ``List 1 then return [← mkListLit type.appArg! []]
  if type.isAppOfArity ``Option 1 then
    return (← mkAppOptM ``Option.none #[some type.appArg!]) :: (← (← constants known type.appArg!).mapM fun one => mkAppM ``Option.some #[one])
  if type.isAppOfArity ``Prod 2 then
    return ← (← constants known type.appFn!.appArg!).flatMapM fun one => do (← constants known type.appArg!).mapM fun other => mkAppM ``Prod.mk #[one, other]
  if let .forallE name taken answer info := type then return (← constants known answer).map (Expr.lam name taken · info)
  if let some (made, fields) ← recordOf type then
    let all ← fields.mapM (constants known)
    let most := all.foldl (fun most one => max most one.length) 0
    if all.any (·.isEmpty) then return []
    -- `{ code := -2, value := 0 }` may be what a refusal looks like, so the fields get every mix when those are few.
    let count := all.foldl (· * ·.length) 1
    let row := fun (at_ : Nat) => if count ≤ pairs then digits (all.toList.map (·.length)) at_ else all.toList.map (at_ % ·.length)
    return (List.range (if count ≤ pairs then count else most)).map fun at_ => mkAppN (mkConst made) (all.zipWith (fun one i => one[i]!) (row at_).toArray)
  if let some (.inductInfo info) := type.constName?.bind (← getEnv).find? then
    if ownModule (← getEnv) info.name then return ← info.ctors.filterMapM fun made => return if (← getConstInfo made).type.isForall then none else some (mkConst made)
  known.numbers.filterMapM fun number => observing? (mkAppOptM ``Sampled.near #[some type, none, some (toExpr number)])

/-- What each side of `term` answers when it is an `if` or a `match`, whatever its condition says. What a side of a `match` binds is
nothing then, and the proof that a side gets is taken on trust: no answer depends on it. -/
def sides (term : Expr) : MetaM (Option (List Expr)) := do
  let args := term.getAppArgs
  let taken := fun (size : Nat) (all : List Expr) => some (all.map fun one => (mkAppN one (args.extract size args.size)).headBeta)
  if (term.isAppOf ``ite || term.isAppOf ``dite) && args.size ≥ 5 then
    let held := fun (claim : Expr) => mkApp (mkConst ``lcProof) claim
    return taken 5 (if term.isAppOf ``ite then [args[3]!, args[4]!]
      else [(mkApp args[3]! (held args[1]!)).headBeta, (mkApp args[4]! (held (mkApp (mkConst ``Not) args[1]!))).headBeta])
  if term.isAppOf ``cond && args.size ≥ 4 then return taken 4 [args[2]!, args[3]!]
  let some info ← term.getAppFn.constName?.bindM getMatcherInfo? | return none
  if args.size < info.arity then return none
  let first := info.numParams + 1 + info.numDiscrs
  return taken info.arity (← (args.extract first info.arity).toList.mapM fun side => do
    let mut side := side
    while side.isLambda do side := side.bindingBody!.instantiate1 (← nothing side.bindingDomain!)
    return side)
where
  nothing (type : Expr) : MetaM Expr := do
    if type.isConstOf ``Unit then return mkConst ``Unit.unit
    if type.isAppOf ``Eq then return mkApp (mkConst ``lcProof) type
    sampleOwn type
    mkAppOptM ``Sampled.near #[some type, none, some (toExpr (0 : Int))]

/-- `term` with one of its branches taking one side whatever its condition says, in each way there is. A branch that stands in it more
than once does so everywhere, since Lean writes a condition twice: as what it says and as how to decide it. -/
def oneWay (term : Expr) : MetaM (List Expr) := do
  let found ← IO.mkRef #[]
  term.forEach fun part => do
    if part.isApp then if let some ways ← sides part then found.modify (·.push (part, ways))
  let all := (← found.get).toList.flatMap fun (part, ways) => ways.map fun way => term.replace fun one => if one == part then some way else none
  if all.length > pairs then throwError "too many branches in the code" else return all

/-- What `term` can end with: each side of its last `if` or `match`, and of the ones in that. -/
partial def ends (term : Expr) : MetaM (List Expr) := do
  if let .lam name type body info := term then
    return ← withLocalDecl name info type fun one => do (← ends (body.instantiate1 one)).mapM (mkLambdaFVars #[one])
  let some ways ← sides term | return [term]
  return (← ways.mapM ends).flatten

/-- [PROOF-GUARD-MIXES] The copies of `code` that take one side of an `if` or a `match` whatever its condition says, and those that
always end in the same place, such as the one that always refuses. The shipped definitions that it calls are part of it. -/
def oneSided (shipped : List Name) (code : Expr) : MetaM (List (String × Expr)) := do
  let env ← getEnv
  let mut body := (← getConstInfo code.constName!).value!
  for _ in [0:8] do
    let calls := fun name => (env.getModuleIdxFor? name).any (fun at_ => shipped.contains env.header.moduleNames[at_.toNat]!) && !isMatcherCore env name &&
      (env.find? name).any fun info => info matches .defnInfo _ && !(info.value!.getUsedConstants.any fun one => one == ``WellFounded.fix || one.getString! == "brecOn")
    body ← Core.betaReduce (← deltaExpand body calls)
  -- A condition that asks nothing about the input, such as `4294967296 = 0`, has one side only.
  body ← transform (← zetaReduce body) (post := fun part => do
    let args := part.getAppArgs
    if !(part.isAppOf ``ite || part.isAppOf ``dite) || args.size < 5 || args[1]!.hasFVar then return .done part
    let .ok held := Kernel.whnf env {} args[2]! | return .done part
    let side := if held.isAppOf ``Decidable.isTrue then args[3]! else if held.isAppOf ``Decidable.isFalse then args[4]! else part
    if side == part then return .done part
    return .done (mkAppN (if part.isAppOf ``dite then mkApp side held.appArg! else side) (args.extract 5 args.size)).headBeta)
  let single ← oneWay body
  if single.isEmpty then return []
  let all := single ++ (← ends body)
  return all.zipIdx.map fun (one, i) => (s!"one side of its branches, {i + 1}", one)

/-- How many inputs of its own a definition is asked about, for answers that a useless copy may always give. -/
def asks : Nat := 24

/-- What `code` answers to each of those inputs, always. An error code that it works out is one of these. -/
def ownAnswers (code : Expr) : MetaM (List (String × Expr)) := do
  let type ← inferType code
  sampleOwn type
  (List.range asks).mapM fun seed => forallTelescope type fun parameters _ => do
    let mut given := #[]
    for one in parameters do
      let some (value, _) ← valueFor #[] ((← inferType one).replaceFVars (parameters.extract 0 given.size) given) (mkNatLit seed) given.size
        | throwError "Lean has no input for {code}"
      given := given.push value
    -- Worked out where it is a number or a choice, so that two answers that are the same look the same.
    let said := mkAppN code given
    let short ← if let some number ← worth said then mkAppOptM ``Sampled.near #[some (← inferType said), none, some (toExpr number)]
      else match Kernel.whnf (← getEnv) {} said with
        | .ok (.const name levels) => pure (.const name levels)
        | _ => pure said
    return (s!"its answer to sample {seed}", ← mkLambdaFVars parameters short)

/-- The useless stand-ins for one definition. -/
structure Ways where
  /-- Each with its name. -/
  all : List (String × Expr)
  /-- How many of them, from the first, are constants and inputs. The others are taken from the code itself. -/
  plain : Nat
  /-- Which of them is its answer to each sample. -/
  answers : List Nat := []

/-- Every useless stand-in for the definition `code`, with its name: it answers a constant, hands back what it was given, takes one side
of its branches, or always gives an answer that the code gives once. One that is what ships is none. A name for a value can only be
nothing: a theorem that holds for more than one limit is no worse for it. -/
def standIns (shipped : List Name) (known : Written) (code : Expr) : MetaM Ways := do
  let env ← getEnv
  let same := fun (one other : Expr) => (Kernel.isDefEq env {} one other).toOption == some true
  -- What the code itself says is compared as it is written: nobody knows how long Lean takes to work out a division of any two words.
  let kept := fun (all : List (String × Expr)) (one : String × Expr) => if all.any (·.2 == one.2) then all else all ++ [one]
  let plain ← forallTelescope (← inferType code) fun parameters answer => do
    let given ← parameters.toList.filterM fun one => do isDefEq (← inferType one) answer
    -- Two numbers can be one word.
    let fixed := (← constants known answer).foldl (init := []) fun kept one => if kept.any (same · one) then kept else kept ++ [one]
    let all ← ((if parameters.isEmpty then fixed.take 1 else fixed) ++ given).mapM fun one => return (" ".intercalate ((((toString (← ppExpr one)).replace "Breaks.Sampled.near " "").splitOn "\n").map (·.trim)), ← mkLambdaFVars parameters one)
    return all.filter fun (_, one) => !same one code
  if !(← inferType code).isForall then return { all := plain, plain := plain.length }
  let sided := (← oneSided shipped code).foldl kept plain
  let answers ← ownAnswers code
  let all := answers.foldl kept sided
  return { all, plain := plain.length, answers := answers.map fun (_, one) => all.findIdx (·.2 == one) }

/-- Whether Lean can show that `copy` answers what `code` answers, whatever it is given. Such a copy is no broken one: code may ask
something that changes nothing, as whether a divisor is -1 before it takes a remainder in words that wrap. -/
def answersTheSame (shipped : List Name) (code copy : Expr) : MetaM Bool := do
  let env ← getEnv
  let ours := fun name => (env.getModuleIdxFor? name).any (fun at_ => shipped.contains env.header.moduleNames[at_.toNat]!) && (env.find? name).any (· matches .defnInfo _)
  let names := " ".intercalate ((code.constName! :: copy.getUsedConstants.toList).eraseDups.filter ours |>.map fun name => s!"_root_.{name}")
  let steps := s!"(repeat' (apply funext; intro)) <;> (unfold {names}) <;> (repeat' split) <;> first | rfl | (simp_all only [beq_iff_eq]; done) | (simp_all only [beq_iff_eq]; bv_decide)"
  let .ok tactic := Parser.runParserCategory env `tactic steps | return false
  let claim ← mkEq copy code
  let goal ← mkFreshExprMVar claim
  try
    let (open_, _) ← Elab.runTactic goal.mvarId! tactic
    let proof ← instantiateMVars goal
    if !open_.isEmpty || proof.hasSorry || proof.hasExprMVar then return false
    -- The kernel has the last word.
    addDecl (.thmDecl { name := ← mkFreshUserName `Breaks.theSame, levelParams := [], type := claim, value := proof })
    return true
  catch _ => return false

end Breaks
