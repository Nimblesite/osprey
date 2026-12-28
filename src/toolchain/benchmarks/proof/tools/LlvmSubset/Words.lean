/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-LEAF] What the proofs about the C runtime's rules share: the comparisons of a word as facts about the number it
   holds, and a call from one compiled function to another. -/
import LlvmSubset.Operators
namespace LlvmSubset

theorem intLt_false {a b : Int} (no : ¬a < b) : intLt a b = false := by
  cases h : intLt a b
  · rfl
  · exact absurd ((intLt_iff _ _).mp h) no

theorem same_word {a b : Int} (ha : IsInt a) (hb : IsInt b) : intEq (asSigned 64 a) (asSigned 64 b) = decide (a = b) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb, Bool.eq_iff_iff, decide_eq_true_iff]
  exact intEq_iff _ _

theorem less_word {a b : Int} (ha : IsInt a) (hb : IsInt b) : intLt (asSigned 64 a) (asSigned 64 b) = decide (a < b) := by
  rw [show asSigned 64 a = a from kept ha, show asSigned 64 b = b from kept hb, Bool.eq_iff_iff, decide_eq_true_iff]
  exact intLt_iff _ _

/-- A negative number read around a whole turn lands in the upper half. -/
theorem whole_turn {half n : Nat} (low : Int.negOfNat half ≤ .negSucc n) : (half : Int) ≤ Int.negSucc n % ((half + half : Nat) : Int) := by
  have raised := Int.add_le_add_right (show -(half : Int) ≤ .negSucc n from low) ((half : Int) + half)
  rw [Int.neg_add_cancel_left] at raised
  have under := Int.add_lt_add_right (Int.negSucc_lt_zero n) ((half : Int) + half)
  rw [Int.zero_add] at under
  rw [Int.natCast_add, ← Int.add_emod_right, Int.emod_eq_of_lt (Int.le_trans (Int.natCast_nonneg _) raised) under]
  exact raised

theorem unsigned_reads (v : Int) : unsigned 64 v = v % ((2 ^ 64 : Nat) : Int) := rfl

/-- One unsigned comparison asks for a number from zero up to `last`: a negative word reads as one past every such bound. -/
theorem says_within {v : Int} {last : Nat} (word : IsInt v) (small : last < 2 ^ 63) :
    intLt (unsigned 64 v) (Int.ofNat (last + 1)) = decide (0 ≤ v ∧ v ≤ last) := by
  rw [Bool.eq_iff_iff, intLt_iff, decide_eq_true_iff]
  cases v with
  | ofNat n =>
    have reads : unsigned 64 (.ofNat n) = .ofNat n :=
      (unsigned_reads _).trans <| Int.emod_eq_of_lt (Int.natCast_nonneg n) (Int.lt_trans word.2 (by decide))
    rw [reads]
    exact ⟨fun h => ⟨Int.natCast_nonneg n, Int.ofNat_le.mpr (Nat.le_of_lt_succ (Int.ofNat_lt.mp h))⟩,
      fun h => Int.ofNat_lt.mpr (Nat.lt_succ_of_le (Int.ofNat_le.mp h.2))⟩
  | negSucc n =>
    have high : ((2 ^ 63 : Nat) : Int) ≤ unsigned 64 (.negSucc n) := by
      have turned := whole_turn (half := 2 ^ 63) word.1
      rwa [show 2 ^ 63 + 2 ^ 63 = 2 ^ 64 by decide, ← unsigned_reads] at turned
    exact ⟨fun h => absurd (Int.lt_of_le_of_lt high h) (Int.not_lt.mpr (Int.ofNat_le.mpr small)),
      fun h => absurd (Int.negSucc_lt_zero n) (Int.not_lt.mpr h.1)⟩

section Steps
variable {callFn : CallFn} {fuel dst : Nat} {rest : List Instr} {env : Env} {st : St}

/-- A call of one of the module's functions, whose answer the proof knows. -/
theorem step_call {index : Nat} {args : List Nat} {values : List Val} {v : Val} {st' : St}
    (given : evalAll env args = .ok values) (answer : callFn index values st = .ok (v, st')) :
    execBody callFn fuel (.call (some dst) (.fn index) args :: rest) env st =
      execBody callFn fuel rest ((dst, v) :: env) st' := by
  have called : execInstr callFn fuel env (.call (some dst) (.fn index) args) st = .ok ((dst, v) :: env, st') := by
    dsimp only [execInstr, execCall, Bind.bind, StateT.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift]
    rw [given]
    dsimp only [Except.bind]
    rw [answer]
    rfl
  rw [body_step, bind_apply, called]

end Steps

/-- What a function of one block answers when another calls it, once its instructions have run. -/
theorem runFn_returns {m : Module} {fuel index : Nat} {args : List Val} {entry : Block} {rest : List Block}
    {env : Env} {st st' : St} {v : Val} (found : m.funcs[index]? = some ⟨entry :: rest⟩)
    (given : Nat.beq entry.params.length args.length = true)
    (ran : execBody (runFn m fuel) fuel entry.body (entry.params.zip args) st = .ok (env, st'))
    (left : leave ⟨entry :: rest⟩ env entry.term = .ok (.inl v)) : runFn m (fuel + 1) index args st = .ok (v, st') := by
  unfold runFn
  rw [found]
  dsimp only
  rw [given]
  unfold runBlocks
  rw [forcePrefix_eq]
  rw [if_pos rfl]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

end LlvmSubset
