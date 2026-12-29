/- [IR-LEAN-KERNEL-RFL] `kernel_rfl` closes `a = b` with `Eq.refl a` and leaves
   the check that `a` and `b` compute to the same thing to Lean's kernel.
   The elaborator's own check re-evaluates shared work and does not finish on
   a run of an emitted function; the kernel is the checker that is trusted
   either way, so nothing is skipped. -/
import Lean
open Lean Elab Tactic Meta

elab "kernel_rfl" : tactic => do
  let goal ← getMainGoal
  let type ← instantiateMVars (← goal.getType)
  let some (α, lhs, _) := type.consumeMData.eq? | throwError "kernel_rfl: the goal is not an equality"
  let level ← getLevel α
  goal.assign (mkApp2 (mkConst ``Eq.refl [level]) α lhs)

/-- [IR-LEAN-KERNEL-RFL] `kernel_exact proof` closes the goal with `proof` and leaves it to Lean's kernel to
    check that it is a proof of the goal, so a step that does not fit the code is refused by the kernel too. -/
elab "kernel_exact " proof:term : tactic => withMainContext do
  let proof ← Term.elabTermAndSynthesize proof none
  (← getMainGoal).assign proof

/-- The Bool in `e` that equals `question` and that the run waits for, taken out of `e`. The kernel evaluates
    `e` until it is stuck on a value it doesn't know, looks inside that value, and so on. -/
private partial def stuckOn (question e : Expr) : MetaM (Option (Expr → Expr)) := do
  let env ← getEnv
  let lctx ← getLCtx
  let stuck ← ofExceptKernelException (Kernel.whnf env lctx e)
  if let .proj type index inner := stuck then
    return (← stuckOn question inner).map fun hole b => .proj type index (hole b)
  let args := stuck.getAppArgs
  let .const name _ := stuck.getAppFn | return none
  let some (.recInfo info) := env.find? name | return none
  let some major := args[info.getMajorIdx]? | return none
  let around (inner : Expr) : Expr := mkAppN stuck.getAppFn (args.set! info.getMajorIdx inner)
  if info.name == ``Bool.rec then
    if ← ofExceptKernelException (Kernel.isDefEq env lctx major question) then return some around
  return (← stuckOn question major).map fun hole b => around (hole b)

/-- [IR-LEAN-KERNEL-RFL] `kernel_split question` proves `run = answer`, where the run waits for a Bool it
    doesn't know: once with `question` true, once with it false, each checked by Lean's kernel as `kernel_rfl` is.
    The search for the place is not trusted: a wrong one is refused by the kernel. -/
elab "kernel_split " question:term : tactic => withMainContext do
  let goal ← getMainGoal
  let question ← instantiateMVars (← Term.elabTermEnsuringType question (mkConst ``Bool))
  let type ← instantiateMVars (← goal.getType)
  let some (α, lhs, rhs) := type.consumeMData.eq? | throwError "kernel_split: the goal is not an equality"
  let some hole ← stuckOn question lhs | throwError "kernel_split: the run does not wait for {question}"
  let level ← getLevel α
  let answers ← kabstract rhs question
  let claim (b : Expr) : Expr := mkApp3 (mkConst ``Eq [level]) α (hole b) (answers.instantiate1 b)
  let motive := Expr.lam `b (mkConst ``Bool) (claim (.bvar 0)) .default
  let case (b : Name) : Expr := mkApp2 (mkConst ``Eq.refl [level]) α (hole (mkConst b))
  goal.assign (mkApp4 (mkConst ``Bool.rec [.zero]) motive (case ``Bool.false) (case ``Bool.true) question)
