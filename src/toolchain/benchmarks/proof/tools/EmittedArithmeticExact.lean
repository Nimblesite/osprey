/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] For every pair of `int` values, the code the compiler emits for `try (a + b)`,
   `try (a - b)`, `try (a * b)`, `try intDiv(a, b)` and `try (a % b)`
   (`src/osprey/examples/proof/safety/checked_arith.osp`) answers the exact number, or the right fault when there is
   none to answer: `Overflow` when the number does not fit, `DivideByZero` and `RemainderByZero` for a zero divisor.

   `EmittedSafetyChecks.lean` runs the same module on chosen numbers. Here the operands are variables: the kernel runs
   the code up to each instruction that looks at them, `LlvmSubset/Operators.lean` says what that instruction
   answers, and the kernel goes on ([IR-LEAN-STEPS]).

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_mem_boot`, `osp_prof_boot`, `osp_release`) does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean`
   and the files beside it). `_test_gate_runtime-table` tests that description against the C runtime on scripted
   calls, and is not known to cover every call listed here. No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedSafetySeen

namespace EmittedArithmeticExact
open LlvmSubset EmittedSafetyChecks

/-- `Success(value)`, and the one block that holds it. -/
def success (value : Int) : Option ResultSeen := some ⟨some (.int 0), some (.int value), .none, 1⟩

/-- `Error` with the kind of fault, its fault record and the box around that. -/
def failure (kind : FaultKindSeen) : Option ResultSeen := some ⟨some (.int 2), some (.int 0), kind, 3⟩

def code (index : Nat) : Func := (EmittedSafetyMod.module.funcs[index]?).getD ⟨[]⟩
def term (index : Nat) : Term := match (code index).blocks with | entry :: _ => entry.term | [] => .unreachable

/-- What function `index` does once it has left its first block for its second. -/
def second (index : Nat) : List Instr := match (code index).blocks with | _ :: next :: _ => next.body | _ => []

/-- A call of function `index` that stands before `body` with `env` in its registers. -/
def standing (index : Nat) (body : List Instr) (env : Env) : Except Fault (Val × St) :=
  remaining (runFn EmittedSafetyMod.module 7) 7 (code index) 7 body (term index) env St.empty

/-- The registers of `tryAdd`, `trySub` and `tryMul` where they do the arithmetic. -/
def ready (a b : Int) : Env :=
  [(14, .int 1025), (13, .int 24), (12, .int 2), (11, .int 131072), (10, .int 513),
   (9, .int (EmittedSafetyMod.«global:Overflow.sgl» + 16)), (8, .int 65536), (7, .int 8), (6, .int 0),
   (5, .int 517), (4, .int 16), (3, .int 0), (2, .int 0), (0, .int a), (1, .int b)]

theorem overflow_checked {index : Nat} {op : OvfOp} {a b : Int} (ha : IsInt a) (hb : IsInt b)
    (starts : observeResult index a b =
      seen (standing index [.ovf 15 op (.int 64) 0 1, .extract 16 15 1] (ready a b)))
    (fits : ∀ n, seen (standing index [.extract 16 15 1] ((15, .pair n false) :: ready a b)) = success n)
    (breaks : ∀ n, seen (standing index [.extract 16 15 1] ((15, .pair n true) :: ready a b)) = failure .overflow) :
    observeResult index a b = if IsInt (exact op a b) then success (exact op a b) else failure .overflow := by
  rw [starts, standing, remaining_computed (i := .ovf 15 op (.int 64) 0 1) rfl
    (show execPure (ready a b) (.ovf 15 op (.int 64) 0 1) = _ from
      congrArg (bound (ready a b) 15) (ovf_answers op ha hb))]
  split
  · rename_i inside
    rw [decide_eq_true inside, kept inside]; exact fits _
  · rename_i outside
    rw [decide_eq_false outside]; exact breaks _

theorem tryAdd_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryAdd(i64,i64)» a b =
      if IsInt (a + b) then success (a + b) else failure .overflow :=
  overflow_checked (op := .sadd) ha hb (by kernel_rfl) (fun _ => by kernel_rfl) (fun _ => by kernel_rfl)

theorem trySub_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«trySub(i64,i64)» a b =
      if IsInt (a - b) then success (a - b) else failure .overflow :=
  overflow_checked (op := .ssub) ha hb (by kernel_rfl) (fun _ => by kernel_rfl) (fun _ => by kernel_rfl)

theorem tryMul_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryMul(i64,i64)» a b =
      if IsInt (a * b) then success (a * b) else failure .overflow :=
  overflow_checked (op := .smul) ha hb (by kernel_rfl) (fun _ => by kernel_rfl) (fun _ => by kernel_rfl)

/-! ### `intDiv` -/

/-- The registers of `tryIntDiv` where it looks at its operands. -/
def readyDiv (a b : Int) : Env :=
  [(19, .int 1025), (18, .int 24), (17, .int 2), (16, .int 131072), (15, .int 513), (14, .int 8), (13, .int 517),
   (12, .int (EmittedSafetyMod.«global:Overflow.sgl» + 16)), (11, .int EmittedSafetyMod.«global:Overflow.sgl»),
   (10, .int (EmittedSafetyMod.«global:DivideByZero.sgl» + 16)),
   (9, .int EmittedSafetyMod.«global:DivideByZero.sgl»),
   (8, .int 16), (7, .int 0), (6, .int 0), (5, .int 1), (4, .int (-1)), (3, .int least), (2, .int 0),
   (0, .int a), (1, .int b)]

def lookedDiv (z m n : Bool) (a b : Int) : Env :=
  (22, bit n) :: (21, bit m) :: (20, bit z) :: readyDiv a b

def chooseDiv : List Instr := [.bin 23 .and (.int 1) 21 22, .select 24 20 5 23]

theorem tryIntDiv_looks {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» a b =
      seen (standing EmittedSafetyMod.«tryIntDiv(i64,i64)» chooseDiv
        (lookedDiv (decide (b = 0)) (decide (a = least)) (decide (b = -1)) a b)) := by
  have starts : observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» a b =
      seen (standing EmittedSafetyMod.«tryIntDiv(i64,i64)»
        (.icmp 20 .eq (.int 64) 1 2 :: .icmp 21 .eq (.int 64) 0 3 :: .icmp 22 .eq (.int 64) 1 4 :: chooseDiv)
        (readyDiv a b)) := by kernel_rfl
  rw [starts, standing,
    remaining_computed rfl (show execPure (readyDiv a b) (.icmp 20 .eq (.int 64) 1 2) = _ from
      congrArg (bound (readyDiv a b) 20) (equal_answers hb zero_is_int)),
    remaining_computed rfl (show execPure ((20, bit (decide (b = 0))) :: readyDiv a b)
        (.icmp 21 .eq (.int 64) 0 3) = _ from
      congrArg (bound ((20, bit (decide (b = 0))) :: readyDiv a b) 21) (equal_answers ha least_is_int)),
    remaining_computed rfl (show execPure ((21, bit (decide (a = least))) :: (20, bit (decide (b = 0))) :: readyDiv a b)
        (.icmp 22 .eq (.int 64) 1 4) = _ from
      congrArg (bound ((21, bit (decide (a = least))) :: (20, bit (decide (b = 0))) :: readyDiv a b) 22)
        (equal_answers hb minus_one_is_int))]
  rfl

theorem tryIntDiv_divides : second EmittedSafetyMod.«tryIntDiv(i64,i64)» = [.bin 25 .sdiv (.int 64) 0 1] := by
  kernel_rfl

theorem chosen_quotient {a b : Int} (ha : IsInt a) (hb : IsInt b) (nonzero : b ≠ 0) (m n : Bool)
    (fits : ¬(a = least ∧ b = -1)) (go : (m && n) = false) :
    seen (standing EmittedSafetyMod.«tryIntDiv(i64,i64)» chooseDiv (lookedDiv false m n a b)) =
      success (a.tdiv b) := by
  have led : standing EmittedSafetyMod.«tryIntDiv(i64,i64)» chooseDiv (lookedDiv false m n a b) =
      remaining (runFn EmittedSafetyMod.module 7) 7 (code EmittedSafetyMod.«tryIntDiv(i64,i64)») 6
        (second EmittedSafetyMod.«tryIntDiv(i64,i64)») (.br 3 [25, 6, 7])
        ((24, bit false) :: (23, bit false) :: lookedDiv false m n a b) St.empty := by
    cases m <;> cases n <;> first | exact absurd go (by decide) | kernel_rfl
  rw [led, tryIntDiv_divides, remaining_computed rfl
    (show execPure ((24, bit false) :: (23, bit false) :: lookedDiv false m n a b)
        (.bin 25 .sdiv (.int 64) 0 1) = _ from
      congrArg (bound ((24, bit false) :: (23, bit false) :: lookedDiv false m n a b) 25)
        (quotient_answers ha hb nonzero fits))]
  cases m <;> cases n <;> kernel_rfl

theorem tryIntDiv_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» a b =
      if b = 0 then failure .divideByZero
      else if IsInt (a.tdiv b) then success (a.tdiv b) else failure .overflow := by
  rw [tryIntDiv_looks ha hb]
  by_cases zero : b = 0
  · rw [if_pos zero, decide_eq_true zero]
    cases decide (a = least) <;> cases decide (b = -1) <;> kernel_rfl
  · rw [if_neg zero, decide_eq_false zero]
    by_cases fits : a = least ∧ b = -1
    · rw [if_neg fun inside => (quotient_fits ha zero).mp inside fits, decide_eq_true fits.1, decide_eq_true fits.2]
      kernel_rfl
    · rw [if_pos ((quotient_fits ha zero).mpr fits)]
      exact chosen_quotient ha hb zero _ _ fits (by
        rw [Bool.and_eq_false_iff, decide_eq_false_iff_not, decide_eq_false_iff_not]
        exact Decidable.not_and_iff_or_not.mp fits)

/-! ### `%` -/

/-- The registers of `tryIntRem` where it looks at its divisor. -/
def readyRem (a b : Int) : Env :=
  [(17, .int 1025), (16, .int 24), (15, .int 2), (14, .int 131072), (13, .int 513),
   (12, .int (EmittedSafetyMod.«global:RemainderByZero.sgl» + 16)),
   (11, .int EmittedSafetyMod.«global:RemainderByZero.sgl»),
   (10, .int 8), (9, .int 517), (8, .int 16), (7, .int 0), (6, .int 0), (5, .int 1), (4, .int (-1)), (3, .int least),
   (2, .int 0), (0, .int a), (1, .int b)]

/-- Every remainder: `least % -1` is asked as `least % 1`, whose answer is the same `0`. -/
def lookRem : List Instr :=
  [.icmp 19 .eq (.int 64) 0 3, .icmp 20 .eq (.int 64) 1 4, .bin 21 .and (.int 1) 19 20, .select 22 21 5 1,
   .bin 23 .srem (.int 64) 0 22]

theorem tryIntRem_asks : second EmittedSafetyMod.«tryIntRem(i64,i64)» = lookRem := by kernel_rfl

/-- Past the test for zero, `tryIntRem` stands at the start of its second block. -/
def standingRem (body : List Instr) (env : Env) : Except Fault (Val × St) :=
  remaining (runFn EmittedSafetyMod.module 7) 7 (code EmittedSafetyMod.«tryIntRem(i64,i64)») 6 body (.br 3 [23, 6, 7])
    env St.empty

def lookedRem (m n : Bool) (a b : Int) : Env :=
  (20, bit n) :: (19, bit m) :: (18, bit false) :: readyRem a b

theorem tryIntRem_zero (a b : Int) :
    seen (standing EmittedSafetyMod.«tryIntRem(i64,i64)» [] ((18, bit true) :: readyRem a b)) =
      failure .remainderByZero := by kernel_rfl

theorem tryIntRem_starts (a b : Int) :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» a b =
      seen (standing EmittedSafetyMod.«tryIntRem(i64,i64)» [.icmp 18 .eq (.int 64) 1 2] (readyRem a b)) := by
  kernel_rfl

theorem tryIntRem_enters (a b : Int) :
    standing EmittedSafetyMod.«tryIntRem(i64,i64)» [] ((18, bit false) :: readyRem a b) =
      standingRem (second EmittedSafetyMod.«tryIntRem(i64,i64)») ((18, bit false) :: readyRem a b) := by kernel_rfl

theorem tryIntRem_looks {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    standingRem (second EmittedSafetyMod.«tryIntRem(i64,i64)») ((18, bit false) :: readyRem a b) =
      standingRem (lookRem.drop 2) (lookedRem (decide (a = least)) (decide (b = -1)) a b) := by
  rw [tryIntRem_asks]
  unfold standingRem lookRem
  rw [remaining_computed rfl (show execPure ((18, bit false) :: readyRem a b) (.icmp 19 .eq (.int 64) 0 3) = _ from
      congrArg (bound ((18, bit false) :: readyRem a b) 19) (equal_answers ha least_is_int)),
    remaining_computed rfl (show execPure ((19, bit (decide (a = least))) :: (18, bit false) :: readyRem a b)
        (.icmp 20 .eq (.int 64) 1 4) = _ from
      congrArg (bound ((19, bit (decide (a = least))) :: (18, bit false) :: readyRem a b) 20)
        (equal_answers hb minus_one_is_int))]
  rfl

/-- The divisor the emitted code uses. -/
def divisor (m n : Bool) (b : Int) : Int := if m && n then 1 else b

theorem divided {a b : Int} (ha : IsInt a) {m n : Bool} (hd : IsInt (divisor m n b)) (nonzero : divisor m n b ≠ 0)
    (fits : ¬(a = least ∧ divisor m n b = -1)) :
    seen (standingRem (lookRem.drop 2) (lookedRem m n a b)) = success (a.tmod (divisor m n b)) := by
  have led : standingRem (lookRem.drop 2) (lookedRem m n a b) =
      standingRem [.bin 23 .srem (.int 64) 0 22]
        ((22, .int (divisor m n b)) :: (21, bit (m && n)) :: lookedRem m n a b) := by
    cases m <;> cases n <;> kernel_rfl
  rw [led, standingRem, remaining_computed rfl
    (show execPure ((22, .int (divisor m n b)) :: (21, bit (m && n)) :: lookedRem m n a b)
        (.bin 23 .srem (.int 64) 0 22) = _ from
      congrArg (bound ((22, .int (divisor m n b)) :: (21, bit (m && n)) :: lookedRem m n a b) 23)
        (remainder_answers ha hd nonzero fits))]
  cases m <;> cases n <;> kernel_rfl

theorem tryIntRem_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» a b =
      if b = 0 then failure .remainderByZero else success (a.tmod b) := by
  rw [tryIntRem_starts, standing, remaining_computed rfl
    (show execPure (readyRem a b) (.icmp 18 .eq (.int 64) 1 2) = _ from
      congrArg (bound (readyRem a b) 18) (equal_answers hb zero_is_int))]
  by_cases zero : b = 0
  · rw [if_pos zero, decide_eq_true zero]; exact tryIntRem_zero a b
  · rw [if_neg zero, decide_eq_false zero]
    refine (congrArg seen ((tryIntRem_enters a b).trans (tryIntRem_looks ha hb))).trans ?_
    by_cases edge : a = least ∧ b = -1
    · rw [decide_eq_true edge.1, decide_eq_true edge.2, divided (m := true) (n := true) ha
        (show IsInt 1 by decide) (show (1 : Int) ≠ 0 by decide)
        (fun h => absurd (show (1 : Int) = -1 from h.2) (by decide))]
      rw [edge.2]; exact congrArg success (Int.tmod_neg a 1).symm
    · have same : divisor (decide (a = least)) (decide (b = -1)) b = b := by
        rw [divisor, if_neg]
        rw [Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff]; exact edge
      rw [divided ha (by rw [same]; exact hb) (by rw [same]; exact zero) (by rw [same]; exact edge), same]

end EmittedArithmeticExact
