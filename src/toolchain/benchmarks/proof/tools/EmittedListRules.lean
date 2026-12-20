/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] (#617)
   Proves the compiled C of the List<T> in-place persistence ownership decisions
   in `src/toolchain/compiler/runtime/list_runtime.c` (`list_rules.h` /
   `list_rules_def.h`):
   - `osp_list_own_after_share`: revoking ownership clears ANY ownership level
     to SHARED (0) across all arbitrary 64-bit integers.
   - `osp_list_own_after_append`: empty or full-tail append grants SPINE (3);
     partial-tail append shares `root` and grants only TAIL (2), never SPINE.
   - `osp_list_own_after_prepend`: empty prepend grants SPINE (3); prepend into
     tail grants TAIL (2); prepend into front grants FRONT (1), never TAIL/SPINE.
   - `osp_list_can_append_chunk`: for ALL flags and ALL arbitrary 64-bit `own`
     and `tailCount`, RC-free spine chunk insertion requires `own == 3` (SPINE)
     and `tailCount == 32`.
   - `osp_list_can_fill_front`: for ALL flags and ALL arbitrary 64-bit `own`,
     in-place front mutation requires `own > 1` when writing `tail` and strictly
     `own == 1` (FRONT) when writing `front` (never TAIL or SPINE, which share `front`).
   - `osp_list_concat_uses_append` (#565): for ALL arbitrary 64-bit `aLen`, `bLen`,
     `aOffset` and `aNotBytes`, `osprey_list_concat` never enters `append_block` on
     byte-packed lists, short left lists (`≤ 32`), trimmed sliding windows needing
     compaction (`aOffset > aLen`), or large right lists (`bLen > 32` and `> aLen / 32`).

   `EmittedListRt` is generated on every run by `scripts/proof/list-rules-ir-lean.sh`
   from clang-compiled LLVM IR of `list_runtime.c` via `ir_lean`. -/
import LlvmSubset
import EmittedListRt

namespace EmittedListRules
open LlvmSubset

/-- The rules call nothing. -/
def noCalls : CallFn := fun _ _ => fault .noFunction

/-- Run compiled single-block function `index` of `EmittedListRt` on `args`. -/
def run (index : Nat) (args : List Val) : Except Fault Val :=
  match EmittedListRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    (runBlocks noCalls 4 ⟨entry :: rest⟩ 1 entry (entry.params.zip args) St.empty).map (·.1)
  | _ => .error .noFunction

/-- A C `bool` argument. -/
def flag (b : Bool) : Val := .int (if b then 1 else 0)

/-- Concrete 1-bit `and` and constant-compare reductions (zero axioms). -/
private theorem and00 : binary .and 1 (.int 0) (.int 0) = .ok (.int 0) := rfl
private theorem and01 : binary .and 1 (.int 0) (.int 1) = .ok (.int 0) := rfl
private theorem and10 : binary .and 1 (.int 1) (.int 0) = .ok (.int 0) := rfl
private theorem and11 : binary .and 1 (.int 1) (.int 1) = .ok (.int 1) := rfl
private theorem or00 : binary .or 1 (.int 0) (.int 0) = .ok (.int 0) := rfl
private theorem or01 : binary .or 1 (.int 0) (.int 1) = .ok (.int 1) := rfl
private theorem or10 : binary .or 1 (.int 1) (.int 0) = .ok (.int 1) := rfl
private theorem or11 : binary .or 1 (.int 1) (.int 1) = .ok (.int 1) := rfl
private theorem eq03 : intEq (asSigned 64 0) (asSigned 64 3) = false := rfl
private theorem eq13 : intEq (asSigned 64 1) (asSigned 64 3) = false := rfl
private theorem eq23 : intEq (asSigned 64 2) (asSigned 64 3) = false := rfl
private theorem lt10 : intLt (asSigned 64 1) (asSigned 64 0) = false := rfl
private theorem lt11 : intLt (asSigned 64 1) (asSigned 64 1) = false := rfl

local macro "dsimp_step" : tactic =>
  `(tactic| dsimp [forcePrefix, forceVal, execBody, settledWhen, execInstr, execPure,
      Instr.changesState, ofTwo, evalOp, lookupReg, bound, LlvmSubset.compare,
      selected, isZeroVal, leave, Ty.bits, MonadLiftT.monadLift, liftM,
      MonadLift.monadLift, StateT.lift, StateT.bind, StateT.pure, Pure.pure,
      Bind.bind, Functor.map, Except.pure, Except.map, Except.bind])

/-- Unfold single-block execution down to its symbolic `icmp` predicates without
    hardcoding register numbers or instruction order (zero axioms). -/
local macro "unfold_run" : tactic =>
  `(tactic| (
      dsimp [run, EmittedListRt.module,
        EmittedListRt.«osp_list_own_after_share», EmittedListRt.«osp_list_own_after_append»,
        EmittedListRt.«osp_list_own_after_prepend», EmittedListRt.«osp_list_can_fill_tail»,
        EmittedListRt.«osp_list_can_append_chunk», EmittedListRt.«osp_list_can_fill_front»,
        EmittedListRt.«osp_list_concat_uses_append»,
        EmittedListRt.fn0, EmittedListRt.fn1, EmittedListRt.fn2, EmittedListRt.fn3,
        EmittedListRt.fn4, EmittedListRt.fn5, EmittedListRt.fn6,
        runBlocks, flag, List.append, List.zip, List.zipWith, List.length,
        List.get?Internal, getElem?]
      try dsimp_step
      repeat first
        | (rw [and00]; try dsimp_step)
        | (rw [and01]; try dsimp_step)
        | (rw [and10]; try dsimp_step)
        | (rw [and11]; try dsimp_step)
        | (rw [or00]; try dsimp_step)
        | (rw [or01]; try dsimp_step)
        | (rw [or10]; try dsimp_step)
        | (rw [or11]; try dsimp_step)
        | (rw [eq03]; try dsimp_step)
        | (rw [eq13]; try dsimp_step)
        | (rw [eq23]; try dsimp_step)
        | (rw [lt10]; try dsimp_step)
        | (rw [lt11]; try dsimp_step)))

/-! ### `osp_list_own_after_share` -/

/-- Revoking ownership on any share/alias clears EVERY ownership level to SHARED (0). -/
theorem own_after_share_exact (own : Int) :
    run EmittedListRt.«osp_list_own_after_share» [.int own] = .ok (.int 0) := by
  kernel_rfl

/-! ### `osp_list_own_after_append` -/

/-- Exact ownership level granted by `osprey_list_append_of` for every flag pair. -/
theorem own_after_append_exact (wasEmpty tailFull : Bool) :
    run EmittedListRt.«osp_list_own_after_append» [flag wasEmpty, flag tailFull]
      = .ok (.int (if wasEmpty || tailFull then 3 else 2)) := by
  cases wasEmpty <;> cases tailFull <;> kernel_rfl

/-! ### `osp_list_own_after_prepend` -/

/-- Exact ownership level granted by `osprey_list_prepend_of` for every flag pair. -/
theorem own_after_prepend_exact (wasEmpty intoTail : Bool) :
    run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail]
      = .ok (.int (if wasEmpty then 3 else if intoTail then 2 else 1)) := by
  cases wasEmpty <;> cases intoTail <;> kernel_rfl

/-! ### `osp_list_can_fill_tail` -/

/-- Exact characterization of `osp_list_can_fill_tail` over ALL 3 flags and ALL 64-bit `own`/`tailCount`. -/
theorem can_fill_tail_exact
    (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intLt (asSigned 64 1) (asSigned 64 own) &&
                   intLt (asSigned 64 tailCount) (asSigned 64 32))) := by
  have h : ∀ x, intLt (asSigned 64 1) (asSigned 64 own) = x →
      ∀ y, intLt (asSigned 64 tailCount) (asSigned 64 32) = y →
      run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes && x && y)) := by
    intro x hx y hy
    cases sameMade <;> cases sameKind <;> cases notBytes <;>
      (unfold_run; rw [hx]; cases x <;> (unfold_run; rw [hy]; cases y <;> kernel_rfl))
  exact h _ rfl _ rfl

/-- SHARED (0) and FRONT-only (1) headers can NEVER mutate `l->tail` in place, for any `tailCount`. -/
theorem shared_or_front_never_fills_tail
    (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) := by
  constructor
  · have h : ∀ y, intLt (asSigned 64 tailCount) (asSigned 64 32) = y →
        run EmittedListRt.«osp_list_can_fill_tail»
          [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) := by
      intro y hy
      cases sameMade <;> cases sameKind <;> cases notBytes <;>
        (unfold_run; rw [hy]; cases y <;> kernel_rfl)
    exact h _ rfl
  · have h : ∀ y, intLt (asSigned 64 tailCount) (asSigned 64 32) = y →
        run EmittedListRt.«osp_list_can_fill_tail»
          [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) := by
      intro y hy
      cases sameMade <;> cases sameKind <;> cases notBytes <;>
        (unfold_run; rw [hy]; cases y <;> kernel_rfl)
    exact h _ rfl

/-- Kernel-reduction witness: FRONT-only (1) at partial tail (1) cannot fill tail. -/
theorem front_only_partial_never_fills_tail (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int 1] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-- Kernel-reduction witness: SPINE (3) at full tail (32) cannot fill tail (no 33rd-slot OOB write). -/
theorem full_tail_never_fills_tail (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, .int 32] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-! ### `osp_list_can_append_chunk` -/

/-- Exact characterization of `osp_list_can_append_chunk` over ALL flags and ALL 64-bit ints. -/
theorem can_append_chunk_exact (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intEq (asSigned 64 own) 3 &&
                   intEq (asSigned 64 tailCount) 32)) := by
  have h : ∀ x, intEq (asSigned 64 own) (asSigned 64 3) = x →
      ∀ y, intEq (asSigned 64 tailCount) (asSigned 64 32) = y →
      run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes && x && y)) := by
    intro x hx y hy
    cases sameMade <;> cases sameKind <;> cases notBytes <;>
      (unfold_run; rw [hx]; cases x <;> (
        try dsimp_step
        repeat first
          | (rw [and00]; try dsimp_step)
          | (rw [and01]; try dsimp_step)
          | (rw [and10]; try dsimp_step)
          | (rw [and11]; try dsimp_step)
        rw [hy]; cases y <;> kernel_rfl))
  exact h _ rfl _ rfl

/-- Neither SHARED (0), FRONT (1), nor TAIL-only (2) may ever mutate the trie spine without RC. -/
theorem non_spine_never_appends_chunk (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, .int tailCount] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_⟩
  · have h : ∀ y, intEq (asSigned 64 tailCount) (asSigned 64 32) = y →
        run EmittedListRt.«osp_list_can_append_chunk»
          [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) := by
      intro y hy
      cases sameMade <;> cases sameKind <;> cases notBytes <;>
        (unfold_run; rw [hy]; cases y <;> kernel_rfl)
    exact h _ rfl
  · have h : ∀ y, intEq (asSigned 64 tailCount) (asSigned 64 32) = y →
        run EmittedListRt.«osp_list_can_append_chunk»
          [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) := by
      intro y hy
      cases sameMade <;> cases sameKind <;> cases notBytes <;>
        (unfold_run; rw [hy]; cases y <;> kernel_rfl)
    exact h _ rfl
  · have h : ∀ y, intEq (asSigned 64 tailCount) (asSigned 64 32) = y →
        run EmittedListRt.«osp_list_can_append_chunk»
          [flag sameMade, flag sameKind, flag notBytes, .int 2, .int tailCount] = .ok (.int 0) := by
      intro y hy
      cases sameMade <;> cases sameKind <;> cases notBytes <;>
        (unfold_run; rw [hy]; cases y <;> kernel_rfl)
    exact h _ rfl

/-- Kernel-reduction witness: TAIL-only (2) at full tail (32) still cannot append chunk. -/
theorem tail_only_full_never_appends_chunk (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, .int 32] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-- Kernel-reduction witness: SPINE (3) at partial tail (31) cannot append chunk. -/
theorem spine_partial_never_appends_chunk (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, .int 31] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-! ### `osp_list_can_fill_front` -/

/-- Exact characterization of `osp_list_can_fill_front` over ALL 5 flags and ALL 64-bit `own`. -/
theorem can_fill_front_exact
    (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) (own : Int) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int own, flag hasFrontRoom, flag frontIsTail]
      = .ok (flag (sameMade && sameKind && notBytes && hasFrontRoom &&
                   (if frontIsTail then intLt 1 (asSigned 64 own)
                    else intEq (asSigned 64 own) 1))) := by
  have h : ∀ t, intLt (asSigned 64 1) (asSigned 64 own) = t →
      ∀ f, intEq (asSigned 64 own) (asSigned 64 1) = f →
      run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int own, flag hasFrontRoom, flag frontIsTail]
      = .ok (flag (sameMade && sameKind && notBytes && hasFrontRoom &&
                   (if frontIsTail then t else f))) := by
    intro t ht f hf
    cases sameMade <;> cases sameKind <;> cases notBytes <;>
      cases hasFrontRoom <;> cases frontIsTail <;>
      (unfold_run; rw [ht, hf]; cases t <;> cases f <;> kernel_rfl)
  exact h _ rfl _ rfl

/-- A SHARED (0) header can NEVER fill front in place, whether targeting front or tail. -/
theorem shared_never_fills_front (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, flag hasFrontRoom, flag frontIsTail]
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;>
    cases hasFrontRoom <;> cases frontIsTail <;> kernel_rfl

/-- TAIL (2) and SPINE (3) headers share `front` and can NEVER mutate `l->front` in place. -/
theorem tail_or_spine_never_fills_shared_front (sameMade sameKind notBytes hasFrontRoom : Bool) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, flag hasFrontRoom, flag false]
      = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, flag hasFrontRoom, flag false]
      = .ok (.int 0) := by
  constructor <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasFrontRoom <;> kernel_rfl

/-! ### End-to-end composed transitions -/

/-- Composing share revocation into tail, chunk, and front gates forbids every in-place mutation. -/
theorem share_revokes_all_writes
    (own tailCount : Int) (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) :
    (do
      let shared ← run EmittedListRt.«osp_list_own_after_share» [.int own]
      let t ← run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      let c ← run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      let f ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasFrontRoom, flag frontIsTail]
      pure (t, c, f))
      = .ok (.int 0, .int 0, .int 0) := by
  rw [own_after_share_exact]
  dsimp only [Bind.bind, Except.bind]
  rw [(shared_or_front_never_fills_tail sameMade sameKind notBytes tailCount).1]
  dsimp only [Bind.bind, Except.bind]
  rw [(non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).1]
  dsimp only [Bind.bind, Except.bind]
  rw [shared_never_fills_front]
  kernel_rfl

/-- Partial-tail `append_of` shares `root`, so its output can NEVER authorize `append_chunk`. -/
theorem append_partial_never_grants_spine
    (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_append» [flag false, flag false]
      run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount])
      = .ok (.int 0) := by
  have hown : run EmittedListRt.«osp_list_own_after_append» [flag false, flag false] = .ok (.int 2) := by
    kernel_rfl
  rw [hown]
  dsimp only [Bind.bind, Except.bind]
  exact (non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).2.2

/-- Front-chunk `prepend_of` shares `tail`, so its output can NEVER authorize tail-side writes. -/
theorem prepend_front_never_grants_tail_front
    (sameMade sameKind notBytes hasFrontRoom : Bool) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag false]
      run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasFrontRoom, flag true])
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasFrontRoom <;> kernel_rfl

/-! ### `osp_list_concat_uses_append` (#565) -/

private theorem andFlag (a b : Bool) :
    binary .and 1 (.int (if a = true then 1 else 0)) (.int (if b = true then 1 else 0))
      = .ok (.int (if (a && b) = true then 1 else 0)) := by
  cases a <;> cases b <;> kernel_rfl

private theorem orFlag (a b : Bool) :
    binary .or 1 (.int (if a = true then 1 else 0)) (.int (if b = true then 1 else 0))
      = .ok (.int (if (a || b) = true then 1 else 0)) := by
  cases a <;> cases b <;> kernel_rfl

private theorem u64_5 : unsigned 64 5 = 5 := rfl

private theorem bool_reorder (p1 p2 p3 p4 aNotBytes : Bool) :
    (aNotBytes && (p4 && (p3 && (p1 || p2)))) = ((p1 || p2) && p3 && p4 && aNotBytes) := by
  cases p1 <;> cases p2 <;> cases p3 <;> cases p4 <;> cases aNotBytes <;> rfl

/-- The compiled logical right shift by 5 computes exact division `u / 32`
    for every 64-bit unsigned value `u` (#565). -/
theorem concat_lshr5_eq_div (aLen : Int) (u : Nat) (hu : unsigned 64 aLen = .ofNat u) :
    binary .lshr 64 (.int aLen) (.int 5) = .ok (.int (wrap 64 (.ofNat (u / 32)))) := by
  simp only [binary, logicalShr, u64_5, hu]
  change Except.ok (Val.int (wrap 64 (Int.ofNat (quotientAt 64 u 32)))) = _
  rw [quotientAt_eq_div 64 u 32 (by decide)]

/-- Exact characterization of `osp_list_concat_uses_append` over ALL 64-bit
    `aLen`, `bLen`, `aOffset`, shift result `q`, and `aNotBytes` (#565). -/
theorem concat_uses_append_exact (aLen bLen aOffset q : Int) (aNotBytes : Bool)
    (hq : binary .lshr 64 (.int aLen) (.int 5) = .ok (.int q)) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes]
      = .ok (flag ((intLt (asSigned 64 bLen) 33 ||
                    intLe (asSigned 64 bLen) (asSigned 64 q)) &&
                   intLt 32 (asSigned 64 aLen) &&
                   intLe (asSigned 64 aOffset) (asSigned 64 aLen) &&
                   aNotBytes)) := by
  unfold_run
  repeat first
    | (rw [hq]; unfold_run)
    | (rw [orFlag]; unfold_run)
    | (rw [andFlag]; unfold_run)
  have h33 : asSigned 64 33 = 33 := rfl
  have h32 : asSigned 64 32 = 32 := rfl
  try rw [h33]
  try rw [h32]
  try rw [bool_reorder]
  first | done | (change _ = _; kernel_rfl)

/-- Byte-packed left lists (`aNotBytes = false`) NEVER enter `append_block`. -/
theorem concat_bytes_never_appends (aLen bLen aOffset q : Int)
    (hq : binary .lshr 64 (.int aLen) (.int 5) = .ok (.int q)) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag false] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset q false hq, Bool.and_false]
  rfl

/-- Trimmed sliding windows (`aOffset > aLen`) ALWAYS compact via builder, never append. -/
theorem concat_trimmed_history_compacts (aLen bLen aOffset q : Int) (aNotBytes : Bool)
    (hq : binary .lshr 64 (.int aLen) (.int 5) = .ok (.int q))
    (htrimmed : intLe (asSigned 64 aOffset) (asSigned 64 aLen) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset q aNotBytes hq, htrimmed,
    Bool.and_false, Bool.false_and]
  rfl

/-- Left lists of length `≤ 32` NEVER take the append fast path. -/
theorem concat_short_left_never_appends (aLen bLen aOffset q : Int) (aNotBytes : Bool)
    (hq : binary .lshr 64 (.int aLen) (.int 5) = .ok (.int q))
    (hshort : intLt 32 (asSigned 64 aLen) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset q aNotBytes hq, hshort,
    Bool.and_false, Bool.false_and, Bool.false_and]
  rfl

/-- Large right lists (`bLen > 32` and `bLen > u / 32`) ALWAYS rebuild instead of appending. -/
theorem concat_large_right_rebuilds (aLen bLen aOffset : Int) (u : Nat) (aNotBytes : Bool)
    (hu : unsigned 64 aLen = .ofNat u)
    (hgt32 : intLt (asSigned 64 bLen) 33 = false)
    (hgtFrac : intLe (asSigned 64 bLen) (asSigned 64 (wrap 64 (.ofNat (u / 32)))) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset _ aNotBytes (concat_lshr5_eq_div aLen u hu),
    hgt32, hgtFrac]
  rfl

/-- Kernel-reduction witness: byte-packed left list (64) never appends. -/
theorem concat_bytes_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 1, .int 0, flag false] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: trimmed window (`aOffset = 65 > aLen = 64`) always compacts. -/
theorem concat_trimmed_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 1, .int 65, flag true] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: left list at boundary `aLen = 32` never appends. -/
theorem concat_short_left_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 32, .int 1, .int 0, flag true] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: right list `bLen = 33 > 64 / 32` always rebuilds. -/
theorem concat_large_right_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 33, .int 0, flag true] =
      .ok (.int 0) := by kernel_rfl

end EmittedListRules
