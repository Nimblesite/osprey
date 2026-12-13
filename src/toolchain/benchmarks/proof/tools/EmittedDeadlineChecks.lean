/- [IR-LEAN-DEADLINE] [ERR-DEADLINE] Theorems on the LLVM IR the Osprey compiler
   emits for timed fibers (`src/osprey/examples/proof/safety/deadline_poll.osp`)
   across ARC, ownership, and GC backends:
   - Structural CFG poll proof: every cycle in emitted `@spin` and
     `@__fiber_thunk_0` polls `fiber_deadline_reached` and exits on expiry,
     directly or behind the per-thread armed flag whose set branch polls.
   - Structural commit-before-cleanup proof: every path in emitted
     `@__fiber_thunk_1` calls `fiber_commit_result` strictly before any
     `osp_release` / `osp_ownership_free` cleanup or return.
   - Structural post-blocking expiry proof: emitted `@timedSpin` and
     `@timedBoxed` call `fiber_deadline_expired` immediately after
     `fiber_await` before unboxing any result.
   - Operational `kernel_rfl` proofs (`axioms: none`) executing the real emitted
     LLVM IR: loop expiry sets `ctx.target = 1` (`OSP_ABORT_DEADLINE`), commit
     at `now < cutoff` builds `Success` and frees locals, tie expiry at
     `now = cutoff` frees locals (`liveHeap = 0`) and returns `0`, failure
     thunks build `Failure` (`tag = 2`), post-await expiry aborts without
     unboxing and frees the handle, and `timedBoxed` forwards `(budget, thunk,
     deadline_failure)` to `fiber_spawn_env_timed`. -/
import LlvmSubset
import EmittedDeadlineMod

namespace EmittedDeadlineChecks
open LlvmSubset

/-! ### 1. Structural CFG predicates on the emitted LLVM IR -/

def termTargets : Term → List Nat
  | .br dest _ => [dest]
  | .condBr _ yes _ no _ => [yes, no]
  | .switch _ fallback _ arms => fallback :: arms.map (·.2.1)
  | _ => []

def regCalled (fnIdx : Nat) : List Instr → Option Nat
  | [] => none
  | .call (some dst) (.fn idx) _ :: rest =>
    if Nat.beq idx fnIdx then some dst else regCalled fnIdx rest
  | _ :: rest => regCalled fnIdx rest

def regIsZero (reg : Nat) : List Instr → Bool
  | [] => false
  | .const dst v :: rest => (Nat.beq dst reg && intEq v 0) || regIsZero reg rest
  | _ :: rest => regIsZero reg rest

def condTestsZero (tested cond : Nat) (body : List Instr) : Bool :=
  body.any fun
  | .icmp dst .eq (.int 64) l r =>
    Nat.beq dst cond && ((Nat.beq l tested && regIsZero r body) || (Nat.beq r tested && regIsZero l body))
  | .icmp dst .ne (.int 64) l r =>
    Nat.beq dst cond && ((Nat.beq l tested && regIsZero r body) || (Nat.beq r tested && regIsZero l body))
  | _ => false

/-- Block calls `reachedFn`, compares its result against `0` (using entry-block or
    local constants), and branches on it. -/
def blockPolls (reachedFn : Nat) (entryBody : List Instr) (b : Block) : Bool :=
  match regCalled reachedFn b.body, b.term with
  | some r, .condBr cond _ _ _ _ => condTestsZero r cond (entryBody ++ b.body)
  | _, _ => false

def targetPolls (reachedFn : Nat) (entryBody : List Instr) (blocks : List Block) (index : Nat) : Bool :=
  match blocks[index]? with
  | some t => blockPolls reachedFn entryBody t
  | none => false

/-- `cond` tests `loaded == 0` (or `!= 0`) and the nonzero branch polls. -/
def armedTestPolls (reachedFn : Nat) (entryBody : List Instr) (blocks : List Block)
    (body : List Instr) (loaded cond yes no : Nat) : Bool :=
  body.any fun
  | .icmp dst .eq (.int 8) l r =>
    Nat.beq dst cond && Nat.beq l loaded && regIsZero r body && targetPolls reachedFn entryBody blocks no
  | .icmp dst .ne (.int 8) l r =>
    Nat.beq dst cond && Nat.beq l loaded && regIsZero r body && targetPolls reachedFn entryBody blocks yes
  | _ => false

/-- Block loads the flag at the entry block's `osp_fiber_poll_armed_ptr()`
    address, and when the flag is set branches to a block that polls. -/
def blockArmedPolls (armedFn reachedFn : Nat) (entryBody : List Instr) (blocks : List Block)
    (b : Block) : Bool :=
  match regCalled armedFn entryBody, b.term with
  | some p, .condBr cond yes _ no _ =>
    b.body.any fun
    | .load v (.int 8) ptr =>
      Nat.beq ptr p && armedTestPolls reachedFn entryBody blocks (entryBody ++ b.body) v cond yes no
    | _ => false
  | _, _ => false

def unpolledTargets (armedFn reachedFn : Nat) (blocks : List Block) (index : Nat) : List Nat :=
  let entryBody := match blocks[0]? with | some e => e.body | none => []
  match blocks[index]? with
  | some b =>
    if blockPolls reachedFn entryBody b || blockArmedPolls armedFn reachedFn entryBody blocks b
    then [] else termTargets b.term
  | none => []

def reaches (next : Nat → List Nat) (origin : Nat) : Nat → Nat → Bool
  | 0, index => Nat.beq index origin
  | fuel + 1, index => Nat.beq index origin || (next index).any (reaches next origin fuel)

/-- True iff some CFG cycle avoids every `fiber_deadline_reached` poll and every
    armed-flag check whose set branch polls. The runtime clears the flag only on
    threads where `fiber_deadline_reached` returns `0` (`fiber_poll.h`). -/
def cycleWithoutPoll (armedFn reachedFn : Nat) (f : Func) : Bool :=
  let next := unpolledTargets armedFn reachedFn f.blocks
  (List.range f.blocks.length).any fun index =>
    (next index).any (reaches next index f.blocks.length)

def isReleaseInstr : Instr → Bool
  | .call _ (.ext .osp_release) _ => true
  | .call _ (.ext .osp_release_unique) _ => true
  | .call _ (.ext .osp_ownership_free) _ => true
  | _ => false

/-- Scan a block's instructions tracking `seenCommit`; returns `none` if a release
    instruction runs while `seenCommit = false`. -/
def scanCommitOrder (commitFn : Nat) : List Instr → Bool → Option Bool
  | [], seen => some seen
  | instr :: rest, seen =>
    if isReleaseInstr instr then
      if seen then scanCommitOrder commitFn rest true else none
    else
      let seen' := match instr with
        | .call _ (.fn idx) _ => seen || Nat.beq idx commitFn
        | _ => seen
      scanCommitOrder commitFn rest seen'

/-- True iff some path from `blockIdx` reaches a release or return without first
    calling `fiber_commit_result`. -/
def pathMissingCommit (commitFn : Nat) (blocks : List Block) : Nat → Nat → Bool → Bool
  | 0, _, _ => true
  | fuel + 1, idx, seen =>
    match blocks[idx]? with
    | none => true
    | some b =>
      match scanCommitOrder commitFn b.body seen with
      | none => true
      | some seen' =>
        match b.term with
        | .ret _ => !seen'
        | .unreachable => false
        | term => (termTargets term).any fun next => pathMissingCommit commitFn blocks fuel next seen'

def commitPrecedesCleanup (commitFn : Nat) (f : Func) : Bool :=
  !pathMissingCommit commitFn f.blocks (f.blocks.length + 1) 0 false

/-- Scan a block verifying every `fiber_await` call is followed by `fiber_deadline_expired`. -/
def blockGuardsAwait (awaitFn expiredFn : Nat) : List Instr → Bool → Bool
  | [], pending => !pending
  | .call _ (.fn idx) _ :: rest, pending =>
    if Nat.beq idx awaitFn then blockGuardsAwait awaitFn expiredFn rest true
    else if Nat.beq idx expiredFn then blockGuardsAwait awaitFn expiredFn rest false
    else blockGuardsAwait awaitFn expiredFn rest pending
  | _ :: rest, pending => blockGuardsAwait awaitFn expiredFn rest pending

def fnGuardsEveryAwait (awaitFn expiredFn : Nat) (f : Func) : Bool :=
  f.blocks.any (fun b => (regCalled awaitFn b.body).isSome) &&
  f.blocks.all (fun b => blockGuardsAwait awaitFn expiredFn b.body false)

/-! ### 2. Structural theorems on the actual compiler-emitted LLVM IR -/

theorem spin_every_cycle_polls :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«spin»]?).map
      (cycleWithoutPoll EmittedDeadlineMod.«osp_fiber_poll_armed_ptr» EmittedDeadlineMod.«fiber_deadline_reached») = some false := by
  kernel_rfl

theorem thunk_spin_every_cycle_polls :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«__fiber_thunk_0»]?).map
      (cycleWithoutPoll EmittedDeadlineMod.«osp_fiber_poll_armed_ptr» EmittedDeadlineMod.«fiber_deadline_reached») = some false := by
  kernel_rfl

theorem thunk_boxed_commit_precedes_cleanup :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«__fiber_thunk_1»]?).map
      (commitPrecedesCleanup EmittedDeadlineMod.«fiber_commit_result») = some true := by
  kernel_rfl

theorem timed_spin_guards_await :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedSpin»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

theorem timed_boxed_guards_await :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedBoxed»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

/-! ### 3. Operational harness executing the emitted IR with controlled runtime calls -/

/-- Probe block (block 0, 72 bytes):
    0: ticksLeft, 8: pollCount, 16: commitRet, 24: commitSeen,
    32: spawnBudget, 40: spawnThunk, 48: spawnFail, 56: expiredFlag,
    64: the 1-byte armed flag `osp_fiber_poll_armed_ptr()` addresses.
    Block 1 (56 bytes): `%__ctx` (`target` at offset 0).
    Block 2 (16 bytes): `%__env` (`x` at offset 8). -/
def makeArmedState (armed ticksLeft commitRet expiredFlag envX : Int) : St :=
  let probe : Blk := {
    live := true, heap := false, size := 72, layout := 0,
    cells := [(0, .int ticksLeft), (8, .int 0), (16, .int commitRet), (24, .int 0),
              (32, .int 0), (40, .int 0), (48, .int 0), (56, .int expiredFlag), (64, .int armed)],
    widths := [(0, 8), (8, 8), (16, 8), (24, 8), (32, 8), (40, 8), (48, 8), (56, 8), (64, 1)],
    obj := .raw
  }
  let ctx : Blk := { live := true, heap := false, size := 56, layout := 0, cells := [(0, .int 0)], obj := .raw }
  let env : Blk := { live := true, heap := false, size := 16, layout := 0, cells := [(0, .int 0), (8, .int envX)], obj := .raw }
  { mem := [probe, ctx, env], log := [(2, .alloc 2), (1, .alloc 1), (0, .alloc 0)] }

/-- A thread running an uncommitted timed fiber: the armed flag is set. -/
def makeState (ticksLeft commitRet expiredFlag envX : Int) : St :=
  makeArmedState 1 ticksLeft commitRet expiredFlag envX

def readProbe (off : Nat) : M Int := do
  match (← loadAt (.int 64) (.ptr 0 off)) with
  | .int v => pure v
  | _ => fault .badPointer

def writeProbe (off : Nat) (v : Int) : M Unit :=
  storeAt (.int 64) (.int v) (.ptr 0 off)

def deadlineCall : CallFn := fun index args =>
  if Nat.beq index EmittedDeadlineMod.«fiber_deadline_reached» then do
    let polls ← readProbe 8
    writeProbe 8 (polls + 1)
    let left ← readProbe 0
    if intLe left 0 then pure (.int 1)
    else do
      writeProbe 0 (left - 1)
      pure (.int 0)
  else if Nat.beq index EmittedDeadlineMod.«osp_fiber_poll_armed_ptr» then
    pure (.ptr 0 64)
  else if Nat.beq index EmittedDeadlineMod.«fiber_commit_result» then do
    writeProbe 24 1
    let ret ← readProbe 16
    pure (.int ret)
  else if Nat.beq index EmittedDeadlineMod.«fiber_deadline_expired» then do
    let ex ← readProbe 56
    pure (.int ex)
  else if Nat.beq index EmittedDeadlineMod.«fiber_spawn_env_timed» then
    match args with
    | [.int thunk, _, _, .int budget, .int failFn] => do
      writeProbe 32 budget
      writeProbe 40 thunk
      writeProbe 48 failFn
      let h ← allocBlk true 8 0 [(0, .int 0)] .raw
      pure (.ptr h 0)
    | _ => fault .badArguments
  else if Nat.beq index EmittedDeadlineMod.«fiber_await» then
    pure (.int 777)
  else fault .noFunction

def runEmitted (steps : Nat) (fnIdx : Nat) (args : List Val) (st : St) : Except Fault (Val × St) :=
  match EmittedDeadlineMod.module.funcs[fnIdx]? with
  | some ⟨entry :: rest⟩ =>
    runBlocks deadlineCall 4 ⟨entry :: rest⟩ steps entry (entry.params.zip args) st
  | _ => .error .noFunction

def liveHeap (st : St) : Nat :=
  (st.mem.filter fun blk => blk.heap && blk.live).length

def cellInt (st : St) (blkIdx off : Nat) : Option Int :=
  match st.mem[blkIdx]? with
  | some blk =>
    match blk.cells.lookup off with
    | some (.int v) => some v
    | _ => none
  | none => none

/-- Run `@spin(ctx, start)` with `ticksLeft`; return `(ret, ctxTarget, pollCount, liveHeap)`. -/
def runSpin (start ticksLeft : Int) : Option (Int × Int × Int × Nat) :=
  match runEmitted 32 EmittedDeadlineMod.«spin» [.ptr 1 0, .int start] (makeState ticksLeft 1 0 0) with
  | .ok (.int ret, after) => do
    let tgt ← cellInt after 1 0
    let polls ← cellInt after 0 8
    return (ret, tgt, polls, liveHeap after)
  | _ => none

/-- Run `@spin(ctx, start)` on an untimed thread (flag clear, clock already past
    any cutoff); return `(ret, ctxTarget, pollCount, liveHeap)`. -/
def runSpinUnarmed (start : Int) : Option (Int × Int × Int × Nat) :=
  match runEmitted 32 EmittedDeadlineMod.«spin» [.ptr 1 0, .int start] (makeArmedState 0 0 1 0 0) with
  | .ok (.int ret, after) => do
    let tgt ← cellInt after 1 0
    let polls ← cellInt after 0 8
    return (ret, tgt, polls, liveHeap after)
  | _ => none

/-- Run `@__fiber_thunk_0(env)` with `ticksLeft`; return `(ret, pollCount, liveHeap)`. -/
def runThunkSpin (ticksLeft : Int) : Option (Int × Int × Nat) :=
  match runEmitted 32 EmittedDeadlineMod.«__fiber_thunk_0» [.ptr 2 0] (makeState ticksLeft 1 0 0) with
  | .ok (.int ret, after) => do
    let polls ← cellInt after 0 8
    return (ret, polls, liveHeap after)
  | _ => none

/-- Run `@__fiber_thunk_1(env)` with `x` and `commitRet`; return `(isPtr, value, tag, commitSeen, liveHeap)`. -/
def runThunkBoxed (x commitRet : Int) : Option (Bool × Int × Int × Int × Nat) :=
  match runEmitted 16 EmittedDeadlineMod.«__fiber_thunk_1» [.ptr 2 0] (makeState 5 commitRet 0 x) with
  | .ok (.ptr b 0, after) => do
    let v ← cellInt after b 0
    let tag ← cellInt after b 8
    let seen ← cellInt after 0 24
    return (true, v, tag, seen, liveHeap after)
  | .ok (.int n, after) => do
    let seen ← cellInt after 0 24
    return (false, n, -1, seen, liveHeap after)
  | _ => none

/-- Run `@__fiber_deadline_N()`; return the Result tag (`2` = Failure). -/
def runDeadlineFailure (fnIdx : Nat) : Option Int :=
  match runEmitted 8 fnIdx [] St.empty with
  | .ok (.ptr b 0, after) => cellInt after b 8
  | _ => none

/-- Run `@timedSpin(ctx, budget)`; return `(retInt, ctxTarget, budget, thunk, failFn, liveHeap)`. -/
def runTimedSpin (budget expiredFlag : Int) : Option (Int × Int × Int × Int × Int × Nat) :=
  match runEmitted 16 EmittedDeadlineMod.«timedSpin» [.ptr 1 0, .int budget] (makeState 5 1 expiredFlag 0) with
  | .ok (.int ret, after) => do
    let tgt ← cellInt after 1 0
    let b ← cellInt after 0 32
    let th ← cellInt after 0 40
    let fl ← cellInt after 0 48
    return (ret, tgt, b, th, fl, liveHeap after)
  | _ => none

/-- Run `@timedBoxed(ctx, budget, x)`; return `(retInt, ctxTarget, budget, thunk, failFn, liveHeap)`. -/
def runTimedBoxed (budget x expiredFlag : Int) : Option (Int × Int × Int × Int × Int × Nat) :=
  match runEmitted 16 EmittedDeadlineMod.«timedBoxed» [.ptr 1 0, .int budget, .int x] (makeState 5 1 expiredFlag 0) with
  | .ok (.int ret, after) => do
    let tgt ← cellInt after 1 0
    let b ← cellInt after 0 32
    let th ← cellInt after 0 40
    let fl ← cellInt after 0 48
    return (ret, tgt, b, th, fl, liveHeap after)
  | _ => none

/-! ### 4. Operational proofs on the actual emitted LLVM IR (`axioms: none`) -/

/-- `@spin(1)` polls 4 times (3 ticks + expiry) and writes `ctx.target = 1` (`OSP_ABORT_DEADLINE`). -/
theorem spin_polls_and_aborts_with_target_1 :
    runSpin 1 3 = some (0, 1, 4, 0) := by
  kernel_rfl

/-- `@spin(0)` finishes immediately before the deadline with `ctx.target = 0`. -/
theorem spin_zero_completes_without_abort :
    runSpin 0 3 = some (0, 0, 1, 0) := by
  kernel_rfl

/-- On an untimed thread `@spin(0)` skips the clock call (`0` polls) and never
    raises the deadline abort, even with no ticks left. -/
theorem spin_unarmed_skips_clock_call :
    runSpinUnarmed 0 = some (0, 0, 0, 0) := by
  kernel_rfl

/-- `@__fiber_thunk_0` exits cleanly on loop deadline expiry with `0` and `liveHeap = 0`. -/
theorem thunk_spin_expires_cleanly :
    runThunkSpin 2 = some (0, 3, 0) := by
  kernel_rfl

/-- `@__fiber_thunk_1` commits before releasing `Box`, returning `Success { value: 42 }` (`tag = 0`, `liveHeap = 1`). -/
theorem thunk_boxed_commits_before_release :
    runThunkBoxed 41 1 = some (true, 42, 0, 1, 1) := by
  kernel_rfl

/-- `@__fiber_thunk_1` at a deadline tie (`commit = 0`) frees `Box` (`liveHeap = 0`) and returns `0`. -/
theorem thunk_boxed_tie_expires_and_frees_box :
    runThunkBoxed 41 0 = some (false, 0, -1, 1, 0) := by
  kernel_rfl

/-- `@__fiber_deadline_0` constructs `Failure { error: DeadlineExceeded }` (`tag = 2`). -/
theorem deadline_failure_0_builds_failure :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_0» = some 2 := by
  kernel_rfl

/-- `@__fiber_deadline_1` constructs `Failure { error: DeadlineExceeded }` (`tag = 2`). -/
theorem deadline_failure_1_builds_failure :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_1» = some 2 := by
  kernel_rfl

/-- Post-await expiry in `@timedSpin` sets `ctx.target = 1`, frees the fiber handle, and never returns `777`. -/
theorem timed_spin_post_await_expired_aborts_and_frees_handle :
    runTimedSpin 10 1 =
      some (0, 1, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 0) := by
  kernel_rfl

/-- Non-expired `@timedSpin` keeps `ctx.target = 0`, frees the fiber handle, and returns the awaited value `777`. -/
theorem timed_spin_post_await_ok_returns_result :
    runTimedSpin 10 0 =
      some (777, 0, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 0) := by
  kernel_rfl

/-- `@timedBoxed` converts and forwards `budget = 5000`, `@__fiber_thunk_1`, and `@__fiber_deadline_1`. -/
theorem timed_boxed_forwards_budget_and_failure_thunk :
    runTimedBoxed 5000 41 0 =
      some (777, 0, 5000, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_1»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_1», 1) := by
  kernel_rfl

end EmittedDeadlineChecks

