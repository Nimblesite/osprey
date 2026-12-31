/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-LEAF] Running a function of several blocks, one block at a time: each
   block's instructions are stepped through as in `Leaf.lean`, then its last line
   says where the run goes. -/
import LlvmSubset.Leaf
namespace LlvmSubset

section Blocks
variable {callFn : CallFn} {fuel steps : Nat} {f : Func} {block next : Block} {env after entered : Env} {st st' : St}

/-- A block whose instructions have run goes where its last line leads. -/
theorem jumps (ran : execBody callFn fuel block.body env st = .ok (after, st'))
    (left : leave f after block.term = .ok (.inr (next, entered))) :
    runBlocks callFn fuel f (steps + 1) block env st = runBlocks callFn fuel f steps next entered st' := by
  conv => lhs; unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]

/-- A block whose last line returns answers it. -/
theorem answers {v : Val} (ran : execBody callFn fuel block.body env st = .ok (after, st'))
    (left : leave f after block.term = .ok (.inl v)) :
    runBlocks callFn fuel f (steps + 1) block env st = .ok (v, st') := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

/-- A block that forks on a flag: to a block that takes nothing, or to one that takes one word. -/
theorem forks {c t e x param : Nat} {b : Bool} {w : Val} {hit miss : Block}
    (ran : execBody callFn fuel block.body env st = .ok (after, st'))
    (term : block.term = .condBr c t [] e [x]) (decides : evalOp after c = .ok (flag b))
    (taken : f.blocks[t]? = some hit) (bare : hit.params = []) (other : f.blocks[e]? = some miss)
    (one : miss.params = [param]) (passed : evalOp after x = .ok w) :
    runBlocks callFn fuel f (steps + 1) block env st =
      if b then runBlocks callFn fuel f steps hit after st'
      else runBlocks callFn fuel f steps miss ((param, w) :: after) st' := by
  cases b
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, flag, isZeroVal, enter, other, one, evalAll,
      passed, Functor.map, Except.map]
    rfl
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, flag, isZeroVal, enter, taken, bare, evalAll,
      Functor.map, Except.map]
    rfl

/-- A block that forks on a flag to one of two blocks that take nothing. -/
theorem turns {c t e : Nat} {b : Bool} {hit miss : Block} (ran : execBody callFn fuel block.body env st = .ok (after, st'))
    (term : block.term = .condBr c t [] e []) (decides : evalOp after c = .ok (flag b))
    (taken : f.blocks[t]? = some hit) (bare : hit.params = []) (other : f.blocks[e]? = some miss) (bare' : miss.params = []) :
    runBlocks callFn fuel f (steps + 1) block env st = runBlocks callFn fuel f steps (if b then hit else miss) after st' := by
  refine jumps ran ?_
  rw [term]
  cases b <;> simp only [leave, decides, Bind.bind, Except.bind, flag, isZeroVal, enter, taken, bare, other, bare',
    evalAll, Functor.map, Except.map] <;> rfl

end Blocks
end LlvmSubset
