/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is
   signed ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-TCO-INLINE-ALL] `tailSumList_all`: for EVERY list of integers shorter than 2^62, the code the compiler
   emitted under `--memory=arc` for `tailSumList` in `src/osprey/examples/proof/safety/tco_and_inline.osp`, called as
   `tailSumList(xs, 0, 0)`, returns the sum of the elements wrapped to 64 bits, within `8 * length + 6` blocks plus
   any spare. The other theorems here are the laps it is built from.

   WHAT THIS IS ABOUT: the IR of that one program. Not the compiler on other programs, and not the machine code LLVM
   makes of that IR.

   ASSUMED, NOT PROVED: `osprey_list_length` and `osprey_list_read_chunk` do what `LlvmSubset` says
   (`LlvmSubset/ListCursor.lean`). The list proved over is the model's trie list, read in chunks of 32; a list the
   runtime keeps flat is read as one run, and this theorem does not cover it. No theorem ties the model to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset` and `ir_lean`. -/
import LlvmSubset
import EmittedTcoInlineMod
set_option linter.unusedSimpArgs false
set_option linter.unusedVariables false

namespace EmittedTailSumList
open LlvmSubset

def cell (v : Val) (size : Nat := 8) : Blk := ⟨true, false, size, 0, [(0, v)], .raw, 1, false, [(0, 8)]⟩
def buf (cells : List (Nat × Val)) (w : List (Nat × Nat)) : Blk := ⟨true, false, 32, 0, cells, .raw, 1, false, w⟩
structure Frame where
  outCells : List (Nat × Val)
  outW : List (Nat × Nat)
  bufCells : List (Nat × Val)
  bufW : List (Nat × Nat)
  base : Val
  count : Int
  start : Int
def mem (xs : List Val) (i acc : Int) (fr : Frame) : Mem :=
  [⟨true, true, 0, 0, [], .list xs false false, 1, false, []⟩, ⟨true, false, 8, 0, fr.outCells, .raw, 1, false, fr.outW⟩, buf fr.bufCells fr.bufW,
   cell (.int 0), cell fr.base, cell (.int fr.count), cell (.int fr.start), cell (.int acc), cell (.int i)]

structure Regs (env : Env) : Prop where
  r3 : lookupReg 3 env = some (.int 1)
  r0 : lookupReg 0 env = some (.ptr 0 0)
  r4 : lookupReg 4 env = some (.int 0)
  r6 : lookupReg 6 env = some (.int 1)
  r7 : lookupReg 7 env = some (.int 0)
  r8 : lookupReg 8 env = some (.int 0)
  r11 : lookupReg 11 env = some (.int 1)
  r12 : lookupReg 12 env = some (.ptr 1 0)
  r13 : lookupReg 13 env = some (.ptr 2 0)
  r14 : lookupReg 14 env = some (.ptr 3 0)
  r15 : lookupReg 15 env = some (.ptr 4 0)
  r16 : lookupReg 16 env = some (.ptr 5 0)
  r17 : lookupReg 17 env = some (.ptr 6 0)
  r18 : lookupReg 18 env = some (.ptr 7 0)
  r19 : lookupReg 19 env = some (.ptr 8 0)

def blk (k : Nat) : Block := EmittedTcoInlineMod.fn2.blocks.getD k ⟨[], [], .unreachable⟩

theorem s0 : asSigned 64 0 = 0 := by rfl
theorem s1 : asSigned 64 1 = 1 := by rfl
theorem u0 : (0 : Int) % 2 = 0 := by rfl
theorem n10 : Nat.beq 1 0 = false := by rfl
theorem b80 : Nat.ble 8 0 = false := by rfl
theorem b88 : Nat.ble 8 8 = true := by rfl
theorem b168 : Nat.ble 16 8 = false := by rfl
theorem b248 : Nat.ble 24 8 = false := by rfl
theorem b08 : Nat.ble 0 8 = true := by rfl
theorem t0 : asSigned 32 0 = 0 := by rfl
theorem t1 : asSigned 32 1 = 1 := by rfl

theorem slot_at (xs : List Val) : ∀ (k base : Nat) (v : Val), xs[k]? = some v → slotAt (base + 8 * k) xs base = some v := by
  induction xs with
  | nil => intro k base v h; simp at h
  | cons a rest ih =>
    intro k base v h
    cases k with
    | zero => simp at h; subst h; simp [slotAt, Nat.beq_refl]
    | succ k =>
      have ne : Nat.beq (base + 8 * (k+1)) base = false := by
        rw [Bool.eq_false_iff]; intro hc; have := Nat.eq_of_beq_eq_true hc; omega
      have h' : rest[k]? = some v := by simpa using h
      have eq : base + 8 * (k+1) = (base + 8) + 8 * k := by omega
      simp only [slotAt, ne]; rw [eq]; exact ih k (base+8) v h'

theorem bin_sub (a b : Int) (h : IsInt (a - b)) : binary .sub 64 (.int a) (.int b) = .ok (.int (a - b)) := by
  show Except.ok (Val.int (wrap 64 (signedSubFast 65 a b))) = _
  rw [signedSubFast_eq_sub, kept h]
theorem bin_add (a b : Int) : binary .add 64 (.int a) (.int b) = .ok (.int (wrap 64 (a + b))) := by
  show Except.ok (Val.int (wrap 64 (signedAddFast 65 a b))) = _
  rw [signedAddFast_eq_add]

theorem gep_word (b off k : Nat) : gep (.int 64) (.ptr b off) [.int (k:Int)] = .ok (.ptr b (off + 8*k)) := by
  have pos : intLt (k:Int) 0 = false := by
    rw [Bool.eq_false_iff]; intro h; rw [intLt_iff] at h; omega
  cases k with
  | zero => simp [gep, show intLt (0:Int) 0 = false from rfl, intEq, gepOffset, forceNat_eq]
  | succ k =>
    have ne : intEq ((k+1 : Nat):Int) 0 = false := by
      rw [Bool.eq_false_iff]; intro h; rw [intEq_iff] at h; omega
    simp only [gep, pos, ne, gepOffset, forceNat_eq, Ty.size, Int.toNat_natCast]
    simp [Nat.mul_comm]

/-- The generated test `osp.CursorMath.outside` (function 0 of the module), run by the emitted loop. -/
theorem outside_hit (fu : Nat) (i f n : Int) (sub : IsInt (i - f))
    (inside : intLe (n % 18446744073709551616) ((i - f) % 18446744073709551616) = false) :
    runFn EmittedTcoInlineMod.module (fu + 5) 0 [.int i, .int f, .int n] = fun s => .ok (.int 0, s) := by
  have less : intLt ((i - f) % 18446744073709551616) (n % 18446744073709551616) = true := by
    rw [intLt_iff]; rw [Bool.eq_false_iff, Ne, intLe_iff] at inside; omega
  funext s
  simp (config := {decide := true}) [EmittedTcoInlineMod.module, EmittedTcoInlineMod.fn0, runFn, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, ofTwo, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, bind, Bind.bind, pure, Pure.pure, evalAll, leave, enter, decided, isZeroVal, Except.bind, fault, forceNat_eq, forceInt_eq, forceVal_eq, Functor.map, Except.map, bin_sub i f sub, LlvmSubset.compare, unsigned, keepsAddress, parityFast, Ty.bits, less]
  all_goals rfl

theorem outside_miss (fu : Nat) (i f n : Int) (sub : IsInt (i - f))
    (past : intLe (n % 18446744073709551616) ((i - f) % 18446744073709551616) = true) :
    runFn EmittedTcoInlineMod.module (fu + 5) 0 [.int i, .int f, .int n] = fun s => .ok (.int 1, s) := by
  have more : intLt ((i - f) % 18446744073709551616) (n % 18446744073709551616) = false := by
    rw [Bool.eq_false_iff]; intro h; rw [intLt_iff] at h; rw [intLe_iff] at past; omega
  funext s
  simp (config := {decide := true}) [EmittedTcoInlineMod.module, EmittedTcoInlineMod.fn0, runFn, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, ofTwo, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, bind, Bind.bind, pure, Pure.pure, evalAll, leave, enter, decided, isZeroVal, Except.bind, fault, forceNat_eq, forceInt_eq, forceVal_eq, Functor.map, Except.map, bin_sub i f sub, LlvmSubset.compare, unsigned, keepsAddress, parityFast, Ty.bits, more]
  all_goals rfl

set_option maxRecDepth 8000 in
set_option maxHeartbeats 4000000 in
theorem hit (c : CallFn) (fu k start count : Nat) (xs : List Val) (acc x : Int) (out : List (Nat × Val)) (ow : List (Nat × Nat))
    (bc : List (Nat × Val)) (bw : List (Nat × Nat)) (env : Env) (R : Regs env)
    (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat)
    (hk : k < xs.length) (hlen : xs.length < 2^62) (hx : xs[k]? = some (.int x))
    (hs : start ≤ k) (hc : k - start < count) (hcn : count < 2^62)
    (hi : asSigned 64 (k:Int) = k) (hn : asSigned 64 (xs.length : Int) = xs.length)
    (more : intLe (xs.length : Int) (k:Int) = false)
    (hsub : IsInt ((k:Int) - (start:Int))) (called : c 0 [.int (k:Int), .int (start:Int), .int (count:Int)] = fun s => .ok (.int 0, s)) (hw : IsInt ((k:Int)+1)) :
    ∃ env' log', Regs env' ∧ ∀ steps,
      runBlocks c fu EmittedTcoInlineMod.fn2 (steps+8) (blk 1) env ⟨mem xs k acc ⟨out, ow, bc, bw, .ptr 0 56, count, start⟩, log, e, ro, room⟩ =
      runBlocks c fu EmittedTcoInlineMod.fn2 steps (blk 1) env'
        ⟨mem xs ((k:Int)+1) (wrap 64 (acc + x)) ⟨out, ow, bc, bw, .ptr 0 56, count, start⟩, log', e, ro, room⟩ := by
  obtain ⟨r3, r0, r4, r6, r7, r8, r11, r12, r13, r14, r15, r16, r17, r18, r19⟩ := R
  have hx' : xs[k] = .int x := by
    have := List.getElem?_eq_getElem hk; rw [this] at hx; exact Option.some.inj hx
  refine ⟨?env, ?log, ?regs, ?run⟩
  case run =>
    intro steps
    simp (config := {maxSteps := 8000000}) [blk, EmittedTcoInlineMod.fn2, mem, cell, buf, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, execCall, bind, Bind.bind, pure, Pure.pure, loadAt, loadFrom, liveBlk, getBlk, loadRawCell, lookupWidth, Ty.size, touch, setBlk, evalAll, callExt, answered, castInt, leave, enter, decided, isZeroVal, resolveList, extListLength, lengthOf, Except.bind, ofTwo, lookupWords, fault, LlvmSubset.compare, Ty.bits, LlvmSubset.cast, castInt, unsigned, keepsAddress, parityFast, intEq, forceNat_eq, forceInt_eq, forceVal_eq, evalIndices, b80, b88, n10, s0, s1, t0, t1, Int.ofNat_eq_natCast, Functor.map, Except.map, bin_sub, bin_add, kept hw, storeAt, storeInto, storeAtRaw, pruneOverlapK, rangesOverlap, touchWithWidths, forceCellSpine_eq, forceWidths_eq, offsetOf, gep_word, loadSlot, elemsBase, slot_at, hx, hx', hsub, called, hw, hi, hn, more, *]
    all_goals rfl
  case regs => constructor <;> simp [lookupReg, r0, r3, r4, r6, r7, r8, r11, r12, r13, r14, r15, r16, r17, r18, r19]

set_option maxRecDepth 8000 in
set_option maxHeartbeats 4000000 in
theorem leave_loop (c : CallFn) (fu steps : Nat) (xs : List Val) (acc : Int) (fr : Frame) (env : Env) (R : Regs env)
    (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat)
    (hn : asSigned 64 (xs.length : Int) = xs.length)
    (done : intLe (xs.length : Int) (xs.length : Int) = true) :
    ∃ log', runBlocks c fu EmittedTcoInlineMod.fn2 (steps+5) (blk 1) env ⟨mem xs xs.length acc fr, log, e, ro, room⟩ =
      .ok (.int acc, ⟨mem xs xs.length acc fr, log', e, ro, room⟩) := by
  obtain ⟨r3, r0, r4, r6, r7, r8, r11, r12, r13, r14, r15, r16, r17, r18, r19⟩ := R
  refine ⟨?log, ?run⟩
  case run =>
    simp (config := {maxSteps := 8000000}) [blk, EmittedTcoInlineMod.fn2, mem, cell, buf, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, execCall, bind, Bind.bind, pure, Pure.pure, loadAt, loadFrom, liveBlk, getBlk, loadRawCell, lookupWidth, Ty.size, touch, setBlk, evalAll, callExt, answered, castInt, leave, enter, decided, isZeroVal, resolveList, extListLength, lengthOf, Except.bind, ofTwo, lookupWords, fault, LlvmSubset.compare, Ty.bits, LlvmSubset.cast, castInt, unsigned, keepsAddress, parityFast, intEq, forceNat_eq, forceInt_eq, forceVal_eq, evalIndices, b80, b88, n10, s0, s1, t0, t1, Int.ofNat_eq_natCast, Functor.map, Except.map, bin_add, storeAt, storeInto, storeAtRaw, pruneOverlapK, rangesOverlap, touchWithWidths, forceCellSpine_eq, forceWidths_eq, offsetOf, gep_word, loadSlot, elemsBase, hn, done, *]

    all_goals rfl

def bufCells (s n : Nat) : List (Nat × Val) := [(24, .int 0), (16, .ptr 0 (56 + 8 * s)), (8, .int n), (0, .int s)]
def bufWidths : List (Nat × Nat) := [(24, 8), (16, 8), (8, 8), (0, 8)]

theorem field0 (b : Nat) : gep (.struct [.int 64, .int 64, .ptr, .int 64]) (.ptr b 0) [.int 0, .int 0] = .ok (.ptr b 0) := by rfl
theorem field1 (b : Nat) : gep (.struct [.int 64, .int 64, .ptr, .int 64]) (.ptr b 0) [.int 0, .int 1] = .ok (.ptr b 8) := by rfl
theorem field2 (b : Nat) : gep (.struct [.int 64, .int 64, .ptr, .int 64]) (.ptr b 0) [.int 0, .int 2] = .ok (.ptr b 16) := by rfl
theorem field3 (b : Nat) : gep (.struct [.int 64, .int 64, .ptr, .int 64]) (.ptr b 0) [.int 0, .int 3] = .ok (.ptr b 24) := by rfl
theorem gep_back (b off s : Nat) : gep (.int 64) (.ptr b (off + 8 * s)) [.int (-(s:Int))] = .ok (.ptr b off) := by
  cases s with
  | zero => exact gep_word b off 0
  | succ s =>
    have neg : intLt (-((s+1 : Nat):Int)) 0 = true := by rw [intLt_iff]; omega
    have back : (-(-((s+1 : Nat):Int))).toNat = s+1 := by omega
    have le : Nat.ble ((s+1) * 8) (off + 8 * (s+1)) = true := Nat.ble_eq.mpr (by omega)
    have sub : off + 8 * (s+1) - (s+1) * 8 = off := by omega
    have sz : Ty.size (.int 64) = 8 := rfl
    simp only [gep, neg, back, sz, le, forceNat_eq, sub, if_true]

set_option maxRecDepth 8000 in
set_option maxHeartbeats 8000000 in
theorem miss (c : CallFn) (fu k start count : Nat) (xs : List Val) (acc x : Int) (out : List (Nat × Val)) (ow : List (Nat × Nat)) (base : Val)
    (bc : List (Nat × Val)) (bw : List (Nat × Nat)) (env : Env) (R : Regs env)
    (buf0 : (bc = [] ∧ bw = []) ∨ ∃ s n : Nat, bc = bufCells s n ∧ bw = bufWidths)
    (out0 : (out = [] ∧ ow = []) ∨ ∃ v : Val, out = [(0, v)] ∧ ow = [(0, 8)])
    (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat)
    (hk : k < xs.length) (hx : xs[k]? = some (.int x))
    (hi : asSigned 64 (k:Int) = k) (hn : asSigned 64 (xs.length : Int) = xs.length)
    (more : intLe (xs.length : Int) (k:Int) = false)
    (hsub : IsInt ((k:Int) - (start:Int))) (called : c 0 [.int (k:Int), .int (start:Int), .int (count:Int)] = fun s => .ok (.int 1, s)) (hw : IsInt ((k:Int)+1))
    (first cnt : Nat) (win : cursorWindow 0 xs.length k = (first, cnt)) (hback : IsInt (0 - (first:Int))) (lo : intLe 0 (k:Int) = true) (up : intLt (k:Int) (xs.length:Int) = true) :
    ∃ env' log', Regs env' ∧ ∀ steps,
      runBlocks c fu EmittedTcoInlineMod.fn2 (steps+8) (blk 1) env ⟨mem xs k acc ⟨out, ow, bc, bw, base, count, start⟩, log, e, ro, room⟩ =
      runBlocks c fu EmittedTcoInlineMod.fn2 steps (blk 1) env'
        ⟨mem xs ((k:Int)+1) (wrap 64 (acc + x)) ⟨[(0, .int x)], [(0, 8)], bufCells first cnt, bufWidths, .ptr 0 56, (cnt : Nat), (first : Nat)⟩, log', e, ro, room⟩ := by
  obtain ⟨r3, r0, r4, r6, r7, r8, r11, r12, r13, r14, r15, r16, r17, r18, r19⟩ := R
  have hx' : xs[k] = .int x := by
    have := List.getElem?_eq_getElem hk; rw [this] at hx; exact Option.some.inj hx
  refine ⟨?env, ?log, ?regs, ?run⟩
  case run =>
    intro steps
    rcases buf0 with ⟨rfl, rfl⟩ | ⟨s, n, rfl, rfl⟩ <;> rcases out0 with ⟨rfl, rfl⟩ | ⟨v, rfl, rfl⟩
    all_goals
      simp (config := {maxSteps := 8000000, decide := true}) [blk, EmittedTcoInlineMod.fn2, mem, cell, buf, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, execCall, bind, Bind.bind, pure, Pure.pure, loadAt, loadFrom, liveBlk, getBlk, loadRawCell, lookupWidth, Ty.size, touch, setBlk, evalAll, callExt, answered, castInt, leave, enter, decided, isZeroVal, resolveList, extListLength, lengthOf, Except.bind, ofTwo, lookupWords, fault, LlvmSubset.compare, Ty.bits, LlvmSubset.cast, castInt, unsigned, keepsAddress, parityFast, intEq, forceNat_eq, forceInt_eq, forceVal_eq, evalIndices, b80, b88, b168, b248, b08, n10, s0, s1, t0, t1, Int.ofNat_eq_natCast, Functor.map, Except.map, bin_add, storeAt, storeInto, storeAtRaw, pruneOverlapK, rangesOverlap, touchWithWidths, forceCellSpine_eq, forceWidths_eq, offsetOf, gep_word, loadSlot, elemsBase, *, field0, field1, field2, field3, gep_back, extListReadChunk, tryGetAt, fillCursor, win, hback, currentRodata, List.length, List.zip, List.zipWith, bin_sub (0:Int) (first:Int) hback, bin_sub (k:Int) (start:Int) hsub, kept hw, hx, hx', hsub, called, hw, hi, hn, more, lo, up, bufCells, bufWidths, *]

      all_goals rfl
  case regs => constructor <;> simp [lookupReg, r0, r3, r4, r6, r7, r8, r11, r12, r13, r14, r15, r16, r17, r18, r19]

theorem enter_loop (c : CallFn) (fu steps : Nat) (xs : List Val) (i acc : Int)
    (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat) :
    ∃ env' log', Regs env' ∧
      runBlocks c fu EmittedTcoInlineMod.fn2 (steps+1) (blk 0) [(0, .ptr 0 0), (1, .int i), (2, .int acc)]
          ⟨[⟨true, true, 0, 0, [], .list xs false false, 1, false, []⟩], log, e, ro, room⟩ =
      runBlocks c fu EmittedTcoInlineMod.fn2 steps (blk 1) env' ⟨mem xs i acc ⟨[], [], [], [], .int 0, 0, 0⟩, log', e, ro, room⟩ := by
  refine ⟨?env, ?log, ?regs, ?run⟩
  case run =>
    simp (config := {maxSteps := 8000000, decide := true}) [blk, EmittedTcoInlineMod.fn2, mem, cell, buf, runBlocks, forcePrefix_eq, execBody, execInstr, execPure, settledWhen_eq, bound, evalOp, lookupReg, liftM, monadLift, MonadLift.monadLift, execCall, bind, Bind.bind, pure, Pure.pure, loadAt, loadFrom, liveBlk, getBlk, loadRawCell, lookupWidth, Ty.size, touch, setBlk, evalAll, leave, enter, decided, isZeroVal, Except.bind, fault, forceNat_eq, forceInt_eq, forceVal_eq, evalIndices, Int.ofNat_eq_natCast, Functor.map, Except.map, storeAt, storeInto, storeAtRaw, pruneOverlapK, rangesOverlap, touchWithWidths, forceCellSpine_eq, forceWidths_eq, offsetOf, allocBlk, St.allocated]
    all_goals rfl
  case regs => constructor <;> simp [lookupReg]

def total (acc : Int) (l : List Int) : Int := l.foldl (fun a x => wrap 64 (a + x)) acc

theorem small (v : Int) (lo : -(2 ^ 62) ≤ v) (hi : v < 2 ^ 62) : IsInt v := by
  refine ⟨?_, ?_⟩
  · have : Int.negOfNat (2 ^ 63) = -(2 ^ 63 : Int) := by rfl
    rw [this]; omega
  · have : Int.ofNat (2 ^ 63) = (2 ^ 63 : Int) := by rfl
    rw [this]; omega

/-- What the loop head can find in the cursor after `k` elements. -/
def Cursor (k : Nat) (fr : Frame) : Prop :=
  ((fr.outCells = [] ∧ fr.outW = []) ∨ ∃ v : Val, fr.outCells = [(0, v)] ∧ fr.outW = [(0, 8)]) ∧
  ((fr.bufCells = [] ∧ fr.bufW = [] ∧ fr.count = 0 ∧ fr.start = 0) ∨
    ∃ s n : Nat, fr.bufCells = bufCells s n ∧ fr.bufW = bufWidths ∧ fr.base = .ptr 0 56 ∧
      fr.count = (n : Int) ∧ fr.start = (s : Int) ∧ s ≤ k ∧ n < 2 ^ 62)

/-- One lap of the loop: eight blocks, one element added, the cursor still right. -/
def Lap (c : CallFn) (fu : Nat) (l : List Int) (k : Nat) (acc x : Int) (fr : Frame) (env : Env) (log : Log)
    (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat) : Prop :=
  ∃ env' log' fr', Regs env' ∧ Cursor (k + 1) fr' ∧ ∀ steps,
    runBlocks c fu EmittedTcoInlineMod.fn2 (steps + 8) (blk 1) env ⟨mem (l.map .int) k acc fr, log, e, ro, room⟩ =
    runBlocks c fu EmittedTcoInlineMod.fn2 steps (blk 1) env'
      ⟨mem (l.map .int) ((k : Int) + 1) (wrap 64 (acc + x)) fr', log', e, ro, room⟩

theorem signed64 (v : Int) (h : IsInt v) : asSigned 64 v = v := by
  unfold asSigned
  rw [show Nat.beq 64 1 = false from rfl]
  exact kept h

theorem at_k (l : List Int) (len : l.length < 2 ^ 62) (k : Nat) (kl : k < l.length) :
    k < (l.map Val.int).length ∧ (l.map Val.int)[k]? = some (.int l[k]) ∧ asSigned 64 (k : Int) = k ∧
    IsInt ((k : Int) + 1) ∧ intLe ((l.map Val.int).length : Int) (k : Int) = false ∧
    asSigned 64 ((l.map Val.int).length : Int) = (l.map Val.int).length := by
  have hl : (l.map Val.int).length = l.length := List.length_map _
  have len' : (l.length : Int) < 2 ^ 62 := by exact_mod_cast len
  have kI : (k : Int) < 2 ^ 62 := by omega
  refine ⟨by omega, ?_, signed64 _ (small _ (by omega) kI), small _ (by omega) (by omega), ?_, ?_⟩
  · rw [List.getElem?_map, List.getElem?_eq_getElem kl]; rfl
  · rw [Bool.eq_false_iff]; intro h; rw [intLe_iff] at h; omega
  · rw [hl]; exact signed64 _ (small _ (by omega) len')

theorem window (len k : Nat) : cursorWindow 0 len k = (k / 32 * 32, min 32 (len - k / 32 * 32)) := by
  unfold cursorWindow chunkBranch
  rw [if_pos (show Nat.beq 0 0 = true from rfl)]

theorem lap_refill (c : CallFn) (fu : Nat) (l : List Int) (len : l.length < 2 ^ 62) (runs : ∃ m, c = runFn EmittedTcoInlineMod.module (m + 5)) (k : Nat) (kl : k < l.length)
    (acc : Int) (out : List (Nat × Val)) (ow : List (Nat × Nat)) (bc : List (Nat × Val)) (bw : List (Nat × Nat))
    (base : Val) (s n : Nat) (env : Env) (R : Regs env) (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat)
    (sk : s ≤ k) (nl : n < 2 ^ 62) (past : n ≤ k - s)
    (buf0 : (bc = [] ∧ bw = []) ∨ ∃ s n : Nat, bc = bufCells s n ∧ bw = bufWidths)
    (outOk : (out = [] ∧ ow = []) ∨ ∃ v : Val, out = [(0, v)] ∧ ow = [(0, 8)]) :
    Lap c fu l k acc l[k] ⟨out, ow, bc, bw, base, (n : Int), (s : Int)⟩ env log e ro room := by
  obtain ⟨kl', hx, hi, hw, more, hn⟩ := at_k l len k kl
  have hl : (l.map Val.int).length = l.length := List.length_map _
  have kI : (k : Int) < 2 ^ 62 := by omega
  have hsub : IsInt ((k : Int) - (s : Int)) := small _ (by omega) (by omega)
  have huge : intLe (((n : Int)) % 18446744073709551616) (((k : Int) - (s : Int)) % 18446744073709551616) = true := by
    rw [Int.emod_eq_of_lt (by omega) (by omega), Int.emod_eq_of_lt (by omega) (by omega), intLe_iff]; omega
  have first_le : k / 32 * 32 ≤ k := Nat.div_mul_le_self k 32
  have near : k < k / 32 * 32 + 32 := by omega
  have hback : IsInt (0 - ((k / 32 * 32 : Nat) : Int)) := small _ (by omega) (by omega)
  have lo : intLe 0 (k : Int) = true := (intLe_iff _ _).mpr (by omega)
  have up : intLt (k : Int) ((l.map Val.int).length : Int) = true := (intLt_iff _ _).mpr (by omega)
  have cur' : Cursor (k + 1) ⟨[(0, .int l[k])], [(0, 8)], bufCells (k / 32 * 32) (min 32 ((l.map Val.int).length - k / 32 * 32)),
      bufWidths, .ptr 0 56, ((min 32 ((l.map Val.int).length - k / 32 * 32) : Nat) : Int), ((k / 32 * 32 : Nat) : Int)⟩ :=
    ⟨Or.inr ⟨_, rfl, rfl⟩, Or.inr ⟨_, _, rfl, rfl, rfl, rfl, rfl, by omega, by omega⟩⟩
  have win := window (l.map Val.int).length k
  generalize hf : k / 32 * 32 = first at win hback cur'
  generalize hm : min 32 ((l.map Val.int).length - first) = cnt at win cur'
  have called : c 0 [.int (k : Int), .int (s : Int), .int (n : Int)] = fun st => .ok (.int 1, st) := by
    obtain ⟨m, rfl⟩ := runs; exact outside_miss m _ _ _ hsub huge
  obtain ⟨env', log', R', run⟩ := miss c fu k s n (l.map .int) acc l[k] out ow base bc bw env R
    buf0 outOk log e ro room kl' hx hi hn more hsub called hw first cnt win hback lo up
  exact ⟨env', log', _, R', cur', run⟩

theorem lap_hit (c : CallFn) (fu : Nat) (l : List Int) (len : l.length < 2 ^ 62) (runs : ∃ m, c = runFn EmittedTcoInlineMod.module (m + 5)) (k : Nat) (kl : k < l.length)
    (acc : Int) (out : List (Nat × Val)) (ow : List (Nat × Nat))
    (s n : Nat) (env : Env) (R : Regs env) (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat)
    (sk : s ≤ k) (nl : n < 2 ^ 62) (inside : k - s < n)
    (outOk : (out = [] ∧ ow = []) ∨ ∃ v : Val, out = [(0, v)] ∧ ow = [(0, 8)]) :
    Lap c fu l k acc l[k] ⟨out, ow, bufCells s n, bufWidths, .ptr 0 56, (n : Int), (s : Int)⟩ env log e ro room := by
  obtain ⟨kl', hx, hi, hw, more, hn⟩ := at_k l len k kl
  have hl : (l.map Val.int).length = l.length := List.length_map _
  have kI : (k : Int) < 2 ^ 62 := by omega
  have hsub : IsInt ((k : Int) - (s : Int)) := small _ (by omega) (by omega)
  have huge : intLe (((n : Int)) % 18446744073709551616) (((k : Int) - (s : Int)) % 18446744073709551616) = false := by
    rw [Int.emod_eq_of_lt (by omega) (by omega), Int.emod_eq_of_lt (by omega) (by omega), Bool.eq_false_iff]
    intro h; rw [intLe_iff] at h; omega
  have cur' : Cursor (k + 1) ⟨out, ow, bufCells s n, bufWidths, .ptr 0 56, (n : Int), (s : Int)⟩ :=
    ⟨outOk, Or.inr ⟨s, n, rfl, rfl, rfl, rfl, rfl, by omega, nl⟩⟩
  have called : c 0 [.int (k : Int), .int (s : Int), .int (n : Int)] = fun st => .ok (.int 0, st) := by
    obtain ⟨m, rfl⟩ := runs; exact outside_hit m _ _ _ hsub huge
  obtain ⟨env', log', R', run⟩ := hit c fu k s n (l.map .int) acc l[k] out ow _ _ env R
    log e ro room kl' (by omega) hx sk inside nl hi hn more hsub called hw
  exact ⟨env', log', _, R', cur', run⟩

theorem loop (c : CallFn) (fu spare : Nat) (l : List Int) (len : l.length < 2 ^ 62) (runs : ∃ m, c = runFn EmittedTcoInlineMod.module (m + 5)) :
    ∀ (d k : Nat), k + d = l.length → ∀ (acc : Int) (fr : Frame), Cursor k fr → ∀ (env : Env), Regs env →
      ∀ (log : Log) (e : Option Nat) (ro : List (Int × List Nat)) (room : Nat),
      ∃ s', runBlocks c fu EmittedTcoInlineMod.fn2 (spare + 8 * d + 5) (blk 1) env
          ⟨mem (l.map .int) k acc fr, log, e, ro, room⟩ = .ok (.int (total acc (l.drop k)), s') := by
  intro d
  induction d with
  | zero =>
    intro k hk acc fr _ env R log e ro room
    have hl : (l.map Val.int).length = l.length := List.length_map _
    have len' : (l.length : Int) < 2 ^ 62 := by exact_mod_cast len
    have hn : asSigned 64 ((l.map Val.int).length : Int) = (l.map Val.int).length := by
      rw [hl]; exact signed64 _ (small _ (by omega) len')
    have hk' : k = (l.map Val.int).length := by omega
    subst hk'
    have done : intLe ((l.map Val.int).length : Int) ((l.map Val.int).length : Int) = true :=
      (intLe_iff _ _).mpr (Int.le_refl _)
    obtain ⟨log', run⟩ := leave_loop c fu spare (l.map .int) acc fr env R log e ro room hn done
    refine ⟨⟨mem (l.map .int) (l.map Val.int).length acc fr, log', e, ro, room⟩, ?_⟩
    have nothing : l.drop (l.map Val.int).length = [] := by rw [hl]; exact List.drop_length
    rw [nothing]
    exact run
  | succ d ih =>
    intro k hk acc fr cur env R log e ro room
    have kl : k < l.length := by omega
    have step : Lap c fu l k acc l[k] fr env log e ro room := by
      obtain ⟨outOk, buf⟩ := cur
      obtain ⟨out, ow, bc, bw, base, count, start⟩ := fr
      rcases buf with ⟨h1, h2, hc, hs⟩ | ⟨s, n, h1, h2, h3, hc, hs, sk, nl⟩
      · subst h1 h2 hc hs
        exact lap_refill c fu l len runs k kl acc out ow [] [] base 0 0 env R log e ro room (by omega) (by omega) (by omega)
          (Or.inl ⟨rfl, rfl⟩) outOk
      · subst h1 h2 h3 hc hs
        by_cases inside : k - s < n
        · exact lap_hit c fu l len runs k kl acc out ow s n env R log e ro room sk nl inside outOk
        · exact lap_refill c fu l len runs k kl acc out ow _ _ _ s n env R log e ro room sk nl (by omega)
            (Or.inr ⟨s, n, rfl, rfl⟩) outOk
    obtain ⟨env', log', fr', R', cur', run⟩ := step
    have cast1 : ((k + 1 : Nat) : Int) = (k : Int) + 1 := by omega
    obtain ⟨s', last⟩ := ih (k + 1) (by omega) (wrap 64 (acc + l[k])) fr' cur' env' R' log' e ro room
    rw [cast1] at last
    have split : spare + 8 * (d + 1) + 5 = (spare + 8 * d + 5) + 8 := by omega
    have rest : total acc (l.drop k) = total (wrap 64 (acc + l[k])) (l.drop (k + 1)) := by
      rw [List.drop_eq_getElem_cons kl]; rfl
    refine ⟨s', ?_⟩
    rw [split, run, rest]
    exact last


/-- If false: a program that sums a list prints a wrong total, or stops, once the list is long.
    ASSUMED: the runtime's list reads do what `LlvmSubset` says, and the list is a trie list, not a flat one.

    The emitted `tailSumList` returns the wrapped sum of every list of integers. -/
theorem tailSumList_all (l : List Int) (len : l.length < 2 ^ 62) (spare : Nat) (log : Log) (e : Option Nat)
    (ro : List (Int × List Nat)) (room : Nat) :
    ∃ s', runFn EmittedTcoInlineMod.module (spare + 8 * l.length + 6) EmittedTcoInlineMod.«tailSumList»
        [.ptr 0 0, .int 0, .int 0]
        ⟨[⟨true, true, 0, 0, [], .list (l.map .int) false false, 1, false, []⟩], log, e, ro, room⟩
      = .ok (.int (total 0 l), s') := by
  obtain ⟨env, log', R, enter⟩ := enter_loop (runFn EmittedTcoInlineMod.module (spare + 8 * l.length + 5))
    (spare + 8 * l.length + 5) (spare + 8 * l.length + 5) (l.map .int) 0 0 log e ro room
  obtain ⟨s', run⟩ := loop (runFn EmittedTcoInlineMod.module (spare + 8 * l.length + 5)) (spare + 8 * l.length + 5)
    spare l len ⟨spare + 8 * l.length, rfl⟩ l.length 0 (by omega) 0 ⟨[], [], [], [], .int 0, 0, 0⟩
    ⟨Or.inl ⟨rfl, rfl⟩, Or.inl ⟨rfl, rfl, rfl, rfl⟩⟩ env R log' e ro room
  refine ⟨s', ?_⟩
  show runBlocks _ _ EmittedTcoInlineMod.fn2 (spare + 8 * l.length + 5 + 1) (blk 0) _ _ = _
  exact enter.trans run

end EmittedTailSumList
