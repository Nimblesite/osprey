/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-SHORT-CIRCUIT] [OPT-TAIL-SHORT-CIRCUIT] (#565)
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/short_circuit.osp`:
   1. `allAbove` and `anyAbove`: tail self-calls behind `||` and `&&` compile
      to pure loops with zero self-recursion, zero indirect calls, and zero
      heap allocations; results for every threshold on the empty list only, and on
      chosen lists otherwise.
   2. `osp.seq.Triple` and `sameTriple`: short-circuit record equality never
      allocates and stops at the first differing field — proven by omitting
      later fields from the `LlvmSubset` heap so any eager load faults with
      `Fault.uninitialized`. The fields that differ are FIXED at `1` and `2`; only the
      fields after them are arbitrary 64-bit values.
   3. `main()` runs all four checks, returns 7, and leaves zero live heap blocks.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_mem_boot`, `osp_prof_boot`, `osp_release`,
   `osprey_list_append_take`, `osprey_list_empty`, `osprey_list_read_chunk`) does what `LlvmSubset` says it does
   (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table` tests that description against
   the C runtime on scripted calls, and is not known to cover every call listed here. No theorem ties the
   description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedShortCircuitMod

namespace EmittedShortCircuit
open LlvmSubset

def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

def twoTriples (c0 c1 : List (Nat × Val)) : St :=
  (St.empty.allocated true 32 0 c0 .raw).allocated true 32 0 c1 .raw

def allocCount (s : St) : Nat := (s.mem.filter (·.heap)).length

def liveRcs (s : St) : List Nat := ((s.mem.filter (·.heap)).filter (·.live)).map (·.rc)

def runAt (idx : Nat) (start : St) (args : List Val) : Except Fault (Val × St) :=
  runFn EmittedShortCircuitMod.module 96 idx args start

def observe (idx : Nat) (start : St) (args : List Val) :
    Except Fault (Val × Nat × List Nat) :=
  (runAt idx start args).map fun (v, s) => (v, allocCount s - allocCount start, liveRcs s)

/-! ### Structural checks: pure loops and zero allocations -/

def allocExts : List Ext :=
  [.osp_alloc, .osp_alloc_tagged, .osp_alloc_tagged_noinit]

def noCallTo (m : Module) (idx target : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk => blk.body.all fun
      | .call _ (.fn callee) _ => callee != target
      | _ => true

def noIndirectCall (m : Module) (idx : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk => blk.body.all fun
      | .call _ (.reg _) _ => false
      | _ => true

def funcFreeOf (f : Func) (exts : List Ext) : Bool :=
  f.blocks.all fun blk => blk.body.all fun
    | .call _ (.ext e) _ => !exts.any (· == e)
    | _ => true

def condBrCount (f : Func) : Nat :=
  (f.blocks.filter fun blk => match blk.term with | .condBr .. => true | _ => false).length

/-- What `check` says of function `idx` of the module, by name: a number would move with every function added before it. -/
def ofFunction {α : Type} (idx : Nat) (check : Func → α) : Option α :=
  (EmittedShortCircuitMod.module.funcs[idx]?).map check

/-- `allAbove` and `anyAbove` compile to pure loops: no self-call, no indirect
    call, and no heap allocation anywhere. -/
theorem tails_are_pure_loops :
    noCallTo EmittedShortCircuitMod.module EmittedShortCircuitMod.«allAbove» EmittedShortCircuitMod.«allAbove» = true ∧
    noIndirectCall EmittedShortCircuitMod.module EmittedShortCircuitMod.«allAbove» = true ∧
    ofFunction EmittedShortCircuitMod.«allAbove» (funcFreeOf · allocExts) = some true ∧
    noCallTo EmittedShortCircuitMod.module EmittedShortCircuitMod.«anyAbove» EmittedShortCircuitMod.«anyAbove» = true ∧
    noIndirectCall EmittedShortCircuitMod.module EmittedShortCircuitMod.«anyAbove» = true ∧
    ofFunction EmittedShortCircuitMod.«anyAbove» (funcFreeOf · allocExts) = some true := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

-- WEAK: stays true when `sameTriple` always answers true.
/-- `osp.seq.Triple` and `sameTriple` perform zero heap allocations and guard
    each of the three fields with its own short-circuit branch. -/
theorem eq_zero_alloc_and_short_circuits :
    ofFunction EmittedShortCircuitMod.«osp.seq.Triple» (funcFreeOf · allocExts) = some true ∧
    ofFunction EmittedShortCircuitMod.«sameTriple» (funcFreeOf · allocExts) = some true ∧
    ofFunction EmittedShortCircuitMod.«osp.seq.Triple» condBrCount = some 3 := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 1. `allAbove` and `anyAbove` ([OPT-TAIL-SHORT-CIRCUIT]) -/

-- WEAK: it only repeats the code.
/-- For EVERY 64-bit threshold `lo`: `allAbove([], 0, 0, lo)` returns `true` (1) with 0 allocs. -/
theorem allAbove_empty (lo : Int) :
    observe EmittedShortCircuitMod.«allAbove(ptr,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int lo] =
      .ok (.int 1, 0, [1]) := by
  kernel_rfl

-- WEAK: stays true when `>` becomes `>=`, because it only checks picked inputs.
/-- Concrete all-pass, late-fail, and early-short-circuit witnesses for `allAbove`, 0 allocs. -/
theorem allAbove_cases :
    observe EmittedShortCircuitMod.«allAbove(ptr,i64,i64,i64)»
        (oneList [.int 5, .int 7]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 1, 0, [1]) ∧
    observe EmittedShortCircuitMod.«allAbove(ptr,i64,i64,i64)»
        (oneList [.int 5, .int 2]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 0, 0, [1]) ∧
    observe EmittedShortCircuitMod.«allAbove(ptr,i64,i64,i64)»
        (oneList [.int 2, .int 99]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit threshold `lo`: `anyAbove([], 0, 0, lo)` returns `false` (0) with 0 allocs. -/
theorem anyAbove_empty (lo : Int) :
    observe EmittedShortCircuitMod.«anyAbove(ptr,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

-- WEAK: stays true when `>` becomes `>=`, because it only checks picked inputs.
/-- Concrete all-fail, early-short-circuit, and late-match witnesses for `anyAbove`, 0 allocs. -/
theorem anyAbove_cases :
    observe EmittedShortCircuitMod.«anyAbove(ptr,i64,i64,i64)»
        (oneList [.int 1, .int 2]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 0, 0, [1]) ∧
    observe EmittedShortCircuitMod.«anyAbove(ptr,i64,i64,i64)»
        (oneList [.int 5, .int 1]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 1, 0, [1]) ∧
    observe EmittedShortCircuitMod.«anyAbove(ptr,i64,i64,i64)»
        (oneList [.int 1, .int 5]) [.ptr 0 0, .int 0, .int 2, .int 3] = .ok (.int 1, 0, [1]) := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 2. `sameTriple` / `osp.seq.Triple` (short-circuit record equality) -/

-- WEAK: it only repeats the code.
/-- Short-circuit at field 0 (`a`): fields `b` (offset 16) and `c` (offset 24)
    are OMITTED from both heap blocks — loading either would fault with
    `Fault.uninitialized`, yet `sameTriple` succeeds with `false` (0) and 0 allocs. -/
theorem sameTriple_short_circuits_field0 :
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 1)] [(0, .int 0), (8, .int 2)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Short-circuit at field 1 (`b`): field `c` (offset 24) is OMITTED from both
    heap blocks — loading it would fault with `Fault.uninitialized`, yet
    `sameTriple` succeeds with `false` (0) and 0 allocs when `a` matches and `b` differs. -/
theorem sameTriple_short_circuits_field1 :
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 7), (16, .int 1)]
                    [(0, .int 0), (8, .int 7), (16, .int 2)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Field 2 (`c`) is still compared when `a` and `b` both match: equal returns 1,
    differing `c` returns 0, with 0 allocs. -/
theorem sameTriple_field2_cases :
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)]
                    [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 1, 0, [1, 1]) ∧
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)]
                    [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 9)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

-- WEAK: it only repeats the code.
/-- Universal `∀` short-circuit at field 0: for EVERY 64-bit `b1, c1, b2, c2`,
    differing `a` (`1` vs `2`) returns `false` (0) with 0 allocs. -/
theorem sameTriple_diff_a_forall (b1 c1 b2 c2 : Int) :
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 1), (16, .int b1), (24, .int c1)]
                    [(0, .int 0), (8, .int 2), (16, .int b2), (24, .int c2)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Universal `∀` short-circuit at field 1: for EVERY 64-bit `c1, c2`,
    matching `a = 7` and differing `b` (`1` vs `2`) returns `false` (0) with 0 allocs. -/
theorem sameTriple_diff_b_forall (c1 c2 : Int) :
    observe EmittedShortCircuitMod.«sameTriple(ptr,ptr)»
        (twoTriples [(0, .int 0), (8, .int 7), (16, .int 1), (24, .int c1)]
                    [(0, .int 0), (8, .int 7), (16, .int 2), (24, .int c2)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- The generated equality itself: true only when all three fields match, and it
    never loads the fields after the first that differs (they are omitted). -/
theorem seqTriple_cases :
    observe EmittedShortCircuitMod.«osp.seq.Triple(i64,i64)»
        (twoTriples [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)]
                    [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 1, 0, [1, 1]) ∧
    observe EmittedShortCircuitMod.«osp.seq.Triple(i64,i64)»
        (twoTriples [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 6)]
                    [(0, .int 0), (8, .int 4), (16, .int 5), (24, .int 9)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) ∧
    observe EmittedShortCircuitMod.«osp.seq.Triple(i64,i64)»
        (twoTriples [(0, .int 0), (8, .int 4)] [(0, .int 0), (8, .int 3)])
        [.ptr 0 0, .ptr 1 0] = .ok (.int 0, 0, [1, 1]) := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 3. `main()` -/

/-- `main()` runs `allAbove`, `anyAbove`, and both `sameTriple` checks, returning
    `1 + 2 + 4 + 0 = 7` and leaving zero live heap blocks. -/
theorem main_runs_clean :
    (runFn EmittedShortCircuitMod.module 128 EmittedShortCircuitMod.«main()» [] St.empty).map
        (fun (v, s) => (v, liveRcs s)) = .ok (.int 7, []) := by
  kernel_rfl

end EmittedShortCircuit
