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
--    `fold(range(lo, hi), seed, step)`, and scoped scalar user aborts.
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

inductive KExpr where
  | litInt (n : Int)
  | litBool (b : Bool)
  | var (x : Nat)
  | arith (op : BinArith) (l r : KExpr)
  | cmp (op : BinCmp) (l r : KExpr)
  | ifElse (c t e : KExpr)
  | letIn (x : Nat) (rhs body : KExpr)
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

/-- Exact Host big-step evaluator (direct-style immediate unwind on abort). -/
def evalHost (ρ : Env) : KExpr → Outcome
  | .litInt n => .ok (.int n)
  | .litBool b => .ok (.bool b)
  | .var x => .ok (ρ x)
  | .arith op l r =>
      match evalHost ρ l with
      | .ok lv =>
          match evalHost ρ r with
          | .ok rv =>
              match evalBinArith op lv.asInt rv.asInt with
              | .ok v => .ok (.int v)
              | .fault k => .arith k
          | err => err
      | err => err
  | .cmp op l r =>
      match evalHost ρ l with
      | .ok lv =>
          match evalHost ρ r with
          | .ok rv => .ok (.bool (evalBinCmp op lv.asInt rv.asInt))
          | err => err
      | err => err
  | .ifElse c t e =>
      match evalHost ρ c with
      | .ok cv => if cv.asBool then evalHost ρ t else evalHost ρ e
      | err => err
  | .letIn x rhs body =>
      match evalHost ρ rhs with
      | .ok rv => evalHost (ρ.set x rv) body
      | err => err
  | .foldRange lo hi seed accVar idxVar step =>
      match evalHost ρ lo with
      | .ok loV =>
          match evalHost ρ hi with
          | .ok hiV =>
              match evalHost ρ seed with
              | .ok seedV =>
                  let trips : Nat := if loV.asInt < hiV.asInt then (hiV.asInt - loV.asInt).toNat else 0
                  runHostFold (fun curIdx acc => evalHost ((ρ.set accVar acc).set idxVar (.int curIdx)) step)
                    trips loV.asInt seedV
              | err => err
          | err => err
      | err => err
  | .tryExpr body =>
      match evalHost ρ body with
      | .ok v => .ok (.resOk v)
      | .arith k => .ok (.resErr k)
      | .userAbort tag p => .userAbort tag p
  | .elvis scrut fallback =>
      match evalHost ρ scrut with
      | .ok (.resOk v) => .ok v
      | .ok (.resErr _) => evalHost ρ fallback
      | .ok other => .ok other
      | err => err
  | .matchRes scrut okVar okArm errVar errArm =>
      match evalHost ρ scrut with
      | .ok (.resOk v) => evalHost (ρ.set okVar v) okArm
      | .ok (.resErr k) => evalHost (ρ.set errVar (.int k.code)) errArm
      | .ok other => .ok other
      | err => err
  | .userAbort tag payload =>
      match evalHost ρ payload with
      | .ok pv => .userAbort tag pv
      | err => err
  | .handleAbort tag body errVar handler =>
      match evalHost ρ body with
      | .ok v => .ok v
      | .arith k => .arith k
      | .userAbort tag' p =>
          if tag' == tag then evalHost (ρ.set errVar p) handler
          else .userAbort tag' p

-- KILL THEOREM 1: 8edccd8f6's naive GPU lowering DISAGREES with Host on
-- `try intDiv(10, i64Max + 1)` — reproduces live M4 Max Metal run!
def exprOverwriteKill : KExpr :=
  .arith .div (.litInt 10) (.arith .add (.litInt i64Max) (.litInt 1))

theorem gpu_8edccd8f6_nonsticky_overwrites_first_fault :
    evalHost (fun _ => .int 0) (.tryExpr exprOverwriteKill) = .ok (.resErr .overflow) ∧
    (evalNaiveTry (fun _ => .int 0) exprOverwriteKill).1 = .resErr .divideByZero ∧
    evalHost (fun _ => .int 0) (.tryExpr exprOverwriteKill) ≠
      .ok (evalNaiveTry (fun _ => .int 0) exprOverwriteKill).1 := by
  decide

-- KILL THEOREM 2: 8edccd8f6's non-short-circuiting GPU enters `fold(range(...))`
-- on a fake `0` bound after `i64Min - 1` overflows, executing 50 iterations
-- where Host executes 0 iterations and immediately aborts with Overflow!
def exprLoopFakeZeroKill : KExpr :=
  .letIn 0 (.arith .sub (.litInt i64Min) (.litInt 1))
    (.foldRange (.var 0) (.litInt 50) (.litInt 0) 1 2 (.arith .add (.var 1) (.var 2)))

theorem gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero :
    evalHost (fun _ => .int 0) (.tryExpr exprLoopFakeZeroKill) = .ok (.resErr .overflow) ∧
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
def evalGpu (ρ : Env) (e : KExpr) (st : GpuState) : KVal × GpuState :=
  match st with
  | .arith k => (dummyVal, .arith k)
  | .userAbort tag p => (dummyVal, .userAbort tag p)
  | .ok =>
    match e with
    | .litInt n => (.int n, .ok)
    | .litBool b => (.bool b, .ok)
    | .var x => (ρ x, .ok)
    | .arith op l r =>
        let (lv, st1) := evalGpu ρ l .ok
        let (rv, st2) := evalGpu ρ r st1
        gpuCheckedOp op lv.asInt rv.asInt st2
    | .cmp op l r =>
        let (lv, st1) := evalGpu ρ l .ok
        let (rv, st2) := evalGpu ρ r st1
        match st2 with
        | .ok => (.bool (evalBinCmp op lv.asInt rv.asInt), .ok)
        | aborted => (dummyVal, aborted)
    | .ifElse c t e =>
        let (cv, st1) := evalGpu ρ c .ok
        match st1 with
        | .ok => if cv.asBool then evalGpu ρ t .ok else evalGpu ρ e .ok
        | aborted => (dummyVal, aborted)
    | .letIn x rhs body =>
        let (rv, st1) := evalGpu ρ rhs .ok
        evalGpu (ρ.set x rv) body st1
    | .foldRange lo hi seed accVar idxVar step =>
        let (loV, st1) := evalGpu ρ lo .ok
        let (hiV, st2) := evalGpu ρ hi st1
        let (seedV, st3) := evalGpu ρ seed st2
        match st3 with
        | .ok =>
            let trips : Nat := if loV.asInt < hiV.asInt then (hiV.asInt - loV.asInt).toNat else 0
            runGpuFold (fun curIdx acc => evalGpu ((ρ.set accVar acc).set idxVar (.int curIdx)) step .ok)
              trips loV.asInt seedV .ok
        | aborted => (dummyVal, aborted)
    | .tryExpr body =>
        -- Fresh `GPU_PRIVATE` local register (`st_local = .ok`), zero heap!
        let (v, localSt) := evalGpu ρ body .ok
        match localSt with
        | .ok => (.resOk v, .ok)
        | .arith k => (.resErr k, .ok)
        | .userAbort tag p => (dummyVal, .userAbort tag p)
    | .elvis scrut fallback =>
        let (sv, st1) := evalGpu ρ scrut .ok
        match st1 with
        | .ok =>
            match sv with
            | .resOk v => (v, .ok)
            | .resErr _ => evalGpu ρ fallback .ok
            | other => (other, .ok)
        | aborted => (dummyVal, aborted)
    | .matchRes scrut okVar okArm errVar errArm =>
        let (sv, st1) := evalGpu ρ scrut .ok
        match st1 with
        | .ok =>
            match sv with
            | .resOk v => evalGpu (ρ.set okVar v) okArm .ok
            | .resErr k => evalGpu (ρ.set errVar (.int k.code)) errArm .ok
            | other => (other, .ok)
        | aborted => (dummyVal, aborted)
    | .userAbort tag payload =>
        let (pv, st1) := evalGpu ρ payload .ok
        match st1 with
        | .ok => (dummyVal, .userAbort tag pv)
        | aborted => (dummyVal, aborted)
    | .handleAbort tag body errVar handler =>
        -- Fresh `GPU_PRIVATE` local register for this handler scope, zero heap!
        let (v, localSt) := evalGpu ρ body .ok
        match localSt with
        | .ok => (v, .ok)
        | .arith k => (dummyVal, .arith k)
        | .userAbort tag' p =>
            if tag' == tag then evalGpu (ρ.set errVar p) handler .ok
            else (dummyVal, .userAbort tag' p)

def toOutcome : KVal × GpuState → Outcome
  | (v, .ok) => .ok v
  | (_, .arith k) => .arith k
  | (_, .userAbort tag p) => .userAbort tag p

-- Helper lemma: aborted GPU register is sticky and invariant across any expr.
theorem evalGpu_aborted_arith (ρ : Env) (e : KExpr) (k : ArithKind) :
    evalGpu ρ e (.arith k) = (dummyVal, .arith k) := by
  cases e <;> rfl

theorem evalGpu_aborted_user (ρ : Env) (e : KExpr) (tag : Nat) (p : KVal) :
    evalGpu ρ e (.userAbort tag p) = (dummyVal, .userAbort tag p) := by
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
-- `if`, `let`, `fold(range)`, and scoped user abort handlers) and EVERY
-- environment `ρ`, the flat thread-private GPU state machine produces the
-- EXACT SAME value, ArithFault kind, or unhandled user abort as Host!
-- =============================================================================
theorem gpu_try_exact_host_equivalence (e : KExpr) :
    ∀ ρ : Env, toOutcome (evalGpu ρ e .ok) = evalHost ρ e := by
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
      cases hgl : evalGpu ρ l .ok with
      | mk lv st1 =>
          rw [hgl] at hl
          cases st1 with
          | ok =>
              simp [toOutcome] at hl
              rw [← hl]
              have hr := ihr ρ
              cases hgr : evalGpu ρ r .ok with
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
  | cmp op l r ihl ihr =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hl := ihl ρ
      cases hgl : evalGpu ρ l .ok with
      | mk lv st1 =>
          rw [hgl] at hl
          cases st1 with
          | ok =>
              simp [toOutcome] at hl
              rw [← hl]
              have hr := ihr ρ
              cases hgr : evalGpu ρ r .ok with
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
      cases hgc : evalGpu ρ c .ok with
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
      cases hgr : evalGpu ρ rhs .ok with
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
  | foldRange lo hi seed accVar idxVar step ihlo ihhi ihseed ihstep =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hlo := ihlo ρ
      cases hglo : evalGpu ρ lo .ok with
      | mk loV st1 =>
          rw [hglo] at hlo
          cases st1 with
          | ok =>
              simp [toOutcome] at hlo
              rw [← hlo]
              have hhi := ihhi ρ
              cases hghi : evalGpu ρ hi .ok with
              | mk hiV st2 =>
                  rw [hghi] at hhi
                  cases st2 with
                  | ok =>
                      simp [toOutcome] at hhi
                      rw [← hhi]
                      have hsd := ihseed ρ
                      cases hgsd : evalGpu ρ seed .ok with
                      | mk seedV st3 =>
                          rw [hgsd] at hsd
                          cases st3 with
                          | ok =>
                              simp [toOutcome] at hsd
                              rw [← hsd]
                              exact runGpuFold_eq_runHostFold
                                (fun curIdx acc => evalGpu ((ρ.set accVar acc).set idxVar (.int curIdx)) step .ok)
                                (fun curIdx acc => evalHost ((ρ.set accVar acc).set idxVar (.int curIdx)) step)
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
      cases hgb : evalGpu ρ body .ok with
      | mk bv localSt =>
          rw [hgb] at hb
          cases localSt <;> simp [toOutcome] at hb ⊢ <;> rw [← hb]
  | elvis scrut fallback ihs ihf =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hs := ihs ρ
      cases hgs : evalGpu ρ scrut .ok with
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
      cases hgs : evalGpu ρ scrut .ok with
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
      cases hgp : evalGpu ρ payload .ok with
      | mk pv st1 =>
          rw [hgp] at hp
          cases st1 <;> simp [toOutcome] at hp ⊢ <;> rw [← hp]
  | handleAbort tag body errVar handler ihb ihh =>
      intro ρ
      simp only [evalGpu, evalHost]
      have hb := ihb ρ
      cases hgb : evalGpu ρ body .ok with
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
theorem gpu_try_elvis_contains_arith_locally (ρ : Env) (body : KExpr) (defaultVal : Int)
    (hNoUserAbort : ∀ tag p, (evalGpu ρ body .ok).2 ≠ .userAbort tag p) :
    (evalGpu ρ (.elvis (.tryExpr body) (.litInt defaultVal)) .ok).2 = .ok := by
  simp only [evalGpu]
  cases h : evalGpu ρ body .ok with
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
theorem gpu_try_never_swallows_user_abort (ρ : Env) (tag : Nat) (payload : Int) :
    evalGpu ρ (.tryExpr (.userAbort tag (.litInt payload))) .ok =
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
  cases k <;> simp [packFault, unpackKind, ArithKind.code] <;> omega

theorem pack_strictly_monotone_in_lane {l1 l2 : Nat} (k1 k2 : ArithKind) (h : l1 < l2) :
    packFault l1 k1 < packFault l2 k2 := by
  have h1 := k1.code_bounds
  have h2 := k2.code_bounds
  simp only [packFault]
  omega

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

def runLaneHost (k : KExpr) (x : Int) : LaneResult :=
  match evalHost (fun _ => .int x) k with
  | .ok v => .ok v
  | .arith err => .fault err
  | .userAbort _ _ => .fault .overflow -- unreachable for well-typed GPU kernels

def runLaneGpu (k : KExpr) (x : Int) : LaneResult :=
  match evalGpu (fun _ => .int x) k .ok with
  | (v, .ok) => .ok v
  | (_, .arith err) => .fault err
  | (_, .userAbort _ _) => .fault .overflow

theorem runLaneGpu_eq_runLaneHost (k : KExpr) (x : Int) :
    runLaneGpu k x = runLaneHost k x := by
  unfold runLaneGpu runLaneHost
  have h := gpu_try_exact_host_equivalence k (fun _ => .int x)
  cases hg : evalGpu (fun _ => .int x) k .ok with
  | mk v st =>
      rw [hg] at h
      cases st <;> simp [toOutcome] at h <;> rw [← h]

/-- Sequential Host `gpuMap` loop: stops at the FIRST failing lane `0..N-1`. -/
def hostMapLoop (k : KExpr) : List Int → Except ArithKind (List KVal)
  | [] => .ok []
  | x :: xs =>
      match runLaneHost k x with
      | .fault err => .error err
      | .ok v =>
          match hostMapLoop k xs with
          | .error err => .error err
          | .ok vs => .ok (v :: vs)

/-- Parallel GPU `gpuMap` dispatch with ONE single `atomic_min` fault word! -/
def gpuMapDispatchAux (k : KExpr) (startLane : Nat) : List Int → List KVal × Option Nat
  | [] => ([], none)
  | x :: xs =>
      let (restVals, restMin) := gpuMapDispatchAux k (startLane + 1) xs
      match runLaneGpu k x with
      | .ok v => (v :: restVals, restMin)
      | .fault err => (dummyVal :: restVals, atomicMin (some (packFault startLane err)) restMin)

def gpuMapDispatch (k : KExpr) (xs : List Int) : Except ArithKind (List KVal) :=
  let (vals, faultWord) := gpuMapDispatchAux k 0 xs
  match faultWord with
  | none => .ok vals
  | some w =>
      match unpackKind w with
      | some err => .error err
      | none => .error .overflow

-- Helper: every packed word produced by `gpuMapDispatchAux k startLane xs`
-- has value `>= startLane * 4 + 1`.
theorem gpuMapDispatchAux_bound (k : KExpr) (startLane : Nat) (xs : List Int) :
    ∀ w, (gpuMapDispatchAux k startLane xs).2 = some w → startLane * 4 + 1 ≤ w := by
  induction xs generalizing startLane with
  | nil =>
      intro w h; cases h
  | cons x xs ih =>
      intro w h
      simp only [gpuMapDispatchAux] at h
      cases hlane : runLaneGpu k x with
      | ok v =>
          rw [hlane] at h
          have hb := ih (startLane + 1) w h
          omega
      | fault err =>
          rw [hlane] at h
          cases hrest : (gpuMapDispatchAux k (startLane + 1) xs).2 with
          | none =>
              rw [hrest] at h
              simp [atomicMin] at h
              subst h
              have hc := err.code_bounds
              simp only [packFault]; omega
          | some w' =>
              rw [hrest] at h
              simp [atomicMin] at h
              subst h
              have hb := ih (startLane + 1) w' hrest
              have hc := err.code_bounds
              have hlt : packFault startLane err ≤ w' := by
                simp only [packFault]; omega
              have hmin : (packFault startLane err).min w' = packFault startLane err :=
                Nat.min_eq_left hlt
              rw [hmin]
              simp only [packFault]; omega

-- Helper: exact equivalence for any starting lane index `startLane`.
theorem gpuMapDispatchAux_eq_hostMapLoop (k : KExpr) (startLane : Nat) (xs : List Int) :
    (match (gpuMapDispatchAux k startLane xs).2 with
     | none => Except.ok (gpuMapDispatchAux k startLane xs).1
     | some w =>
         match unpackKind w with
         | some err => Except.error err
         | none => Except.error .overflow) = hostMapLoop k xs := by
  induction xs generalizing startLane with
  | nil =>
      simp [gpuMapDispatchAux, hostMapLoop]
  | cons x xs ih =>
      simp only [gpuMapDispatchAux, hostMapLoop]
      rw [← runLaneGpu_eq_runLaneHost k x]
      cases hlane : runLaneGpu k x with
      | ok v =>
          have ih' := ih (startLane + 1)
          cases hrest : (gpuMapDispatchAux k (startLane + 1) xs).2 with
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
          -- Because `startLane < startLane + 1`, `packFault startLane err` is
          -- STRICTLY smaller than any fault in `xs`!
          cases hrest : (gpuMapDispatchAux k (startLane + 1) xs).2 with
          | none =>
              simp [atomicMin, unpack_pack_roundtrip]
          | some w' =>
              have hb := gpuMapDispatchAux_bound k (startLane + 1) xs w' hrest
              have hc := err.code_bounds
              have hlt : packFault startLane err < w' := by
                simp only [packFault]; omega
              have hmin : Nat.min (packFault startLane err) w' = packFault startLane err :=
                Nat.min_eq_left (Nat.le_of_lt hlt)
              simp [atomicMin, hmin, unpack_pack_roundtrip]

-- =============================================================================
-- CROWN JEWEL THEOREM 2: PARALLEL GPU DISPATCH (ONE 4/8-BYTE `atomic_min` WORD)
-- EQUALS SEQUENTIAL HOST `gpuMap` LOOP FOR EVERY KERNEL AND EVERY INPUT BUFFER!
-- =============================================================================
theorem gpu_atomic_min_dispatch_eq_host_sequential (k : KExpr) (xs : List Int) :
    gpuMapDispatch k xs = hostMapLoop k xs :=
  gpuMapDispatchAux_eq_hostMapLoop k 0 xs

-- Smoke check: verify axioms used by our Crown Jewel theorems!
#print axioms gpu_8edccd8f6_nonsticky_overwrites_first_fault
#print axioms gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero
#print axioms gpu_try_exact_host_equivalence
#print axioms gpu_try_elvis_contains_arith_locally
#print axioms gpu_try_never_swallows_user_abort
#print axioms reduceAtomicMin_swap
#print axioms gpu_atomic_min_dispatch_eq_host_sequential

end GpuTryProofs
