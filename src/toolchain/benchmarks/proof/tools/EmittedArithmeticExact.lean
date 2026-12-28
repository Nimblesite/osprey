/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] For every pair of `int` values, the code the compiler emits for `try (a + b)`,
   `try (a - b)`, `try (a * b)`, `try intDiv(a, b)` and `try (a % b)`
   (`src/osprey/examples/proof/safety/checked_arith.osp`) answers the exact number, or the right fault when there is
   none to answer: `Overflow` when the number does not fit, `DivideByZero` and `RemainderByZero` for a zero divisor.

   `EmittedSafetyChecks.lean` runs the same module on chosen numbers. Here the operands are variables: the kernel runs
   the code up to each instruction that looks at them, `LlvmSubset/Operators.lean` says what that instruction
   answers, and the kernel goes on ([IR-LEAN-STEPS]). The IR is what `osprey --llvm` prints. No optimiser ran on it.

   Each operator calls a function that the compiler generates from `checked_math.lean` ([ARITH-CHECKED-MATH]).
   `CheckedMathProofs.lean` is about that Lean definition, and the generator that writes the IR is not proved, so the
   first theorems here are about the IR it wrote for `int`: what `@osp.CheckedMath.divSigned.i64` and the others
   answer for every pair of operands and any state of the memory, which they leave as it was.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_mem_boot`, `osp_prof_boot`, `osp_release`) does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean`
   and the files beside it). `_test_gate_runtime-table` tests that description against the C runtime on scripted
   calls, and is not known to cover every call listed here. No theorem ties the description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedSafetySeen

namespace EmittedArithmeticExact
open LlvmSubset EmittedSafetyChecks

/-- `Success(value)`, and the one block that holds it. -/
def success (value : Int) : Option ResultSeen := some ⟨some (.int 0), some (.int value), .none, 1⟩

/-- `Error` with the kind of fault, its fault record and the box around that. -/
def failure (kind : FaultKindSeen) : Option ResultSeen := some ⟨some (.int 2), some (.int 0), kind, 3⟩

/-- The emitted function `index`, and its block `at'`. -/
def code (index : Nat) : Func := (EmittedSafetyMod.module.funcs[index]?).getD ⟨[]⟩
def block (index at' : Nat) : Block := ((code index).blocks[at']?).getD ⟨[], [], .unreachable⟩

/-! ### The generated functions -/

/-- A call of function `index` that stands before `body` in its block `at'`, with `steps` blocks still allowed. -/
def standing (steps index at' : Nat) (body : List Instr) (env : Env) : M Val :=
  remaining (runFn EmittedSafetyMod.module 6) 6 (code index) steps body (block index at').term env

/-- What the call of a generated function answers: the state is the one it was given. -/
def asked (index : Nat) (a b : Int) (s : St) : Except Fault (Val × St) :=
  runFn EmittedSafetyMod.module 7 index [.int a, .int b] s

theorem one_intrinsic {index : Nat} {op : OvfOp} {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St)
    (starts : asked index a b s = standing 6 index 0 [.ovf 2 op (.int 64) 0 1] [(0, .int a), (1, .int b)] s)
    (ends : ∀ n over, standing 6 index 0 [] [(2, .pair n [over]), (0, .int a), (1, .int b)] s = .ok (.pair n [over], s)) :
    asked index a b s = .ok (.pair (wrap 64 (exact op a b)) [!decide (IsInt (exact op a b))], s) := by
  have ran : execPure [(0, .int a), (1, .int b)] (.ovf 2 op (.int 64) 0 1) =
      .ok ((2, .pair (wrap 64 (exact op a b)) [!decide (IsInt (exact op a b))]) :: [(0, .int a), (1, .int b)]) :=
    congrArg (bound [(0, .int a), (1, .int b)] 2) (ovf_answers op ha hb)
  rw [starts, standing, remaining_computed rfl ran]
  exact ends _ _

theorem addSigned_every {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St) :
    asked EmittedSafetyMod.«osp.CheckedMath.addSigned.i64(i64,i64)» a b s =
      .ok (.pair (wrap 64 (a + b)) [!decide (IsInt (a + b))], s) :=
  one_intrinsic (op := .sadd) ha hb s (by kernel_rfl) (fun _ _ => by kernel_rfl)

theorem subSigned_every {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St) :
    asked EmittedSafetyMod.«osp.CheckedMath.subSigned.i64(i64,i64)» a b s =
      .ok (.pair (wrap 64 (a - b)) [!decide (IsInt (a - b))], s) :=
  one_intrinsic (op := .ssub) ha hb s (by kernel_rfl) (fun _ _ => by kernel_rfl)

theorem mulSigned_every {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St) :
    asked EmittedSafetyMod.«osp.CheckedMath.mulSigned.i64(i64,i64)» a b s =
      .ok (.pair (wrap 64 (a * b)) [!decide (IsInt (a * b))], s) :=
  one_intrinsic (op := .smul) ha hb s (by kernel_rfl) (fun _ _ => by kernel_rfl)

/-- The registers of `divSigned` where it looks at its divisor. -/
def readyDiv (a b : Int) : Env :=
  [(7, .poison), (6, .int 1), (5, .int 0), (4, .int (-1)), (3, .int least), (2, .int 0), (0, .int a), (1, .int b)]

theorem divSigned_every {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St) :
    asked EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» a b s =
      if b = 0 then .ok (.pair 0 [true, false], s)
      else if IsInt (a.tdiv b) then .ok (.pair (a.tdiv b) [false, false], s)
      else .ok (.pair 0 [false, true], s) := by
  -- Looked at by themselves first: the kernel refuses another instruction here at once, where the runs below would
  -- compute a quotient of unknown numbers and need more than 10 GB.
  have decides_here : (block EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 2).body =
      [.icmp 9 .eq (.int 64) 0 3, .icmp 10 .eq (.int 64) 1 4, .bin 11 .and (.int 1) 9 10] := by kernel_rfl
  have divides_here : (block EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 4).body =
      [.bin 12 .sdiv (.int 64) 0 1] := by kernel_rfl
  have starts : asked EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» a b s =
      standing 6 EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 0 [.icmp 8 .eq (.int 64) 1 2] (readyDiv a b) s := by
    kernel_rfl
  have zero' : execPure (readyDiv a b) (.icmp 8 .eq (.int 64) 1 2) = .ok ((8, bit (decide (b = 0))) :: readyDiv a b) :=
    congrArg (bound (readyDiv a b) 8) (equal_answers hb zero_is_int)
  rw [starts, standing, remaining_computed rfl zero']
  by_cases zero : b = 0
  · rw [if_pos zero, decide_eq_true zero]; kernel_rfl
  rw [if_neg zero, decide_eq_false zero]
  have enters : standing 6 EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 0 [] ((8, bit false) :: readyDiv a b) s =
      standing 5 EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 2
        [.icmp 9 .eq (.int 64) 0 3, .icmp 10 .eq (.int 64) 1 4, .bin 11 .and (.int 1) 9 10]
        ((8, bit false) :: readyDiv a b) s := by kernel_rfl
  have edge' (m : Bool) : execPure ((9, bit m) :: (8, bit false) :: readyDiv a b) (.icmp 10 .eq (.int 64) 1 4) =
      .ok ((10, bit (decide (b = -1))) :: (9, bit m) :: (8, bit false) :: readyDiv a b) :=
    congrArg (bound ((9, bit m) :: (8, bit false) :: readyDiv a b) 10) (equal_answers hb minus_one_is_int)
  have least' : execPure ((8, bit false) :: readyDiv a b) (.icmp 9 .eq (.int 64) 0 3) =
      .ok ((9, bit (decide (a = least))) :: (8, bit false) :: readyDiv a b) :=
    congrArg (bound ((8, bit false) :: readyDiv a b) 9) (equal_answers ha least_is_int)
  refine enters.trans ?_
  rw [standing, remaining_computed rfl least', remaining_computed rfl (edge' _)]
  by_cases past : a = least ∧ b = -1
  · rw [if_neg fun inside => (quotient_fits ha zero).mp inside past, decide_eq_true past.1, decide_eq_true past.2]
    kernel_rfl
  rw [if_pos ((quotient_fits ha zero).mpr past)]
  have divides (m n : Bool) (go : (m && n) = false) :
      standing 5 EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 2 [.bin 11 .and (.int 1) 9 10]
          ((10, bit n) :: (9, bit m) :: (8, bit false) :: readyDiv a b) s =
        standing 4 EmittedSafetyMod.«osp.CheckedMath.divSigned.i64(i64,i64)» 4 [.bin 12 .sdiv (.int 64) 0 1]
          ((11, bit false) :: (10, bit n) :: (9, bit m) :: (8, bit false) :: readyDiv a b) s := by
    cases m <;> cases n <;> first | exact absurd go (by decide) | kernel_rfl
  have quotient (env : Env) (left : evalOp env 0 = .ok (.int a)) (right : evalOp env 1 = .ok (.int b)) :
      execPure env (.bin 12 .sdiv (.int 64) 0 1) = .ok ((12, .int (a.tdiv b)) :: env) := by
    show bound env 12 (ofTwo env 0 1 (binary .sdiv 64)) = _
    rw [ofTwo, left, right]
    exact congrArg (bound env 12) (quotient_answers ha hb zero past)
  refine (divides _ _ ?_).trans ?_
  · rw [Bool.and_eq_false_iff, decide_eq_false_iff_not, decide_eq_false_iff_not]
    exact Decidable.not_and_iff_or_not.mp past
  rw [standing, remaining_computed rfl (quotient _ rfl rfl)]
  cases decide (a = least) <;> cases decide (b = -1) <;> kernel_rfl

/-- The registers of `remSigned` where it looks at its divisor. -/
def readyRem (a b : Int) : Env :=
  [(6, .poison), (5, .int 1), (4, .int 0), (3, .int (-1)), (2, .int 0), (0, .int a), (1, .int b)]

theorem remSigned_every {a b : Int} (ha : IsInt a) (hb : IsInt b) (s : St) :
    asked EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» a b s =
      if b = 0 then .ok (.pair 0 [true], s) else .ok (.pair (a.tmod b) [false], s) := by
  have starts : asked EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» a b s =
      standing 6 EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 0 [.icmp 7 .eq (.int 64) 1 2] (readyRem a b) s := by
    kernel_rfl
  have zero' : execPure (readyRem a b) (.icmp 7 .eq (.int 64) 1 2) = .ok ((7, bit (decide (b = 0))) :: readyRem a b) :=
    congrArg (bound (readyRem a b) 7) (equal_answers hb zero_is_int)
  rw [starts, standing, remaining_computed rfl zero']
  by_cases zero : b = 0
  · rw [if_pos zero, decide_eq_true zero]; kernel_rfl
  rw [if_neg zero, decide_eq_false zero]
  have enters : standing 6 EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 0 [] ((7, bit false) :: readyRem a b) s =
      standing 5 EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 2 [.icmp 8 .eq (.int 64) 1 3]
        ((7, bit false) :: readyRem a b) s := by kernel_rfl
  have one' : execPure ((7, bit false) :: readyRem a b) (.icmp 8 .eq (.int 64) 1 3) =
      .ok ((8, bit (decide (b = -1))) :: (7, bit false) :: readyRem a b) :=
    congrArg (bound ((7, bit false) :: readyRem a b) 8) (equal_answers hb minus_one_is_int)
  refine enters.trans ?_
  rw [standing, remaining_computed rfl one']
  by_cases one : b = -1
  · rw [decide_eq_true one, one, Int.tmod_neg, Int.tmod_one]; kernel_rfl
  rw [decide_eq_false one]
  -- Looked at by itself first: the kernel refuses another instruction here at once, where the run below would
  -- compute a quotient of unknown numbers and need more than 10 GB.
  have divides_here : (block EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 4).body =
      [.bin 9 .srem (.int 64) 0 1] := by kernel_rfl
  have divides : standing 5 EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 2 []
        ((8, bit false) :: (7, bit false) :: readyRem a b) s =
      standing 4 EmittedSafetyMod.«osp.CheckedMath.remSigned.i64(i64,i64)» 4 [.bin 9 .srem (.int 64) 0 1]
        ((8, bit false) :: (7, bit false) :: readyRem a b) s := by kernel_rfl
  have rest : execPure ((8, bit false) :: (7, bit false) :: readyRem a b) (.bin 9 .srem (.int 64) 0 1) =
      .ok ((9, .int (a.tmod b)) :: (8, bit false) :: (7, bit false) :: readyRem a b) :=
    congrArg (bound ((8, bit false) :: (7, bit false) :: readyRem a b) 9)
      (remainder_answers ha hb zero fun edge => one edge.2)
  refine divides.trans ?_
  rw [standing, remaining_computed rfl rest]
  kernel_rfl

/-! ### The operators, from the first instruction of a function that uses them -/

/-- The registers and the state of function `index` after the first `count` instructions of a call. -/
def reached (index count : Nat) (a b : Int) : Env × St :=
  match execBody (runFn EmittedSafetyMod.module 7) 7 ((block index 0).body.take count) [(0, .int a), (1, .int b)] St.empty with
  | .ok after => after
  | .error _ => ([], St.empty)

/-- What `index` does once the call it makes after `count` instructions has answered `v` into register `into`. -/
def resumed (index count into : Nat) (a b : Int) (v : Val) : Option ResultSeen :=
  seen (remaining (runFn EmittedSafetyMod.module 7) 7 (code index) 7 ((block index 0).body.drop (count + 1))
    (block index 0).term ((into, v) :: (reached index count a b).1) (reached index count a b).2)

theorem parameters_run (c : CallFn) (fuel steps : Nat) (f : Func) (entry : Block) (env : Env) :
    runBlocks c fuel f (steps + 1) entry env = remaining c fuel f steps entry.body entry.term env := by
  rw [runBlocks, forcePrefix_eq]
  rfl

/-- A run of `index` is a run of its first block. -/
theorem observed_from_entry {index : Nat} {f : Func} {entry : Block} {rest : List Block} (a b : Int)
    (found : EmittedSafetyMod.module.funcs[index]? = some f) (begins : f.blocks = entry :: rest)
    (parameters : entry.params = [0, 1]) :
    observeResult index a b =
      seen (remaining (runFn EmittedSafetyMod.module 7) 7 f 7 entry.body entry.term [(0, .int a), (1, .int b)] St.empty) := by
  show seen (runFn EmittedSafetyMod.module 8 index [.int a, .int b] St.empty) = _
  rw [runFn, found]
  dsimp only
  rw [begins]
  dsimp only
  rw [parameters]
  rw [if_pos (by rfl), parameters_run]
  rfl

theorem answered_call {index count into callee : Nat} {a b : Int} {v : Val}
    (found : EmittedSafetyMod.module.funcs[index]? = some (code index))
    (begins : (code index).blocks = block index 0 :: (code index).blocks.tail)
    (parameters : (block index 0).params = [0, 1])
    (holds : (block index 0).body =
      (block index 0).body.take count ++ .call (some into) (.fn callee) [0, 1] :: (block index 0).body.drop (count + 1))
    (ran : execBody (runFn EmittedSafetyMod.module 7) 7 ((block index 0).body.take count) [(0, .int a), (1, .int b)] St.empty =
      .ok ((reached index count a b).1, (reached index count a b).2))
    (operands : evalAll (reached index count a b).1 [0, 1] = .ok [.int a, .int b])
    (answers : asked callee a b (reached index count a b).2 = .ok (v, (reached index count a b).2)) :
    observeResult index a b = resumed index count into a b v := by
  rw [observed_from_entry a b found begins parameters, holds, remaining_append ran]
  refine congrArg seen (remaining_append (first := [_]) ?_)
  have calls : execInstr (runFn EmittedSafetyMod.module 7) 7 (reached index count a b).1 (.call (some into) (.fn callee) [0, 1]) =
      (liftM (evalAll (reached index count a b).1 [0, 1]) >>= fun values =>
        runFn EmittedSafetyMod.module 7 callee values >>= fun v => pure (answered (reached index count a b).1 v (some into))) := rfl
  have made : execInstr (runFn EmittedSafetyMod.module 7) 7 (reached index count a b).1 (.call (some into) (.fn callee) [0, 1])
      (reached index count a b).2 = .ok ((into, v) :: (reached index count a b).1, (reached index count a b).2) := by
    rw [calls, operands]
    show (runFn EmittedSafetyMod.module 7 callee [.int a, .int b] >>= fun v =>
      (pure (answered (reached index count a b).1 v (some into)) : M Env)) (reached index count a b).2 = _
    rw [bind_apply, show runFn EmittedSafetyMod.module 7 callee [.int a, .int b] (reached index count a b).2 = _ from answers]
    rfl
  rw [body_step, bind_apply, made]
  rfl

theorem tryAdd_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.tryAdd a b = if IsInt (a + b) then success (a + b) else failure .overflow := by
  rw [answered_call (count := 25) (into := 22) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (addSigned_every ha hb _)]
  by_cases fits : IsInt (a + b)
  · rw [if_pos fits, decide_eq_true fits, kept fits]; kernel_rfl
  · rw [if_neg fits, decide_eq_false fits]; kernel_rfl

theorem trySub_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.trySub a b = if IsInt (a - b) then success (a - b) else failure .overflow := by
  rw [answered_call (count := 25) (into := 22) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (subSigned_every ha hb _)]
  by_cases fits : IsInt (a - b)
  · rw [if_pos fits, decide_eq_true fits, kept fits]; kernel_rfl
  · rw [if_neg fits, decide_eq_false fits]; kernel_rfl

theorem tryMul_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.tryMul a b = if IsInt (a * b) then success (a * b) else failure .overflow := by
  rw [answered_call (count := 25) (into := 22) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (mulSigned_every ha hb _)]
  by_cases fits : IsInt (a * b)
  · rw [if_pos fits, decide_eq_true fits, kept fits]; kernel_rfl
  · rw [if_neg fits, decide_eq_false fits]; kernel_rfl

theorem tryIntDiv_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.tryIntDiv a b =
      if b = 0 then failure .divideByZero
      else if IsInt (a.tdiv b) then success (a.tdiv b) else failure .overflow := by
  have answers := divSigned_every ha hb (reached EmittedSafetyMod.tryIntDiv 27 a b).2
  by_cases zero : b = 0
  · rw [if_pos zero] at answers ⊢
    rw [answered_call (count := 27) (into := 24) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) answers]; kernel_rfl
  rw [if_neg zero] at answers ⊢
  by_cases fits : IsInt (a.tdiv b)
  · rw [if_pos fits] at answers ⊢
    rw [answered_call (count := 27) (into := 24) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) answers]; kernel_rfl
  · rw [if_neg fits] at answers ⊢
    rw [answered_call (count := 27) (into := 24) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) answers]; kernel_rfl

theorem tryIntRem_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.tryIntRem a b =
      if b = 0 then failure .remainderByZero else success (a.tmod b) := by
  have answers := remSigned_every ha hb (reached EmittedSafetyMod.tryIntRem 25 a b).2
  by_cases zero : b = 0
  · rw [if_pos zero] at answers ⊢
    rw [answered_call (count := 25) (into := 22) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) answers]; kernel_rfl
  · rw [if_neg zero] at answers ⊢
    rw [answered_call (count := 25) (into := 22) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) (by kernel_rfl) answers]; kernel_rfl

end EmittedArithmeticExact
