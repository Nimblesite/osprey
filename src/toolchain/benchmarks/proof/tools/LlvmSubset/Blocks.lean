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
variable {callFn : CallFn} {fuel steps : Nat} {f : Func} {block next : Block} {env after entered : Env}

/-- A block whose instructions have run goes where its last line leads. -/
theorem jumps (ran : execBody callFn fuel block.body env St.empty = .ok (after, St.empty))
    (left : leave f after block.term = .ok (.inr (next, entered))) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = runBlocks callFn fuel f steps next entered St.empty := by
  conv => lhs; unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]

/-- A block whose last line returns answers it. -/
theorem answers {v : Val} (ran : execBody callFn fuel block.body env St.empty = .ok (after, St.empty))
    (left : leave f after block.term = .ok (.inl v)) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = .ok (v, St.empty) := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

/-- A block with an instruction the machine cannot do answers nothing. -/
theorem stops {fault : Fault} (ran : execBody callFn fuel block.body env St.empty = .error fault) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = .error fault := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]

/-- A block that forks on a flag: to a block that takes nothing, or to one that takes one word. -/
theorem forks {c t e x param : Nat} {b : Bool} {w : Val} {hit miss : Block}
    (ran : execBody callFn fuel block.body env St.empty = .ok (after, St.empty))
    (term : block.term = .condBr c t [] e [x]) (decides : evalOp after c = .ok (flag b))
    (taken : f.blocks[t]? = some hit) (bare : hit.params = []) (other : f.blocks[e]? = some miss)
    (one : miss.params = [param]) (passed : evalOp after x = .ok w) :
    runBlocks callFn fuel f (steps + 1) block env St.empty =
      if b then runBlocks callFn fuel f steps hit after St.empty
      else runBlocks callFn fuel f steps miss ((param, w) :: after) St.empty := by
  have condition : decided (flag b) = .ok (flag b) := by cases b <;> rfl
  cases b
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, condition, flag, isZeroVal, enter, other, one, evalAll,
      passed, Functor.map, Except.map]
    rfl
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, condition, flag, isZeroVal, enter, taken, bare, evalAll,
      Functor.map, Except.map]
    rfl

end Blocks
end LlvmSubset
