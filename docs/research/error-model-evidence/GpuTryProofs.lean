-- =============================================================================
-- GpuTryProofs.lean — Formal verification of GPU `try`, `?:`, `match Result`,
-- `fold(range(...))`, scoped scalar user aborts, and O(1) atomic_min dispatch.
--
-- Two halves:
--   1. DISPROOF of 8edccd8f6's naive non-sticky, non-short-circuiting GPU
--      lowering (mirrors `gpu_device_lib.metal:12-15` where `osprey_fault`
--      overwrites `fault[0] = code` and returns fake `0`, continuing execution):
--      proves Host != GPU on both fault kind (`10 / (MAX + 1)`) and loop
--      execution (`let s = MIN - 1 in fold(range(s, hi), ...)`).
--   2. IRONCLAD GUARANTEE of the tweaked GPU lowering (`GPU_PRIVATE` sticky-first
--      register + structured short-circuit guards + kernel-internal tagged
--      Result + single packed `atomic_min((lane << 2) | code)` global word):
--      proves bit-for-bit, fault-for-fault, schedule-independent equivalence
--      with sequential Host semantics across ALL expressions, nesting depths,
--      and lane permutations.
--
-- Zero `sorry`, zero custom axioms.
-- =============================================================================

namespace GpuTryProofs

-- -----------------------------------------------------------------------------
-- 1. Arithmetic domain and checked 64-bit signed operations (Rule 3 exact)
-- -----------------------------------------------------------------------------

inductive ArithKind where
  | overflow
  | divideByZero
  | remainderByZero
  deriving DecidableEq, Repr

def ArithKind.code : ArithKind → Nat
  | .overflow => 1
  | .divideByZero => 2
  | .remainderByZero => 3

/-- The `osprey_gpu_launch` error status retains the packed word's kind. -/
def launchArithStatus (kind : ArithKind) : Int := -1 - Int.ofNat kind.code

def launchArithKind : Int → Option ArithKind
  | -2 => some .overflow
  | -3 => some .divideByZero
  | -4 => some .remainderByZero
  | _ => none

theorem launch_status_preserves_arith_kind (kind : ArithKind) :
    launchArithKind (launchArithStatus kind) = some kind := by
  cases kind <;> rfl

theorem launch_status_disjoint_from_success_and_backend_failure :
    (launchArithKind 0, launchArithKind 1, launchArithKind (-1)) = (none, none, none) := rfl

theorem ArithKind.code_bounds (k : ArithKind) : 1 ≤ k.code ∧ k.code ≤ 3 := by
  cases k <;> decide

theorem ArithKind.code_injective {a b : ArithKind} (h : a.code = b.code) : a = b := by
  cases a <;> cases b <;> first | rfl | contradiction

def i64Min : Int := -9223372036854775808
def i64Max : Int :=  9223372036854775807

def inI64 (n : Int) : Bool := decide (i64Min ≤ n ∧ n ≤ i64Max)

inductive OpRes where
  | ok (v : Int)
  | fault (k : ArithKind)
  deriving DecidableEq, Repr

def checkedAdd (a b : Int) : OpRes :=
  let s := a + b
  if inI64 s then .ok s else .fault .overflow

def checkedSub (a b : Int) : OpRes :=
  let d := a - b
  if inI64 d then .ok d else .fault .overflow

def checkedMul (a b : Int) : OpRes :=
  let p := a * b
  if inI64 p then .ok p else .fault .overflow

-- Rule 3: intDiv(_, 0) = DivideByZero; intDiv(MIN, -1) = Overflow.
def checkedDiv (a b : Int) : OpRes :=
  if b == 0 then .fault .divideByZero
  else if a == i64Min && b == -1 then .fault .overflow
  else .ok (a.tdiv b)

-- Rule 3: intRem(_, 0) = RemainderByZero; intRem(MIN, -1) = 0 (no fault).
def checkedRem (a b : Int) : OpRes :=
  if b == 0 then .fault .remainderByZero
  else if a == i64Min && b == -1 then .ok 0
  else .ok (a.tmod b)

-- -----------------------------------------------------------------------------
-- 2. Kernel AST supporting nested `try`, `?:`, `match Result`, `if`, `let`,
--    `fold(range(lo, hi), seed, step)`, float `/` & `%`, bounds-checked
--    `gpuGet`, and scoped scalar user aborts.
-- -----------------------------------------------------------------------------

inductive BinArith where
  | add | sub | mul | div | rem
  deriving DecidableEq, Repr

def evalBinArith : BinArith → Int → Int → OpRes
  | .add => checkedAdd
  | .sub => checkedSub
  | .mul => checkedMul
  | .div => checkedDiv
  | .rem => checkedRem

/-- Float `/` and `%` zero-divisor fault semantics (Rule 3: `/` -> DivideByZero,
    `%` -> RemainderByZero; non-zero finite operation abstracted as total fn). -/
inductive FloatOp where
  | fdiv
  | frem
  deriving DecidableEq, Repr

def evalFloatOp (fOp : FloatOp) (nonZeroStep : Int → Int → Int) (a b : Int) : OpRes :=
  if b == 0 then
    match fOp with
    | .fdiv => .fault .divideByZero
    | .frem => .fault .remainderByZero
  else .ok (nonZeroStep a b)

inductive BinCmp where
  | eq | lt
  deriving DecidableEq, Repr

def evalBinCmp : BinCmp → Int → Int → Bool
  | .eq, a, b => decide (a = b)
  | .lt, a, b => decide (a < b)

/-- Scalar + kernel-internal tagged Result values (no heap, fixed register size). -/
inductive KVal where
  | int (n : Int)
  | bool (b : Bool)
  | resOk (v : KVal)
  | resErr (k : ArithKind)
  deriving DecidableEq, Repr

def KVal.asInt : KVal → Int
  | .int n => n
  | _ => 0

def KVal.asBool : KVal → Bool
  | .bool b => b
  | _ => false

abbrev Env := Nat → KVal

def Env.set (ρ : Env) (x : Nat) (v : KVal) : Env :=
  fun y => if y == x then v else ρ y

/-- Read-only captured GPU buffers (`gpuGet` oracle, `gpu_device/loops.rs:120`). -/
abbrev BufEnv := Nat → List Int

def bufLookup (bufs : BufEnv) (bufId : Nat) (idx : Int) : Option Int :=
  if idx < 0 then none else (bufs bufId)[idx.toNat]?

inductive KExpr where
  | litInt (n : Int)
  | litBool (b : Bool)
  | var (x : Nat)
  | arith (op : BinArith) (l r : KExpr)
  | floatOp (op : FloatOp) (l r : KExpr)
  | cmp (op : BinCmp) (l r : KExpr)
  | ifElse (c t e : KExpr)
  | letIn (x : Nat) (rhs body : KExpr)
  | gpuGet (bufId : Nat) (idx fallback : KExpr)
  | foldRange (lo hi seed : KExpr) (accVar idxVar : Nat) (step : KExpr)
  | tryExpr (body : KExpr)
  | elvis (scrut fallback : KExpr)
  | matchRes (scrut : KExpr) (okVar : Nat) (okArm : KExpr) (errVar : Nat) (errArm : KExpr)
  | userAbort (tag : Nat) (payload : KExpr)
  | handleAbort (tag : Nat) (body : KExpr) (errVar : Nat) (handler : KExpr)
  deriving Repr

-- -----------------------------------------------------------------------------
-- 3. PART 1: Formal DISPROOF of 8edccd8f6's naive non-sticky, non-short-circuit
--    GPU lowering (mirrors `gpu_device_lib.metal:12-15` literally).
-- -----------------------------------------------------------------------------

/-- Naive GPU fault word from 8edccd8f6: unconditional overwrite, returns fake 0,
    continues executing subsequent arithmetic and loops. -/
def naiveOp (op : BinArith) (a b : Int) (fault : Option ArithKind) : Int × Option ArithKind :=
  match evalBinArith op a b with
  | .ok v => (v, fault)
  | .fault k => (0, some k) -- mirrors `fault[0] = code; return 0;` (OVERWRITES!)

/-- Structurally-recursive naive fold helper (does NOT short-circuit on fault!). -/
def runNaiveFold (stepFn : Int → Int → Option ArithKind → Int × Option ArithKind × Nat)
    : Nat → Int → Int → Option ArithKind → Nat → Int × Option ArithKind × Nat
  | 0, _, acc, fk, iters => (acc, fk, iters)
  | k' + 1, curIdx, acc, fk, iters =>
      let (acc', fk', it) := stepFn curIdx acc fk
      runNaiveFold stepFn k' (curIdx + 1) acc' fk' (iters + 1 + it)

/-- Naive evaluator for straight-line arithmetic + fold without short-circuiting. -/
def evalNaiveArith (ρ : Env) : KExpr → Option ArithKind → Int × Option ArithKind × Nat
  | .litInt n, f => (n, f, 0)
  | .var x, f => ((ρ x).asInt, f, 0)
  | .arith op l r, f =>
      let (lv, f1, s1) := evalNaiveArith ρ l f
      let (rv, f2, s2) := evalNaiveArith ρ r f1
      let (v, f3) := naiveOp op lv rv f2
      (v, f3, s1 + s2)
  | .letIn x rhs body, f =>
      let (rv, f1, s1) := evalNaiveArith ρ rhs f
      let (bv, f2, s2) := evalNaiveArith (ρ.set x (.int rv)) body f1
      (bv, f2, s1 + s2)
  | .foldRange lo hi seed accVar idxVar step, f =>
      let (loV, f1, s1) := evalNaiveArith ρ lo f
      let (hiV, f2, s2) := evalNaiveArith ρ hi f1
      let (accV, f3, s3) := evalNaiveArith ρ seed f2
      let trips : Nat := if loV < hiV then (hiV - loV).toNat else 0
      -- Naive GPU does NOT check `f3` before entering the `for` loop!
      runNaiveFold
        (fun curIdx acc fk => evalNaiveArith ((ρ.set accVar (.int acc)).set idxVar (.int curIdx)) step fk)
        trips loV accV f3 (s1 + s2 + s3)
  | _, f => (0, f, 0)

def evalNaiveTry (ρ : Env) (body : KExpr) : KVal × Nat :=
  let (v, f, iters) := evalNaiveArith ρ body none
  match f with
  | none => (.resOk (.int v), iters)
  | some k => (.resErr k, iters)

-- -----------------------------------------------------------------------------
-- 4. Exact Host Semantics (`evalHost`) vs Tweaked GPU State Machine (`evalGpu`)
-- -----------------------------------------------------------------------------

/-- Host operational outcome: value, unhandled Arith fault, or unhandled user abort. -/
inductive Outcome where
  | ok (v : KVal)
  | arith (k : ArithKind)
  | userAbort (tag : Nat) (payload : KVal)
  deriving DecidableEq, Repr

/-- Structurally-recursive fold helper for Host semantics. -/
def runHostFold (stepFn : Int → KVal → Outcome) : Nat → Int → KVal → Outcome
  | 0, _, acc => .ok acc
  | n + 1, curIdx, acc =>
      match stepFn curIdx acc with
      | .ok acc' => runHostFold stepFn n (curIdx + 1) acc'
      | err => err

/-- Exact Host big-step evaluator (direct-style immediate unwind on abort).
    Parameterized by captured read-only buffers `bufs` (`gpuGet`) and total
    IEEE non-zero float step `fStep` (shared identically by Host and GPU). -/
def evalHost (bufs : BufEnv) (fStep : Int → Int → Int) (ρ : Env) : KExpr → Outcome
  | .litInt n => .ok (.int n)
  | .litBool b => .ok (.bool b)
  | .var x => .ok (ρ x)
  | .arith op l r =>
      match evalHost bufs fStep ρ l with
      | .ok lv =>
          match evalHost bufs fStep ρ r with
          | .ok rv =>
              match evalBinArith op lv.asInt rv.asInt with
              | .ok v => .ok (.int v)
              | .fault k => .arith k
          | err => err
      | err => err
  | .floatOp op l r =>
      match evalHost bufs fStep ρ l with
      | .ok lv =>
          match evalHost bufs fStep ρ r with
          | .ok rv =>
              match evalFloatOp op fStep lv.asInt rv.asInt with
              | .ok v => .ok (.int v)
              | .fault k => .arith k
          | err => err
      | err => err
  | .cmp op l r =>
      match evalHost bufs fStep ρ l with
      | .ok lv =>
          match evalHost bufs fStep ρ r with
          | .ok rv => .ok (.bool (evalBinCmp op lv.asInt rv.asInt))
          | err => err
      | err => err
  | .ifElse c t e =>
      match evalHost bufs fStep ρ c with
      | .ok cv => if cv.asBool then evalHost bufs fStep ρ t else evalHost bufs fStep ρ e
      | err => err
  | .letIn x rhs body =>
      match evalHost bufs fStep ρ rhs with
      | .ok rv => evalHost bufs fStep (ρ.set x rv) body
      | err => err
  | .gpuGet bufId idx fallback =>
      match evalHost bufs fStep ρ idx with
      | .ok idxV =>
          match bufLookup bufs bufId idxV.asInt with
          | some w => .ok (.int w)
          | none => evalHost bufs fStep ρ fallback
      | err => err
  | .foldRange lo hi seed accVar idxVar step =>
      match evalHost bufs fStep ρ lo with
      | .ok loV =>
          match evalHost bufs fStep ρ hi with
          | .ok hiV =>
              match evalHost bufs fStep ρ seed with
              | .ok seedV =>
                  let trips : Nat := if loV.asInt < hiV.asInt then (hiV.asInt - loV.asInt).toNat else 0
                  runHostFold (fun curIdx acc => evalHost bufs fStep ((ρ.set accVar acc).set idxVar (.int curIdx)) step)
                    trips loV.asInt seedV
              | err => err
          | err => err
      | err => err
  | .tryExpr body =>
      match evalHost bufs fStep ρ body with
      | .ok v => .ok (.resOk v)
      | .arith k => .ok (.resErr k)
      | .userAbort tag p => .userAbort tag p
  | .elvis scrut fallback =>
      match evalHost bufs fStep ρ scrut with
      | .ok (.resOk v) => .ok v
      | .ok (.resErr _) => evalHost bufs fStep ρ fallback
      | .ok other => .ok other
      | err => err
  | .matchRes scrut okVar okArm errVar errArm =>
      match evalHost bufs fStep ρ scrut with
      | .ok (.resOk v) => evalHost bufs fStep (ρ.set okVar v) okArm
      | .ok (.resErr k) => evalHost bufs fStep (ρ.set errVar (.int k.code)) errArm
      | .ok other => .ok other
      | err => err
  | .userAbort tag payload =>
      match evalHost bufs fStep ρ payload with
      | .ok pv => .userAbort tag pv
      | err => err
  | .handleAbort tag body errVar handler =>
      match evalHost bufs fStep ρ body with
      | .ok v => .ok v
      | .arith k => .arith k
      | .userAbort tag' p =>
          if tag' == tag then evalHost bufs fStep (ρ.set errVar p) handler
          else .userAbort tag' p

def emptyBufs : BufEnv := fun _ => []
def defaultFStep : Int → Int → Int := fun a b => a.tdiv b

-- KILL THEOREM 1: 8edccd8f6's naive GPU lowering DISAGREES with Host on
-- `try intDiv(10, i64Max + 1)` — reproduces live M4 Max Metal run!
def exprOverwriteKill : KExpr :=
  .arith .div (.litInt 10) (.arith .add (.litInt i64Max) (.litInt 1))

theorem gpu_8edccd8f6_nonsticky_overwrites_first_fault :
    evalHost emptyBufs defaultFStep (fun _ => .int 0) (.tryExpr exprOverwriteKill) = .ok (.resErr .overflow) ∧
    (evalNaiveTry (fun _ => .int 0) exprOverwriteKill).1 = .resErr .divideByZero ∧
    evalHost emptyBufs defaultFStep (fun _ => .int 0) (.tryExpr exprOverwriteKill) ≠
      .ok (evalNaiveTry (fun _ => .int 0) exprOverwriteKill).1 := by
  have bound : i64Max < i64Max + 1 := Int.lt_add_of_pos_right i64Max (Int.ofNat_lt.mpr (Nat.zero_lt_succ 0))
  have noFit : inI64 (i64Max + 1) = false := by
    unfold inI64
    exact decide_eq_false (fun h => Int.not_le.mpr bound h.2)
  have addFault : checkedAdd i64Max 1 = .fault .overflow := by
    simp only [checkedAdd, noFit, Bool.false_eq_true, if_false]
  have host : evalHost emptyBufs defaultFStep (fun _ => .int 0) (.tryExpr exprOverwriteKill) = .ok (.resErr .overflow) := by
    simp only [exprOverwriteKill, evalHost, KVal.asInt, evalBinArith, addFault]
  have device : (evalNaiveTry (fun _ => .int 0) exprOverwriteKill).1 = .resErr .divideByZero := by
    simp only [exprOverwriteKill, evalNaiveTry, evalNaiveArith, naiveOp, evalBinArith, addFault]
    rfl
  refine ⟨host, device, ?_⟩
  rw [host, device]
  intro h
  cases h

-- KILL THEOREM 2: 8edccd8f6's non-short-circuiting GPU enters `fold(range(...))`
-- on a fake `0` bound after `i64Min - 1` overflows, executing 50 iterations
-- where Host executes 0 iterations and immediately aborts with Overflow!
def exprLoopFakeZeroKill : KExpr :=
  .letIn 0 (.arith .sub (.litInt i64Min) (.litInt 1))
    (.foldRange (.var 0) (.litInt 50) (.litInt 0) 1 2 (.arith .add (.var 1) (.var 2)))

theorem gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero :
    evalHost emptyBufs defaultFStep (fun _ => .int 0) (.tryExpr exprLoopFakeZeroKill) = .ok (.resErr .overflow) ∧
    (evalNaiveTry (fun _ => .int 0) exprLoopFakeZeroKill).2 = 50 := by
  decide

-- -----------------------------------------------------------------------------
-- 5. PART 2: Tweaked GPU Flat Thread-Private Register Machine (`evalGpu`)
--    ZERO heap, ZERO handler frames, ZERO `setjmp`/`longjmp`, ZERO continuations!
--    Uses ONLY thread-private scalar registers (`GPU_PRIVATE GpuFaultReg`) with
--    sticky-first write + structured short-circuit guard (`if (st != ok) skip`).
-- -----------------------------------------------------------------------------

/-- Thread-private (`GPU_PRIVATE`) abort/fault register state.
    In Metal/OpenCL: `ulong kind` (0 = ok, 1..3 = ArithKind, >=4 = user abort tag)
    paired with a scalar payload register for kernel-local user aborts. -/
inductive GpuState where
  | ok
  | arith (k : ArithKind)
  | userAbort (tag : Nat) (payload : KVal)
  deriving DecidableEq, Repr

def GpuState.isAborted : GpuState → Bool
  | .ok => false
  | _ => true

/-- Sticky-first checked arithmetic on a `GPU_PRIVATE` fault register. -/
def gpuCheckedOp (op : BinArith) (a b : Int) (st : GpuState) : KVal × GpuState :=
  match st with
  | .ok =>
      match evalBinArith op a b with
      | .ok v => (.int v, .ok)
      | .fault k => (.int 0, .arith k)
  | aborted => (.int 0, aborted) -- sticky-first: NEVER overwrites an earlier fault!

/-- Sticky-first checked float `/` and `%` on a `GPU_PRIVATE` fault register. -/
def gpuCheckedFloatOp (op : FloatOp) (fStep : Int → Int → Int) (a b : Int) (st : GpuState)
    : KVal × GpuState :=
  match st with
  | .ok =>
      match evalFloatOp op fStep a b with
      | .ok v => (.int v, .ok)
      | .fault k => (.int 0, .arith k)
  | aborted => (.int 0, aborted)

def dummyVal : KVal := .int 0

/-- Structurally-recursive GPU fold helper with `if (st != ok) break;` guard. -/
def runGpuFold (stepFn : Int → KVal → KVal × GpuState)
    : Nat → Int → KVal → GpuState → KVal × GpuState
  | _, _, _, .arith k => (dummyVal, .arith k)
  | _, _, _, .userAbort tag p => (dummyVal, .userAbort tag p)
  | 0, _, acc, .ok => (acc, .ok)
  | n + 1, curIdx, acc, .ok =>
      -- Structured `if (local_fault) break;` at every loop iteration!
      let (acc', st') := stepFn curIdx acc
      runGpuFold stepFn n (curIdx + 1) acc' st'

/-- Flat GPU kernel evaluator: takes and returns `(KVal × GpuState)` using ONLY
    thread-private registers and structured `if (st != ok)` short-circuiting. -/
def evalGpu (bufs : BufEnv) (fStep : Int → Int → Int) (ρ : Env) (e : KExpr) (st : GpuState)
    : KVal × GpuState :=
  match st with
  | .arith k => (dummyVal, .arith k)
  | .userAbort tag p => (dummyVal, .userAbort tag p)
  | .ok =>
    match e with
    | .litInt n => (.int n, .ok)
    | .litBool b => (.bool b, .ok)
    | .var x => (ρ x, .ok)
    | .arith op l r =>
        let (lv, st1) := evalGpu bufs fStep ρ l .ok
        let (rv, st2) := evalGpu bufs fStep ρ r st1
        gpuCheckedOp op lv.asInt rv.asInt st2
    | .floatOp op l r =>
        let (lv, st1) := evalGpu bufs fStep ρ l .ok
        let (rv, st2) := evalGpu bufs fStep ρ r st1
        gpuCheckedFloatOp op fStep lv.asInt rv.asInt st2
    | .cmp op l r =>
        let (lv, st1) := evalGpu bufs fStep ρ l .ok
        let (rv, st2) := evalGpu bufs fStep ρ r st1
        match st2 with
        | .ok => (.bool (evalBinCmp op lv.asInt rv.asInt), .ok)
        | aborted => (dummyVal, aborted)
    | .ifElse c t e =>
        let (cv, st1) := evalGpu bufs fStep ρ c .ok
        match st1 with
        | .ok => if cv.asBool then evalGpu bufs fStep ρ t .ok else evalGpu bufs fStep ρ e .ok
        | aborted => (dummyVal, aborted)
    | .letIn x rhs body =>
        let (rv, st1) := evalGpu bufs fStep ρ rhs .ok
        evalGpu bufs fStep (ρ.set x rv) body st1
    | .gpuGet bufId idx fallback =>
        let (idxV, st1) := evalGpu bufs fStep ρ idx .ok
        match st1 with
        | .ok =>
            match bufLookup bufs bufId idxV.asInt with
            | some w => (.int w, .ok)
            | none => evalGpu bufs fStep ρ fallback .ok
        | aborted => (dummyVal, aborted)
    | .foldRange lo hi seed accVar idxVar step =>
        let (loV, st1) := evalGpu bufs fStep ρ lo .ok
        let (hiV, st2) := evalGpu bufs fStep ρ hi st1
        let (seedV, st3) := evalGpu bufs fStep ρ seed st2
        match st3 with
        | .ok =>
            let trips : Nat := if loV.asInt < hiV.asInt then (hiV.asInt - loV.asInt).toNat else 0
            runGpuFold (fun curIdx acc => evalGpu bufs fStep ((ρ.set accVar acc).set idxVar (.int curIdx)) step .ok)
              trips loV.asInt seedV .ok
        | aborted => (dummyVal, aborted)
    | .tryExpr body =>
        -- Fresh `GPU_PRIVATE` local register (`st_local = .ok`), zero heap!
        let (v, localSt) := evalGpu bufs fStep ρ body .ok
        match localSt with
        | .ok => (.resOk v, .ok)
        | .arith k => (.resErr k, .ok)
        | .userAbort tag p => (dummyVal, .userAbort tag p)
    | .elvis scrut fallback =>
        let (sv, st1) := evalGpu bufs fStep ρ scrut .ok
        match st1 with
        | .ok =>
            match sv with
            | .resOk v => (v, .ok)
            | .resErr _ => evalGpu bufs fStep ρ fallback .ok
            | other => (other, .ok)
        | aborted => (dummyVal, aborted)
    | .matchRes scrut okVar okArm errVar errArm =>
        let (sv, st1) := evalGpu bufs fStep ρ scrut .ok
        match st1 with
        | .ok =>
            match sv with
            | .resOk v => evalGpu bufs fStep (ρ.set okVar v) okArm .ok
            | .resErr k => evalGpu bufs fStep (ρ.set errVar (.int k.code)) errArm .ok
            | other => (other, .ok)
        | aborted => (dummyVal, aborted)
    | .userAbort tag payload =>
        let (pv, st1) := evalGpu bufs fStep ρ payload .ok
        match st1 with
        | .ok => (dummyVal, .userAbort tag pv)
        | aborted => (dummyVal, aborted)
    | .handleAbort tag body errVar handler =>
        -- Fresh `GPU_PRIVATE` local register for this handler scope, zero heap!
        let (v, localSt) := evalGpu bufs fStep ρ body .ok
        match localSt with
        | .ok => (v, .ok)
        | .arith k => (dummyVal, .arith k)
        | .userAbort tag' p =>
            if tag' == tag then evalGpu bufs fStep (ρ.set errVar p) handler .ok
            else (dummyVal, .userAbort tag' p)

def toOutcome : KVal × GpuState → Outcome
  | (v, .ok) => .ok v
  | (_, .arith k) => .arith k
  | (_, .userAbort tag p) => .userAbort tag p

-- Helper lemma: aborted GPU register is sticky and invariant across any expr.
theorem evalGpu_aborted_arith (bufs : BufEnv) (fStep : Int → Int → Int) (ρ : Env) (e : KExpr) (k : ArithKind) :
    evalGpu bufs fStep ρ e (.arith k) = (dummyVal, .arith k) := by
  cases e <;> rfl

theorem evalGpu_aborted_user (bufs : BufEnv) (fStep : Int → Int → Int) (ρ : Env) (e : KExpr) (tag : Nat) (p : KVal) :
    evalGpu bufs fStep ρ e (.userAbort tag p) = (dummyVal, .userAbort tag p) := by
  cases e <;> rfl

-- Helper lemma: loop equivalence assuming step equivalence for all states.
theorem runGpuFold_eq_runHostFold
    (gpuStep : Int → KVal → KVal × GpuState)
    (hostStep : Int → KVal → Outcome)
    (hStep : ∀ curIdx acc, toOutcome (gpuStep curIdx acc) = hostStep curIdx acc)
    (n : Nat) (curIdx : Int) (acc : KVal) :
    toOutcome (runGpuFold gpuStep n curIdx acc .ok) =
      runHostFold hostStep n curIdx acc := by
  induction n generalizing curIdx acc with
  | zero =>
      simp [runGpuFold, runHostFold, toOutcome]
  | succ n ih =>
      simp only [runGpuFold, runHostFold]
      have h1 := hStep curIdx acc
      cases hgpu : gpuStep curIdx acc with
      | mk acc' st' =>
          rw [hgpu] at h1
          cases st' with
          | ok =>
              simp [toOutcome] at h1
              rw [← h1]
              exact ih (curIdx + 1) acc'
          | arith k =>
              simp [toOutcome] at h1
              rw [← h1]
              simp [runGpuFold, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at h1
              rw [← h1]
              simp [runGpuFold, toOutcome]

-- =============================================================================
-- CROWN JEWEL THEOREM 1: EXACT HOST-GPU SEMANTIC EQUIVALENCE
-- For EVERY kernel expression `e` (arbitrarily nested `try`, `?:`, `match`,
-- `if`, `let`, `gpuGet`, float `/` & `%`, `fold(range)`, and scoped scalar user
-- abort handlers), EVERY captured buffer environment `bufs`, EVERY IEEE non-zero
-- float oracle `fStep`, and EVERY variable environment `ρ`:
--   the flat thread-private GPU state machine produces the EXACT SAME value,
--   ArithFault kind, or unhandled user abort as Host!
-- =============================================================================
theorem gpu_try_exact_host_equivalence (bufs : BufEnv) (fStep : Int → Int → Int) (e : KExpr) :
    ∀ ρ : Env, toOutcome (evalGpu bufs fStep ρ e .ok) = evalHost bufs fStep ρ e := by
  induction e with
  | litInt n =>
      intro ρ; rfl
  | litBool b =>
      intro ρ; rfl
  | var x =>
      intro ρ; rfl
  | arith op l r ihl ihr =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hl := ihl ρ
      cases hgl : evalGpu bufs fStep ρ l .ok with
      | mk lv st1 =>
          rw [hgl] at hl
          cases st1 with
          | ok =>
              simp [toOutcome] at hl
              rw [← hl]
              have hr := ihr ρ
              cases hgr : evalGpu bufs fStep ρ r .ok with
              | mk rv st2 =>
                  rw [hgr] at hr
                  cases st2 with
                  | ok =>
                      simp [toOutcome] at hr
                      rw [← hr]
                      simp only [gpuCheckedOp]
                      cases evalBinArith op lv.asInt rv.asInt <;> rfl
                  | arith k =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
                  | userAbort tag p =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
          | arith k =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_arith, gpuCheckedOp, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_user, gpuCheckedOp, toOutcome]
  | floatOp op l r ihl ihr =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hl := ihl ρ
      cases hgl : evalGpu bufs fStep ρ l .ok with
      | mk lv st1 =>
          rw [hgl] at hl
          cases st1 with
          | ok =>
              simp [toOutcome] at hl
              rw [← hl]
              have hr := ihr ρ
              cases hgr : evalGpu bufs fStep ρ r .ok with
              | mk rv st2 =>
                  rw [hgr] at hr
                  cases st2 with
                  | ok =>
                      simp [toOutcome] at hr
                      rw [← hr]
                      simp only [gpuCheckedFloatOp]
                      cases evalFloatOp op fStep lv.asInt rv.asInt <;> rfl
                  | arith k =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
                  | userAbort tag p =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
          | arith k =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_arith, gpuCheckedFloatOp, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_user, gpuCheckedFloatOp, toOutcome]
  | cmp op l r ihl ihr =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hl := ihl ρ
      cases hgl : evalGpu bufs fStep ρ l .ok with
      | mk lv st1 =>
          rw [hgl] at hl
          cases st1 with
          | ok =>
              simp [toOutcome] at hl
              rw [← hl]
              have hr := ihr ρ
              cases hgr : evalGpu bufs fStep ρ r .ok with
              | mk rv st2 =>
                  rw [hgr] at hr
                  cases st2 with
                  | ok =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
                  | arith k =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
                  | userAbort tag p =>
                      simp [toOutcome] at hr
                      rw [← hr]; rfl
          | arith k =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_arith, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at hl
              rw [← hl]
              simp [evalGpu_aborted_user, toOutcome]
  | ifElse c t e ihc iht ihe =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hc := ihc ρ
      cases hgc : evalGpu bufs fStep ρ c .ok with
      | mk cv st1 =>
          rw [hgc] at hc
          cases st1 with
          | ok =>
              simp [toOutcome] at hc
              rw [← hc]
              cases hcb : cv.asBool
              · simp [hcb]
                exact ihe ρ
              · simp [hcb]
                exact iht ρ
          | arith k =>
              simp [toOutcome] at hc
              rw [← hc]; rfl
          | userAbort tag p =>
              simp [toOutcome] at hc
              rw [← hc]; rfl
  | letIn x rhs body ihr ihb =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hr := ihr ρ
      cases hgr : evalGpu bufs fStep ρ rhs .ok with
      | mk rv st1 =>
          rw [hgr] at hr
          cases st1 with
          | ok =>
              simp [toOutcome] at hr
              rw [← hr]
              exact ihb (ρ.set x rv)
          | arith k =>
              simp [toOutcome] at hr
              rw [← hr]
              simp [evalGpu_aborted_arith, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at hr
              rw [← hr]
              simp [evalGpu_aborted_user, toOutcome]
  | gpuGet bufId idx fallback ihi ihf =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hi := ihi ρ
      cases hgi : evalGpu bufs fStep ρ idx .ok with
      | mk idxV st1 =>
          rw [hgi] at hi
          cases st1 with
          | ok =>
              simp [toOutcome] at hi
              rw [← hi]
              cases hlu : bufLookup bufs bufId idxV.asInt with
              | some w => simp [hlu, toOutcome]
              | none =>
                  simp [hlu]
                  exact ihf ρ
          | arith k =>
              simp [toOutcome] at hi
              rw [← hi]; rfl
          | userAbort tag p =>
              simp [toOutcome] at hi
              rw [← hi]; rfl
  | foldRange lo hi seed accVar idxVar step ihlo ihhi ihseed ihstep =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hlo := ihlo ρ
      cases hglo : evalGpu bufs fStep ρ lo .ok with
      | mk loV st1 =>
          rw [hglo] at hlo
          cases st1 with
          | ok =>
              simp [toOutcome] at hlo
              rw [← hlo]
              have hhi := ihhi ρ
              cases hghi : evalGpu bufs fStep ρ hi .ok with
              | mk hiV st2 =>
                  rw [hghi] at hhi
                  cases st2 with
                  | ok =>
                      simp [toOutcome] at hhi
                      rw [← hhi]
                      have hsd := ihseed ρ
                      cases hgsd : evalGpu bufs fStep ρ seed .ok with
                      | mk seedV st3 =>
                          rw [hgsd] at hsd
                          cases st3 with
                          | ok =>
                              simp [toOutcome] at hsd
                              rw [← hsd]
                              exact runGpuFold_eq_runHostFold
                                (fun curIdx acc => evalGpu bufs fStep ((ρ.set accVar acc).set idxVar (.int curIdx)) step .ok)
                                (fun curIdx acc => evalHost bufs fStep ((ρ.set accVar acc).set idxVar (.int curIdx)) step)
                                (fun curIdx acc => ihstep ((ρ.set accVar acc).set idxVar (.int curIdx)))
                                (if loV.asInt < hiV.asInt then (hiV.asInt - loV.asInt).toNat else 0)
                                loV.asInt seedV
                          | arith k =>
                              simp [toOutcome] at hsd
                              rw [← hsd]; rfl
                          | userAbort tag p =>
                              simp [toOutcome] at hsd
                              rw [← hsd]; rfl
                  | arith k =>
                      simp [toOutcome] at hhi
                      rw [← hhi]
                      simp [evalGpu_aborted_arith, toOutcome]
                  | userAbort tag p =>
                      simp [toOutcome] at hhi
                      rw [← hhi]
                      simp [evalGpu_aborted_user, toOutcome]
          | arith k =>
              simp [toOutcome] at hlo
              rw [← hlo]
              simp [evalGpu_aborted_arith, toOutcome]
          | userAbort tag p =>
              simp [toOutcome] at hlo
              rw [← hlo]
              simp [evalGpu_aborted_user, toOutcome]
  | tryExpr body ihb =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hb := ihb ρ
      cases hgb : evalGpu bufs fStep ρ body .ok with
      | mk bv localSt =>
          rw [hgb] at hb
          cases localSt <;> simp [toOutcome] at hb ⊢ <;> rw [← hb]
  | elvis scrut fallback ihs ihf =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hs := ihs ρ
      cases hgs : evalGpu bufs fStep ρ scrut .ok with
      | mk sv st1 =>
          rw [hgs] at hs
          cases st1 with
          | ok =>
              simp [toOutcome] at hs
              rw [← hs]
              cases sv with
              | resOk v => rfl
              | resErr k => exact ihf ρ
              | int n => rfl
              | bool b => rfl
          | arith k =>
              simp [toOutcome] at hs
              rw [← hs]; rfl
          | userAbort tag p =>
              simp [toOutcome] at hs
              rw [← hs]; rfl
  | matchRes scrut okVar okArm errVar errArm ihs ihok iherr =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hs := ihs ρ
      cases hgs : evalGpu bufs fStep ρ scrut .ok with
      | mk sv st1 =>
          rw [hgs] at hs
          cases st1 with
          | ok =>
              simp [toOutcome] at hs
              rw [← hs]
              cases sv with
              | resOk v => exact ihok (ρ.set okVar v)
              | resErr k => exact iherr (ρ.set errVar (.int k.code))
              | int n => rfl
              | bool b => rfl
          | arith k =>
              simp [toOutcome] at hs
              rw [← hs]; rfl
          | userAbort tag p =>
              simp [toOutcome] at hs
              rw [← hs]; rfl
  | userAbort tag payload ihp =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hp := ihp ρ
      cases hgp : evalGpu bufs fStep ρ payload .ok with
      | mk pv st1 =>
          rw [hgp] at hp
          cases st1 <;> simp [toOutcome] at hp ⊢ <;> rw [← hp]
  | handleAbort tag body errVar handler ihb ihh =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hb := ihb ρ
      cases hgb : evalGpu bufs fStep ρ body .ok with
      | mk bv localSt =>
          rw [hgb] at hb
          cases localSt with
          | ok =>
              simp [toOutcome] at hb ⊢
              rw [← hb]
          | arith k =>
              simp [toOutcome] at hb ⊢
              rw [← hb]
          | userAbort tag' p =>
              simp only [toOutcome] at hb
              rw [← hb]
              cases hEq : (tag' == tag)
              · simp [hEq, toOutcome]
              · simp only [hEq, ite_true]
                exact ihh (ρ.set errVar p)

-- Corollary: `try e ?: fallback` (with pure literal fallback and no user aborts
-- in `e`) NEVER escapes to the lane's global fault word!
theorem gpu_try_elvis_contains_arith_locally (bufs : BufEnv) (fStep : Int → Int → Int)
    (ρ : Env) (body : KExpr) (defaultVal : Int)
    (hNoUserAbort : ∀ tag p, (evalGpu bufs fStep ρ body .ok).2 ≠ .userAbort tag p) :
    (evalGpu bufs fStep ρ (.elvis (.tryExpr body) (.litInt defaultVal)) .ok).2 = .ok := by
  simp only [evalGpu]
  cases h : evalGpu bufs fStep ρ body .ok with
  | mk v st =>
      cases st with
      | ok => rfl
      | arith k => rfl
      | userAbort tag p =>
          exfalso
          have := hNoUserAbort tag p
          rw [h] at this
          exact this rfl

-- Corollary: `try` NEVER swallows a user abort on GPU (exact Rule 2 + Rule 4).
theorem gpu_try_never_swallows_user_abort (bufs : BufEnv) (fStep : Int → Int → Int)
    (ρ : Env) (tag : Nat) (payload : Int) :
    evalGpu bufs fStep ρ (.tryExpr (.userAbort tag (.litInt payload))) .ok =
      (dummyVal, .userAbort tag (.int payload)) := by
  rfl

-- -----------------------------------------------------------------------------
-- 6. PART 3: Multi-Lane Dispatch Equivalence — Single O(1) Packed `atomic_min`
--    Word vs Sequential Host `gpuMap` Loop (ZERO O(N) fault buffer!).
-- -----------------------------------------------------------------------------

/-- Pack `(lane, kind)` into one word: `lane * 4 + kind.code` (`code ∈ {1,2,3}`).
    Sentinel `none` represents `UINT64_MAX` / `UINT32_MAX` (no lane faulted). -/
def packFault (lane : Nat) (k : ArithKind) : Nat := lane * 4 + k.code

def unpackKind (packed : Nat) : Option ArithKind :=
  match packed % 4 with
  | 1 => some .overflow
  | 2 => some .divideByZero
  | 3 => some .remainderByZero
  | _ => none

theorem unpack_pack_roundtrip (lane : Nat) (k : ArithKind) :
    unpackKind (packFault lane k) = some k := by
  unfold unpackKind packFault
  rw [Nat.mul_add_mod_self_right, Nat.mod_eq_of_lt (Nat.lt_succ_of_le k.code_bounds.2)]
  cases k <;> rfl

private theorem pack_before_next_lane (lane : Nat) (kind : ArithKind) :
    packFault lane kind < (lane + 1) * 4 := by
  unfold packFault
  rw [Nat.add_mul, Nat.one_mul]
  exact Nat.add_lt_add_left (Nat.lt_succ_of_le kind.code_bounds.2) _

private theorem first_word_le_pack (lane : Nat) (kind : ArithKind) :
    lane * 4 + 1 ≤ packFault lane kind :=
  Nat.add_le_add_left kind.code_bounds.1 _

private theorem first_word_increases (lane : Nat) :
    lane * 4 + 1 ≤ (lane + 1) * 4 + 1 :=
  Nat.add_le_add_right (Nat.mul_le_mul_right 4 (Nat.le_succ lane)) 1

theorem pack_strictly_monotone_in_lane {l1 l2 : Nat} (k1 k2 : ArithKind) (h : l1 < l2) :
    packFault l1 k1 < packFault l2 k2 := by
  have nextLane : (l1 + 1) * 4 ≤ l2 * 4 := Nat.mul_le_mul_right 4 h
  exact Nat.lt_of_lt_of_le (pack_before_next_lane l1 k1)
    (Nat.le_trans nextLane (Nat.le_add_right _ _))

/-- Single-word atomic_min lattice: `none` = sentinel `UINT_MAX`, `some w` = packed word. -/
def atomicMin (a b : Option Nat) : Option Nat :=
  match a, b with
  | none, x => x
  | x, none => x
  | some x, some y => some (Nat.min x y)

theorem atomicMin_comm (a b : Option Nat) : atomicMin a b = atomicMin b a := by
  cases a <;> cases b <;> simp [atomicMin, Nat.min_comm]

theorem atomicMin_assoc (a b c : Option Nat) :
    atomicMin (atomicMin a b) c = atomicMin a (atomicMin b c) := by
  cases a <;> cases b <;> cases c <;> simp [atomicMin, Nat.min_assoc]

theorem atomicMin_idem (a : Option Nat) : atomicMin a a = a := by
  cases a <;> simp [atomicMin]

theorem atomicMin_none_left (a : Option Nat) : atomicMin none a = a := by
  cases a <;> rfl

theorem atomicMin_none_right (a : Option Nat) : atomicMin a none = a := by
  cases a <;> rfl

/-- Reduction of arbitrary list of lane fault contributions via `atomicMin`. -/
def reduceAtomicMin (contribs : List (Option Nat)) : Option Nat :=
  contribs.foldl atomicMin none

theorem reduceAtomicMin_append (xs ys : List (Option Nat)) :
    reduceAtomicMin (xs ++ ys) = atomicMin (reduceAtomicMin xs) (reduceAtomicMin ys) := by
  unfold reduceAtomicMin
  rw [List.foldl_append]
  suffices ∀ (acc : Option Nat) (zs : List (Option Nat)),
      zs.foldl atomicMin acc = atomicMin acc (zs.foldl atomicMin none) by
    exact this (xs.foldl atomicMin none) ys
  intro acc zs
  induction zs generalizing acc with
  | nil => simp [atomicMin_none_right]
  | cons z zs ih =>
      simp only [List.foldl_cons]
      rw [ih (atomicMin acc z), ih (atomicMin none z), atomicMin_none_left, atomicMin_assoc]

/-- Schedule independence: swapping ANY two adjacent lane writes yields the
    EXACT same `atomic_min` result (hence ANY permutation of GPU thread warps
    yields the exact same result!). -/
theorem reduceAtomicMin_swap (p q : List (Option Nat)) (a b : Option Nat) :
    reduceAtomicMin (p ++ [a, b] ++ q) = reduceAtomicMin (p ++ [b, a] ++ q) := by
  rw [reduceAtomicMin_append, reduceAtomicMin_append,
      reduceAtomicMin_append, reduceAtomicMin_append]
  have hPair : reduceAtomicMin [a, b] = reduceAtomicMin [b, a] := by
    simp [reduceAtomicMin, atomicMin_none_right, atomicMin_comm]
  rw [hPair]

/-- Per-lane execution of a kernel `k` (param var `0`) on input `x` (assuming
    no unhandled user aborts, since kernels reject unhandled user aborts). -/
inductive LaneResult where
  | ok (v : KVal)
  | fault (k : ArithKind)
  deriving DecidableEq, Repr

def runLaneHost (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (x : Int) : LaneResult :=
  match evalHost bufs fStep (fun _ => .int x) k with
  | .ok v => .ok v
  | .arith err => .fault err
  | .userAbort _ _ => .fault .overflow -- unreachable for well-typed GPU kernels

def runLaneGpu (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (x : Int) : LaneResult :=
  match evalGpu bufs fStep (fun _ => .int x) k .ok with
  | (v, .ok) => .ok v
  | (_, .arith err) => .fault err
  | (_, .userAbort _ _) => .fault .overflow

theorem runLaneGpu_eq_runLaneHost (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (x : Int) :
    runLaneGpu bufs fStep k x = runLaneHost bufs fStep k x := by
  unfold runLaneGpu runLaneHost
  have h := gpu_try_exact_host_equivalence bufs fStep k (fun _ => .int x)
  cases hg : evalGpu bufs fStep (fun _ => .int x) k .ok with
  | mk v st =>
      rw [hg] at h
      cases st <;> simp [toOutcome] at h <;> rw [← h]

/-- Sequential Host `gpuMap` loop: stops at the FIRST failing lane `0..N-1`. -/
def hostMapLoop (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : List Int → Except ArithKind (List KVal)
  | [] => .ok []
  | x :: xs =>
      match runLaneHost bufs fStep k x with
      | .fault err => .error err
      | .ok v =>
          match hostMapLoop bufs fStep k xs with
          | .error err => .error err
          | .ok vs => .ok (v :: vs)

/-- Parallel GPU `gpuMap` dispatch with ONE single `atomic_min` fault word! -/
def gpuMapDispatchAux (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (startLane : Nat)
    : List Int → List KVal × Option Nat
  | [] => ([], none)
  | x :: xs =>
      let (restVals, restMin) := gpuMapDispatchAux bufs fStep k (startLane + 1) xs
      match runLaneGpu bufs fStep k x with
      | .ok v => (v :: restVals, restMin)
      | .fault err => (dummyVal :: restVals, atomicMin (some (packFault startLane err)) restMin)

def gpuMapDispatch (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (xs : List Int)
    : Except ArithKind (List KVal) :=
  let (vals, faultWord) := gpuMapDispatchAux bufs fStep k 0 xs
  match faultWord with
  | none => .ok vals
  | some w =>
      match unpackKind w with
      | some err => .error err
      | none => .error .overflow

-- Helper: every packed word produced by `gpuMapDispatchAux k startLane xs`
-- has value `>= startLane * 4 + 1`.
theorem gpuMapDispatchAux_bound (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (startLane : Nat) (xs : List Int) :
    ∀ w, (gpuMapDispatchAux bufs fStep k startLane xs).2 = some w → startLane * 4 + 1 ≤ w := by
  induction xs generalizing startLane with
  | nil =>
      intro w h; cases h
  | cons x xs ih =>
      intro w h
      simp only [gpuMapDispatchAux] at h
      cases hlane : runLaneGpu bufs fStep k x with
      | ok v =>
          rw [hlane] at h
          exact Nat.le_trans (first_word_increases startLane) (ih (startLane + 1) w h)
      | fault err =>
          rw [hlane] at h
          cases hrest : (gpuMapDispatchAux bufs fStep k (startLane + 1) xs).2 with
          | none =>
              rw [hrest] at h
              simp [atomicMin] at h
              subst h
              exact first_word_le_pack startLane err
          | some w' =>
              rw [hrest] at h
              simp [atomicMin] at h
              subst h
              have hb := ih (startLane + 1) w' hrest
              have hlt : packFault startLane err ≤ w' :=
                Nat.le_trans (Nat.le_of_lt (pack_before_next_lane startLane err))
                  (Nat.le_trans (Nat.le_succ _) hb)
              have hmin : (packFault startLane err).min w' = packFault startLane err :=
                Nat.min_eq_left hlt
              rw [hmin]
              exact first_word_le_pack startLane err

-- Helper: exact equivalence for any starting lane index `startLane`.
theorem gpuMapDispatchAux_eq_hostMapLoop (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (startLane : Nat) (xs : List Int) :
    (match (gpuMapDispatchAux bufs fStep k startLane xs).2 with
     | none => Except.ok (gpuMapDispatchAux bufs fStep k startLane xs).1
     | some w =>
         match unpackKind w with
         | some err => Except.error err
         | none => Except.error .overflow) = hostMapLoop bufs fStep k xs := by
  induction xs generalizing startLane with
  | nil =>
      simp [gpuMapDispatchAux, hostMapLoop]
  | cons x xs ih =>
      simp only [gpuMapDispatchAux, hostMapLoop]
      rw [← runLaneGpu_eq_runLaneHost bufs fStep k x]
      cases hlane : runLaneGpu bufs fStep k x with
      | ok v =>
          have ih' := ih (startLane + 1)
          cases hrest : (gpuMapDispatchAux bufs fStep k (startLane + 1) xs).2 with
          | none =>
              rw [hrest] at ih'
              simp only at ih' ⊢
              rw [← ih']
          | some w =>
              rw [hrest] at ih'
              simp only at ih' ⊢
              cases hun : unpackKind w with
              | some err =>
                  rw [hun] at ih'
                  simp only at ih' ⊢
                  rw [← ih']
              | none =>
                  rw [hun] at ih'
                  simp only at ih' ⊢
                  rw [← ih']
      | fault err =>
          cases hrest : (gpuMapDispatchAux bufs fStep k (startLane + 1) xs).2 with
          | none =>
              simp [atomicMin, unpack_pack_roundtrip]
          | some w' =>
              have hb := gpuMapDispatchAux_bound bufs fStep k (startLane + 1) xs w' hrest
              have hc := err.code_bounds
              have hlt : packFault startLane err < w' := by
                simp only [packFault]; omega
              have hmin : Nat.min (packFault startLane err) w' = packFault startLane err :=
                Nat.min_eq_left (Nat.le_of_lt hlt)
              simp [atomicMin, hmin, unpack_pack_roundtrip]

-- =============================================================================
-- CROWN JEWEL THEOREM 2: PARALLEL GPU DISPATCH (ONE 4-BYTE `atomic_min` WORD)
-- EQUALS SEQUENTIAL HOST `gpuMap` LOOP FOR EVERY KERNEL AND EVERY INPUT BUFFER!
-- =============================================================================
theorem gpu_atomic_min_dispatch_eq_host_sequential
    (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (xs : List Int) :
    gpuMapDispatch bufs fStep k xs = hostMapLoop bufs fStep k xs :=
  gpuMapDispatchAux_eq_hostMapLoop bufs fStep k 0 xs

-- -----------------------------------------------------------------------------
-- 7. PART 4: REAL FINITE-WIDTH `UInt32` CHUNKED `atomic_min` PROOFS
--    Closes OspreyPi5's exact 32-bit wrap & sentinel counterexample!
--    Works on Metal 1.0+ AND OpenCL 1.1+ with ZERO 64-bit atomic extensions!
-- -----------------------------------------------------------------------------

/-- Max lanes per portable 32-bit atomic_min chunk: `2^30 - 1 = 1,073,741,823`.
    For any `lane < u32ChunkMax`, `lane <= 2^30 - 2`, so
    `(lane << 2) | 3 <= 0xFFFFFFFB < 0xFFFFFFFF = u32Sentinel`. -/
def u32ChunkMax : Nat := (1 <<< 30) - 1
def u32Sentinel : UInt32 := 0xFFFFFFFF

/-- `osprey_gpu_launch` admits a lane count before converting it to an unsigned dispatch word. -/
def launchLaneCount (count : Int) : Option Nat :=
  if count < 0 then none else some count.toNat

theorem negative_lane_count_refuses_dispatch (count : Int) (negative : count < 0) :
    launchLaneCount count = none := by
  unfold launchLaneCount
  exact if_pos negative

theorem nonnegative_lane_count_is_preserved (count : Int) (nonnegative : 0 ≤ count) :
    Option.map Int.ofNat (launchLaneCount count) = some count := by
  rw [launchLaneCount, if_neg (Int.not_lt.mpr nonnegative)]
  exact congrArg some (Int.toNat_of_nonneg nonnegative)

def u32Pack (lane : Nat) (k : ArithKind) : UInt32 :=
  (UInt32.ofNat lane <<< 2) ||| UInt32.ofNat k.code

def u32UnpackKind (packed : UInt32) : Option ArithKind :=
  unpackKind packed.toNat

def u32AtomicMin (a b : UInt32) : UInt32 := if a ≤ b then a else b

/-- Separate the low bit of an OR whose left operand is even. -/
private theorem or_even_low_bit (n c : Nat) : (n * 2) ||| c = (n ||| (c / 2)) * 2 + c % 2 := by
  by_cases hn : n = 0
  · subst n
    simp only [Nat.zero_mul, Nat.zero_or]
    exact (Nat.div_add_mod' c 2).symm
  by_cases hc : c = 0
  · subst c
    simp only [Nat.or_zero, Nat.zero_div, Nat.zero_mod, Nat.add_zero]
  have hd : n * 2 / 2 = n := Nat.mul_div_cancel n (Nat.succ_pos 1)
  have hm : n * 2 % 2 = 0 := Nat.mul_mod_left n 2
  have hp : n * 2 ≠ 0 := Nat.mul_ne_zero hn (Nat.succ_ne_zero 1)
  change Nat.bitwise Bool.or (n * 2) c = (Nat.bitwise Bool.or n (c / 2)) * 2 + c % 2
  rw [Nat.bitwise]
  simp only [if_neg hp, if_neg hc, hd, hm, Nat.zero_ne_one, decide_false, Bool.false_or]
  cases Nat.mod_two_eq_zero_or_one c with
  | inl h => simp [h, Nat.mul_two]
  | inr h => simp [h, Nat.mul_two]

theorem nat_mul4_lor_lt4 (n c : Nat) (hc : c < 4) : (n * 4) ||| c = n * 4 + c := by
  rw [show n * 4 = n * 2 * 2 by rw [Nat.mul_assoc]]
  rcases c with _ | _ | _ | _ | c
  · simp only [Nat.or_zero, Nat.add_zero]
  · rw [or_even_low_bit, or_even_low_bit]
    change ((n ||| 0) * 2 + 0) * 2 + 1 = n * 2 * 2 + 1
    simp only [Nat.or_zero, Nat.add_zero]
  · rw [or_even_low_bit, or_even_low_bit]
    change ((n ||| 0) * 2 + 1) * 2 + 0 = n * 2 * 2 + 2
    rw [Nat.or_zero, Nat.add_mul, Nat.one_mul, Nat.add_zero]
  · rw [or_even_low_bit, or_even_low_bit]
    change ((n ||| 0) * 2 + 1) * 2 + 1 = n * 2 * 2 + 3
    rw [Nat.or_zero, Nat.add_mul, Nat.one_mul, Nat.add_assoc]
  · exact (Nat.not_lt_of_ge (Nat.le_add_left 4 c) hc).elim

private theorem u32_pack_as_nat (lane code : Nat) (hl : lane < 4294967296) (hc : code < 4294967296) :
    ((UInt32.ofNat lane <<< 2) ||| UInt32.ofNat code).toNat = (lane * 4 % 4294967296) ||| code := by
  simp only [UInt32.toNat_or, UInt32.toNat_shiftLeft, UInt32.toNat_ofNat']
  have count : (2 : UInt32).toNat % 32 = 2 := rfl
  rw [Nat.mod_eq_of_lt hl, Nat.mod_eq_of_lt hc, count, Nat.shiftLeft_eq]

-- Without the bound, lane 2^30 wraps below lane 1 and lane 2^30 - 1 hits the sentinel.
theorem u32_pack_wraps_without_bound :
    u32Pack (1 <<< 30) .remainderByZero < u32Pack 1 .overflow ∧
    u32Pack ((1 <<< 30) - 1) .remainderByZero = u32Sentinel := by
  have boundLarge : 1073741824 < 4294967296 := Nat.le_of_ble_eq_true rfl
  have boundBelow : 1073741823 < 4294967296 := Nat.le_of_ble_eq_true rfl
  have boundOne : 1 < 4294967296 := Nat.le_of_ble_eq_true rfl
  have boundKind : 3 < 4294967296 := Nat.le_of_ble_eq_true rfl
  have lastWord : 4294967292 < 4294967296 := Nat.le_of_ble_eq_true rfl
  have fourFits : 4 < 4294967296 := Nat.le_of_ble_eq_true rfl
  constructor
  · apply UInt32.lt_iff_toNat_lt.mpr
    change ((UInt32.ofNat 1073741824 <<< 2) ||| UInt32.ofNat 3).toNat <
      ((UInt32.ofNat 1 <<< 2) ||| UInt32.ofNat 1).toNat
    rw [u32_pack_as_nat 1073741824 3 boundLarge boundKind, u32_pack_as_nat 1 1 boundOne boundOne]
    change (4294967296 % 4294967296 ||| 3) < (4 % 4294967296 ||| 1)
    rw [Nat.mod_self, Nat.zero_or, Nat.mod_eq_of_lt fourFits, nat_mul4_lor_lt4 1 1 (Nat.le_of_ble_eq_true rfl)]
    exact Nat.le_of_ble_eq_true rfl
  · apply UInt32.toNat_inj.mp
    change ((UInt32.ofNat 1073741823 <<< 2) ||| UInt32.ofNat 3).toNat = 4294967295
    rw [u32_pack_as_nat 1073741823 3 boundBelow boundKind]
    change (4294967292 % 4294967296 ||| 3) = 4294967295
    rw [Nat.mod_eq_of_lt lastWord, nat_mul4_lor_lt4 1073741823 3 (Nat.le_of_ble_eq_true rfl)]

-- Exact arithmetic identity on real `UInt32` when `lane < u32ChunkMax`:
-- ZERO 32-bit wrap AND strictly below `u32Sentinel` (`0xFFFFFFFF`)!
theorem u32_pack_toNat_eq (lane : Nat) (k : ArithKind) (h : lane < u32ChunkMax) :
    (u32Pack lane k).toNat = lane * 4 + k.code := by
  have bound : lane < 1073741823 := h
  have kindFits : k.code < 4 := Nat.lt_succ_of_le k.code_bounds.2
  have laneFits : lane < 4294967296 :=
    Nat.lt_trans bound (Nat.le_of_ble_eq_true rfl)
  have wordFits : lane * 4 < 4294967296 :=
    Nat.lt_trans (Nat.mul_lt_mul_of_pos_right bound (Nat.succ_pos 3)) (Nat.le_of_ble_eq_true rfl)
  unfold u32Pack
  rw [u32_pack_as_nat lane k.code laneFits (Nat.lt_trans kindFits (Nat.le_of_ble_eq_true rfl)),
    Nat.mod_eq_of_lt wordFits, nat_mul4_lor_lt4 lane k.code kindFits]

theorem u32_pack_lt_sentinel (lane : Nat) (k : ArithKind) (h : lane < u32ChunkMax) :
    (u32Pack lane k).toNat < u32Sentinel.toNat := by
  rw [u32_pack_toNat_eq lane k h]
  have lastLane : lane ≤ 1073741822 :=
    Nat.le_of_lt_succ (show lane < 1073741823 from h)
  have word : lane * 4 + k.code ≤ 4294967291 :=
    Nat.add_le_add (Nat.mul_le_mul_right 4 lastLane) k.code_bounds.2
  exact Nat.lt_of_le_of_lt word (Nat.le_of_ble_eq_true rfl)

theorem u32_pack_strictly_monotone {l1 l2 : Nat} (k1 k2 : ArithKind)
    (h12 : l1 < l2) (h2 : l2 < u32ChunkMax) :
    (u32Pack l1 k1).toNat < (u32Pack l2 k2).toNat := by
  rw [u32_pack_toNat_eq l1 k1 (Nat.lt_trans h12 h2), u32_pack_toNat_eq l2 k2 h2]
  exact pack_strictly_monotone_in_lane k1 k2 h12

theorem u32_unpack_pack_roundtrip (lane : Nat) (k : ArithKind) (h : lane < u32ChunkMax) :
    u32UnpackKind (u32Pack lane k) = some k := by
  unfold u32UnpackKind
  rw [u32_pack_toNat_eq lane k h]
  exact unpack_pack_roundtrip lane k

/-- Single-chunk real-`UInt32` GPU dispatch (invariant: `startLane + xs.length ≤ u32ChunkMax`). -/
def u32ChunkAux (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (startLane : Nat)
    : List Int → List KVal × UInt32
  | [] => ([], u32Sentinel)
  | x :: xs =>
      let (restVals, restMin) := u32ChunkAux bufs fStep k (startLane + 1) xs
      match runLaneGpu bufs fStep k x with
      | .ok v => (v :: restVals, restMin)
      | .fault err => (dummyVal :: restVals, u32AtomicMin (u32Pack startLane err) restMin)

def u32ChunkDispatch (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (xs : List Int)
    : Except ArithKind (List KVal) :=
  let (vals, faultWord) := u32ChunkAux bufs fStep k 0 xs
  if faultWord == u32Sentinel then .ok vals
  else
    match u32UnpackKind faultWord with
    | some err => .error err
    | none => .error .overflow

theorem u32ChunkAux_bound (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (startLane : Nat) (xs : List Int) (hFit : startLane + xs.length ≤ u32ChunkMax) :
    (u32ChunkAux bufs fStep k startLane xs).2 = u32Sentinel ∨
    startLane * 4 + 1 ≤ (u32ChunkAux bufs fStep k startLane xs).2.toNat := by
  induction xs generalizing startLane with
  | nil =>
      left; rfl
  | cons x xs ih =>
      simp only [List.length_cons] at hFit
      have hNext : startLane + 1 + xs.length ≤ u32ChunkMax := by
        rw [Nat.add_assoc, Nat.add_comm 1]
        exact hFit
      have hLane : startLane < u32ChunkMax :=
        Nat.lt_of_lt_of_le (Nat.lt_succ_self _)
          (Nat.le_trans (Nat.le_add_right _ _) hNext)
      simp only [u32ChunkAux]
      cases hrun : runLaneGpu bufs fStep k x with
      | ok v =>
          simp only
          cases ih (startLane + 1) hNext with
          | inl hSent => left; exact hSent
          | inr hGe => right; exact Nat.le_trans (first_word_increases startLane) hGe
      | fault err =>
          simp only
          right
          have hPack := u32_pack_toNat_eq startLane err hLane
          have hltS := u32_pack_lt_sentinel startLane err hLane
          unfold u32AtomicMin
          cases hCmp : decide (u32Pack startLane err ≤ (u32ChunkAux bufs fStep k (startLane + 1) xs).2) with
          | true =>
              simp only [of_decide_eq_true hCmp, ite_true]
              rw [hPack]
              exact first_word_le_pack startLane err
          | false =>
              have hNotLe : ¬ (u32Pack startLane err ≤ (u32ChunkAux bufs fStep k (startLane + 1) xs).2) :=
                of_decide_eq_false hCmp
              simp only [hNotLe, ite_false]
              cases ih (startLane + 1) hNext with
              | inl hSent =>
                  rw [hSent] at hNotLe
                  exfalso; apply hNotLe
                  exact Nat.le_of_lt hltS
              | inr hGe => exact Nat.le_trans (first_word_increases startLane) hGe

theorem u32ChunkAux_eq_hostMapLoop (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (startLane : Nat) (xs : List Int) (hFit : startLane + xs.length ≤ u32ChunkMax) :
    (if (u32ChunkAux bufs fStep k startLane xs).2 == u32Sentinel
     then Except.ok (u32ChunkAux bufs fStep k startLane xs).1
     else match u32UnpackKind (u32ChunkAux bufs fStep k startLane xs).2 with
          | some err => Except.error err
          | none => Except.error .overflow) = hostMapLoop bufs fStep k xs := by
  induction xs generalizing startLane with
  | nil =>
      simp [u32ChunkAux, hostMapLoop]
  | cons x xs ih =>
      simp only [List.length_cons] at hFit
      have hLane : startLane < u32ChunkMax := by omega
      have hNext : startLane + 1 + xs.length ≤ u32ChunkMax := by omega
      simp only [u32ChunkAux, hostMapLoop]
      rw [← runLaneGpu_eq_runLaneHost bufs fStep k x]
      cases hrun : runLaneGpu bufs fStep k x with
      | ok v =>
          simp only
          have ih' := ih (startLane + 1) hNext
          cases hEq : ((u32ChunkAux bufs fStep k (startLane + 1) xs).2 == u32Sentinel)
          · rw [hEq] at ih'
            simp only [Bool.false_eq_true, ite_false] at ih' ⊢
            rw [← ih']
            cases u32UnpackKind (u32ChunkAux bufs fStep k (startLane + 1) xs).2 <;> rfl
          · rw [hEq] at ih'
            simp only [ite_true] at ih' ⊢
            rw [← ih']
      | fault err =>
          simp only
          have hPack := u32_pack_toNat_eq startLane err hLane
          have hk := err.code_bounds
          have hltS := u32_pack_lt_sentinel startLane err hLane
          have hMinEq : u32AtomicMin (u32Pack startLane err) (u32ChunkAux bufs fStep k (startLane + 1) xs).2
              = u32Pack startLane err := by
            unfold u32AtomicMin
            have hLe : u32Pack startLane err ≤ (u32ChunkAux bufs fStep k (startLane + 1) xs).2 := by
              cases u32ChunkAux_bound bufs fStep k (startLane + 1) xs hNext with
              | inl hSent =>
                  rw [hSent]
                  exact Nat.le_of_lt hltS
              | inr hGe =>
                  show (u32Pack startLane err).toNat ≤ (u32ChunkAux bufs fStep k (startLane + 1) xs).2.toNat
                  omega
            simp [hLe]
          rw [hMinEq]
          have hNeSent : (u32Pack startLane err == u32Sentinel) = false := by
            cases hC : (u32Pack startLane err == u32Sentinel) with
            | false => rfl
            | true =>
                have hEqS : u32Pack startLane err = u32Sentinel := eq_of_beq hC
                have := congrArg UInt32.toNat hEqS
                omega
          rw [hNeSent]
          simp only [Bool.false_eq_true, ite_false, u32_unpack_pack_roundtrip startLane err hLane]

-- REAL UInt32 SINGLE-CHUNK THEOREM (0 wrap, 0 sentinel collision!)
theorem u32_chunk_dispatch_eq_hostMapLoop
    (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (xs : List Int)
    (hFit : xs.length ≤ u32ChunkMax) :
    u32ChunkDispatch bufs fStep k xs = hostMapLoop bufs fStep k xs := by
  unfold u32ChunkDispatch
  exact u32ChunkAux_eq_hostMapLoop bufs fStep k 0 xs (by simpa using hFit)

/-- Multi-chunk host dispatch over arbitrary-length list of chunks (each chunk
    has `c.length ≤ u32ChunkMax`): runs `u32ChunkDispatch` on each chunk in order
    and stops immediately on the first faulting chunk! -/
def u32ChunkedDispatch (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : List (List Int) → Except ArithKind (List KVal)
  | [] => .ok []
  | c :: cs =>
      match u32ChunkDispatch bufs fStep k c with
      | .error err => .error err
      | .ok vs =>
          match u32ChunkedDispatch bufs fStep k cs with
          | .error err => .error err
          | .ok rest => .ok (vs ++ rest)

theorem hostMapLoop_append (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (xs ys : List Int) :
    hostMapLoop bufs fStep k (xs ++ ys) =
      match hostMapLoop bufs fStep k xs with
      | .error err => .error err
      | .ok vs =>
          match hostMapLoop bufs fStep k ys with
          | .error err => .error err
          | .ok ws => .ok (vs ++ ws) := by
  induction xs with
  | nil =>
      simp only [List.nil_append, hostMapLoop]
      cases hostMapLoop bufs fStep k ys <;> rfl
  | cons x xs ih =>
      simp only [List.cons_append, hostMapLoop]
      cases runLaneHost bufs fStep k x with
      | fault err => rfl
      | ok v =>
          rw [ih]
          cases hostMapLoop bufs fStep k xs with
          | error err => rfl
          | ok vs =>
              cases hostMapLoop bufs fStep k ys <;> rfl

-- =============================================================================
-- CROWN JEWEL THEOREM 3: MULTI-CHUNK PORTABLE 32-BIT `atomic_min` DISPATCH
-- EQUALS SEQUENTIAL HOST `gpuMap` FOR ARBITRARY-LENGTH BUFFERS (> 2^30 LANES!)
-- =============================================================================
theorem u32_chunked_dispatch_eq_host_sequential
    (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (chunks : List (List Int))
    (hFit : ∀ c ∈ chunks, c.length ≤ u32ChunkMax) :
    u32ChunkedDispatch bufs fStep k chunks = hostMapLoop bufs fStep k chunks.flatten := by
  induction chunks with
  | nil => rfl
  | cons c cs ih =>
      simp only [u32ChunkedDispatch, List.flatten_cons]
      rw [hostMapLoop_append]
      have hc : c.length ≤ u32ChunkMax := hFit c (List.Mem.head cs)
      rw [u32_chunk_dispatch_eq_hostMapLoop bufs fStep k c hc]
      have hcs : ∀ c' ∈ cs, c'.length ≤ u32ChunkMax :=
        fun c' hm => hFit c' (List.Mem.tail c hm)
      rw [ih hcs]

-- -----------------------------------------------------------------------------
-- 8. PART 5: ALL FOUR GPU COMBINATORS — `gpuFold`, `gpuScan`, `gpuFilter`
--    (closing OspreyPi5's coverage audit + `entries.rs:33-55, 138-164` no-break bug!)
-- -----------------------------------------------------------------------------

def foldEnv (acc : KVal) (elem : Int) : Env :=
  (Env.set (Env.set (fun _ => KVal.int 0) 0 acc) 1 (KVal.int elem))

/-- Binary kernel step `(acc, elem)` bound to vars `0` and `1`. -/
def runFoldStepHost (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (acc : KVal) (elem : Int) : LaneResult :=
  match evalHost bufs fStep (foldEnv acc elem) k with
  | .ok v => .ok v
  | .arith err => .fault err
  | .userAbort _ _ => .fault .overflow

def runFoldStepGpu (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (acc : KVal) (elem : Int) : LaneResult :=
  match evalGpu bufs fStep (foldEnv acc elem) k .ok with
  | (v, .ok) => .ok v
  | (_, .arith err) => .fault err
  | (_, .userAbort _ _) => .fault .overflow

theorem runFoldStepGpu_eq_host (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr) (acc : KVal) (elem : Int) :
    runFoldStepGpu bufs fStep k acc elem = runFoldStepHost bufs fStep k acc elem := by
  unfold runFoldStepGpu runFoldStepHost
  have h := gpu_try_exact_host_equivalence bufs fStep k (foldEnv acc elem)
  cases hg : evalGpu bufs fStep (foldEnv acc elem) k .ok with
  | mk v st =>
      rw [hg] at h
      cases st <;> simp [toOutcome] at h <;> rw [← h]

/-- `gpuFold` with structured `if (lane_fault != 0) break;` vs Host fold. -/
def hostGpuFold (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : KVal → List Int → Except ArithKind KVal
  | acc, [] => .ok acc
  | acc, x :: xs =>
      match runFoldStepHost bufs fStep k acc x with
      | .fault err => .error err
      | .ok acc' => hostGpuFold bufs fStep k acc' xs

def deviceGpuFold (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : KVal → List Int → Option ArithKind → KVal × Option ArithKind
  | acc, _, some err => (acc, some err) -- `if (lane_fault != 0) break;`!
  | acc, [], none => (acc, none)
  | acc, x :: xs, none =>
      match runFoldStepGpu bufs fStep k acc x with
      | .fault err => (acc, some err)
      | .ok acc' => deviceGpuFold bufs fStep k acc' xs none

theorem gpuFold_with_break_eq_hostFold (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (acc : KVal) (xs : List Int) :
    (match deviceGpuFold bufs fStep k acc xs none with
     | (v, none) => Except.ok v
     | (_, some err) => Except.error err) = hostGpuFold bufs fStep k acc xs := by
  induction xs generalizing acc with
  | nil => rfl
  | cons x xs ih =>
      simp only [deviceGpuFold, hostGpuFold]
      rw [runFoldStepGpu_eq_host]
      cases runFoldStepHost bufs fStep k acc x with
      | fault err => rfl
      | ok acc' => exact ih acc'

/-- `gpuScan` with structured `if (lane_fault != 0) break;` vs Host scan. -/
def hostGpuScan (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : KVal → List Int → Except ArithKind (List KVal)
  | _, [] => .ok []
  | acc, x :: xs =>
      match runFoldStepHost bufs fStep k acc x with
      | .fault err => .error err
      | .ok acc' =>
          match hostGpuScan bufs fStep k acc' xs with
          | .error err => .error err
          | .ok rest => .ok (acc' :: rest)

def deviceGpuScan (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : KVal → List Int → Option ArithKind → List KVal × Option ArithKind
  | _, _, some err => ([], some err) -- `if (lane_fault != 0) break;`!
  | _, [], none => ([], none)
  | acc, x :: xs, none =>
      match runFoldStepGpu bufs fStep k acc x with
      | .fault err => ([], some err)
      | .ok acc' =>
          let (rest, f) := deviceGpuScan bufs fStep k acc' xs none
          (acc' :: rest, f)

theorem gpuScan_with_break_eq_hostScan (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (acc : KVal) (xs : List Int) :
    (match deviceGpuScan bufs fStep k acc xs none with
     | (vs, none) => Except.ok vs
     | (_, some err) => Except.error err) = hostGpuScan bufs fStep k acc xs := by
  induction xs generalizing acc with
  | nil => rfl
  | cons x xs ih =>
      simp only [deviceGpuScan, hostGpuScan]
      rw [runFoldStepGpu_eq_host]
      cases runFoldStepHost bufs fStep k acc x with
      | fault err => rfl
      | ok acc' =>
          simp only
          have ih' := ih acc'
          cases hdev : deviceGpuScan bufs fStep k acc' xs none with
          | mk rest f =>
              rw [hdev] at ih'
              cases f <;> simp [← ih']

/-- `gpuFilter` with structured `if (lane_fault != 0) break;` vs Host filter. -/
def hostGpuFilter (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : List Int → Except ArithKind (List Int)
  | [] => .ok []
  | x :: xs =>
      match runLaneHost bufs fStep k x with
      | .fault err => .error err
      | .ok pred =>
          match hostGpuFilter bufs fStep k xs with
          | .error err => .error err
          | .ok rest => .ok (if pred.asBool then x :: rest else rest)

def deviceGpuFilter (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    : List Int → Option ArithKind → List Int × Option ArithKind
  | _, some err => ([], some err) -- `if (lane_fault != 0) break;`!
  | [], none => ([], none)
  | x :: xs, none =>
      match runLaneGpu bufs fStep k x with
      | .fault err => ([], some err)
      | .ok pred =>
          let (rest, f) := deviceGpuFilter bufs fStep k xs none
          (if pred.asBool then x :: rest else rest, f)

theorem gpuFilter_with_break_eq_hostFilter (bufs : BufEnv) (fStep : Int → Int → Int) (k : KExpr)
    (xs : List Int) :
    (match deviceGpuFilter bufs fStep k xs none with
     | (vs, none) => Except.ok vs
     | (_, some err) => Except.error err) = hostGpuFilter bufs fStep k xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
      simp only [deviceGpuFilter, hostGpuFilter]
      rw [runLaneGpu_eq_runLaneHost]
      cases runLaneHost bufs fStep k x with
      | fault err => rfl
      | ok pred =>
          simp only
          cases hdev : deviceGpuFilter bufs fStep k xs none with
          | mk rest f =>
              rw [hdev] at ih
              cases f <;> simp [← ih]

-- Smoke check: verify axioms used by our Crown Jewel theorems!
#print axioms gpu_8edccd8f6_nonsticky_overwrites_first_fault
#print axioms gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero
#print axioms gpu_try_exact_host_equivalence
#print axioms gpu_try_elvis_contains_arith_locally
#print axioms gpu_try_never_swallows_user_abort
#print axioms reduceAtomicMin_swap
#print axioms gpu_atomic_min_dispatch_eq_host_sequential
#print axioms u32_pack_wraps_without_bound
#print axioms u32_pack_toNat_eq
#print axioms u32_pack_lt_sentinel
#print axioms u32_chunked_dispatch_eq_host_sequential
#print axioms gpuFold_with_break_eq_hostFold
#print axioms gpuScan_with_break_eq_hostScan
#print axioms gpuFilter_with_break_eq_hostFilter

end GpuTryProofs
