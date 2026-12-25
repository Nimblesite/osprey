/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] The Perceus ARC runtime, proved of the code
   that runs. `EmittedArc` is generated on every run by `scripts/proof/arc-ir-lean.sh`
   from `src/toolchain/compiler/runtime/memory_arc.c` as clang compiles it
   (`osp_retain`, `osp_retain_body`, `osp_mem_sole_owner`, `tracked_drop`, `arc_drop_hdr`,
   `osp_mem_set_layout`), so each statement is about
   those exact LLVM instructions.

   State layout:
   - Block 0 (32 bytes): runtime probe `{ lockDepth : i64 @ 0, reclaimed : i64 @ 8, wlPushed : i64 @ 16,
     nulMarked : i64 @ 24 }`.
   - Block 1 (16 bytes): `OspArcHdr { meta : i64 @ 0, rc : i32 @ 8, size : u32 @ 12 }`.

   The helper dispatch (`runtimeCall`) models the internal helpers:
   - `heap_lock`: increments `lockDepth`.
   - `heap_unlock`: faults if `lockDepth ≤ 0`, otherwise decrements `lockDepth`.
   - `arc_lookup_body(p)`: returns `.ptr 1 0` when `p` is the managed body `.ptr 1 0`, else null (`.int 0`).
   - `arc_release_zero_locked(p)`: faults unless `lockDepth = 1` and `p = .ptr 1 0`, sets `reclaimed = 1`.
   - `arc_wl_push(p)`: faults unless `p = .ptr 1 0`, sets `wlPushed = 1`.
   - `osp_mark_nul_string()`: sets `nulMarked = 1` (a string layout may hold an embedded NUL).

   Every theorem proves BOTH the exact header/reclaim transition AND lock balance (`lockDepth = 0`),
   and the `_is_step` theorems say the compiled code takes the step
   `ArcLifetime.step` and `ArcLifetime.reclaims` say: retain at 1, at the
   maximum and on every immortal count; release at 1, 2, a parked block and
   every immortal count. Counts between are not covered. -/
import LlvmSubset
import ArcLifetime
import EmittedArc

namespace EmittedArcRuntime
open LlvmSubset
open ArcLifetime (State Event step reclaims ofRc maxRc)

/-- Read an integer from the probe block (block 0) at byte offset `off`. -/
def readProbe (off : Nat) : M Int := do
  match (← loadAt (.int 64) (.ptr 0 off)) with
  | .int v => pure v
  | _ => fault .badPointer

/-- Write an integer to the probe block (block 0) at byte offset `off`. -/
def writeProbe (off : Nat) (v : Int) : M Unit :=
  storeAt (.int 64) (.int v) (.ptr 0 off)

/-- Internal runtime helper dispatch for `memory_arc.c`. -/
def runtimeCall : CallFn := fun index args =>
  if index = EmittedArc.«heap_lock» then do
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
        writeProbe 8 1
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

/-- Initial heap: probe block (block 0) + a managed block (block 1): its
    `OspArcHdr` with refcount `rc` in bytes 0-15 and its 16-byte body after it,
    so the body address is `.ptr 1 16`. -/
def arcState (rc : Int) : St :=
  let s0 := St.empty.allocated true 32 0 [(0, .int 0), (8, .int 0), (16, .int 0), (24, .int 0)] .raw
  s0.allocated true 32 0 [(0, .int 0), (8, .int rc), (12, .int 16)] .raw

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

def seen (ran : Except Fault (Val × St)) : Except Fault Seen :=
  ran.map fun (_, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some probe, some hdr =>
      ⟨probe.cells.lookup 0, probe.cells.lookup 8, probe.cells.lookup 16, hdr.cells.lookup 8⟩
    | _, _ => ⟨none, none, none, none⟩

/-! ### `osp_mem_set_layout` -/

/-- Observable post-state of a layout write: lock depth, the NUL-string mark
    and the header's `meta` word. -/
def seenLayout (ran : Except Fault (Val × St)) : Except Fault (Option Val × Option Val × Option Val) :=
  ran.map fun (_, s) =>
    match s.mem[0]?, s.mem[1]? with
    | some probe, some hdr => (probe.cells.lookup 0, probe.cells.lookup 24, hdr.cells.lookup 0)
    | _, _ => (none, none, none)

/-- `osp_mem_set_layout(NULL, m)` touches neither the lock nor any header. -/
theorem set_layout_null (m : Int) :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.int 0, .int m] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 0)) := by kernel_rfl

/-- A foreign pointer takes and releases the lock and writes no header. -/
theorem set_layout_foreign (m : Int) :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.int 4096, .int m] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 0)) := by kernel_rfl

/-- A managed body gets the new `meta`, lock-balanced, with no NUL mark for a
    non-string kind. -/
theorem set_layout_managed :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 3] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 3)) := by kernel_rfl

/-- A string layout (kind 7) is marked as possibly holding an embedded NUL. -/
theorem set_layout_string :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 7] (arcState 1))
      = .ok (some (.int 0), some (.int 1), some (.int 7)) := by kernel_rfl

/-- A kind one off a string (6, 8) is not marked. -/
theorem set_layout_near_string :
    seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 6] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 6))
    ∧ seenLayout (run EmittedArc.«osp_mem_set_layout» [.ptr 1 0, .int 8] (arcState 1))
      = .ok (some (.int 0), some (.int 0), some (.int 8)) := by
  constructor <;> kernel_rfl

/-! ### `osp_retain` -/

/-- `osp_retain(NULL)` is a no-op and never touches the lock or header. -/
theorem retain_null (rc : Int) :
    seen (run EmittedArc.«osp_retain» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- `osp_retain(foreign)` acquires and releases the lock cleanly without touching the header. -/
theorem retain_foreign (rc : Int) :
    seen (run EmittedArc.«osp_retain» [.int 4096] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- `osp_retain` on a parked block (`rc = 0`) leaves `rc = 0` (no resurrection!). -/
theorem retain_parked :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- `osp_retain` on an immortal block (`rc = -1`) leaves `rc = -1`. -/
theorem retain_immortal :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- `osp_retain` at `INT32_MAX` saturates to `-1` (immortal) with zero overflow. -/
theorem retain_saturates :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 2147483647))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- `osp_retain` on a live block (`rc = 1`) increments to `2`. -/
theorem retain_one :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 2)⟩ := by kernel_rfl

/-- `osp_retain` one below saturation (`rc = INT32_MAX - 1`) increments to `INT32_MAX`. -/
theorem retain_near_max :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 2147483646))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 2147483647)⟩ := by kernel_rfl

/-- `osp_retain` on ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged. -/
theorem retain_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  conv => lhs; unfold seen; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-! ### `osp_retain_body`: the dup of a block the caller allocated, with no
    registry probe. The body is the address 16 bytes past its header. -/

/-- `osp_retain_body(NULL)` is a no-op and never touches the lock or header. -/
theorem retain_body_null (rc : Int) :
    seen (run EmittedArc.«osp_retain_body» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- A parked block (`rc = 0`) is never resurrected. -/
theorem retain_body_parked :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) keeps its count. -/
theorem retain_body_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  conv => lhs; unfold seen; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- At `INT32_MAX` the count saturates to immortal: no signed overflow. -/
theorem retain_body_saturates :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 2147483647))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- A live block gains one owner, with the lock released on exit. -/
theorem retain_body_one :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 2)⟩ := by kernel_rfl

/-- On a live block the probe-free dup leaves exactly the state the probed
    `osp_retain` leaves: skipping the registry changes nothing a program sees. -/
theorem retain_body_is_retain :
    seen (run EmittedArc.«osp_retain_body» [.ptr 1 16] (arcState 1))
      = seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 1)) := by
  rw [retain_body_one, retain_one]

/-! ### `osp_mem_sole_owner`: whether a block may be rewritten in place. -/

/-- The answer and the lock depth it leaves. -/
def soleOwner (rc layout : Int) : Except Fault (Val × Option Val) :=
  (run EmittedArc.«osp_mem_sole_owner» [.ptr 1 16, .int layout] (arcState rc)).map fun (v, s) =>
    (v, (s.mem[0]?).bind (·.cells.lookup 0))

/-- One owner and the expected layout: the block is the caller's alone. -/
theorem sole_owner_one : soleOwner 1 0 = .ok (.int 1, some (.int 0)) := by kernel_rfl

/-- A second owner forbids writing in place. -/
theorem sole_owner_shared : soleOwner 2 0 = .ok (.int 0, some (.int 0)) := by kernel_rfl

/-- A parked block is nobody's. -/
theorem sole_owner_parked : soleOwner 0 0 = .ok (.int 0, some (.int 0)) := by kernel_rfl

/-- NO negative `i32` immortal block is ever written in place. -/
theorem sole_owner_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    soleOwner (Int.negSucc k) 0 = .ok (.int 0, some (.int 0)) := by
  conv => lhs; unfold soleOwner; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- A block of another layout (a lent view's header) is refused even with one owner. -/
theorem sole_owner_other_layout : soleOwner 1 513 = .ok (.int 0, some (.int 0)) := by kernel_rfl

/-! ### `tracked_drop` (`osp_release`) -/

/-- `tracked_drop(NULL)` is a no-op and never touches the lock or header. -/
theorem drop_null (rc : Int) :
    seen (run EmittedArc.«tracked_drop» [.int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- `tracked_drop(foreign)` locks & unlocks cleanly without touching the header or reclaiming. -/
theorem drop_foreign (rc : Int) :
    seen (run EmittedArc.«tracked_drop» [.int 4096] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- `tracked_drop` on a parked block (`rc = 0`) leaves `rc = 0` and does NOT reclaim. -/
theorem drop_parked :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- `tracked_drop` on an immortal block (`rc = -1`) leaves `rc = -1` and does NOT reclaim. -/
theorem drop_immortal :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- `tracked_drop` on the last owner (`rc = 1`) sets `rc = 0`, calls `arc_release_zero_locked`
    while holding the lock, and releases the lock cleanly. -/
theorem drop_last :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 1), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- `tracked_drop` on ANY negative `i32` immortal block (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged and never reclaims. -/
theorem drop_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  conv => lhs; unfold seen; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- `tracked_drop` on `rc = 2` decrements to `1` without reclaiming. -/
theorem drop_two :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 2))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

/-- `tracked_drop` on `rc = 3` decrements to `2` without reclaiming. -/
theorem drop_three :
    seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 3))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 2)⟩ := by kernel_rfl

/-! ### `arc_drop_hdr` (child drop in worklist walk) -/

/-- `arc_drop_hdr` with a NULL header is a no-op. -/
theorem drop_hdr_null (rc : Int) :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .int 0] (arcState rc))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int rc)⟩ := by kernel_rfl

/-- `arc_drop_hdr` on a parked child (`rc = 0`) leaves `rc = 0` and does NOT push to worklist. -/
theorem drop_hdr_parked :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState 0))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 0)⟩ := by kernel_rfl

/-- `arc_drop_hdr` on an immortal child (`rc = -1`) leaves `rc = -1` and does NOT push. -/
theorem drop_hdr_immortal :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState (-1)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (-1))⟩ := by kernel_rfl

/-- `arc_drop_hdr` on a child's last owner (`rc = 1`) sets `rc = 0` and pushes to worklist. -/
theorem drop_hdr_last :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState 1))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 1), some (.int 0)⟩ := by kernel_rfl

/-- `arc_drop_hdr` on ANY negative `i32` immortal child (`rc ∈ [-2^31, -1]`) leaves `rc` unchanged and does NOT push. -/
theorem drop_hdr_immortal_any (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState (Int.negSucc k)))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int (Int.negSucc k))⟩ := by
  conv => lhs; unfold seen; arg 2; whnf
  rw [asSigned_32_negSucc k hk]; kernel_rfl

/-- `arc_drop_hdr` on a shared child (`rc = 2`) decrements to `1` and does NOT push. -/
theorem drop_hdr_two :
    seen (run EmittedArc.«arc_drop_hdr» [.ptr 1 0, .ptr 1 0] (arcState 2))
      = .ok ⟨some (.int 0), some (.int 0), some (.int 0), some (.int 1)⟩ := by kernel_rfl

/-! ### Refinement to `ArcLifetime.step` & `ArcLifetime.reclaims` -/

/-- Project an observed runtime state onto `(ArcLifetime.State, reclaimed?)`. -/
def model : Seen → Option (State × Bool)
  | ⟨some (.int 0), some (.int rec), _, some (.int rc)⟩ => some (ofRc rc, rec != 0)
  | _ => none

/-- Compiled `osp_retain` on a fresh object (`rc = 1`) refines `ArcLifetime.step (.live 0) .retain`. -/
theorem retain_one_is_step :
    (seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 1))).map model
      = .ok (some (step (.live 0) .retain, reclaims (.live 0) .retain)) := by
  rw [retain_one]
  rfl

/-- Compiled `osp_retain` at `maxRc` refines `ArcLifetime.step _ .retain` (saturating to `immortal`). -/
theorem retain_saturates_is_step :
    (seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState 2147483647))).map model
      = .ok (some (step (.live (maxRc - 1)) .retain, reclaims (.live (maxRc - 1)) .retain)) := by
  rw [retain_saturates]
  rfl

/-- Compiled `osp_retain` on any negative `i32` immortal object refines `ArcLifetime.step .immortal .retain`. -/
theorem retain_immortal_is_step (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    (seen (run EmittedArc.«osp_retain» [.ptr 1 0] (arcState (Int.negSucc k)))).map model
      = .ok (some (step .immortal .retain, reclaims .immortal .retain)) := by
  rw [retain_immortal_any k hk]
  rfl

/-- Compiled `tracked_drop` on the last owner refines `ArcLifetime.step (.live 0) .release`. -/
theorem drop_last_is_step :
    (seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 1))).map model
      = .ok (some (step (.live 0) .release, reclaims (.live 0) .release)) := by
  rw [drop_last]
  rfl

/-- Compiled `tracked_drop` on a shared object (`rc = 2`) refines `ArcLifetime.step (.live 1) .release`. -/
theorem drop_two_is_step :
    (seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 2))).map model
      = .ok (some (step (.live 1) .release, reclaims (.live 1) .release)) := by
  rw [drop_two]
  rfl

/-- Compiled `tracked_drop` on a parked block refines `ArcLifetime.step .parked .release`. -/
theorem drop_parked_is_step :
    (seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState 0))).map model
      = .ok (some (step .parked .release, reclaims .parked .release)) := by
  rw [drop_parked]
  rfl

/-- Compiled `tracked_drop` on any negative `i32` immortal block refines `ArcLifetime.step .immortal .release`. -/
theorem drop_immortal_is_step (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    (seen (run EmittedArc.«tracked_drop» [.ptr 1 0] (arcState (Int.negSucc k)))).map model
      = .ok (some (step .immortal .release, reclaims .immortal .release)) := by
  rw [drop_immortal_any k hk]
  rfl

end EmittedArcRuntime
