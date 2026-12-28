/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
import LlvmSubset
/-! [IR-LEAN-STOPS] Stop a run right after an instruction, name the value it computed, and go on.

A kernel that computes a run gets stuck where a branch depends on a comparison of two words that are variables. A proof
gets past it in three steps: `go` runs to that comparison, `name` replaces its answer with a flag that is equal to it,
and the flag is then a variable that a proof can take case by case. `finish_go` shows that stopping changes nothing, so
what is proved of the pieces holds of the whole run. A stop is found by the kind of its instruction and never by a
register's or a block's number, so code that is only laid out in another way keeps its proof. -/
namespace LlvmSubset

/-- A run that stands inside a block: what is left of it, the registers, and how many more blocks it may enter. -/
structure Stop where
  rest : List Instr
  term : Term
  env : Env
  steps : Nat

/-- A run that has answered, or stands at a stop. -/
abbrev Halt := Val ⊕ Stop

section
variable (at' : Instr → Bool) (callFn : CallFn) (fuel : Nat) (f : Func)

/-- Leave a block by `term` and run to the answer. -/
def leaving (steps : Nat) (term : Term) (env : Env) : M Val := do
  match ← liftM (leave f env term) with
  | .inl v => pure v
  | .inr (block, env) => runBlocks callFn fuel f steps block env

/-- The rest of a run. -/
def finish : Halt → M Val
  | .inl v => pure v
  | .inr ⟨rest, term, env, steps⟩ => do leaving callFn fuel f steps term (← execBody callFn fuel rest env)

/-- `instrs` up to and including the first that `at'` picks, and those after it. -/
def bodyTo : List Instr → Env → M (Env × Option (List Instr))
  | [], env => pure (env, none)
  | instr :: rest, env => do
    let env ← settledWhen instr.changesState (execInstr callFn fuel env instr)
    forcePrefix 1 env fun env => if at' instr then pure (env, some rest) else bodyTo rest env

/-- Run on from inside a block to the first instruction that `at'` picks. -/
def go : Nat → List Instr → Term → Env → M Halt
  | 0, instrs, term, env => pure (.inr ⟨instrs, term, env, 0⟩)
  | steps + 1, instrs, term, env => do
    match ← bodyTo at' callFn fuel instrs env with
    | (env, some rest) => pure (.inr ⟨rest, term, env, steps + 1⟩)
    | (env, none) =>
      match ← liftM (leave f env term) with
      | .inl v => pure (.inl v)
      | .inr (block, env) => forcePrefix block.params.length env fun env => go steps block.body block.term env

/-- The same from a stop. -/
def goOn : Halt → M Halt
  | .inl v => pure (.inl v)
  | .inr ⟨rest, term, env, steps⟩ => go at' callFn fuel f steps rest term env
end

/-- The newest register, holding `v`. -/
def name (v : Val) : Halt → Halt
  | .inr ⟨rest, term, (key, _) :: env, steps⟩ => .inr ⟨rest, term, (key, v) :: env, steps⟩
  | halt => halt

/-- What the newest register holds at a stop, or `other` for a run that is over. -/
def newest (r : Except Fault (Halt × St)) (other : Val) : Val :=
  match r with
  | .ok (.inr ⟨_, _, (_, v) :: _, _⟩, _) => v
  | _ => other

/-- A register named by what it holds is the same register. -/
theorem name_newest {r : Except Fault (Halt × St)} {v : Val} (holds : newest r v = v) :
    r.map (fun p => (name v p.1, p.2)) = r := by
  rcases r with _ | ⟨_ | ⟨rest, term, _ | ⟨⟨key, w⟩, env⟩, steps⟩, s⟩
  · rfl
  · rfl
  · rfl
  · have same : w = v := holds
    rw [same]; rfl

/-- Both cases of a flag. A kernel checks `cases` twice over, once for the goal and once for the equation it adds. -/
theorem each {holds : Bool → Prop} (no : holds false) (yes : holds true) : ∀ flag, holds flag
  | false => no
  | true => yes

theorem M.bind_def {α β : Type} (m : M α) (k : α → M β) (s : St) :
    (m >>= k) s = match m s with | .ok (a, next) => k a next | .error e => .error e := rfl

theorem M.bind_assoc {α β γ : Type} (m : M α) (k : α → M β) (l : β → M γ) :
    (m >>= k >>= l) = (m >>= fun a => k a >>= l) := by
  funext s
  simp only [M.bind_def]
  cases m s with
  | error e => rfl
  | ok r => cases r; rfl

theorem M.pure_bind {α β : Type} (a : α) (k : α → M β) : ((pure a : M α) >>= k) = k a := rfl

theorem bodyTo_rest (at' : Instr → Bool) (callFn : CallFn) (fuel : Nat) (instrs : List Instr) : ∀ env,
    (bodyTo at' callFn fuel instrs env >>= fun r => execBody callFn fuel (r.2.getD []) r.1)
      = execBody callFn fuel instrs env := by
  induction instrs with
  | nil => intro env; rfl
  | cons instr rest ih =>
    intro env
    simp only [bodyTo, execBody, M.bind_assoc, forcePrefix_eq]
    congr 1
    funext env
    cases at' instr with
    | true => rfl
    | false => exact ih env

/-- Stopping changes nothing. -/
theorem finish_go (at' : Instr → Bool) (callFn : CallFn) (fuel : Nat) (f : Func) : ∀ steps instrs term env,
    (go at' callFn fuel f steps instrs term env >>= finish callFn fuel f)
      = finish callFn fuel f (.inr ⟨instrs, term, env, steps⟩) := by
  intro steps
  induction steps with
  | zero => intros; rfl
  | succ steps ih =>
    intro instrs term env
    simp only [go, finish, M.bind_assoc]
    rw [← bodyTo_rest at' callFn fuel instrs env, M.bind_assoc]
    congr 1
    funext r
    obtain ⟨env, stop⟩ := r
    cases stop with
    | some rest => rfl
    | none =>
      simp only [Option.getD, execBody, M.pure_bind, leaving, M.bind_assoc]
      congr 1
      funext next
      cases next with
      | inl v => rfl
      | inr entered =>
        obtain ⟨block, env⟩ := entered
        simp only [forcePrefix_eq]
        rw [ih]
        simp only [finish, leaving, runBlocks, forcePrefix_eq]
        rfl

/-- What the code of a deadline branches on, a comparison of two words or of a time with a cutoff, and the product inside a time:
    a kernel compares a product inside a sum inside a comparison far more slowly than one after the other. -/
def halts : Instr → Bool
  | .icmp _ .eq (.int 32) _ _ | .icmp _ .eq (.int 64) _ _ | .icmp _ .uge (.int 64) _ _
  | .bin _ .mul (.int 64) _ _ => true
  | _ => false

def value (b : Bool) : Val := .int (if b then 1 else 0)

section
variable (callFn : CallFn) (f : Func)

/-- Run a function. -/
def run (args : List Val) : M Val :=
  match f.blocks with
  | entry :: _ => runBlocks callFn 16 f 16 entry (entry.params.zip args)
  | [] => fault .noBlock

/-- To the first stop. -/
def first (args : List Val) : M Halt :=
  match f.blocks with
  | entry :: _ => go halts callFn 16 f 15 entry.body entry.term (entry.params.zip args)
  | [] => fault .noBlock

/-- To the next one, after what the last computed was named `v`. -/
def next (m : M Halt) (v : Val) : M Halt := m >>= fun h => goOn halts callFn 16 f (name v h)

/-- To the answer, after what the last computed was named `v`. -/
def ending (m : M Halt) (v : Val) : M Val := m >>= fun h => finish callFn 16 f (name v h)

theorem run_is_first (args : List Val) (s : St) :
    run callFn f args s = (first callFn f args >>= finish callFn 16 f) s := by
  unfold run first
  cases f.blocks with
  | nil => rfl
  | cons entry rest => rw [finish_go]; show runBlocks callFn 16 f (15 + 1) entry _ s = _; rw [runBlocks, forcePrefix_eq]; rfl

theorem goOn_finish (h : Halt) : (goOn halts callFn 16 f h >>= finish callFn 16 f) = finish callFn 16 f h := by
  cases h with
  | inl v => rfl
  | inr s => exact finish_go ..

/-- What was computed at this stop is `v`, if the run got there. -/
def Named (m : M Halt) (s : St) (v : Val) : Prop := newest (m s) v = v

theorem ending_named {m : M Halt} {s : St} {v : Val} (named : Named m s v) :
    (m >>= finish callFn 16 f) s = ending callFn f m v s := by
  rw [M.bind_def, ← name_newest named]
  simp only [ending, M.bind_def]
  cases m s with
  | error e => rfl
  | ok r => cases r; rfl

theorem ending_next (m : M Halt) (v : Val) (s : St) :
    ending callFn f m v s = (next callFn f m v >>= finish callFn 16 f) s := by
  simp only [ending, next, M.bind_assoc, goOn_finish]

/-- To the second stop, the third and the fourth, in a function that takes nothing. -/
def second (a : Val) : M Halt := next callFn f (first callFn f []) a
def third (a b : Val) : M Halt := next callFn f (second callFn f a) b
def fourth (a b c : Val) : M Halt := next callFn f (third callFn f a b) c
end

variable {callFn : CallFn} {f : Func} {s : St} {a b c d : Val}

theorem one_named {args : List Val} (one : Named (first callFn f args) s a) :
    run callFn f args s = ending callFn f (first callFn f args) a s := by
  rw [run_is_first, ending_named _ _ one]

theorem two_named (one : Named (first callFn f []) s a) (two : Named (second callFn f a) s b) :
    run callFn f [] s = ending callFn f (second callFn f a) b s := by
  rw [one_named one, ending_next]
  exact ending_named _ _ two

theorem three_named (one : Named (first callFn f []) s a) (two : Named (second callFn f a) s b)
    (three : Named (third callFn f a b) s c) : run callFn f [] s = ending callFn f (third callFn f a b) c s := by
  rw [two_named one two, ending_next]
  exact ending_named _ _ three

theorem four_named (one : Named (first callFn f []) s a) (two : Named (second callFn f a) s b)
    (three : Named (third callFn f a b) s c) (four : Named (fourth callFn f a b c) s d) :
    run callFn f [] s = ending callFn f (fourth callFn f a b c) d s := by
  rw [three_named one two three, ending_next]
  exact ending_named _ _ four

end LlvmSubset
