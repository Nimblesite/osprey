/- [IR-LEAN-STEPS] A run of an emitted function on arguments that are variables. The kernel computes a run only
   while nothing asks for a number the theorem leaves open. These lemmas stop a run at such an instruction, take
   its answer from a hypothesis, and go on. Each is an equation about `runFn` itself, so nothing is assumed about
   the function. -/
import LlvmSubset.Exec
namespace LlvmSubset

/-- One instruction, then the others. -/
theorem body_step (c : CallFn) (fuel : Nat) (i : Instr) (more : List Instr) (env : Env) :
    execBody c fuel (i :: more) env = (execInstr c fuel env i >>= fun env => execBody c fuel more env) := by
  show (settledWhen i.changesState (execInstr c fuel env i) >>= fun env =>
    forcePrefix 1 env fun env => execBody c fuel more env) = _
  rw [settledWhen_eq]; simp only [forcePrefix_eq]

theorem bind_apply {α β : Type} (m : M α) (k : α → M β) (s : St) :
    (m >>= k) s = match m s with | .ok (a, s) => k a s | .error e => .error e := rfl

theorem body_append (c : CallFn) (fuel : Nat) (first more : List Instr) : ∀ (env : Env) (s : St),
    execBody c fuel (first ++ more) env s =
      match execBody c fuel first env s with
      | .ok (env, s) => execBody c fuel more env s
      | .error e => .error e := by
  induction first with
  | nil => intro env s; rfl
  | cons i rest ih =>
    intro env s
    rw [List.cons_append, body_step, body_step, bind_apply, bind_apply]
    cases execInstr c fuel env i s with
    | error e => rfl
    | ok r => exact ih r.1 r.2

/-- What is left of a run: the instructions of a block still to come, its end, and the blocks after it. -/
def remaining (c : CallFn) (fuel : Nat) (f : Func) (steps : Nat) (body : List Instr) (term : Term) (env : Env) : M Val := do
  let env ← execBody c fuel body env
  let next ← liftM (leave f env term)
  match next with
  | .inl v => pure v
  | .inr (block, env) => runBlocks c fuel f steps block env

theorem runBlocks_remaining (c : CallFn) (fuel : Nat) (f : Func) (steps : Nat) (block : Block) (env : Env) :
    runBlocks c fuel f (steps + 1) block env = remaining c fuel f steps block.body block.term env := by
  show (forcePrefix block.params.length env fun env => remaining c fuel f steps block.body block.term env) = _
  rw [forcePrefix_eq]

/-- Instructions that ran are done with. -/
theorem remaining_append {c : CallFn} {fuel steps : Nat} {f : Func} {first more : List Instr} {term : Term}
    {env env' : Env} {s s' : St} (ran : execBody c fuel first env s = .ok (env', s')) :
    remaining c fuel f steps (first ++ more) term env s = remaining c fuel f steps more term env' s' := by
  unfold remaining
  rw [bind_apply, bind_apply, body_append, ran]

/-- An instruction that only computes answers what `computed` says, whatever that rests on. -/
theorem remaining_computed {c : CallFn} {fuel steps : Nat} {f : Func} {i : Instr} {more : List Instr} {term : Term}
    {env env' : Env} {s : St} (kept : i.changesState = false) (computed : execPure env i = .ok env') :
    remaining c fuel f steps (i :: more) term env s = remaining c fuel f steps more term env' s := by
  apply remaining_append (first := [i])
  rw [body_step, execInstr_computes c fuel env i kept, computed]; rfl

/-- The end of a block leads to the next one. -/
theorem remaining_entered {c : CallFn} {fuel steps : Nat} {f : Func} {term : Term} {env env' : Env} {next : Block}
    {s : St} (led : leave f env term = .ok (.inr (next, env'))) :
    remaining c fuel f (steps + 1) [] term env s = remaining c fuel f steps next.body next.term env' s := by
  rw [← runBlocks_remaining]
  unfold remaining
  rw [bind_apply]
  show ((liftM (leave f env term) : M (Val ⊕ (Block × Env))) >>= _) s = _
  rw [bind_apply, led]

end LlvmSubset
