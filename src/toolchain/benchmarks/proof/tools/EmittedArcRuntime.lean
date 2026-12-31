/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] [MEM-ARC-REGISTRY] What the Perceus ARC runtime does to a block, as it ships: `osp_retain`,
   `osp_retain_body`, `osp_mem_sole_owner`, `tracked_drop` (`osp_release`), `osp_mem_set_layout`, and the count steps
   `arc_hold` and `arc_let_go` that they call. `EmittedArc` is generated on every run by `scripts/proof/arc-ir-lean.sh` from
   `src/toolchain/compiler/runtime/memory_arc.c`, compiled as the release archives are, inlining on.

   Every theorem holds for any address, any count that fits the header's word, any layout word, any registry word, and with
   or without a second thread (`TrackedHeap.lean` holds the memory). A run that touches the heap without the lock once a
   second thread has existed, takes it twice or doesn't give it back ends in a fault or another state, so each theorem also
   says that the lock is taken before anything is touched, and given back.

   NOT COVERED: what the lock, the reclaim and `arc_holds_far` do inside (stand-ins, named in `EmittedArcSteps.lean`), what
   happens when two threads run at once, and memory that was freed: the stand-in for the reclaim counts and frees nothing.
   `arc_drop_hdr` has no code of its own in the archives, so nothing here is about it.
   The Linux and Windows archives are built with this clang and the macOS ones with Apple's: nothing here is about those. -/
import EmittedArcSteps
namespace EmittedArcRuntime
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Steps EmittedArcHeap EmittedArcSteps

variable {h : Heap} {p : Nat}

/-- The way out of a function that answers nothing, from the heap `heap`. -/
local macro "leaves_nothing " heap:term : tactic => `(tactic|
  exact gives_back (h := $heap) (fun _ => ⟨_, by step_all [loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => rfl) rfl)

/-- The way in, up to the registry's answer: NULL is refused, the lock is taken, the registry is asked. -/
local macro "asks_about " fits:term:max ppSpace some':term:max ppSpace blocks:num : tactic => `(tactic| (
  refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
  rw [real_address $some' $fits, if_neg Bool.false_ne_true]
  refine takes_lock $blocks (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  asks_registry $fits))

/-! ### `tracked_drop` -/

/-- `drop_does` for a block of ours. -/
private theorem drop_takes_one (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .arc (dropped h) p (alone h) (.int 0) (run EmittedArc.«tracked_drop» [.int p] h p log) := by
  asks_about fits some' 9
  all_goals
    rw [known, Bool.not_true, if_neg Bool.false_ne_true, dropped]
    refine .on (turns (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [owned_says fits]
    by_cases owned : 0 < h.count
    · rw [decide_eq_true owned, if_pos rfl]
      obtain ⟨after, ran⟩ := let_go_takes fits _
      refine .on (turns (by step_all [calls rfl ran]) rfl rfl rfl rfl rfl rfl) ?_
      by_cases last : h.count = 1
      · rw [decide_eq_true last, if_pos rfl, if_pos last]
        have parked : oneLess h.count = 0 := by rw [last]; rfl
        refine .on (jumps (by step_all [calls rfl (reclaims (fits.counts (oneLess_fits fits)) body parked _)]) rfl) ?_
        leaves_nothing { h with count := oneLess h.count, handed := h.handed + 1 }
      · rw [decide_eq_false last, if_neg Bool.false_ne_true, if_neg last]
        leaves_nothing { h with count := oneLess h.count }
    · rw [decide_eq_false owned, if_neg Bool.false_ne_true, if_neg fun one : h.count = 1 => owned (one ▸ by decide), oneLess, if_neg owned]
      leaves_nothing h

/-- `drop_does` for any other address. -/
private theorem drop_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«tracked_drop» [.int p] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 9
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-- `osp_release` on any address. A block of ours has one owner fewer, and the reclaim is asked for exactly when that was the last one; a
    parked (0) or pinned (negative) block stays as it is. On NULL or on an address that the registry doesn't know it changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    If false: a block is reclaimed under an owner, is never reclaimed, or its lock is never given back; or a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem drop_does (fits : Fits h p) (log : Trace) :
    Ends .arc (onOurs dropped h p) p (alone h) (.int 0) (run EmittedArc.«tracked_drop» [.int p] h p log) :=
  for_any_address fits (fun some' known body => drop_takes_one fits some' known body log) fun other => drop_leaves_others fits other log

/-! ### `osp_retain` -/

/-- `retain_does` for a block of ours. -/
private theorem retain_adds_one (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .arc (retained h) p (alone h) (.int 0) (run EmittedArc.«osp_retain» [.int p] h p log) := by
  asks_about fits some' 9
  all_goals
    rw [known, Bool.not_true, if_neg Bool.false_ne_true]
    obtain ⟨after, ran⟩ := hold_adds fits _
    refine .on (jumps (by step_all [to_count fits body rfl rfl, calls rfl ran]) rfl) ?_
    leaves_nothing (retained h)

/-- `retain_does` for any other address. -/
private theorem retain_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«osp_retain» [.int p] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 9
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-- `osp_retain` on any address. A block of ours has one owner more; the largest count pins it for good, and a parked or pinned one stays as
    it is. On NULL or on an address that the registry doesn't know it changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    If false: a new owner isn't counted, so the block is reclaimed under it, or a reclaimed block comes back; or a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem retain_does (fits : Fits h p) (log : Trace) :
    Ends .arc (onOurs retained h p) p (alone h) (.int 0) (run EmittedArc.«osp_retain» [.int p] h p log) :=
  for_any_address fits (fun some' known body => retain_adds_one fits some' known body log) fun other => retain_leaves_others fits other log

/-! ### `osp_retain_body` -/

/-- `retain_body_does` for a body. -/
private theorem retain_body_adds_one (fits : Fits h p) (body : p = h.base + 16) (log : Trace) :
    Ends .arc (retained h) p (alone h) (.int 0) (run EmittedArc.«osp_retain_body» [.int p] h p log) := by
  refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
  rw [real_address (body ▸ Nat.succ_pos _) fits, if_neg Bool.false_ne_true]
  refine takes_lock 4 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  exact gives_back (h := retained h) (fun log => (hold_adds fits log).elim fun _ ran =>
    ⟨_, by step_all [to_count fits body rfl rfl, calls rfl ran, loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => rfl) rfl

/-- `retain_body_does` for NULL. -/
private theorem retain_body_null (log : Trace) : Ends .arc h 0 (alone h) (.int 0) (run EmittedArc.«osp_retain_body» [.int 0] h 0 log) :=
  .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))

/-- `osp_retain_body`, which doesn't ask the registry, does on a body what `osp_retain` does, and nothing on NULL.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    Given body: src/toolchain/compiler/runtime/list_runtime.c#prepend_covered (it and the other callers in the list runtime hand it nodes that `alloc_node` made)
    If false: a new owner isn't counted, or the count is changed without the lock, or a program that copies an absent value crashes. -/
theorem retain_body_does (fits : Fits h p) (body : p = 0 ∨ p = h.base + 16) (log : Trace) :
    Ends .arc (if p = 0 then h else retained h) p (alone h) (.int 0) (run EmittedArc.«osp_retain_body» [.int p] h p log) := by
  by_cases null : p = 0
  · rw [if_pos null]; subst null; exact retain_body_null log
  · rw [if_neg null]; exact retain_body_adds_one fits (body.resolve_left null) log

/-! ### `osp_mem_sole_owner` -/

/-- `osp_mem_sole_owner` says yes exactly when the block has one owner and the layout asked for, and changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    Given body: src/toolchain/compiler/runtime/list_trie.h#solely_owned (it and the other callers in the list and map runtime hand it blocks that they allocated)
    Given word: src/toolchain/compiler/runtime/memory_tracked_heap.h#osp_mem_sole_owner (the layout is an `int64_t`)
    If false: a value that somebody else still reads is changed in place. -/
theorem sole_owner_says (fits : Fits h p) (body : p = h.base + 16) {layout : Int} (word : IsInt layout) (log : Trace) :
    Ends .arc h p (alone h) (flag (decide (h.count = 1 ∧ h.layout = layout))) (run EmittedArc.«osp_mem_sole_owner» [.int p, .int layout] h p log) := by
  refine takes_lock 6 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  refine .on (forks (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl rfl) ?_
  rw [count_is fits 1 (by kernel_rfl)]
  by_cases one : h.count = 1
  · rw [decide_eq_true one, if_pos rfl]
    refine .on (jumps (by step_all [to_layout fits body rfl rfl, loads rfl (load_layout fits), flag_widens _]) rfl) ?_
    rw [words_equal fits.layout word, show decide (h.count = 1 ∧ h.layout = layout) = decide (h.layout = layout) from
      decide_eq_decide.mpr ⟨And.right, And.intro one⟩]
    exact gives_back (h := h) (fun _ => ⟨_, by step_all [loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => by step_all []) rfl
  · rw [decide_eq_false one, if_neg Bool.false_ne_true, decide_eq_false fun both : _ ∧ _ => one both.1]
    exact gives_back (h := h) (fun _ => ⟨_, by step_all [loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => by step_all []) rfl

/-! ### `osp_mem_set_layout` -/

/-- `set_layout_does` for a block of ours. -/
private theorem set_layout_writes (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16)
    {layout : Int} (word : IsInt layout) (log : Trace) :
    Ends .arc (laidOut h layout) p (alone h) (.int 0) (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p log) := by
  asks_about fits some' 10
  all_goals
    rw [known, Bool.not_true, if_neg Bool.false_ne_true, laidOut]
    refine .on (turns (by step_all [to_layout fits body rfl rfl, masked_word 8 word (by decide)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [words_equal (nat_is_int (Nat.lt_trans (Nat.mod_lt _ (by decide)) (by decide))) (by decide)]
    by_cases string : bitsOf layout % 2 ^ 8 = 7
    · rw [decide_eq_true (show ((bitsOf layout % 2 ^ 8 : Nat) : Int) = 7 from congrArg Nat.cast string), if_pos rfl]
      refine .on (turns (by step_all [loads rfl load_nul]) rfl rfl rfl rfl rfl rfl) ?_
      rw [eq_decides, show asSigned (Ty.int 8).bits 0 = 0 by kernel_rfl, show asSigned (Ty.int 8).bits h.mark = asSigned 8 h.mark from rfl]
      by_cases unmarked : asSigned 8 h.mark = 0
      · rw [decide_eq_true unmarked, if_pos rfl, if_pos ⟨string, unmarked⟩]
        refine .on (jumps (by step_all [stores rfl rfl (store_nul 1)]) rfl) ?_
        refine .on (jumps (by step_all [stores rfl rfl (store_layout (fits.marked 1) layout)]) rfl) ?_
        leaves_nothing { h with mark := 1, layout }
      · rw [decide_eq_false unmarked, if_neg Bool.false_ne_true, if_neg fun both : _ ∧ _ => unmarked both.2]
        refine .on (jumps (by step_all [stores rfl rfl (store_layout fits layout)]) rfl) ?_
        leaves_nothing { h with layout }
    · rw [decide_eq_false fun same : ((bitsOf layout % 2 ^ 8 : Nat) : Int) = 7 => string (Int.natCast_inj.mp same), if_neg Bool.false_ne_true, if_neg fun both : _ ∧ _ => string both.1]
      refine .on (jumps (by step_all [stores rfl rfl (store_layout fits layout)]) rfl) ?_
      leaves_nothing { h with layout }

/-- `set_layout_does` for any other address. -/
private theorem set_layout_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (layout : Int) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 10
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-- `osp_mem_set_layout` on any address. A block of ours gets the layout and nothing else of it changes; a string's layout also sets the mark
    that a string may hold a NUL. On NULL or on an address that the registry doesn't know it changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    Given word: src/toolchain/compiler/runtime/memory_tracked_heap.h#osp_mem_set_layout (the layout is an `int64_t`)
    If false: the reclaim follows words that are no pointers, or a string with a NUL is compared as if it ended there; or a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem set_layout_does (fits : Fits h p) {layout : Int} (word : IsInt layout) (log : Trace) :
    Ends .arc (onOurs (laidOut · layout) h p) p (alone h) (.int 0) (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p log) :=
  for_any_address fits (fun some' known body => set_layout_writes fits some' known body word log) fun other => set_layout_leaves_others fits other layout log

/-! ### One call after another -/

private theorem still_fits (fits : Fits h p) (what : Call) : Fits (onOurs what.leaves h p) p := by
  unfold onOurs
  split
  · cases what
    · exact fits.counts (oneMore_fits fits)
    · exact { fits.counts (oneLess_fits fits) with }
  · exact fits

private theorem one_call (what : Call) (fits : Fits h p) (log : Trace) :
    Ends .arc (onOurs what.leaves h p) p (alone h) (.int 0) (run what.function [.int p] h p log) := by
  cases what with
  | retain => exact retain_does fits log
  | drop => exact drop_does fits log

private theorem same_answer (what : Call) (h : Heap) (p : Nat) : isOurs (what.leaves h) p = isOurs h p := by cases what <;> rfl

private theorem same_place (what : Call) (h : Heap) : (what.leaves h).far = h.far ∧ alone (what.leaves h) = alone h := by cases what <;> exact ⟨rfl, rfl⟩

private theorem in_turn (trace : List Call) : ∀ {h : Heap}, Fits h p → ∀ log,
    ∃ log', calls h.far p trace (state .arc h p (alone h) log) = .ok ((), state .arc (onOurs (after trace) h p) p (alone h) log') := by
  induction trace with
  | nil => intro h _ log; exact ⟨log, by rw [onOurs]; split <;> rfl⟩
  | cons what rest next =>
    intro h fits log
    obtain ⟨left, ran⟩ := one_call what fits log
    obtain ⟨last, on⟩ := next (still_fits fits what) left
    refine ⟨last, ?_⟩
    show (do let _ ← call h.far p what.function [.int p]; calls h.far p rest : M Unit) _ = _
    dsimp only [Bind.bind]
    rw [show call h.far p what.function [.int p] (state .arc h p (alone h) log) = _ from ran]
    show calls h.far p rest (state .arc (onOurs what.leaves h p) p (alone h) left) = _
    have place : (onOurs what.leaves h p).far = h.far ∧ alone (onOurs what.leaves h p) = alone h := by
      unfold onOurs; split
      · exact same_place what h
      · exact ⟨rfl, rfl⟩
    rw [place.1, place.2] at on
    rw [on]
    congr 3
    unfold onOurs
    cases mine : isOurs h p with
    | true => rw [if_pos rfl, same_answer, mine]; rfl
    | false => rw [if_neg Bool.false_ne_true, mine]; rfl

private theorem stays (trace : List Call) {h : Heap} (nobody : ¬0 < h.count) : after trace h = h := by
  have more : retained h = h := by
    rw [retained, oneMore, if_neg fun top : h.count = 2147483647 => nobody (top ▸ by decide), if_neg nobody]
  have less : dropped h = h := by
    rw [dropped, oneLess, if_neg nobody, if_neg fun one : h.count = 1 => nobody (one ▸ by decide)]
  induction trace with
  | nil => rfl
  | cons what rest next => cases what <;> simp only [after, Call.leaves, more, less, next]

private theorem owners_say (trace : List Call) : ∀ {h : Heap}, after trace h = lifetime trace h := by
  induction trace with
  | nil =>
    intro h
    rw [lifetime, owners, Int.add_zero]
    split <;> rfl
  | cons what rest next =>
    intro h
    by_cases some' : 0 < h.count
    · rw [lifetime, if_pos some']
      cases what with
      | retain =>
        show after rest (retained h) = _
        by_cases top : h.count = 2147483647
        · rw [stays rest (show ¬0 < (retained h).count by rw [retained]; show ¬0 < oneMore h.count; rw [oneMore, if_pos top]; decide),
            owners, if_pos top, retained, oneMore, if_pos top, Int.add_zero]
        · have grown : oneMore h.count = h.count + 1 := by rw [oneMore, if_neg top, if_pos some']
          rw [next, lifetime, retained, grown, owners, if_neg top]
          show (if 0 < h.count + 1 then _ else _) = _
          rw [if_pos (Int.lt_trans some' (Int.lt_succ _))]
      | drop =>
        show after rest (dropped h) = _
        have fewer : oneLess h.count = h.count - 1 := by rw [oneLess, if_pos some']
        by_cases last : h.count = 1
        · rw [stays rest (show ¬0 < (dropped h).count by show ¬0 < oneLess h.count; rw [fewer, last]; decide),
            owners, if_pos last, dropped, fewer, if_pos last, last]; rfl
        · rw [next, lifetime, dropped, fewer, if_neg last, owners, if_neg last]
          show (if 0 < h.count - 1 then _ else _) = _
          have more : (1 : Int) < h.count := Int.lt_iff_le_and_ne.mpr ⟨some', Ne.symm last⟩
          rw [if_pos (Int.sub_pos_of_lt more)]
    · rw [stays _ some', lifetime, if_neg some']

/-- What becomes of a block under any retains and releases, in any order, on any address. While the block has owners, its count is their
    number. The release by the last one asks for its reclaim, and no call after that asks again or brings it back. One owner more than the
    count can hold pins it for good. A block that begins parked or pinned stays so, and an address that is no block of ours changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (what `Fits` lists: C types, the first page, and that
    `arc_insert` enters only bodies; addresses below 2^20 name globals here)
    If false: a block is reclaimed while somebody still owns it, or twice, or it leaks; or a value that lives as long as the program is
    reclaimed. -/
theorem lives_until_the_last_release (trace : List Call) (fits : Fits h p) (log : Trace) :
    ∃ log', calls h.far p trace (state .arc h p (alone h) log) = .ok ((), state .arc (onOurs (lifetime trace) h p) p (alone h) log') := by
  have ran := in_turn trace fits log
  rwa [show after trace = lifetime trace from funext fun _ => owners_say trace] at ran

end EmittedArcRuntime
