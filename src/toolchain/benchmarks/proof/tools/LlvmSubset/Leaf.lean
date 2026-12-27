/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-LEAF] Running a function that calls nothing, as each decision rule of
   the C runtime does, and the rules that step through its code one instruction
   at a time. A register may hold a word that still names a theorem's own
   variables, so a proof is a chain of small steps, and no kernel has to run the
   function again for every combination of inputs. -/
import LlvmSubset.Steps
import LlvmSubset.Tactic
namespace LlvmSubset

/-- What a function that calls nothing can call. -/
def noCalls : CallFn := fun _ _ => fault .noFunction

/-- Run function `index` of `m`, which calls nothing, on `args`; its return value. -/
def runLeaf (m : Module) (index : Nat) (args : List Val) : Except Fault Val :=
  match m.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    (runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args) St.empty).map (·.1)
  | _ => .error .noFunction

/-- A C `bool` argument. -/
def flag (b : Bool) : Val := .int (if b then 1 else 0)

theorem and_flags (a b : Bool) : binary .and 1 (flag a) (flag b) = .ok (flag (a && b)) := by
  cases a <;> cases b <;> kernel_rfl

theorem or_flags (a b : Bool) : binary .or 1 (flag a) (flag b) = .ok (flag (a || b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- A function of one block answers what its return names once its instructions have run. -/
theorem runLeaf_returns {m : Module} {index : Nat} {args : List Val} {entry : Block} {rest : List Block}
    {env : Env} {st : St} {v : Val} (found : m.funcs[index]? = some ⟨entry :: rest⟩)
    (ran : execBody noCalls 4 entry.body (entry.params.zip args) St.empty = .ok (env, st))
    (left : leave ⟨entry :: rest⟩ env entry.term = .ok (.inl v)) : runLeaf m index args = .ok v := by
  unfold runLeaf
  rw [found]
  dsimp only
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

/-- `r` leaves `v` in the register it is bound to: its answer, or poison where a
    promise is broken ([IR-LEAN-POISON]). -/
inductive Leaves : Except Fault Val → Val → Prop
  | answer (v : Val) : Leaves (.ok v) v
  | broken : Leaves (.error .poison) .poison

theorem Leaves.of_eq {r : Except Fault Val} {v : Val} (answer : r = .ok v) : Leaves r v :=
  answer ▸ .answer v

theorem Leaves.unique {v w : Val} (leaves : Leaves (.ok v) w) : w = v := by cases leaves; rfl

section Steps
variable {callFn : CallFn} {fuel dst : Nat} {rest : List Instr} {env : Env} {st : St}

/-- An instruction that only computes. -/
theorem step_val {instr : Instr} {v : Val} (computes : instr.changesState = false)
    (answer : execPure env instr = .ok ((dst, v) :: env)) :
    execBody callFn fuel (instr :: rest) env st = execBody callFn fuel rest ((dst, v) :: env) st := by
  dsimp only [execBody, settledWhen]
  rw [computes, execInstr_computes callFn fuel env instr computes, answer]
  exact congrFun (forcePrefix_eq 1 ((dst, v) :: env) fun env => execBody callFn fuel rest env) st

/-- An instruction whose answer the proof knows, broken promises included. -/
theorem step_leaves {instr : Instr} {r : Except Fault Val} {v : Val} (computes : instr.changesState = false)
    (answers : execPure env instr = bound env dst r) (leaves : Leaves r v) :
    execBody callFn fuel (instr :: rest) env st = execBody callFn fuel rest ((dst, v) :: env) st :=
  step_val computes (answers.trans (by cases leaves <;> rfl))

theorem step_const {x : Int} :
    execBody callFn fuel (.const dst x :: rest) env st = execBody callFn fuel rest ((dst, .int x) :: env) st :=
  step_val rfl rfl

theorem step_bin {op : BinOp} {ty : Ty} {l r : Nat} {a b : Val} {x : Int} (left : evalOp env l = .ok a)
    (right : evalOp env r = .ok b) (answer : binary op ty.bits a b = .ok (.int x)) :
    execBody callFn fuel (.bin dst op ty l r :: rest) env st = execBody callFn fuel rest ((dst, .int x) :: env) st := by
  refine step_val rfl ?_
  dsimp only [execPure, ofTwo, Bind.bind]
  rw [left, right]
  dsimp only [Except.bind]
  rw [answer]
  rfl

theorem step_and {l r : Nat} {a b : Bool} (left : evalOp env l = .ok (flag a)) (right : evalOp env r = .ok (flag b)) :
    execBody callFn fuel (.bin dst .and (.int 1) l r :: rest) env st =
      execBody callFn fuel rest ((dst, flag (a && b)) :: env) st :=
  step_bin left right (and_flags a b)

theorem step_or {l r : Nat} {a b : Bool} (left : evalOp env l = .ok (flag a)) (right : evalOp env r = .ok (flag b)) :
    execBody callFn fuel (.bin dst .or (.int 1) l r :: rest) env st =
      execBody callFn fuel rest ((dst, flag (a || b)) :: env) st :=
  step_bin left right (or_flags a b)

theorem step_icmp {pred : Pred} {ty : Ty} {l r : Nat} {a b : Val} {holds : Bool} (left : evalOp env l = .ok a)
    (right : evalOp env r = .ok b) (answer : compare pred ty.bits a b = .ok (flag holds)) :
    execBody callFn fuel (.icmp dst pred ty l r :: rest) env st =
      execBody callFn fuel rest ((dst, flag holds) :: env) st := by
  refine step_val rfl ?_
  dsimp only [execPure, ofTwo, Bind.bind]
  rw [left, right]
  dsimp only [Except.bind]
  rw [answer]
  rfl

theorem step_select {c t f : Nat} {b : Bool} {x y : Val} (condition : evalOp env c = .ok (flag b))
    (whenTrue : evalOp env t = .ok x) (whenFalse : evalOp env f = .ok y) :
    execBody callFn fuel (.select dst c t f :: rest) env st =
      execBody callFn fuel rest ((dst, if b then x else y) :: env) st := by
  refine step_val rfl ?_
  dsimp only [execPure, selected, Bind.bind]
  rw [condition]
  cases b
  · exact congrArg (bound env dst) whenFalse
  · exact congrArg (bound env dst) whenTrue

theorem step_select_words {c t f : Nat} {b : Bool} {x y : Int} (condition : evalOp env c = .ok (flag b))
    (whenTrue : evalOp env t = .ok (.int x)) (whenFalse : evalOp env f = .ok (.int y)) :
    execBody callFn fuel (.select dst c t f :: rest) env st =
      execBody callFn fuel rest ((dst, .int (if b then x else y)) :: env) st := by
  refine (step_select condition whenTrue whenFalse).trans ?_
  cases b <;> rfl

theorem step_select_flags {c t f : Nat} {b x y : Bool} (condition : evalOp env c = .ok (flag b))
    (whenTrue : evalOp env t = .ok (flag x)) (whenFalse : evalOp env f = .ok (flag y)) :
    execBody callFn fuel (.select dst c t f :: rest) env st =
      execBody callFn fuel rest ((dst, flag (if b then x else y)) :: env) st := by
  refine (step_select condition whenTrue whenFalse).trans ?_
  cases b <;> rfl

theorem step_in_range {ty : Ty} {a : Nat} {low high x : Int} (kept : inRange ty.bits low high (.int x) = .ok (.int x))
    (value : evalOp env a = .ok (.int x)) :
    execBody callFn fuel (.inRange dst ty a low high :: rest) env st =
      execBody callFn fuel rest ((dst, .int x) :: env) st := by
  refine step_val rfl ?_
  dsimp only [execPure, Bind.bind]
  rw [value]
  exact congrArg (bound env dst) kept

/-- A call of one of the module's functions, whose answer the proof knows. -/
theorem step_call {index : Nat} {args : List Nat} {values : List Val} {v : Val} {st' : St}
    (given : evalAll env args = .ok values) (answer : callFn index values st = .ok (v, st')) :
    execBody callFn fuel (.call (some dst) (.fn index) args :: rest) env st =
      execBody callFn fuel rest ((dst, v) :: env) st' := by
  have called : execInstr callFn fuel env (.call (some dst) (.fn index) args) st = .ok ((dst, v) :: env, st') := by
    dsimp only [execInstr, execCall, Bind.bind, StateT.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift]
    rw [given]
    dsimp only [Except.bind]
    rw [answer]
    rfl
  rw [body_step, bind_apply, called]

end Steps

/-- What a function of one block answers when another calls it, once its instructions have run. -/
theorem runFn_returns {m : Module} {fuel index : Nat} {args : List Val} {entry : Block} {rest : List Block}
    {env : Env} {st st' : St} {v : Val} (found : m.funcs[index]? = some ⟨entry :: rest⟩)
    (given : Nat.beq entry.params.length args.length = true)
    (ran : execBody (runFn m fuel) fuel entry.body (entry.params.zip args) st = .ok (env, st'))
    (left : leave ⟨entry :: rest⟩ env entry.term = .ok (.inl v)) : runFn m (fuel + 1) index args st = .ok (v, st') := by
  unfold runFn
  rw [found]
  dsimp only
  rw [given]
  unfold runBlocks
  rw [forcePrefix_eq]
  rw [if_pos rfl]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

/-- A choice between two words of a range is a word of that range. -/
theorem inRange_if {bits : Nat} {low high x y : Int} {b : Bool} (whenTrue : inRange bits low high (.int x) = .ok (.int x))
    (whenFalse : inRange bits low high (.int y) = .ok (.int y)) :
    inRange bits low high (.int (if b then x else y)) = .ok (.int (if b then x else y)) := by
  cases b
  · exact whenFalse
  · exact whenTrue

open Lean Elab Tactic Meta in
/-- The instruction the goal's body starts with, when one is left. -/
private def headInstr (goal : MVarId) : MetaM (Option Expr) := goal.withContext do
  let some (_, ran, _) := (← instantiateMVars (← goal.getType)).consumeMData.eq? | return none
  unless ran.isAppOf ``execBody do return none
  let body ← whnf (ran.getArg! 2)
  unless body.isAppOfArity ``List.cons 3 do return none
  some <$> whnf (body.getArg! 1)

open Lean Elab Tactic Meta in
/-- The rules that may step over `instr` by themselves, the most telling answer first. -/
private def ownRules (instr : Expr) : TacticM (List Lean.Term) := do
  match instr.getAppFn.constName? with
  | some ``Instr.icmp => return [← `(step_icmp rfl rfl rfl), ← `(step_val rfl rfl)]
  | some ``Instr.select =>
    return [← `(step_select_flags rfl rfl rfl), ← `(step_select_words rfl rfl rfl),
      ← `(step_select rfl rfl rfl), ← `(step_val rfl rfl)]
  | some ``Instr.inRange => return [← `(step_in_range (by repeat first | refine inRange_if ?_ ?_ | rfl) rfl)]
  | some ``Instr.bin =>
    unless ← isDefEq (instr.getArg! 2) (mkApp (mkConst ``Ty.int) (mkNatLit 1)) do return []
    match (← whnf (instr.getArg! 1)).constName? with
    | some ``BinOp.and => return [← `(step_and rfl rfl)]
    | some ``BinOp.or => return [← `(step_or rfl rfl)]
    | _ => return []
  | some ``Instr.const => return [← `(step_const)]
  | _ => return []

open Lean Elab Tactic in
/-- Steps over the whole body. `given` holds the answers the proof gives itself, in the order of the code. -/
private partial def stepAll (given : List Lean.Term) : TacticM Unit := do
  let some instr ← headInstr (← getMainGoal) | evalTactic (← `(tactic| rfl))
  for rule in ← ownRules instr do
    if ← tryTactic (evalTactic (← `(tactic| refine Eq.trans $rule ?_))) then return ← stepAll given
  let answer :: given := given | throwError "run_leaf: no answer given for {instr}"
  evalTactic (← `(tactic| first
    | refine Eq.trans (step_leaves rfl rfl (Leaves.of_eq $answer)) ?_
    | refine Eq.trans (step_call rfl $answer) ?_
    | refine Eq.trans (step_leaves rfl rfl $answer) ?_))
  stepAll given

open Lean Elab Tactic in
elab "step_all" " [" given:term,* "]" : tactic => stepAll given.getElems.toList

open Lean in
/-- A word's reading: signed, unsigned or wrapped. -/
private def isReading (e : Expr) : Bool :=
  e.isAppOfArity ``asSigned 2 || e.isAppOfArity ``unsigned 2 || e.isAppOfArity ``wrap 2

open Lean Meta in
/-- The number a closed reading stands for. -/
private def workedOut (reading : Expr) : MetaM Expr := do
  let valueOf (e : Expr) := do ofExceptKernelException (Kernel.whnf (← getEnv) (← getLCtx) e)
  let number ← valueOf reading
  match number.isAppOfArity ``Int.negSucc 1, ← valueOf (number.getArg! 0) with
  | false, .lit (.natVal n) => return toExpr (Int.ofNat n)
  | true, .lit (.natVal n) => return toExpr (Int.negSucc n)
  | _, _ => return reading

open Lean in
/-- What the last check has to look into no further: a reading of a variable, then a comparison of such words. -/
private def opaquePart (claim : Expr) : Option Expr :=
  let inner (holds : Expr → Bool) := claim.find? fun e =>
    holds e && e.hasFVar && !e.hasLooseBVars && !(e.getAppArgs.any fun arg => (arg.find? holds).isSome)
  inner isReading <|> inner fun e => e.isAppOfArity ``intLt 2 || e.isAppOfArity ``intEq 2

open Lean Elab Tactic Meta in
/-- Leaves the check that the code's answer is the claimed one to Lean's kernel. Readings of constants
    become numbers, and each reading and comparison of a variable becomes a variable of its own: both
    sides hold the same ones, and a kernel that could look inside them would search for minutes before
    it refused a false claim. -/
elab "same_answer" : tactic => do
  let goal ← getMainGoal
  let claim ← goal.withContext do
    Meta.transform (← instantiateMVars (← goal.getType)) (pre := fun e =>
      if isReading e && !e.hasFVar && !e.hasLooseBVars then return .done (← workedOut e) else return .continue)
  replaceMainGoal [← goal.replaceTargetDefEq claim]
  repeat
    let goal ← getMainGoal
    let some part := opaquePart (← instantiateMVars (← goal.getType)) | break
    let (_, next) ← goal.generalize #[{ expr := part }]
    replaceMainGoal [next]
  evalTactic (← `(tactic| kernel_rfl))

/-- [IR-LEAN-LEAF] Proves what a function of one block answers by running it one
    instruction at a time. Constants, comparisons, flags joined by `and` or `or`,
    choices by a flag and the range promised for a choice have rules above; the
    proof gives the answers of the other instructions, in the order of the code.
    What the last register holds is compared with the claim by Lean's kernel. -/
macro "run_leaf" " [" given:term,* "]" : tactic => `(tactic| (
  refine runLeaf_returns (env := ?env) (st := ?st) rfl ?ran ?left
  case ran => step_all [$given,*]
  case left => same_answer))

end LlvmSubset
