/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] [FAILURE-EXPLICIT] What one call of the ownership runtime does to a block, as it ships: `tracked_drop`
   (`osp_ownership_free`, `osp_release`), `osp_retain`, `osp_retain_body`, `osp_ownership_share`, `osp_mem_snapshot_hold` and `arc_request`.
   `EmittedOwnRt` is generated on every run by `scripts/proof/ownership-runtime-ir-lean.sh` from
   `src/toolchain/compiler/runtime/memory_ownership.c`, compiled as the release archives are, inlining on.

   Every theorem holds for any address, any count that fits the header's word, any layout word, any registry word, and with
   or without a second thread (`TrackedHeap.lean` holds the memory). A run that touches the heap without the lock once a
   second thread has existed, takes it twice or doesn't give it back ends in a fault or another state, so each theorem also
   says that the lock is taken before anything is touched, and given back.

   NOT COVERED: what the lock, the reclaim, the allocator and `arc_holds_far` do inside (stand-ins, named in `EmittedOwnershipSteps.lean`),
   what happens when two threads run at once, and memory that was freed: the stand-in for the reclaim counts and frees nothing.
   The Linux and Windows archives are built with this clang and the macOS ones with Apple's: nothing here is about those. -/
import EmittedOwnershipSteps
namespace EmittedOwnershipRuntime
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Steps EmittedOwnershipHeap EmittedOwnershipSteps

variable {h : Heap} {p : Nat}

/-- The way out of a function that answers nothing, from the heap `heap`. -/
local macro "leaves_nothing " heap:term : tactic => `(tactic|
  exact gives_back (h := $heap) (fun _ => ⟨_, by step_all [loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => rfl) rfl)

/-- The way in, up to the registry's answer: NULL is refused, the lock is taken, the registry is asked. -/
local macro "asks_about " fits:term:max ppSpace some':term:max : tactic => `(tactic| (
  refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
  rw [real_address $some' $fits, if_neg Bool.false_ne_true]
  refine takes_lock 13 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  asks_registry $fits))

/-- The whole run when the registry says no, or the address is NULL. -/
local macro "leaves_others " fits:term:max ppSpace other:term:max : tactic => `(tactic| (
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about $fits (Nat.pos_of_ne_zero null)
    all_goals
      rw [($other).resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h))

/-- From the registry's yes on. -/
local macro "is_ours " known:term:max : tactic => `(tactic| rw [($known : _ = true), Bool.not_true, if_neg Bool.false_ne_true])

/-- The block that stores the count `count`, and the way out behind it. -/
local macro "stores_count " fits:term:max ppSpace count:term:max : tactic => `(tactic| (
  refine .on (jumps (by step_all [stores rfl rfl (store_count $fits $count)]) rfl) ?_
  leaves_nothing { h with count := $count }))

/-- The block that keeps `h` for good, and the way out behind it. -/
local macro "keeps_it " fits:term:max : tactic => `(tactic| (
  refine .on (jumps (by step_all [stores rfl rfl (store_count $fits 3), loads rfl load_kept, kept_counted _, stores rfl rfl (store_kept _)]) rfl) ?_
  leaves_nothing (keptForGood h)))

/-- The switch that gives a handle one sharer more, the store behind it and the way out. -/
local macro "one_sharer_more " fits:term:max ppSpace owned:term:max : tactic => `(tactic| (
  rw [moreSharers]
  by_cases one : h.count = 1
  · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_pos one]; rfl))) ?_
    rw [if_pos one]
    stores_count $fits 17
  · rw [if_neg one, oneMore]
    by_cases last : h.count = 2147483647
    · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_pos last]; rfl))) ?_
      rw [if_pos last]
      refine .on (jumps (by step_all []) rfl) ?_
      stores_count $fits (-1)
    · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_neg last]; rfl))) ?_
      rw [if_neg last]
      refine .on (jumps (by step_all [up_exactly $owned $fits last]) rfl) ?_
      stores_count $fits (h.count + 1)))

/-! ### `tracked_drop` -/

/-- `osp_ownership_free` on a block of ours: the one owner's free asks for the reclaim, a moving block passes to the version that took it, a
    handle loses one sharer, and a kept, parked or pinned block stays as it is.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `free_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: a block is reclaimed under the version that took it or under a sharer, or it leaks. -/
theorem free_lets_go (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (freed h) p (alone h) (.int 0) (run EmittedOwnRt.«tracked_drop» [.int p] h p log) := by
  asks_about fits some'
  all_goals
    is_ours known
    refine .on (turns (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [owned_says fits, freed]
    by_cases owned : 0 < h.count
    · rw [decide_eq_true owned, if_pos rfl]
      by_cases one : h.count = 1
      · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_pos one]; rfl))) ?_
        rw [if_pos one]
        refine .on (jumps (by step_all [calls rfl (reclaims fits body one _)]) rfl) ?_
        leaves_nothing { h with handed := h.handed + 1 }
      · rw [if_neg one]
        by_cases moving : h.count = 2
        · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_pos moving]; rfl))) ?_
          rw [if_pos (.inl moving)]
          stores_count fits 1
        · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_neg moving]; rfl))) ?_
          refine .on (turns (by step_all [same_sign owned fits]) rfl rfl rfl rfl rfl rfl) ?_
          rw [count_above_unsigned owned fits]
          by_cases handle : 16 < h.count
          · rw [decide_eq_true handle, if_pos rfl]
            refine .on (jumps (by step_all [down owned fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
            rw [count_is fits 17 (by kernel_rfl)]
            by_cases first : h.count = 17
            · rw [decide_eq_true first, if_pos rfl, if_pos (.inr first)]
              leaves_nothing { h with count := 1 }
            · rw [decide_eq_false first, if_neg Bool.false_ne_true, if_neg fun either => either.elim moving first, if_pos handle]
              leaves_nothing { h with count := h.count - 1 }
          · rw [decide_eq_false handle, if_neg Bool.false_ne_true, if_neg fun either => either.elim moving fun first => handle (first ▸ by decide),
              if_neg handle]
            leaves_nothing h
    · rw [decide_eq_false owned, if_neg Bool.false_ne_true, if_neg fun one : h.count = 1 => owned (one ▸ by decide),
        if_neg fun either => either.elim (fun two => owned (two ▸ by decide)) fun first => owned (first ▸ by decide),
        if_neg fun handle : 16 < h.count => owned (Int.lt_trans (by decide) handle)]
      leaves_nothing h

/-- `osp_ownership_free` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (it asks; for a block of ours see `free_lets_go`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem free_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .ownership h p (alone h) (.int 0) (run EmittedOwnRt.«tracked_drop» [.int p] h p log) := by
  leaves_others fits other

/-! ### `osp_retain` and `osp_retain_body` -/

/-- What both do once they have the block's header. -/
local macro "takes_it " fits:term:max ppSpace body:term:max ppSpace steps:term:max : tactic => `(tactic| (
  refine .on (turns $steps rfl rfl rfl rfl rfl rfl) ?_
  rw [count_below $fits 1 (by kernel_rfl), taken]
  by_cases nobody : h.count < 1
  · rw [decide_eq_true nobody, if_pos rfl, if_pos nobody]
    refine .on (jumps (by step_all []) ((switches rfl).trans (by
      rw [if_neg fun one => Int.not_lt.mpr (Int.le_of_eq one.symm) nobody, if_neg fun two => absurd (two ▸ nobody) (by decide)]; rfl))) ?_
    leaves_nothing h
  · have owned : 0 < h.count := Int.not_lt.mp nobody
    rw [decide_eq_false nobody, if_neg Bool.false_ne_true, if_neg nobody]
    refine .on (turns (by
      step_all [
        to_layout $fits $body rfl rfl, loads rfl (load_layout $fits), masked_word 8 ($fits).layout (by decide), subtype_bits ($fits).layout]) rfl rfl rfl rfl rfl rfl) ?_
    rw [no_handle]
    cases handle : isHandle h.layout with
    | true =>
      rw [Bool.not_true, if_neg Bool.false_ne_true, if_pos rfl]
      one_sharer_more $fits owned
    | false =>
      rw [Bool.not_false, if_pos rfl, if_neg Bool.false_ne_true]
      by_cases one : h.count = 1
      · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_pos one]; rfl))) ?_
        rw [if_pos one]
        stores_count $fits 2
      · rw [if_neg one]
        by_cases moving : h.count = 2
        · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_pos moving]; rfl))) ?_
          rw [if_pos moving]
          keeps_it $fits
        · refine .on (jumps (by step_all []) ((switches rfl).trans (by rw [if_neg one, if_neg moving]; rfl))) ?_
          rw [if_neg moving]
          leaves_nothing h))

/-- `osp_retain` on a block of ours: an owned block starts moving to the new version, and one that already moves is kept to the end of the
    run, because no one could tell whose free is the last. A handle gets one sharer more. A parked or pinned block stays as it is.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_ownership.c#osp_retain (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `retain_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: the source's free takes the block from under the new version, or two versions free it. -/
theorem retain_takes (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (taken h) p (alone h) (.int 0) (run EmittedOwnRt.«osp_retain» [.int p] h p log) := by
  asks_about fits some'
  all_goals
    is_ours known
    takes_it fits body (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)])

/-- `osp_retain` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_ownership.c#osp_retain (it asks; for a block of ours see `retain_takes`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem retain_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .ownership h p (alone h) (.int 0) (run EmittedOwnRt.«osp_retain» [.int p] h p log) := by
  leaves_others fits other

/-- `osp_retain_body`, which doesn't ask the registry: on a body it does what `osp_retain` does.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given body: src/toolchain/compiler/runtime/list_runtime.c#prepend_covered (it and the other callers in the list runtime hand it nodes that `alloc_node` made)
    If false: a list's node is freed under the new version of the list, or its count is changed without the lock. -/
theorem retain_body_takes (fits : Fits h p) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (taken h) p (alone h) (.int 0) (run EmittedOwnRt.«osp_retain_body» [.int p] h p log) := by
  refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
  rw [real_address (body ▸ Nat.succ_pos _) fits, if_neg Bool.false_ne_true]
  refine takes_lock 13 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  takes_it fits body (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)])

/-- `osp_retain_body` on NULL reads and changes nothing.
    If false: a program that copies an absent value crashes. -/
theorem retain_body_null (log : Trace) : Ends .ownership h 0 (alone h) (.int 0) (run EmittedOwnRt.«osp_retain_body» [.int 0] h 0 log) :=
  .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))

/-! ### `osp_ownership_share` -/

/-- `osp_ownership_share` on a block of ours: a handle gets one sharer more. Any other block is one that the compiler should have refused, so it
    is kept to the end of the run. A parked or pinned block stays as it is.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_ownership.c#osp_ownership_share (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `share_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: a fiber or a channel is freed under a sharer, or a block with two owners is freed twice. -/
theorem share_adds_sharer (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (shared h) p (alone h) (.int 0) (run EmittedOwnRt.«osp_ownership_share» [.int p] h p log) := by
  asks_about fits some'
  all_goals
    is_ours known
    refine .on (turns (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [count_below fits 1 (by kernel_rfl), shared]
    by_cases nobody : h.count < 1
    · rw [decide_eq_true nobody, if_pos rfl, if_pos nobody]
      leaves_nothing h
    · have owned : 0 < h.count := Int.not_lt.mp nobody
      rw [decide_eq_false nobody, if_neg Bool.false_ne_true, if_neg nobody]
      refine .on (turns (by
        step_all [
          to_layout fits body rfl rfl, loads rfl (load_layout fits), masked_word 8 fits.layout (by decide), subtype_bits fits.layout]) rfl rfl rfl rfl rfl rfl) ?_
      rw [no_handle]
      cases handle : isHandle h.layout with
      | true =>
        rw [Bool.not_true, if_neg Bool.false_ne_true, if_pos rfl]
        one_sharer_more fits owned
      | false =>
        rw [Bool.not_false, if_pos rfl, if_neg Bool.false_ne_true]
        refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
        rw [count_is fits 3 (by kernel_rfl)]
        by_cases already : h.count = 3
        · rw [decide_eq_true already, if_pos rfl, if_pos already]
          leaves_nothing h
        · rw [decide_eq_false already, if_neg Bool.false_ne_true, if_neg already]
          keeps_it fits

/-- `osp_ownership_share` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_ownership.c#osp_ownership_share (it asks; for a block of ours see `share_adds_sharer`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem share_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .ownership h p (alone h) (.int 0) (run EmittedOwnRt.«osp_ownership_share» [.int p] h p log) := by
  leaves_others fits other

/-! ### `osp_mem_snapshot_hold` -/

/-- `osp_mem_snapshot_hold` on a block of ours: an owned block gets its first sharer whatever its layout, one with sharers gets one more, and
    any other that is neither parked nor pinned is kept to the end of the run.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_ownership.c#osp_mem_snapshot_hold (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `hold_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: a handler environment is freed under the fiber that inherited it. -/
theorem hold_adds_sharer (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .ownership (held h) p (alone h) (.int 0) (run EmittedOwnRt.«osp_mem_snapshot_hold» [.int p] h p log) := by
  asks_about fits some'
  all_goals
    is_ours known
    refine .on (turns (by step_all [to_count fits body rfl rfl, loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [count_is fits 1 (by kernel_rfl), held]
    by_cases one : h.count = 1
    · rw [decide_eq_true one, if_pos rfl, if_pos one]
      stores_count fits 17
    · rw [decide_eq_false one, if_neg Bool.false_ne_true, if_neg one]
      refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
      rw [count_above fits 16 (by kernel_rfl)]
      by_cases sharers : 16 < h.count
      · rw [decide_eq_true sharers, if_pos rfl, if_pos sharers, oneMore]
        refine .on (jumps (by step_all [up (Int.lt_trans (by decide) sharers) fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
        rw [count_is fits 2147483647 (by kernel_rfl)]
        by_cases last : h.count = 2147483647
        · rw [decide_eq_true last, if_pos rfl, if_pos last]
          leaves_nothing { h with count := -1 }
        · rw [decide_eq_false last, if_neg Bool.false_ne_true, if_neg last, if_neg last]
          leaves_nothing { h with count := h.count + 1 }
      · rw [decide_eq_false sharers, if_neg Bool.false_ne_true, if_neg sharers]
        refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
        rw [count_below fits 1 (by kernel_rfl), count_is fits 3 (by kernel_rfl), ← Bool.decide_or]
        by_cases stays : h.count < 1 ∨ h.count = 3
        · rw [decide_eq_true stays, if_pos rfl, if_pos stays]
          leaves_nothing h
        · rw [decide_eq_false stays, if_neg Bool.false_ne_true, if_neg stays]
          keeps_it fits

/-- `osp_mem_snapshot_hold` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_ownership.c#osp_mem_snapshot_hold (it asks; for a block of ours see `hold_adds_sharer`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem hold_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .ownership h p (alone h) (.int 0) (run EmittedOwnRt.«osp_mem_snapshot_hold» [.int p] h p log) := by
  leaves_others fits other

/-! ### `arc_request` -/

/-- The way out of a function that hands on the word it was given, from the heap `heap`. -/
local macro "hands_back " heap:term : tactic => `(tactic| (
  refine .on (forks_with (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl) ?_
  show Ends .ownership $heap p (alone h) _ (if alone h then _ else _)
  cases single : alone h with
  | true => exact .on (answers (by step_all []) rfl) (.now rfl rfl)
  | false => exact .on (jumps (by step_all [calls rfl (unlocks _)]) rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))))

/-- `arc_request` answers what the allocator answers about the size and the layout that were asked for, and asks it once. A size over 32 bits is
    refused, and so is a string without room for its last byte; a negative size asks for nothing.
    Given size': src/toolchain/compiler/runtime/memory_tracked_heap.h#arc_request (the size is an `int64_t`)
    Given word: src/toolchain/compiler/runtime/memory_tracked_heap.h#arc_request (the layout is an `int64_t`)
    If false: a block is smaller than its header says, or a string is written past its end. -/
theorem request_answers (allocates : Allocator) {size layout : Int} (size' : IsInt size) (word : IsInt layout) (zero : Int) (log : Trace) :
    Ends .ownership (requested allocates h size layout zero).2 p (alone h) (.int (requested allocates h size layout zero).1)
      (call allocates h.far p EmittedOwnRt.«arc_request» [.int size, .int layout, .int zero] (state .ownership h p (alone h) log)) := by
  refine .on (forks_with (by step_all [masked_word 8 word (by decide)]) rfl rfl rfl rfl rfl rfl rfl) ?_
  rw [word_less size' (by decide), words_equal (nat_is_int (Nat.lt_trans (Nat.mod_lt _ (by decide)) (by decide))) (by decide), requested,
    show decide (((bitsOf layout % 2 ^ 8 : Nat) : Int) = 7) = decide (bitsOf layout % 2 ^ 8 = 7) from decide_eq_decide.mpr ⟨Int.natCast_inj.mp, congrArg Nat.cast⟩,
    ← Bool.decide_and]
  by_cases empty : size < 1 ∧ bitsOf layout % 2 ^ 8 = 7
  · rw [decide_eq_true empty, if_pos rfl, if_pos empty]
    exact .on (answers (by step_all []) rfl) (.now rfl rfl)
  · rw [decide_eq_false empty, if_neg Bool.false_ne_true, if_neg empty]
    refine takes_lock 8 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
    refine .on (forks_with (by step_all []) rfl rfl rfl rfl rfl rfl rfl) ?_
    rw [word_less (by decide) size']
    by_cases huge : 4294967295 < size
    · rw [decide_eq_true huge, if_pos rfl, if_pos huge]
      hands_back h
    · rw [decide_eq_false huge, if_neg Bool.false_ne_true, if_neg huge]
      refine .on (jumps (by step_all [at_least_zero size', calls rfl (allocated _ _ _ _)]) rfl) ?_
      hands_back { h with handed := h.handed + 1 }

end EmittedOwnershipRuntime
