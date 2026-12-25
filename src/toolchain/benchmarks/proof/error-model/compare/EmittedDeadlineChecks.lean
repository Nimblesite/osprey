/- [ERR-MODEL-SEVEN-DEADLINE] The optimized Clang output for the benchmark's
   every-iteration poll, with the clock word supplied by the interpreter. -/
import LlvmSubset
import DeadlineIR

namespace EmittedDeadlineChecks
open LlvmSubset

def worker : Nat := DeadlineIR.«loop_div_poll_every_iter»

def contextAt (tick deadline : Int) : St :=
  St.empty.allocated false 24 0 [(0, .int tick), (8, .int deadline), (16, .int 0)] .raw

def observe (count tick deadline : Int) : Except Fault (Val × Val) := do
  let (value, final) ← runFn DeadlineIR.module 24 worker [.int count, .ptr 0 0] (contextAt tick deadline)
  let (expired, _) ← loadAt (.int 8) (.ptr 0 16) final
  pure (value, expired)

def mixesAccumulator : Instr → Bool
  | .bin _ .mul (.int 64) _ _ => true
  | _ => false

/-- Run the actual prologue and guard up to the first work block. -/
def reachesWork (f : Func) : Nat → Block → Env → M Bool
  | 0, _, _ => fault .fuel
  | fuel + 1, block, regs => do
    if block.body.any mixesAccumulator then pure true
    else
      let regs ← execBody (runFn DeadlineIR.module 0) 0 block.body regs
      match ← liftM (leave f regs block.term) with
      | .inl _ => pure false
      | .inr (next, regs) => reachesWork f fuel next regs

def beforeDeadline : Except Fault Bool := do
  let some f := DeadlineIR.module.funcs[worker]? | .error .noFunction
  let some entry := f.blocks.head? | .error .noBlock
  let (worked, _) ← reachesWork f f.blocks.length entry (entry.params.zip [.int 1, .ptr 0 0]) (contextAt 9 10)
  pure worked

theorem poll_at_deadline : observe 2 10 10 = .ok (.int 0, .int 1) := by kernel_rfl
theorem poll_after_deadline : observe 2 11 10 = .ok (.int 0, .int 1) := by kernel_rfl
theorem poll_before_deadline : beforeDeadline = .ok true := by kernel_rfl
theorem commit_at_deadline_without_loop : observe 0 10 10 = .ok (.int 0, .int 1) := by kernel_rfl
theorem commit_before_deadline_without_loop : observe 0 9 10 = .ok (.int 1, .int 0) := by kernel_rfl

def targets : Term → List Nat
  | .br dest _ => [dest]
  | .condBr _ yes _ no _ => [yes, no]
  | .switch _ fallback _ arms => fallback :: arms.map (·.2.1)
  | _ => []

def hasConstant (entry : Block) (reg : Nat) (value : Int) : Bool :=
  entry.body.any fun
  | .const dest actual => dest == reg && actual == value
  | _ => false

def readsDeadline (entry : Block) (context deadline : Nat) : Bool :=
  entry.body.any fun
  | .gepInbounds address (.int 8) base [.reg offset] =>
    base == context && hasConstant entry offset 8 && entry.body.any fun
    | .load dest (.int 64) source => dest == deadline && source == address
    | _ => false
  | _ => false

/-- The expired edge writes the flag at byte 16 and returns zero. -/
def exitsExpired (blocks : List Block) (entry : Block) (context index : Nat) : Bool :=
  match blocks[index]? with
  | some ⟨[], [.gepInbounds address (.int 8) base [.reg offset], .store (.int 8) value to],
      .br join [answer]⟩ =>
    base == context && address == to && hasConstant entry offset 16 &&
      hasConstant entry value 1 && hasConstant entry answer 0 &&
      match blocks[join]? with
      | some ⟨[param], [], .ret (some returned)⟩ => param == returned
      | _ => false
  | _ => false

/-- Match a fresh clock read that controls the unsigned deadline branch.
    Clock readings below the deadline take the true edge. All other readings
    take the verified expiry exit. -/
def checksDeadline (blocks : List Block) (entry : Block) (context : Nat) (block : Block) : Bool :=
  match block.term with
  | .condBr condition _ _ expired [] =>
    exitsExpired blocks entry context expired && block.body.any fun
    | .load tick (.int 64) address => address == context && block.body.any fun
      | .icmp dest .ult (.int 64) clock deadline =>
        dest == condition && clock == tick && readsDeadline entry context deadline
      | _ => false
    | _ => false
  | _ => false

def hasUnsignedPoll (f : Func) : Bool :=
  match f.blocks.head?, f.blocks.head?.bind (·.params[1]?) with
  | some entry, some context => f.blocks.any (checksDeadline f.blocks entry context)
  | _, _ => false

theorem poll_compares_ticks_as_unsigned :
    (DeadlineIR.module.funcs[worker]?).map hasUnsignedPoll = some true := by kernel_rfl

def unguardedTargets (blocks : List Block) (guard : Block → Bool) (index : Nat) : List Nat :=
  match blocks[index]? with
  | some block => if guard block then [] else targets block.term
  | none => []

def returnsTo (next : Nat → List Nat) (origin : Nat) : Nat → Nat → Bool
  | 0, index => index == origin
  | fuel + 1, index => index == origin || (next index).any (returnsTo next origin fuel)

def loopWithoutDeadlineCheck (blocks : List Block) : Bool :=
  match blocks.head?, blocks.head?.bind (·.params[1]?) with
  | some entry, some context =>
    let next := unguardedTargets blocks (checksDeadline blocks entry context)
    (List.range blocks.length).any fun index =>
      (next index).any (returnsTo next index blocks.length)
  | _, _ => true

theorem every_cycle_checks_deadline :
    (DeadlineIR.module.funcs[worker]?).map (fun f => loopWithoutDeadlineCheck f.blocks) = some false := by
  kernel_rfl

def returnsWithoutCheck (blocks : List Block) (guard : Block → Bool) : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, index =>
    match blocks[index]? with
    | none => false
    | some block =>
      if guard block then false
      else match block.term with
        | .ret _ => true
        | term => (targets term).any (returnsWithoutCheck blocks guard fuel)

def bypassesResultCheck (f : Func) : Bool :=
  match f.blocks.head?, f.blocks.head?.bind (·.params[1]?) with
  | some entry, some context =>
    let afterWork := (f.blocks.filter (fun b => b.body.any mixesAccumulator)).flatMap (targets ∘ Block.term)
    (0 :: afterWork).any (returnsWithoutCheck f.blocks (checksDeadline f.blocks entry context) f.blocks.length)
  | _, _ => true

/-- A return from entry or after a work block crosses an expiry guard. -/
theorem every_return_checks_deadline_after_work :
    (DeadlineIR.module.funcs[worker]?).map bypassesResultCheck = some false := by kernel_rfl

end EmittedDeadlineChecks
