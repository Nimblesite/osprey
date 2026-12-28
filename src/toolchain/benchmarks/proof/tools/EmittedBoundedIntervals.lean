/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [VERIFY-KERNEL-ONLY] [IR-LEAN] [GC-ARC-PERCEUS] [FAILURE-EXPLICIT]
   Emitted `--memory=arc` LLVM IR of the shipped `@osprey/bounded` interval arithmetic
   (`src/osprey/packages/bounded/src/bounds.ospml` and the `interval_math.lean` beside it), via
   `src/osprey/examples/proof/safety/bounded_intervals`, for the inputs written here:
   - `Bounds::literal`
   - `probeCovers` (`Bounds::covers`)
   - `probeAdd`, `probeSub` and `probeMul` (`Bounds::add`, `subtract` and `multiply`), and that an overflow has no range

   IntervalMathProofs.lean proves the rules for every `int` in the Lean they are generated from. What the theorems here add
   is the way through the compiler: the answer, and that no block of memory is left behind.

   `EmittedBoundedIntervalsMod` is generated on every run from the compiled package by
   `scripts/proof/bounded-intervals-ir-lean.sh`, which also breaks the package's source and sees these theorems fail.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged_noinit`, `osp_release`) does
   what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table`
   tests that description against the C runtime on scripted calls, and is not known to cover every call listed here.
   No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedBoundedIntervalsMod

namespace EmittedBoundedIntervals
open LlvmSubset

/-- Exact singleton address of `Words::Unknown` (`@Unknown.sgl + 16`). -/
def unknownSingletonAddr : Int :=
  EmittedBoundedIntervalsMod.«global:__osp_7x626f756e646564_5x576f726473_7x556e6b6e6f776e.sgl» + 16

/-- Observed outcome of an emitted `Words::Interval` call (`Known Bound | Unknown`). -/
inductive IntervalSeen where
  | known (lo hi : Int) (liveHeap : Nat)
  | unknown (liveHeap : Nat)
  | other
  deriving DecidableEq, Repr

/-- Observed outcome of an emitted `probeCovers` (`i1`) call. -/
structure BoolSeen where
  result : Val
  liveHeap : Nat
  deriving DecidableEq, Repr

/-- Observed outcome of an emitted `Bounds::literal` call. -/
structure BoundSeen where
  lo : Option Val
  hi : Option Val
  liveHeap : Nat
  deriving DecidableEq, Repr

def liveHeapCount (s : St) : Nat :=
  (s.mem.filter (fun b => b.heap && b.live)).length

def inspectInterval (r : Except Fault (Val × St)) : Option IntervalSeen :=
  match r with
  | .error _ => none
  | .ok (v, s) =>
      let live := liveHeapCount s
      match v with
      | .int addr =>
          if addr == unknownSingletonAddr then some (.unknown live)
          else some .other
      | .ptr b 0 =>
          match getBlk s.mem b with
          | some blk =>
              match blk.cells.lookup 0, blk.cells.lookup 8 with
              | some (.int 0), some (.ptr inner 0) =>
                  match getBlk s.mem inner with
                  | some ib =>
                      match ib.cells.lookup 8, ib.cells.lookup 16 with
                      | some (.int lo), some (.int hi) => some (.known lo hi live)
                      | _, _ => some .other
                  | none => some .other
              | _, _ => some .other
          | none => some .other
      | _ => some .other

def inspectBool (r : Except Fault (Val × St)) : Option BoolSeen :=
  match r with
  | .error _ => none
  | .ok (v, s) => some ⟨v, liveHeapCount s⟩

def inspectBound (r : Except Fault (Val × St)) : Option BoundSeen :=
  match r with
  | .error _ => none
  | .ok (.ptr b 0, s) =>
      match getBlk s.mem b with
      | some blk => some ⟨blk.cells.lookup 8, blk.cells.lookup 16, liveHeapCount s⟩
      | none => none
  | .ok _ => none

/-! ### Functional & overflow-rejection theorems on emitted `bounds.ospml` IR (`axioms: none`) -/

-- WEAK: it only repeats the code.
/-- Emitted `Bounds::covers([0, 10], [2, 5]) = true` with zero leaked ARC heap blocks. -/
theorem covers_emitted_inside :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int 2, .int 5] St.empty) =
    some ⟨.int 1, 0⟩ := by
  kernel_rfl

-- WEAK: stays true when `covers` always answers false.
-- WEAK: it only repeats the code.
/-- Emitted `Bounds::covers([0, 10], [-1, 5]) = false` with zero leaked ARC heap blocks. -/
theorem covers_emitted_below_lo :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int (-1), .int 5] St.empty) =
    some ⟨.int 0, 0⟩ := by
  kernel_rfl

-- WEAK: stays true when `covers` always answers false.
-- WEAK: it only repeats the code.
/-- Emitted `Bounds::covers([0, 10], [2, 11]) = false` with zero leaked ARC heap blocks. -/
theorem covers_emitted_above_hi :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int 2, .int 11] St.empty) =
    some ⟨.int 0, 0⟩ := by
  kernel_rfl

-- WEAK: stays true when `sumKnown` always answers true.
/-- Emitted `Bounds::add([1, 2], [3, 4]) = Known [4, 6]` with only the 2 returned ARC blocks live. -/
theorem add_emitted_known :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265416464(i64,i64,i64,i64)»
      [.int 1, .int 2, .int 3, .int 4] St.empty) =
    some (.known 4 6 2) := by
  kernel_rfl

-- WEAK: stays true when `sumFits` always answers false, or when `cappedSum` just hands back its first number.
/-- Emitted `Bounds::add([INT64_MAX, INT64_MAX], [1, 1]) = Unknown` with zero leaked ARC blocks. -/
theorem add_emitted_overflow_unknown :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265416464(i64,i64,i64,i64)»
      [.int 9223372036854775807, .int 9223372036854775807, .int 1, .int 1] St.empty) =
    some (.unknown 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Emitted `Bounds::subtract([10, 20], [1, 5]) = Known [5, 19]` (exact cross-endpoint subtraction). -/
theorem sub_emitted_known :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265537562(i64,i64,i64,i64)»
      [.int 10, .int 20, .int 1, .int 5] St.empty) =
    some (.known 5 19 2) := by
  kernel_rfl

-- WEAK: stays true when `differenceFits` always answers false, or when `cappedDifference` gives a wrong answer for every input.
/-- Emitted `Bounds::subtract([INT64_MIN, 0], [1, 1]) = Unknown` with zero leaked ARC blocks. -/
theorem sub_emitted_overflow_unknown :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265537562(i64,i64,i64,i64)»
      [.int (-9223372036854775808), .int 0, .int 1, .int 1] St.empty) =
    some (.unknown 0) := by
  kernel_rfl

-- WEAK: stays true when `productFits` always answers true.
/-- Emitted `Bounds::multiply([-2, 3], [-4, 5]) = Known [-12, 15]` via real emitted
    `productKnown`, `productLow` and `productHigh`. -/
theorem mul_emitted_four_corners :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 2000
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f62654d756c(i64,i64,i64,i64)»
      [.int (-2), .int 3, .int (-4), .int 5] St.empty) =
    some (.known (-12) 15 2) := by
  kernel_rfl

-- WEAK: stays true when `productFits` always answers true.
/-- Emitted `Bounds::multiply([-5, 2], [-1, 4]) = Known [-20, 8]`, where the
    `a.lo * b.hi = -20` corner uniquely attains the hull minimum. -/
theorem mul_emitted_neg_lo_hi :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 2000
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f62654d756c(i64,i64,i64,i64)»
      [.int (-5), .int 2, .int (-1), .int 4] St.empty) =
    some (.known (-20) 8 2) := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Emitted `Bounds::literal(7) = Bound(lo = 7, hi = 7)` with 1 live block. -/
theorem literal_emitted_singleton :
    inspectBound (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_7x6c69746572616c(i64)»
      [.int 7] St.empty) =
    some ⟨some (.int 7), some (.int 7), 1⟩ := by
  kernel_rfl

/-! ### Every function of the generated `IntervalMath`

Each answer is worked out by hand from what the rule means on whole numbers, not read off the program. -/

/-- What a function of `IntervalMath` answers for each list of arguments, a yes as 1. -/
def answers (fnIdx : Nat) (asked : List (List Int)) : List (Option Int) := asked.map fun arguments =>
  match runFn EmittedBoundedIntervalsMod.module 400 fnIdx (arguments.map .int) St.empty with
  | .ok (.int v, _) => some v
  | _ => none

-- WEAK: it only repeats the code.
/-- Division toward zero, with Lean's answers where `int` has none. -/
theorem lean_int_64div_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_12x6c65616e496e743634446976(i64,i64)»
        [[7, 2], [-7, 2], [7, -2], [7, 0], [-9223372036854775808, -1], [-9223372036854775808, 1], [9223372036854775807, -1]] =
      [some 3, some (-3), some (-3), some 0, some (-9223372036854775808), some (-9223372036854775808), some (-9223372036854775807)] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether the exact sum is an `int`. -/
theorem sum_fits_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_7x73756d46697473(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808]] =
      [some 1, some 1, some 0, some 0, some 1, some 0, some 1, some 1] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether the exact difference is an `int`. -/
theorem difference_fits_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_14x646966666572656e636546697473(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808]] =
      [some 1, some 1, some 1, some 1, some 0, some 1, some 0, some 0] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether the exact product is an `int`. -/
theorem product_fits_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_11x70726f6475637446697473(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808], [3037000500, 3037000500], [4294967296, -2147483648]] =
      [some 1, some 1, some 1, some 0, some 1, some 0, some 0, some 1, some 0, some 1] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The sum, held at the ends of `int`. -/
theorem capped_sum_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_9x63617070656453756d(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808]] =
      [some (-2), some 9223372036854775807, some 9223372036854775807, some (-9223372036854775808), some (-9223372036854775807), some (-9223372036854775808), some (-1), some (-9223372036854775808)] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The difference, held at the ends of `int`. -/
theorem capped_difference_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_16x636170706564446966666572656e6365(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808]] =
      [some 12, some 9223372036854775807, some 9223372036854775806, some (-9223372036854775807), some (-9223372036854775808), some 9223372036854775807, some 9223372036854775807, some 9223372036854775807] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The product, held at the ends of `int`. -/
theorem capped_product_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_13x63617070656450726f64756374(i64,i64)»
        [[5, -7], [9223372036854775807, 0], [9223372036854775807, 1], [-9223372036854775808, -1], [-9223372036854775808, 1], [-1, -9223372036854775808], [9223372036854775807, -9223372036854775808], [0, -9223372036854775808], [3037000500, 3037000500]] =
      [some (-35), some 0, some 9223372036854775807, some 9223372036854775807, some (-9223372036854775808), some 9223372036854775807, some (-9223372036854775808), some 0, some 9223372036854775807] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The least of four. -/
theorem least_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_5x6c65617374(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [4, 1, 2, 3], [3, 4, 1, 2], [2, 3, 4, 1], [9223372036854775807, -9223372036854775808, 0, -1]] =
      [some 1, some 1, some 1, some 1, some (-9223372036854775808)] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The greatest of four. -/
theorem greatest_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_8x6772656174657374(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [4, 1, 2, 3], [3, 4, 1, 2], [2, 3, 4, 1], [9223372036854775807, -9223372036854775808, 0, -1]] =
      [some 4, some 4, some 4, some 4, some 9223372036854775807] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether the second interval lies in the first. -/
theorem covers_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_6x636f76657273(i64,i64,i64,i64)»
        [[0, 10, 0, 10], [0, 10, -1, 5], [0, 10, 2, 11], [-9223372036854775808, 9223372036854775807, -9223372036854775808, 9223372036854775807]] =
      [some 1, some 0, some 0, some 1] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether every sum is an `int`. -/
theorem sum_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_8x73756d4b6e6f776e(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [-2, 3, -4, 5], [-9223372036854775808, 0, -1, 1], [0, 9223372036854775807, 1, 1], [-5, 2, -1, 4], [-9223372036854775808, 0, -1, 0]] =
      [some 1, some 1, some 0, some 0, some 1, some 0] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether every difference is an `int`. -/
theorem difference_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_15x646966666572656e63654b6e6f776e(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [-2, 3, -4, 5], [-9223372036854775808, 0, -1, 1], [0, 9223372036854775807, 1, 1], [-5, 2, -1, 4], [0, 9223372036854775807, -1, 0]] =
      [some 1, some 1, some 0, some 1, some 1, some 0] := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Whether every product is an `int`. -/
theorem product_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_12x70726f647563744b6e6f776e(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [-2, 3, -4, 5], [-9223372036854775808, 0, -1, 1], [0, 9223372036854775807, 1, 1], [-5, 2, -1, 4], [2, 9223372036854775807, 1, 2]] =
      [some 1, some 1, some 0, some 1, some 1, some 0] := by
  kernel_rfl

-- WEAK: stays true when `productFits` always answers true.
/-- The least product, held at the ends of `int`. -/
theorem product_low_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_10x70726f647563744c6f77(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [-2, 3, -4, 5], [-9223372036854775808, 0, -1, 1], [0, 9223372036854775807, 1, 1], [-5, 2, -1, 4]] =
      [some 3, some (-12), some (-9223372036854775808), some 0, some (-20)] := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- The greatest product, held at the ends of `int`. -/
theorem product_high_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_11x70726f6475637448696768(i64,i64,i64,i64)»
        [[1, 2, 3, 4], [-2, 3, -4, 5], [-9223372036854775808, 0, -1, 1], [0, 9223372036854775807, 1, 1], [-5, 2, -1, 4]] =
      [some 8, some 15, some 9223372036854775807, some 9223372036854775807, some 8] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether `intDiv` has a range: no divisor is zero and no quotient overflows. -/
theorem quotient_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_13x71756f7469656e744b6e6f776e(i64,i64,i64)»
        [[0, 1, 1], [0, 0, 3], [0, 3, 2], [0, -3, -1], [-9223372036854775808, -3, -1], [-9223372036854775808, -3, -2], [0, -1, 1]] =
      [some 1, some 0, some 0, some 1, some 0, some 1, some 0] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The least quotient. -/
theorem quotient_low_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_11x71756f7469656e744c6f77(i64,i64,i64,i64)»
        [[-7, 9, 1, 3], [7, 9, 1, 3], [-7, 9, -3, -1], [-9, -7, -3, -1], [-9223372036854775808, 0, 1, 9223372036854775807]] =
      [some (-7), some 2, some (-9), some 2, some (-9223372036854775808)] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The greatest quotient. -/
theorem quotient_high_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_12x71756f7469656e7448696768(i64,i64,i64,i64)»
        [[-9, -7, 1, 3], [0, 7, 1, 3], [-7, 9, -3, -1], [7, 9, -3, -1], [0, 9223372036854775807, 1, 9223372036854775807]] =
      [some (-2), some 7, some 7, some (-2), some 9223372036854775807] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether `%` has a range: no divisor is zero. -/
theorem remainder_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_14x72656d61696e6465724b6e6f776e(i64,i64)»
        [[1, 1], [-5, -1], [0, 5], [1, 0], [-1, 1]] =
      [some 1, some 1, some 0, some 0, some 0] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- How far from zero a remainder can be. -/
theorem remainder_reach_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_14x72656d61696e6465725265616368(i64,i64)»
        [[1, 10], [-10, -1], [-9223372036854775808, -1]] =
      [some 9, some 9, some 9223372036854775807] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- What no remainder is below. -/
theorem remainder_low_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_12x72656d61696e6465724c6f77(i64,i64,i64)»
        [[5, 1, 10], [-5, 1, 10], [-10, 1, 5], [-10, -5, -1], [-9223372036854775808, -9223372036854775808, -1]] =
      [some 0, some (-5), some (-4), some (-4), some (-9223372036854775807)] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- What no remainder is above. -/
theorem remainder_high_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_13x72656d61696e64657248696768(i64,i64,i64)»
        [[5, 1, 10], [10, 1, 5], [-5, 1, 10], [10, -5, -1], [9223372036854775807, 1, 9223372036854775807]] =
      [some 5, some 4, some 0, some 4, some 9223372036854775806] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Whether one side is never negative. -/
theorem mask_known_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_9x6d61736b4b6e6f776e(i64,i64)»
        [[0, -1], [-1, 0], [-1, -1], [0, 0]] =
      [some 1, some 1, some 0, some 1] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- What no `bitAnd` is above. -/
theorem mask_high_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_8x6d61736b48696768(i64,i64,i64,i64)»
        [[0, 5, 0, 3], [0, 5, -1, 3], [-1, 5, 0, 3]] =
      [some 3, some 5, some 3] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- `<`, `<=`, `>`, `>=`, `==`, `!=` when they do not hold. -/
theorem negated_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_7x6e656761746564(i64)»
        [[0], [1], [2], [3], [4], [5]] =
      [some 3, some 2, some 1, some 0, some 5, some 4] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The same with their sides swapped. -/
theorem flipped_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_7x666c6970706564(i64)»
        [[0], [1], [2], [3], [4], [5]] =
      [some 2, some 3, some 0, some 1, some 4, some 5] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The least number of the first interval that can stand in the comparison. -/
theorem narrowed_low_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_11x6e6172726f7765644c6f77(i64,i64,i64,i64,i64)»
        [[0, 0, 9, 3, 5], [1, 0, 9, 3, 5], [2, 0, 9, 3, 5], [3, 0, 9, 3, 5], [4, 0, 9, 3, 5], [5, 3, 9, 3, 3], [5, 3, 9, 3, 4]] =
      [some 0, some 0, some 4, some 3, some 3, some 4, some 3] := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- The greatest number of the first interval that can. -/
theorem narrowed_high_emitted :
    answers EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_12x496e74657276616c4d617468_12x6e6172726f77656448696768(i64,i64,i64,i64,i64)»
        [[0, 0, 9, 3, 5], [1, 0, 9, 3, 5], [2, 0, 9, 3, 5], [3, 0, 9, 3, 5], [4, 0, 9, 3, 5], [5, 3, 9, 9, 9], [5, 3, 9, 8, 9]] =
      [some 4, some 5, some 9, some 9, some 5, some 8, some 9] := by
  kernel_rfl

end EmittedBoundedIntervals
