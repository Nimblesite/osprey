/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT]
   Proves the compiled C runtime of `src/toolchain/compiler/runtime/memory_ownership.c`
   (including `arc_request` from `memory_tracked_heap.h`, shared with `memory_arc.c`):
   - `tracked_drop`: 6-state ownership header machine (OWNED=1, MOVING=2, SHARED=3,
     HELD+n=16+n, parked=0, immortal<0) with lock balance.
   - `osp_retain`, `own_take` & `own_share_handle`: moving handover, double-take quarantine,
     fiber-handle sharing, and `INT32_MAX` saturation to immortal (-1).
   - `arc_request`: string `size < 1` rejection, `UINT32_MAX` truncation ceiling,
     negative raw size clamping via `llvm.smax.i64`, and lock balance.

   `EmittedOwnRt` is generated on every run by `scripts/proof/ownership-runtime-ir-lean.sh`
   directly from clang-compiled LLVM IR via `ir_lean --allow-declared`.

   NOT THE SHIPPED BUILD. `memory_ownership.c` is compiled with the command that builds `bin/memory_ownership.o` AND
   INLINING OFF. In the archives `own_share_handle` and `own_take` have no IR of their own, and `arc_request`,
   `osp_retain` and `tracked_drop` carry copies of the functions they call, so their IR there is not the IR proved
   here.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedOwnRt

namespace EmittedOwnershipRuntime
open LlvmSubset

/-- Probe block (block 0, 40 bytes):
    0: lockDepth, 8: reclaimed, 16: kept, 24: allocCalled, 32: allocSize. -/
def readProbe (off : Nat) : M Int := do
  match (← loadAt (.int 64) (.ptr 0 off)) with
  | .int v => pure v
  | _ => fault .badPointer

def writeProbe (off : Nat) (v : Int) : M Unit :=
  storeAt (.int 64) (.int v) (.ptr 0 off)

/-- The compiled `own_share_handle`, run on `args`. -/
def shareHandle (args : List Val) : M Val :=
  match EmittedOwnRt.module.funcs[EmittedOwnRt.«own_share_handle»]? with
  | some ⟨entry :: rest⟩ =>
    runBlocks (fun _ _ => fault .noFunction) 2 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- The calls the compiled `own_take` makes: the compiled `own_share_handle`, and
    `own_keep`, which records the quarantine in the probe. -/
def takeCall : CallFn := fun index args =>
  if index = EmittedOwnRt.«own_share_handle» then shareHandle args
  else if index = EmittedOwnRt.«own_keep» then
    match args with
    | [.ptr 1 0] => do
      writeProbe 16 1
      pure (.int 0)
    | _ => fault .badArguments
  else fault .noFunction

/-- Internal runtime helper dispatch for `memory_ownership.c`. `osp_retain` runs the
    compiled `own_take`, so its theorems cover the take rule itself. -/
def runtimeCall : CallFn := fun index args =>
  if index = EmittedOwnRt.«heap_lock» then do
    let d ← readProbe 0
    writeProbe 0 (d + 1)
    pure (.int 0)
  else if index = EmittedOwnRt.«heap_unlock» then do
    let d ← readProbe 0
    if d ≤ 0 then fault .badArguments
    else do
      writeProbe 0 (d - 1)
      pure (.int 0)
  else if index = EmittedOwnRt.«arc_lookup_body» then
    match args with
    | [.ptr 1 0] => pure (.ptr 1 0)
    | [_] => pure (.int 0)
    | _ => fault .badArguments
  else if index = EmittedOwnRt.«arc_release_zero_locked» then
    match args with
    | [.ptr 1 0] => do
      let d ← readProbe 0
      if d = 1 then do
        writeProbe 8 1
        pure (.int 0)
      else fault .badArguments
    | _ => fault .badArguments
  else if index = EmittedOwnRt.«arc_alloc_locked» then
    match args with
    | [.int sz, _, _] => do
      let d ← readProbe 0
      if d = 1 then do
        writeProbe 24 1
        writeProbe 32 sz
        pure (.ptr 1 0)
      else fault .badArguments
    | _ => fault .badArguments
  else if index = EmittedOwnRt.«own_share_handle» then shareHandle args
  else if index = EmittedOwnRt.«own_take» then
    match EmittedOwnRt.module.funcs[EmittedOwnRt.«own_take»]? with
    | some ⟨entry :: rest⟩ => runBlocks takeCall 3 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
    | _ => fault .noFunction
  else fault .noFunction

/-- Initial heap: probe block (block 0) + `OspArcHdr { layout, rc, size }` (block 1). -/
def ownState (layout rc : Int) : St :=
  let s0 := St.empty.allocated true 40 0
    [(0, .int 0), (8, .int 0), (16, .int 0), (24, .int 0), (32, .int 0)] .raw
  s0.allocated true 16 0 [(0, .int layout), (8, .int rc), (12, .int 16)] .raw

/-- Run compiled function `index` of `EmittedOwnRt` on `args`. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedOwnRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks runtimeCall 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

structure Seen where
  ret : Val
  lockDepth : Option Val
  reclaimed : Option Val
  kept : Option Val
  allocCalled : Option Val
  allocSize : Option Val
  rc : Option Val
  deriving DecidableEq, Repr

def seen (ran : Except Fault (Val × St)) : Except Fault Seen :=
  ran.map fun (v, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some probe, some hdr =>
      ⟨v, probe.cells.lookup 0, probe.cells.lookup 8, probe.cells.lookup 16,
       probe.cells.lookup 24, probe.cells.lookup 32, hdr.cells.lookup 8⟩
    | _, _ => ⟨v, none, none, none, none, none, none⟩

/-! ### 1. `tracked_drop` (`OSP_HEAP_DROP_LAST` 6-state machine) -/

-- WEAK: it only checks picked inputs.
theorem drop_owned :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 1), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_moving_handover :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 0 2))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_shared_quarantined :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 0 3))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 3)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_held_to_owned :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 518 17))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_held_decrement :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 518 18))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 17)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_parked :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 0 0))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem drop_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedOwnRt.«tracked_drop» [.ptr 1 0] (ownState 0 (Int.negSucc k)))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  conv => lhs; unfold seen; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-! ### 2. `osp_retain` & `own_share_handle` -/

-- WEAK: it only checks picked inputs.
theorem retain_owned_moves :
    seen (run EmittedOwnRt.«osp_retain» [.ptr 1 0] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 2)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem retain_moving_quarantines :
    seen (run EmittedOwnRt.«osp_retain» [.ptr 1 0] (ownState 0 2))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 1),
             some (.int 0), some (.int 0), some (.int 2)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem share_handle_from_owned :
    seen (run EmittedOwnRt.«own_share_handle» [.ptr 1 0] (ownState 518 1))
      = .ok ⟨.int 1, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 17)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem share_handle_from_held :
    seen (run EmittedOwnRt.«own_share_handle» [.ptr 1 0] (ownState 518 17))
      = .ok ⟨.int 1, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 18)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem share_handle_saturates :
    seen (run EmittedOwnRt.«own_share_handle» [.ptr 1 0] (ownState 518 2147483647))
      = .ok ⟨.int 1, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem share_handle_rejects_gpu_buffer :
    seen (run EmittedOwnRt.«own_share_handle» [.ptr 1 0] (ownState 262 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem share_handle_rejects_raw :
    seen (run EmittedOwnRt.«own_share_handle» [.ptr 1 0] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

/-! ### 3. `arc_request` (size ceiling, string-length guard, negative clamping) -/

-- WEAK: it only checks picked inputs.
theorem request_string_zero_rejected :
    seen (run EmittedOwnRt.«arc_request» [.int 0, .int 7, .int 1] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem request_string_neg_rejected :
    seen (run EmittedOwnRt.«arc_request» [.int (-5), .int 7, .int 1] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem request_string_one_accepted :
    seen (run EmittedOwnRt.«arc_request» [.int 1, .int 7, .int 1] (ownState 0 1))
      = .ok ⟨.ptr 1 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 1), some (.int 1), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem request_oversize_rejected :
    seen (run EmittedOwnRt.«arc_request» [.int 4294967296, .int 0, .int 1] (ownState 0 1))
      = .ok ⟨.int 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem request_neg_raw_clamps_to_zero :
    seen (run EmittedOwnRt.«arc_request» [.int (-8), .int 0, .int 1] (ownState 0 1))
      = .ok ⟨.ptr 1 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 1), some (.int 0), some (.int 1)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem request_valid_raw_allocates :
    seen (run EmittedOwnRt.«arc_request» [.int 64, .int 0, .int 1] (ownState 0 1))
      = .ok ⟨.ptr 1 0, some (.int 0), some (.int 0), some (.int 0),
             some (.int 1), some (.int 64), some (.int 1)⟩ := by kernel_rfl

end EmittedOwnershipRuntime
