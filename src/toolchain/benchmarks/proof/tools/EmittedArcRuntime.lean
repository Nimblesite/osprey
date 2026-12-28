/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] The Perceus ARC runtime, compiled with
   inlining off. `EmittedArc` is generated on every run by `scripts/proof/arc-ir-lean.sh`
   from `src/toolchain/compiler/runtime/memory_arc.c` as clang compiles it
   (`osp_retain`, `osp_retain_body`, `osp_mem_sole_owner`, `tracked_drop`, `arc_drop_hdr`,
   `osp_mem_set_layout`, and the count steps `arc_let_go` and `arc_hold` they call), so each statement is about
   those exact LLVM instructions.

   State layout:
   - Block 0 (32 bytes): runtime probe `{ lockDepth : i64 @ 0, reclaimed : i64 @ 8, wlPushed : i64 @ 16,
     nulMarked : i64 @ 24 }`.
   - Block 1 (16 bytes): `OspArcHdr { meta : i64 @ 0, rc : i32 @ 8, size : u32 @ 12 }`.

   The helper dispatch (`runtimeCall`) models the internal helpers:
   - `heap_lock`: increments `lockDepth`.
   - `heap_unlock`: faults if `lockDepth ≤ 0`, otherwise decrements `lockDepth`.
   - `arc_lookup_body(p)`: returns `.ptr 1 0` when `p` is the managed body `.ptr 1 0`, else null (`.int 0`).
   - `arc_release_zero_locked(p)`: faults unless `lockDepth = 1` and `p = .ptr 1 0`, counts one more in `reclaimed`.
   - `arc_wl_push(p)`: faults unless `p = .ptr 1 0`, sets `wlPushed = 1`.
   - `osp_mark_nul_string()`: sets `nulMarked = 1` (a string layout may hold an embedded NUL).

   Every theorem about one call proves BOTH the exact header/reclaim transition AND lock balance (`lockDepth = 0`).
   Each call that reads the count is covered at every count: parked (0), owned, the largest and immortal
   (negative). The last section calls `osp_retain` and `tracked_drop` one after another: whatever its
   owners do, a block is reclaimed once, when the last of them lets go, and nothing brings a parked one
   back or changes an immortal one. That only owners call is assumed (`ByOwners`), what the reclaim itself
   does is not covered, and nothing here is about threads: the lock is a counter.

   NOT THE SHIPPED BUILD. `memory_arc.c` is compiled with the command that builds `bin/memory_arc.o` AND INLINING
   OFF. In the archives `arc_drop_hdr` has no IR of its own, and `osp_retain`, `osp_retain_body`,
   `osp_mem_sole_owner`, `tracked_drop` and `osp_mem_set_layout` carry copies of the functions they call, so their
   IR there is not the IR proved here.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import LlvmSubset.Counts
import EmittedArc

namespace EmittedArcRuntime
open LlvmSubset

/-- Read an integer from the probe block (block 0) at byte offset `off`. -/
def readProbe (off : Nat) : M Int := do
  match (← loadAt (.int 64) (.ptr 0 off)) with
  | .int v => pure v
  | _ => fault .badPointer

/-- Write an integer to the probe block (block 0) at byte offset `off`. -/
def writeProbe (off : Nat) (v : Int) : M Unit :=
  storeAt (.int 64) (.int v) (.ptr 0 off)

/-- `arc_let_go` and `arc_hold`, run as compiled; they call nothing. -/
def step (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    runBlocks (fun _ _ => fault .noFunction) 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- Internal runtime helper dispatch for `memory_arc.c`. -/
def runtimeCall : CallFn := fun index args =>
  if index = EmittedArc.«arc_let_go» ∨ index = EmittedArc.«arc_hold» then step index args
  else if index = EmittedArc.«heap_lock» then do
    let d ← readProbe 0
    writeProbe 0 (d + 1)
    pure (.int 0)
  else if index = EmittedArc.«heap_unlock» then do
    let d ← readProbe 0
    if d ≤ 0 then fault .badArguments
    else do
      writeProbe 0 (d - 1)
      pure (.int 0)
  else if index = EmittedArc.«arc_lookup_body» then
    match args with
    | [.ptr 1 0] => pure (.ptr 1 0)
    | [_] => pure (.int 0)
    | _ => fault .badArguments
  else if index = EmittedArc.«arc_hdr» then
    match args with
    | [.ptr 1 16] => pure (.ptr 1 0)
    | _ => fault .badArguments
  else if index = EmittedArc.«arc_release_zero_locked» then
    match args with
    | [.ptr 1 0] => do
      let d ← readProbe 0
      if d = 1 then do
        let reclaimed ← readProbe 8
        writeProbe 8 (reclaimed + 1)
        pure (.int 0)
      else fault .badArguments
    | _ => fault .badArguments
  else if index = EmittedArc.«arc_wl_push» then
    match args with
    | [.ptr 1 0] => do
      writeProbe 16 1
      pure (.int 0)
    | _ => fault .badArguments
  else if index = EmittedArc.«osp_mark_nul_string» then do
    writeProbe 24 1
    pure (.int 0)
  else fault .noFunction

/-- The heap between two calls: nobody holds the lock, the block was reclaimed `reclaimed` times, and the
    count in its header is `rc`. Block 0 is the probe. Block 1 is the managed block: its `OspArcHdr` in
    bytes 0-15 and its 16-byte body after it, so the body address is `.ptr 1 16`. -/
def between (reclaimed rc : Int) (log : Log) : St :=
  { St.empty with
    mem := [⟨true, true, 32, 0, [(0, .int 0), (8, .int reclaimed), (16, .int 0), (24, .int 0)], .raw, 1, false,
        [(0, 8), (8, 8), (16, 8), (24, 8)]⟩,
      ⟨true, true, 32, 0, [(8, .int rc), (0, .int 0), (12, .int 16)], .raw, 1, false, [(8, 4), (0, 8), (12, 4)]⟩]
    log := log }

/-- Initial heap: a managed block with refcount `rc` on which nothing has been called yet. -/
def arcState (rc : Int) : St := between 0 rc [(1, .alloc 1), (0, .alloc 0)]

/-- Run compiled function `index` of `EmittedArc` on `args`. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks runtimeCall 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- Observable post-state: lock depth, reclaimed flag, worklist-pushed flag, and header `rc`. -/
structure Seen where
  lockDepth : Option Val
  reclaimed : Option Val
  wlPushed : Option Val
  rc : Option Val
  deriving DecidableEq, Repr

def seen {α : Type} (ran : Except Fault (α × St)) : Except Fault Seen :=
  ran.map fun (_, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some probe, some hdr =>
      ⟨probe.cells.lookup 0, probe.cells.lookup 8, probe.cells.lookup 16, hdr.cells.lookup 8⟩
    | _, _ => ⟨none, none, none, none⟩

/-- What a call that writes a new count logs: the lock taken, the count read and written, the lock given back. -/
def counted : Log := [(0, .read 0), (0, .read 0), (1, .read 1), (1, .read 1), (0, .read 0), (0, .read 0)]

/-- A drop reads the count once more than a retain: `tracked_drop` asks whether it is counted, then
    `arc_let_go` reads it. -/
def dropped : Log :=
  [(0, .read 0), (0, .read 0), (1, .read 1), (1, .read 1), (1, .read 1), (0, .read 0), (0, .read 0)]

/-- The run ended, and the heap is as it is between two calls with the count now `rc`. -/
def leaves (rc : Int) (log : Log) : Except Fault (Val × St) := .ok (.int 0, between 0 rc log)

-- Where a run depends on a count that is still open, `run_to_word` stops at one of these.
attribute [local irreducible] asSigned unsigned keeps wrap signedAddFast

/-- Steps over `rc + 1` where the count is not the largest: each word the run waits for, in whatever
    order the compiled code asks, filled in with what it is. -/
local macro "one_more_owner" fits:term : tactic => `(tactic| (
  iterate 8
    run_to_word
    try rw [zero_read]
    try rw [count_read (Nat.lt_of_succ_lt $fits)]
    try rw [one_read]
    try rw [one_more_fits $fits]
    try rw [one_unsigned]
    try rw [count_unsigned (Nat.lt_of_succ_lt $fits)]
    try rw [one_more_fits_unsigned $fits]
    try rw [not_largest $fits]))

/-- Steps over `rc - 1` where another owner is left. -/
local macro "one_owner_less" fits:term : tactic => `(tactic| (
  iterate 8
    run_to_word
    try rw [zero_read]
    try rw [count_read $fits]
    try rw [less_read]
    try rw [one_less_fits $fits]
    try rw [one_less_wraps $fits]
    try rw [count_read (Nat.lt_of_succ_lt $fits)]
    try rw [one_read]))

/-! ### `osp_mem_set_layout` -/

/-- Observable post-state of a layout write: lock depth, the NUL-string mark
    and the header's `meta` word. -/
def seenLayout (ran : Except Fault (Val × St)) : Except Fault (Option Val × Option Val × Option Val) :=
  ran.map fun (_, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some probe, some hdr => (probe.cells.lookup 0, probe.cells.lookup 24, hdr.cells.lookup 0)
    | _, _ => (none, none, none)

-- WEAK: it only checks picked inputs.
/-- `osp_mem_set_layout(NULL, m)` touches neither the lock nor any header. -/
theorem set_layout_null (m : Int) :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.int 0, .int m] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 0)) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A foreign pointer takes and releases the lock and writes no header. -/
theorem set_layout_foreign (m : Int) :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.int 4096, .int m] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 0)) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A managed body gets the new `meta`, lock-balanced, with no NUL mark for a
    non-string kind. -/
theorem set_layout_managed :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 3] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 3)) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A string layout (kind 7) is marked as possibly holding an embedded NUL. -/
theorem set_layout_string :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 7] (arcState 1))
      = .ok (some (.int 0), some (.int 1), some (.int 7)) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A kind one off a string (6, 8) is not marked. -/
theorem set_layout_near_string :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 6] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 6))
    ∧ seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 8] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 8)) := by
  constructor <;> kernel_rfl

/-! ### `osp_retain` -/

-- WEAK: it only checks picked inputs.
/-- `osp_retain(NULL)` is a no-op and never touches the lock or header. -/
theorem retain_null (rc : Int) :
    seen (run EmittedArc.«osp_retain» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `osp_retain(foreign)` acquires and releases the lock cleanly without touching the header. -/
theorem retain_foreign (rc : Int) :
    seen (run EmittedArc.«osp_retain» [.int 4096] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `osp_retain` on a parked block (`rc = 0`) leaves `rc = 0` (no resurrection!). -/
theorem retain_parked :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `osp_retain` on an immortal block (`rc = -1`) leaves `rc = -1`. -/
theorem retain_immortal :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `osp_retain` at `INT32_MAX` saturates to `-1` (immortal) with zero overflow. -/
theorem retain_saturates :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 2147483647))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- `osp_retain` on every block that has an owner and is below `INT32_MAX`: one owner more. -/
theorem retain_shared {n : Nat} (fits : n + 2 < 2 ^ 31) (log : Log) :
    run EmittedArc.«osp_retain» [.ptr 1 0] (between 0 (.ofNat (n + 1)) log) = leaves (.ofNat (n + 2)) (counted ++ log) := by
  one_more_owner fits
  refine Eq.trans ?_ (congrArg (leaves · (counted ++ log)) (one_more_wraps fits))
  kernel_rfl

/-- `osp_retain` on ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged. -/
theorem retain_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  unfold seen
  iterate 3
    run_to_word
    try rw [zero_read]
    try rw [asSigned_32_negSucc k hk]
  kernel_rfl

/-! ### `osp_retain_body`: the dup of a block the caller allocated, with no
    registry probe. The body is the address 16 bytes past its header. -/

-- WEAK: it only checks picked inputs.
/-- `osp_retain_body(NULL)` is a no-op and never touches the lock or header. -/
theorem retain_body_null (rc : Int) :
    seen (run EmittedArc.«osp_retain_body» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A parked block (`rc = 0`) is never resurrected. -/
theorem retain_body_parked :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) keeps its count. -/
theorem retain_body_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  unfold seen
  iterate 3
    run_to_word
    try rw [zero_read]
    try rw [asSigned_32_negSucc k hk]
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- At `INT32_MAX` the count saturates to immortal: no signed overflow. -/
theorem retain_body_saturates :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 2147483647))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- A block that has an owner gains one more, with the lock released on exit. -/
theorem retain_body_shared {n : Nat} (fits : n + 2 < 2 ^ 31) (log : Log) :
    run EmittedArc.«osp_retain_body» [.ptr 1 16] (between 0 (.ofNat (n + 1)) log)
      = leaves (.ofNat (n + 2)) (counted ++ log) := by
  one_more_owner fits
  refine Eq.trans ?_ (congrArg (leaves · (counted ++ log)) (one_more_wraps fits))
  kernel_rfl

/-- On such a block the probe-free dup leaves exactly the state the probed
    `osp_retain` leaves: skipping the registry changes nothing a program sees. -/
theorem retain_body_is_retain {n : Nat} (fits : n + 2 < 2 ^ 31) (log : Log) :
    run EmittedArc.«osp_retain_body» [.ptr 1 16] (between 0 (.ofNat (n + 1)) log)
      = run EmittedArc.«osp_retain» [.ptr 1 0] (between 0 (.ofNat (n + 1)) log) :=
  (retain_body_shared fits log).trans (retain_shared fits log).symm

/-! ### `osp_mem_sole_owner`: whether a block may be rewritten in place. -/

/-- The answer and the lock depth it leaves. -/
def soleOwner (rc layout : Int) : Except Fault (Val × Option Val) :=
  (run EmittedArc.«osp_mem_sole_owner» [.ptr 1 16, .int layout] (arcState rc)).map fun (v, s) =>
    (v, (s.mem[0]?).bind (·.cells.lookup 0))

-- WEAK: it only checks picked inputs.
/-- One owner and the expected layout: the block is the caller's alone. -/
theorem sole_owner_one : soleOwner 1 0 = .ok (.int 1, some (.int 0)) := by kernel_rfl

/-- A second owner forbids writing in place, however many more there are. -/
theorem sole_owner_shared {n : Nat} (fits : n + 2 < 2 ^ 31) (layout : Int) :
    soleOwner (.ofNat (n + 2)) layout = .ok (.int 0, some (.int 0)) := by
  unfold soleOwner
  run_to_word
  rw [one_read, count_read fits]
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A parked block is nobody's. -/
theorem sole_owner_parked : soleOwner 0 0 = .ok (.int 0, some (.int 0)) := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- NO negative `i32` immortal block is ever written in place. -/
theorem sole_owner_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    soleOwner (Int.negSucc k) 0 = .ok (.int 0, some (.int 0)) := by
  unfold soleOwner
  iterate 3
    run_to_word
    try rw [zero_read]
    try rw [asSigned_32_negSucc k hk]
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- A block of another layout (a lent view's header) is refused even with one owner. -/
theorem sole_owner_other_layout : soleOwner 1 513 = .ok (.int 0, some (.int 0)) := by kernel_rfl

/-! ### `tracked_drop` (`osp_release`) -/

-- WEAK: it only checks picked inputs.
/-- `tracked_drop(NULL)` is a no-op and never touches the lock or header. -/
theorem drop_null (rc : Int) :
    seen (run EmittedArc.«tracked_drop» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tracked_drop(foreign)` locks & unlocks cleanly without touching the header or reclaiming. -/
theorem drop_foreign (rc : Int) :
    seen (run EmittedArc.«tracked_drop» [.int 4096] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tracked_drop` on a parked block (`rc = 0`) leaves `rc = 0` and does NOT reclaim. -/
theorem drop_parked :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tracked_drop` on an immortal block (`rc = -1`) leaves `rc = -1` and does NOT reclaim. -/
theorem drop_immortal :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tracked_drop` on the last owner (`rc = 1`) sets `rc = 0`, calls `arc_release_zero_locked`
    while holding the lock, and releases the lock cleanly. -/
theorem drop_last :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 1), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- `tracked_drop` on ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged and never reclaims. -/
theorem drop_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  unfold seen
  iterate 3
    run_to_word
    try rw [zero_read]
    try rw [asSigned_32_negSucc k hk]
  kernel_rfl

/-- `tracked_drop` on every block that has another owner: one owner less, and nothing reclaimed. -/
theorem drop_shared {n : Nat} (fits : n + 2 < 2 ^ 31) (log : Log) :
    run EmittedArc.«tracked_drop» [.ptr 1 0] (between 0 (.ofNat (n + 2)) log) = leaves (.ofNat (n + 1)) (dropped ++ log) := by
  one_owner_less fits
  kernel_rfl

/-! ### `arc_drop_hdr` (child drop in worklist walk) -/

-- WEAK: it only checks picked inputs.
/-- `arc_drop_hdr` with a NULL header is a no-op. -/
theorem drop_hdr_null (rc : Int) :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `arc_drop_hdr` on a parked child (`rc = 0`) leaves `rc = 0` and does NOT push to worklist. -/
theorem drop_hdr_parked :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `arc_drop_hdr` on an immortal child (`rc = -1`) leaves `rc = -1` and does NOT push. -/
theorem drop_hdr_immortal :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `arc_drop_hdr` on a child's last owner (`rc = 1`) sets `rc = 0` and pushes to worklist. -/
theorem drop_hdr_last :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 1), some (.int 0)⟩ := by kernel_rfl

/-- `arc_drop_hdr` on ANY negative `i32` immortal child (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged and does NOT push. -/
theorem drop_hdr_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  unfold seen
  iterate 3
    run_to_word
    try rw [zero_read]
    try rw [asSigned_32_negSucc k hk]
  kernel_rfl

/-- `arc_drop_hdr` on every child that has another owner: one owner less, and it is NOT pushed. -/
theorem drop_hdr_shared {n : Nat} (fits : n + 2 < 2 ^ 31) :
    run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState (.ofNat (n + 2)))
      = leaves (.ofNat (n + 1)) [(1, .read 1), (1, .read 1), (1, .alloc 1), (0, .alloc 0)] := by
  one_owner_less fits
  kernel_rfl

/-! ### One call after another -/

/-- What owners do with a block: a new owner (`osp_retain`), or one lets go (`tracked_drop`). -/
inductive Call where
  | retain
  | drop

def one : Call → M Val
  | .retain => run EmittedArc.«osp_retain» [.ptr 1 0]
  | .drop => run EmittedArc.«tracked_drop» [.ptr 1 0]

/-- The compiled functions, called in this order on the block. -/
def calls : List Call → M Unit
  | [] => pure ()
  | call :: rest => do
    let _ ← one call
    calls rest

private theorem next_call {call : Call} {rest : List Call} {start next : St} {v : Val}
    (ran : one call start = .ok (v, next)) : calls (call :: rest) start = calls rest next := by
  have unfolded : calls (call :: rest) start = (match one call start with
    | .ok (_, s) => calls rest s
    | .error e => .error e) := by kernel_rfl
  rw [unfolded, ran]

/-- What a call that changes no count logs: the lock taken, the count read, the lock given back. -/
private def looked : Log := [(0, .read 0), (0, .read 0), (1, .read 1), (0, .read 0), (0, .read 0)]

/-- A parked block stays parked IN THIS MODEL: whatever is called on it, nothing brings it back
    and it is not reclaimed again. THE MODEL NEVER FREES: `arc_release_zero_locked` only counts in
    the probe, and the block stays readable with a count of 0. The real one frees or recycles the
    body (`arc_free_or_recycle`), so a real call on a reclaimed block reads freed or reused
    memory and is undefined in C. `osp_retain_body` and `arc_drop_hdr` read the header without
    looking the block up, so for them "nothing changes" says nothing about the real runtime.
    What this does show: the compiled functions never ask for a second reclaim. -/
theorem parked_for_good (trace : List Call) (reclaimed : Int) (log : Log) :
    seen (calls trace (between reclaimed 0 log))
      = .ok ⟨some (.int 0), some (.int reclaimed), some (.int 0), some (.int 0)⟩ := by
  induction trace generalizing log with
  | nil => rfl
  | cons call rest ih =>
    refine Eq.trans ?_ (ih (looked ++ log))
    cases call <;> kernel_rfl

/-- An immortal block, any negative `i32` count, keeps its count whatever is called on it and is
    never reclaimed. -/
theorem immortal_for_good (k : Nat) (hk : Nat.ble k 2147483647 = true) (trace : List Call) (log : Log) :
    seen (calls trace (between 0 (Int.negSucc k) log))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  induction trace generalizing log with
  | nil => rfl
  | cons call rest ih =>
    have kept : one call (between 0 (Int.negSucc k) log)
        = .ok (.int 0, between 0 (Int.negSucc k) (looked ++ log)) := by
      cases call <;> (iterate 4 (run_to_word; try rw [zero_read]; try rw [asSigned_32_negSucc k hk])) <;> kernel_rfl
    rw [next_call kept]
    exact ih (looked ++ log)

/-- `ByOwners k trace j`: from `k` owners, only an owner calls, each `retain` adds an owner and each `drop`
    is by one that is left, and `j` remain. Fewer than `2 ^ 31` ever own it: one more makes it immortal. -/
inductive ByOwners : Nat → List Call → Nat → Prop
  | done (k : Nat) : ByOwners k [] k
  | retain {k j : Nat} {rest : List Call} (fits : k + 2 < 2 ^ 31) :
      ByOwners (k + 2) rest j → ByOwners (k + 1) (.retain :: rest) j
  | drop {k j : Nat} {rest : List Call} : ByOwners k rest j → ByOwners (k + 1) (.drop :: rest) j

/-- How often a block with this many owners left was reclaimed. -/
def reclaims : Nat → Int
  | 0 => 1
  | _ + 1 => 0

/-- Whatever owners do and in whatever order, the run ends, the count is the number of owners left, and
    the block is reclaimed exactly when nobody owns it any more, once. -/
theorem every_trace {k j : Nat} {trace : List Call} (byOwners : ByOwners k trace j) (fits : k < 2 ^ 31) (log : Log) :
    ∃ after, calls trace (between (reclaims k) (.ofNat k) log) = .ok ((), between (reclaims j) (.ofNat j) after) := by
  induction byOwners generalizing log with
  | done k => exact ⟨log, rfl⟩
  | @retain k j rest more _ ih =>
    obtain ⟨after, ran⟩ := ih more (counted ++ log)
    exact ⟨after, (next_call (call := .retain) (retain_shared more log)).trans ran⟩
  | @drop k j rest _ ih =>
    cases k with
    | zero =>
      have last : one .drop (between 0 1 log)
          = .ok (.int 0, between 1 0 ((0, .read 0) :: (0, .read 0) :: (0, .read 0) :: (dropped ++ log))) := by kernel_rfl
      obtain ⟨after, ran⟩ := ih (by decide) ((0, .read 0) :: (0, .read 0) :: (0, .read 0) :: (dropped ++ log))
      exact ⟨after, (next_call last).trans ran⟩
    | succ others =>
      obtain ⟨after, ran⟩ := ih (Nat.lt_of_succ_lt fits) (dropped ++ log)
      exact ⟨after, (next_call (call := .drop) (drop_shared fits log)).trans ran⟩

/-- `n` times over, one more owner that lets go again. -/
def pairs : Nat → List Call
  | 0 => []
  | n + 1 => .retain :: .drop :: pairs n

/-- A fresh block, shared and dropped again any number of times, is reclaimed when its last owner
    lets go. The compiled functions ask for its reclaim exactly once, whatever is still called on
    it `after` that. The count is of a probe word: THE MODEL NEVER FREES the block, and a real
    call on a reclaimed block is undefined in C (see `parked_for_good`). -/
theorem reclaimed_exactly_once (n : Nat) (after : List Call) :
    seen (calls (pairs n ++ .drop :: after) (arcState 1))
      = .ok ⟨some (.int 0), some (.int 1), some (.int 0), some (.int 0)⟩ := by
  have shared : ∀ n log, seen (calls (pairs n ++ .drop :: after) (between 0 1 log))
      = .ok ⟨some (.int 0), some (.int 1), some (.int 0), some (.int 0)⟩ := by
    intro n
    induction n with
    | zero =>
      intro log
      refine Eq.trans ?_ (parked_for_good after 1
        ((0, .read 0) :: (0, .read 0) :: (0, .read 0) :: (dropped ++ log)))
      kernel_rfl
    | succ n ih =>
      intro log
      refine Eq.trans ?_ (ih (dropped ++ (counted ++ log)))
      kernel_rfl
  exact shared n _

end EmittedArcRuntime
