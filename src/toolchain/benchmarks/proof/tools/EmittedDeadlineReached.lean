/- [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] The IR that the release build's command for bin/fiber_runtime.o
   makes of `fiber_deadline_reached` and `fiber_deadline_from_budget`: what the first answers and leaves for every
   fiber field and every clock reading, a failed one included, and what the second answers for every budget when
   the clock cannot be read.
   EXPLANATORY until the tool passes it and two agents who did not write it sign it.
   ASSUMED: LlvmSubset and ir_lean; thread_fiber is not null; one thread touches the fiber during the call, and a
   thread-local global is that thread's cell; the strict aliasing clang's !tbaa claims of this C. The IR is
   clang 21's for Linux: the published GCC, Apple and Windows binaries are not covered. -/
/- WITHDRAWN, do not sign: both theorems. THE MIRROR RULE: `deadline_reached_exact` reads the condition of
   `fiber_deadline_reached` back field by field, and `unread_clock_sets_a_passed_cutoff` reads back one `if`. A break
   kills them and they still enforce nothing the code does not already say. What would: once a poll answers reached,
   every later poll and commit refuses, whatever the clock says. Not proved. -/
import LlvmSubset
import EmittedFiberRelease
open LlvmSubset
namespace FR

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

/-- Block 0: `thread_fiber`. Block 1: the fiber. -/
def st (f : F) : St :=
  { St.empty with mem := [⟨true, false, 8, 0, [(0, .ptr 1 0)], .global, 1, false, [(0,8)]⟩, fiberBlk f] }

/-- `clock_gettime(CLOCK_MONOTONIC, spec)`: it fills `spec` and answers 0, or answers -1 and writes nothing. -/
def clockGettime : Option (Int × Int) → List Val → M Val
  | some (s, n), [.int 1, spec@(.ptr b o)] => do
    storeAt (.int 64) (.int s) spec
    storeAt (.int 64) (.int n) (.ptr b (o + 8))
    pure (.int 0)
  | none, [.int 1, .ptr _ _] => pure (.int (-1))
  | _, _ => fault .badArguments

def call (now : Option (Int × Int)) : CallFn := fun i args =>
  if Nat.beq i EmittedFiberRelease.«clock_gettime» then clockGettime now args else fault .noFunction

def run (now : Option (Int × Int)) (i : Nat) (args : List Val) : M Val :=
  match EmittedFiberRelease.module.funcs[i]? with
  | some ⟨entry :: rest⟩ => runBlocks (call now) 16 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- A block that was there before the call: its header, how many cells and widths it has, and both at the cell
    of `thread_fiber` and at every cell of the fiber. A store moves its cell to the front, so order is left out. -/
def held (m : Blk) : Blk × Nat × Nat × List (Option Val × Option Nat) :=
  ({ m with cells := [], widths := [] }, m.cells.length, m.widths.length,
    [0, 59, 60, 61, 64, 72].map fun o => (m.cells.lookup o, m.widths.lookup o))

/-- The answer, and both blocks that were there before the call. -/
def seen (r : Except Fault (Val × St)) : Except Fault (Val × List (Blk × Nat × Nat × List (Option Val × Option Nat))) :=
  r.map fun (v, s) => (v, (s.mem.take 2).map held)

end FR

open LlvmSubset FR
namespace FR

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
def fn := EmittedFiberRelease.fn0
def body0 := match fn.blocks[0]? with | some x => x.body | none => []
def body1 := match fn.blocks[1]? with | some x => x.body | none => []
def blk (i : Nat) : Block := match fn.blocks[i]? with | some x => x | none => ⟨[], [], .unreachable⟩
/-- Up to and including register 32, `shields != 0`. -/
def prefix1 (now : Option (Int × Int)) : M Env := do
  let env ← execBody (call now) 16 body0 []
  execBody (call now) 16 (body1.take 11) env
def setReg (r : Nat) (w : Val) (p : Env × St) : Env × St := (patch (fun d => if d == r then some w else none) p.1, p.2)

def restB1 (now : Option (Int × Int)) (env : Env) : M Val := do
  let env ← execBody (call now) 16 (body1.drop 11) env
  after (call now) 16 fn 14 (blk 1).term env

def patched (now : Option (Int × Int)) (z : Bool) : M Val := fun s0 =>
  match (prefix1 now s0).map (setReg 32 (b z)) with
  | .ok (env, s1) => restB1 now env s1
  | .error e => .error e

/-- Leave a block by `t` and run the next block's body. -/
def hop (now : Option (Int × Int)) (t : Term) (env : Env) : M Env := do
  let next ← liftM (leave fn env t)
  match next with
  | .inl _ => fault .noBlock
  | .inr (block, env) => execBody (call now) 16 block.body env

/-- From the entry to the comparison with the clock, with register 32 (`shields != 0`) false. -/
def prefix2 (now : Option (Int × Int)) : M Env := fun s0 =>
  (match (prefix1 now s0).map (setReg 32 (b false)) with
   | .ok (env, s1) => (do
       let env ← execBody (call now) 16 (body1.drop 11) env
       let env ← hop now (blk 1).term env
       let env ← hop now (blk 2).term env
       hop now (blk 3).term env : M Env) s1
   | .error e => .error e)

/-- Register 49 is `now < cutoff`. -/
def clocked (now : Option (Int × Int)) (early : Bool) : M Val := fun s0 =>
  match (prefix2 now s0).map (setReg 49 (b early)) with
  | .ok (env, s1) => after (call now) 16 fn 11 (blk 5).term env s1
  | .error e => .error e

/-- The nanoseconds the code makes of a reading. -/
def now_ (s n : Int) : Int := unsigned 64 (wrap 64 (signedAddFast 65 (wrap 64 (s * 1000000000)) n))

/-- Whether the reading is before the cutoff. A clock that cannot be read is before no cutoff. -/
def early (now : Option (Int × Int)) (cut : Int) : Bool :=
  match now with
  | some (s, n) => intLt (now_ s n) (unsigned 64 cut)
  | none => false

/-- The answer, and memory as it was before the call, but for `expired`. -/
def spec (sh cut : Int) (timed committed expired shielding early : Bool) :
    Except Fault (Val × List (Blk × Nat × Nat × List (Option Val × Option Nat))) :=
  let can := timed && !(shielding || committed)
  seen (.ok (b (can && (expired || !early)),
    st ⟨timed, committed, expired || (can && !early), sh, cut⟩))

/-- For every fiber and every clock reading or failure to read: `fiber_deadline_reached` answers 1 exactly when
    the fiber is timed, neither committed nor shielded, and either expired, at or past its cutoff, or the clock
    cannot be read; it then latches `expired`. Every other cell that was
    there before the call, `thread_fiber` included, is as it was. -/
theorem deadline_reached_exact (now : Option (Int × Int)) (sh cut : Int) (timed committed expired : Bool) :
    seen (run now EmittedFiberRelease.«fiber_deadline_reached» [] (st ⟨timed, committed, expired, sh, cut⟩))
      = spec sh cut timed committed expired (!(intEq (asSigned 32 sh) 0)) (early now cut) := by
  have split : run now EmittedFiberRelease.«fiber_deadline_reached» [] (st ⟨timed, committed, expired, sh, cut⟩)
      = (prefix1 now >>= restB1 now) (st ⟨timed, committed, expired, sh, cut⟩) := by
    cases timed <;> cases committed <;> cases expired <;> kernel_rfl
  have shields : prefix1 now (st ⟨timed, committed, expired, sh, cut⟩)
      = (prefix1 now (st ⟨timed, committed, expired, sh, cut⟩)).map
          (setReg 32 (b (!(intEq (asSigned 32 sh) 0)))) := by
    cases timed <;> cases committed <;> cases expired <;> kernel_rfl
  have named : run now EmittedFiberRelease.«fiber_deadline_reached» [] (st ⟨timed, committed, expired, sh, cut⟩)
      = patched now (!(intEq (asSigned 32 sh) 0)) (st ⟨timed, committed, expired, sh, cut⟩) := by
    rw [split]
    unfold patched
    rw [← shields]
    kernel_rfl
  rw [named]
  generalize (!(intEq (asSigned 32 sh) 0)) = z
  by_cases clock : timed = true ∧ committed = false ∧ expired = false ∧ z = false
  · obtain ⟨rfl, rfl, rfl, rfl⟩ := clock
    cases now with
    | none => kernel_rfl
    | some reading =>
      obtain ⟨s, n⟩ := reading
      have reach : patched (some (s, n)) false (st ⟨true, false, false, sh, cut⟩)
          = (prefix2 (some (s, n)) >>= after (call (some (s, n))) 16 fn 11 (blk 5).term)
              (st ⟨true, false, false, sh, cut⟩) := by kernel_rfl
      have tested : prefix2 (some (s, n)) (st ⟨true, false, false, sh, cut⟩)
          = (prefix2 (some (s, n)) (st ⟨true, false, false, sh, cut⟩)).map
              (setReg 49 (b (intLt (now_ s n) (unsigned 64 cut)))) := by kernel_rfl
      have both : patched (some (s, n)) false (st ⟨true, false, false, sh, cut⟩)
          = clocked (some (s, n)) (intLt (now_ s n) (unsigned 64 cut)) (st ⟨true, false, false, sh, cut⟩) := by
        rw [reach]
        unfold clocked
        rw [← tested]
        kernel_rfl
      rw [both]
      show _ = spec sh cut true false false false (intLt (now_ s n) (unsigned 64 cut))
      generalize intLt (now_ s n) (unsigned 64 cut) = e
      cases e <;> kernel_rfl
  · generalize early now cut = e
    cases timed <;> cases committed <;> cases expired <;> cases z <;>
      first | exact absurd ⟨rfl, rfl, rfl, rfl⟩ clock | kernel_rfl

/-- For every budget: a cutoff set while the clock cannot be read is 0, which `deadline_reached_exact` shows
    every later call finds passed, whether or not the clock can be read by then. -/
theorem unread_clock_sets_a_passed_cutoff (budget : Int) :
    (run none EmittedFiberRelease.«fiber_deadline_from_budget» [.int budget] St.empty).map (·.1)
      = .ok (.int 0) := by
  kernel_rfl

#print axioms deadline_reached_exact
#print axioms unread_clock_sets_a_passed_cutoff
end FR
