/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey until the score tool passes it and two agents who did not write
   it have signed it ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] The IR that the release build's command for bin/fiber_runtime.o makes of
   `fiber_commit_result` and `fiber_deadline_expired`: what each answers and writes for every fiber field and, for the
   first, every clock reading or failure to read.
   ASSUMED: LlvmSubset and ir_lean; thread_fiber is not null; one thread touches the fiber during the call, and a
   thread-local global is that thread's cell; the strict aliasing clang's !tbaa claims of this C. The IR is
   clang 21's for Linux: the published GCC, Apple and Windows binaries are not covered. -/
/- WITHDRAWN, do not sign: both theorems. THE MIRROR RULE: each reads the condition of its function back field by
   field. What would not: a committed result stays final under any later poll. Not proved. -/
import LlvmSubset
import EmittedDeadlineCallsRt
open LlvmSubset
namespace DC

/-- The fields of `Fiber` the deadline code touches. -/
structure F where
  timed : Bool
  committed : Bool
  expired : Bool
  shields : Int
  cutoff : Int

def bit (b : Bool) : Int := if b then 1 else 0

def fiberBlk (f : F) : Blk :=
  ⟨true, false, 80, 0, [(59, .int (bit f.timed)), (60, .int (bit f.committed)), (61, .int (bit f.expired)),
    (64, .int f.shields), (72, .int f.cutoff)], .raw, 1, false, [(59,1),(60,1),(61,1),(64,4),(72,8)]⟩

/-- Block 0: `osp_fiber_poll_armed`. Block 1: `thread_fiber`. Block 2: the fiber. -/
def st (armed : Int) (f : F) : St :=
  { St.empty with mem := [⟨true, false, 1, 0, [(0, .int armed)], .global, 1, false, [(0,1)]⟩,
    ⟨true, false, 8, 0, [(0, .ptr 2 0)], .global, 1, false, [(0,8)]⟩, fiberBlk f] }

/-- `clock_gettime(CLOCK_MONOTONIC, spec)`: it fills `spec` and answers 0, or answers -1 and writes nothing. -/
def clockGettime : Option (Int × Int) → List Val → M Val
  | some (s, n), [.int 1, spec@(.ptr b o)] => do
    storeAt (.int 64) (.int s) spec
    storeAt (.int 64) (.int n) (.ptr b (o + 8))
    pure (.int 0)
  | none, [.int 1, .ptr _ _] => pure (.int (-1))
  | _, _ => fault .badArguments

def call (now : Option (Int × Int)) : CallFn := fun i args =>
  if Nat.beq i EmittedDeadlineCallsRt.«clock_gettime» then clockGettime now args else fault .noFunction

def run (now : Option (Int × Int)) (i : Nat) (args : List Val) : M Val :=
  match EmittedDeadlineCallsRt.module.funcs[i]? with
  | some ⟨entry :: rest⟩ => runBlocks (call now) 16 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- A block that was there before the call: its header, how many cells and widths it has, and both at every offset
    any of the three blocks uses. A store moves its cell to the front, so order is left out. -/
def held (m : Blk) : Blk × Nat × Nat × List (Option Val × Option Nat) :=
  ({ m with cells := [], widths := [] }, m.cells.length, m.widths.length,
    [0, 59, 60, 61, 64, 72].map fun o => (m.cells.lookup o, m.widths.lookup o))

/-- The answer, and the three blocks that were there before the call. -/
def seen (r : Except Fault (Val × St)) : Except Fault (Val × List (Blk × Nat × Nat × List (Option Val × Option Nat))) :=
  r.map fun (v, s) => (v, (s.mem.take 3).map held)

end DC

open LlvmSubset DC
namespace DC

/-- `runBlocks`, with the answers of some registers given by `ov`: a proof names the value of each branch test. -/
def patch (ov : Nat → Option Val) : Env → Env
  | [] => []
  | (d, v) :: rest => match ov d with
    | some w => (d, w) :: rest
    | none => (d, v) :: rest

def body (ov : Nat → Option Val) (c : CallFn) (fuel : Nat) : List Instr → Env → M Env
  | [], env => pure env
  | instr :: rest, env => do
    let env ← settledWhen instr.changesState (execInstr c fuel env instr)
    forcePrefix 1 (patch ov env) fun env => body ov c fuel rest env

def blocks (ov : Nat → Option Val) (c : CallFn) (fuel : Nat) (f : Func) : Nat → Block → Env → M Val
  | 0, _, _ => fault .fuel
  | steps + 1, block, env => forcePrefix block.params.length env fun env => do
    let env ← body ov c fuel block.body env
    let next ← liftM (leave f env block.term)
    match next with
    | .inl v => pure v
    | .inr (block, env) => blocks ov c fuel f steps block env

/-- What `runBlocks` does once a block's body has run. -/
def after (c : CallFn) (fuel : Nat) (f : Func) (steps : Nat) (t : Term) (env : Env) : M Val := do
  let next ← liftM (leave f env t)
  match next with
  | .inl v => pure v
  | .inr (block, env) => runBlocks c fuel f steps block env

def b (z : Bool) : Val := .int (if z then 1 else 0)
def fn := EmittedDeadlineCallsRt.fn4
def blk (i : Nat) : Block := match fn.blocks[i]? with | some x => x | none => ⟨[], [], .unreachable⟩
def setReg (r : Nat) (w : Val) (p : Env × St) : Env × St := (patch (fun d => if d == r then some w else none) p.1, p.2)

/-- Leave a block by `t` and run the next block's body. -/
def hop (now : Option (Int × Int)) (t : Term) (env : Env) : M Env := do
  let next ← liftM (leave fn env t)
  match next with
  | .inl _ => fault .noBlock
  | .inr (block, env) => execBody (call now) 16 block.body env

/-- Up to and including register 32, `shields != 0`, in a timed fiber. -/
def prefix1 (now : Option (Int × Int)) : M Env := do
  let env ← execBody (call now) 16 (blk 0).body []
  let env ← execBody (call now) 16 (blk 1).body env
  execBody (call now) 16 ((blk 2).body.take 7) env

def restB (now : Option (Int × Int)) (env : Env) : M Val := do
  let env ← execBody (call now) 16 ((blk 2).body.drop 7) env
  after (call now) 16 fn 13 (blk 2).term env

def patched (now : Option (Int × Int)) (z : Bool) : M Val := fun s0 =>
  match (prefix1 now s0).map (setReg 32 (b z)) with
  | .ok (env, s1) => restB now env s1
  | .error e => .error e

/-- From the entry to the comparison with the clock, neither shielded nor committed nor expired. -/
def prefix2 (now : Option (Int × Int)) : M Env := fun s0 =>
  (match (prefix1 now s0).map (setReg 32 (b false)) with
   | .ok (env, s1) => (do
       let env ← execBody (call now) 16 ((blk 2).body.drop 7) env
       let env ← hop now (blk 2).term env
       let env ← hop now (blk 3).term env
       hop now (blk 4).term env : M Env) s1
   | .error e => .error e)

/-- Register 47 is `now < cutoff`. -/
def clocked (now : Option (Int × Int)) (early : Bool) : M Val := fun s0 =>
  match (prefix2 now s0).map (setReg 47 (b early)) with
  | .ok (env, s1) => after (call now) 16 fn 10 (blk 6).term env s1
  | .error e => .error e

/-- The nanoseconds the code makes of a reading. -/
def now_ (s n : Int) : Int := unsigned 64 (wrap 64 (signedAddFast 65 (wrap 64 (s * 1000000000)) n))

/-- Whether the reading is before the cutoff. A clock that cannot be read is before no cutoff. -/
def early (now : Option (Int × Int)) (cut : Int) : Bool :=
  match now with
  | some (s, n) => intLt (now_ s n) (unsigned 64 cut)
  | none => false

/-- A result is refused exactly when the fiber is timed, not yet committed, not shielded, and its deadline has
    passed; `expired` is then latched. Otherwise a timed fiber is committed and the poll disarmed. -/
def spec (armed sh cut : Int) (timed committed expired shielding early : Bool) :
    Except Fault (Val × List (Blk × Nat × Nat × List (Option Val × Option Nat))) :=
  let late := timed && !(shielding || committed) && (expired || !early)
  let commit := timed && !late
  seen (.ok (b (!late),
    st (if commit then 0 else armed) ⟨timed, committed || commit, expired || late, sh, cut⟩))

theorem commit_result_exact (now : Option (Int × Int)) (armed sh cut : Int) (timed committed expired : Bool) :
    seen (run now EmittedDeadlineCallsRt.«fiber_commit_result» [] (st armed ⟨timed, committed, expired, sh, cut⟩))
      = spec armed sh cut timed committed expired (!(intEq (asSigned 32 sh) 0)) (early now cut) := by
  cases timed with
  | false =>
    generalize early now cut = e
    generalize (!(intEq (asSigned 32 sh) 0)) = z
    cases committed <;> cases expired <;> kernel_rfl
  | true =>
    have split : run now EmittedDeadlineCallsRt.«fiber_commit_result» [] (st armed ⟨true, committed, expired, sh, cut⟩)
        = (prefix1 now >>= restB now) (st armed ⟨true, committed, expired, sh, cut⟩) := by
      cases committed <;> cases expired <;> kernel_rfl
    have shields : prefix1 now (st armed ⟨true, committed, expired, sh, cut⟩)
        = (prefix1 now (st armed ⟨true, committed, expired, sh, cut⟩)).map
            (setReg 32 (b (!(intEq (asSigned 32 sh) 0)))) := by
      cases committed <;> cases expired <;> kernel_rfl
    have named : run now EmittedDeadlineCallsRt.«fiber_commit_result» [] (st armed ⟨true, committed, expired, sh, cut⟩)
        = patched now (!(intEq (asSigned 32 sh) 0)) (st armed ⟨true, committed, expired, sh, cut⟩) := by
      rw [split]
      unfold patched
      rw [← shields]
      kernel_rfl
    rw [named]
    generalize (!(intEq (asSigned 32 sh) 0)) = z
    by_cases clock : committed = false ∧ expired = false ∧ z = false
    · obtain ⟨rfl, rfl, rfl⟩ := clock
      cases now with
      | none => kernel_rfl
      | some reading =>
        obtain ⟨s, n⟩ := reading
        have reach : patched (some (s, n)) false (st armed ⟨true, false, false, sh, cut⟩)
            = (prefix2 (some (s, n)) >>= after (call (some (s, n))) 16 fn 10 (blk 6).term)
                (st armed ⟨true, false, false, sh, cut⟩) := by kernel_rfl
        have tested : prefix2 (some (s, n)) (st armed ⟨true, false, false, sh, cut⟩)
            = (prefix2 (some (s, n)) (st armed ⟨true, false, false, sh, cut⟩)).map
                (setReg 47 (b (intLt (now_ s n) (unsigned 64 cut)))) := by kernel_rfl
        have both : patched (some (s, n)) false (st armed ⟨true, false, false, sh, cut⟩)
            = clocked (some (s, n)) (intLt (now_ s n) (unsigned 64 cut)) (st armed ⟨true, false, false, sh, cut⟩) := by
          rw [reach]
          unfold clocked
          rw [← tested]
          kernel_rfl
        rw [both]
        show _ = spec armed sh cut true false false false (intLt (now_ s n) (unsigned 64 cut))
        generalize intLt (now_ s n) (unsigned 64 cut) = e
        cases e <;> kernel_rfl
    · generalize early now cut = e
      cases committed <;> cases expired <;> cases z <;>
        first | exact absurd ⟨rfl, rfl, rfl⟩ clock | kernel_rfl

#print axioms commit_result_exact
/-! ### `fiber_deadline_expired` -/

def fnE := EmittedDeadlineCallsRt.fn3
def blkE (i : Nat) : Block := match fnE.blocks[i]? with | some x => x | none => ⟨[], [], .unreachable⟩

/-- Up to and including register 25, `shields != 0`, in a timed fiber. -/
def prefixE : M Env := do
  let env ← execBody (call none) 16 (blkE 0).body []
  let env ← execBody (call none) 16 (blkE 1).body env
  execBody (call none) 16 ((blkE 2).body.take 7) env

def restE (env : Env) : M Val := do
  let env ← execBody (call none) 16 ((blkE 2).body.drop 7) env
  after (call none) 16 fnE 13 (blkE 2).term env

def patchedE (z : Bool) : M Val := fun s0 =>
  match (prefixE s0).map (setReg 25 (b z)) with
  | .ok (env, s1) => restE env s1
  | .error e => .error e

/-- For every fiber: `fiber_deadline_expired` answers 1 exactly when the fiber is timed, neither committed nor
    shielded, and already expired. It writes nothing and never reads the clock. -/
theorem deadline_expired_exact (armed sh cut : Int) (timed committed expired : Bool) :
    seen (run none EmittedDeadlineCallsRt.«fiber_deadline_expired» [] (st armed ⟨timed, committed, expired, sh, cut⟩))
      = seen (.ok (b (timed && !(!(intEq (asSigned 32 sh) 0) || committed) && expired),
          st armed ⟨timed, committed, expired, sh, cut⟩)) := by
  cases timed with
  | false =>
    generalize (!(intEq (asSigned 32 sh) 0)) = z
    cases committed <;> cases expired <;> kernel_rfl
  | true =>
    have split : run none EmittedDeadlineCallsRt.«fiber_deadline_expired» [] (st armed ⟨true, committed, expired, sh, cut⟩)
        = (prefixE >>= restE) (st armed ⟨true, committed, expired, sh, cut⟩) := by
      cases committed <;> cases expired <;> kernel_rfl
    have shields : prefixE (st armed ⟨true, committed, expired, sh, cut⟩)
        = (prefixE (st armed ⟨true, committed, expired, sh, cut⟩)).map
            (setReg 25 (b (!(intEq (asSigned 32 sh) 0)))) := by
      cases committed <;> cases expired <;> kernel_rfl
    have named : run none EmittedDeadlineCallsRt.«fiber_deadline_expired» [] (st armed ⟨true, committed, expired, sh, cut⟩)
        = patchedE (!(intEq (asSigned 32 sh) 0)) (st armed ⟨true, committed, expired, sh, cut⟩) := by
      rw [split]
      unfold patchedE
      rw [← shields]
      kernel_rfl
    rw [named]
    generalize (!(intEq (asSigned 32 sh) 0)) = z
    cases committed <;> cases expired <;> cases z <;> kernel_rfl

#print axioms deadline_expired_exact
end DC
