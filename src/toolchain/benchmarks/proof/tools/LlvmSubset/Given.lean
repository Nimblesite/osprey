/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-GIVEN] Running one compiled function that calls another by an address which it reads from memory, whatever
   stands at that address, on a block anywhere in any memory. The library does not import this file: only gates that use it
   build it. -/
import LlvmSubset.Blocks
import LlvmSubset.Words
namespace LlvmSubset.Given
open LlvmSubset

/-- Run function `index` of `m` alone on `args`. Each call that it makes reaches `given`, which gets the address it calls and what it
    hands over. A theorem that holds for every `given` speaks of whatever stands there. -/
def runGiven (m : Module) (given : CallFn) (index : Nat) (args : List Val) : M Val :=
  match m.funcs[index]? with
  | none => fault .noFunction
  | some f =>
    match f.blocks with
    | [] => fault .noBlock
    | entry :: _ =>
      if Nat.beq entry.params.length args.length then runBlocks given 4 f 16 entry (entry.params.zip args)
      else fault .badArguments

/-- A live block of `size` bytes from the C allocator, with these words in it. -/
def raw (size : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat)) : Blk := ⟨true, true, size, 0, cells, .raw, 1, false, widths⟩

/-- The state `s`, but its memory holds `blk` behind the blocks `before` it and in front of those `after` it. -/
def among (s : St) (before after : Mem) (blk : Blk) : St := { s with mem := before ++ blk :: after }

/-- `s` after `count` more reads or writes of block `b`. -/
def touched (b : Nat) : Nat → St → St
  | 0, s => s
  | count + 1, s => touched b count { s with log := (b, .read b) :: s.log }

section Block
variable {s : St} {before after : Mem} {blk new : Blk} {size off : Nat} {cells kept : List (Nat × Val)} {widths left : List (Nat × Nat)} {ty : Ty} {v : Val}

theorem getBlk_here : ∀ before : Mem, getBlk (before ++ blk :: after) before.length = some blk
  | [] => rfl
  | _ :: rest => getBlk_here rest

theorem setBlk_here : ∀ before : Mem, setBlk (before ++ blk :: after) before.length new = before ++ new :: after
  | [] => rfl
  | first :: rest => congrArg (first :: ·) (setBlk_here rest)

theorem live_here {dead : Fault} : liveBlk dead before.length (among s before after (raw size cells widths)) =
    .ok (raw size cells widths, among s before after (raw size cells widths)) := by
  dsimp only [liveBlk, among]
  rw [getBlk_here]; rfl

theorem touch_here : touch before.length cells .raw (among s before after (raw size cells widths)) =
    .ok ((), among (touched before.length 1 s) before after (raw size cells widths)) := by
  dsimp only [touch, among]
  rw [getBlk_here]
  dsimp only [raw]
  rw [if_pos rfl, setBlk_here]; rfl

theorem touchWithWidths_here {cells' : List (Nat × Val)} {widths' : List (Nat × Nat)} :
    touchWithWidths before.length cells' widths' .raw (among s before after (raw size cells widths)) =
      .ok ((), among (touched before.length 1 s) before after (raw size cells' widths')) := by
  dsimp only [touchWithWidths, among]
  rw [getBlk_here]
  dsimp only [raw]
  rw [if_pos rfl, setBlk_here]; rfl

/-- A word is read as it was written. -/
theorem reads (inside : Nat.ble (off + ty.size) size = true) (found : lookupReg off cells = some v)
    (wide : lookupWidth off widths = some ty.size) :
    loadAt ty (.ptr before.length off) (among s before after (raw size cells widths)) =
      .ok (v, among (touched before.length 1 s) before after (raw size cells widths)) := by
  have one : loadRawCell ty before.length off (raw size cells widths) (among s before after (raw size cells widths)) =
      .ok (v, among (touched before.length 1 s) before after (raw size cells widths)) := by
    dsimp only [loadRawCell, raw]
    rw [if_pos inside, found, wide]
    dsimp only
    rw [Nat.beq_refl, if_pos rfl]
    dsimp only [Bind.bind]
    have at_ := touch_here (s := s) (before := before) (after := after) (size := size) (cells := cells) (widths := widths)
    dsimp only [raw] at at_
    rw [at_]; rfl
  dsimp only [loadAt, loadFrom, Bind.bind]
  rw [live_here]
  exact one

/-- A word is written over those that it covers, `kept` being the others. -/
theorem writes (inside : Nat.ble (off + ty.size) size = true)
    (pruned : ∀ k : List (Nat × Val) → List (Nat × Nat) → M Unit, pruneOverlapK off ty.size cells widths k = k kept left) :
    storeAt ty v (.ptr before.length off) (among s before after (raw size cells widths)) =
      .ok ((), among (touched before.length 1 s) before after (raw size ((off, v) :: kept) ((off, ty.size) :: left))) := by
  dsimp only [storeAt, storeInto, Bind.bind]
  rw [live_here]
  dsimp only [storeAtRaw, raw]
  rw [if_pos inside, pruned, forceVal_eq, forceCellSpine_eq, forceWidths_eq]
  exact touchWithWidths_here

end Block

section Steps
variable {given : CallFn} {fuel : Nat} {env : Env} {st st' : St}

theorem step_load {dst pointer : Nat} {ty : Ty} {p v : Val} {rest : List Instr} (at' : evalOp env pointer = .ok p) (found : loadAt ty p st = .ok (v, st')) :
    execBody given fuel (.load dst ty pointer :: rest) env st = execBody given fuel rest ((dst, v) :: env) st' := by
  refine step_ran ?_
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [at']
  dsimp only [Pure.pure]
  rw [found]

theorem step_store {value pointer : Nat} {ty : Ty} {p v : Val} {rest : List Instr} (what : evalOp env value = .ok v) (at' : evalOp env pointer = .ok p)
    (done : storeAt ty v p st = .ok ((), st')) :
    execBody given fuel (.store ty value pointer :: rest) env st = execBody given fuel rest env st' := by
  refine step_ran ?_
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [what, at']
  dsimp only [Pure.pure]
  rw [done]

theorem step_rmw {dst pointer operand : Nat} {op : RmwOp} {ty : Ty} {p x v new : Val} {rest : List Instr} {mid : St} (at' : evalOp env pointer = .ok p)
    (by' : evalOp env operand = .ok x) (found : loadAt ty p st = .ok (v, mid)) (made : rmw op ty.bits v x = .ok new) (done : storeAt ty new p mid = .ok ((), st')) :
    execBody given fuel (.atomicrmw dst op ty pointer operand :: rest) env st = execBody given fuel rest ((dst, v) :: env) st' := by
  refine step_ran ?_
  dsimp only [execInstr, rmwAt, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [at', by']
  dsimp only [Pure.pure]
  rw [found]
  dsimp only
  rw [made]
  dsimp only
  rw [done]

/-- An address some bytes further on in the block. -/
theorem step_inbounds {s : St} {before after : Mem} {size dst base from' to' : Nat} {ty : Ty} {cells : List (Nat × Val)} {widths : List (Nat × Nat)}
    {indices : List Index} {rest : List Instr} (at' : evalOp env base = .ok (.ptr before.length from')) (goes : offsetOf env ty base indices = .ok (.ptr before.length to'))
    (starts : Nat.ble from' size = true) (ends : Nat.ble to' size = true) :
    execBody given fuel (.gepInbounds dst ty base indices :: rest) env (among s before after (raw size cells widths)) =
      execBody given fuel rest ((dst, .ptr before.length to') :: env) (among s before after (raw size cells widths)) := by
  refine step_ran ?_
  have stays : stayInside (.ptr before.length from') (.ptr before.length to') (among s before after (raw size cells widths)) =
      .ok (.ptr before.length to', among s before after (raw size cells widths)) := by
    dsimp only [stayInside, currentMem, among, Bind.bind]
    rw [getBlk_here]
    dsimp only [raw]
    rw [starts, ends]; rfl
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [at', goes]
  dsimp only [Pure.pure]
  rw [stays]

/-- A call through an address: whatever `given` does with it, in the memory of that moment. -/
theorem step_call {target n : Nat} {args : List Nat} {values : List Val} {rest : List Instr} (at' : evalOp env target = .ok (.int n)) (handed : evalAll env args = .ok values) :
    execBody given fuel (.call none (.reg target) args :: rest) env st = (given n values >>= fun _ => execBody given fuel rest env) st := by
  have called : execInstr given fuel env (.call none (.reg target) args) st = (given n values >>= fun _ => pure env) st := by
    have reaches : callAt given values (.int n) = given n values := by
      dsimp only [callAt]
      rw [intLt_false (Int.not_lt.mpr (Int.natCast_nonneg n)), if_neg Bool.false_ne_true]; rfl
    dsimp only [execInstr, execCall, Bind.bind, liftM, monadLift, MonadLift.monadLift]
    rw [at', handed]
    dsimp only [Pure.pure]
    rw [reaches]; rfl
  dsimp only [Bind.bind] at called ⊢
  cases ran : given n values st with
  | ok answer => obtain ⟨_, next⟩ := answer; rw [ran] at called; exact step_ran called
  | error e =>
    rw [ran] at called
    dsimp only [execBody]
    rw [settledWhen_eq]
    dsimp only [Bind.bind]
    rw [called]

/-- A block in which something goes wrong ends the run. -/
theorem stops {f : Func} {block : Block} {steps : Nat} {e : Fault} (ran : execBody given fuel block.body env st = .error e) :
    runBlocks given fuel f (steps + 1) block env st = .error e := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind]
  rw [ran]

end Steps
end LlvmSubset.Given
