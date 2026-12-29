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

/-- `osp_release` on a block of ours: one owner fewer, and the reclaim is asked for exactly when that was the last one. A parked
    (0) or pinned (negative) block stays as it is.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `drop_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: a block is reclaimed under an owner, is never reclaimed, or its lock is never given back. -/
theorem drop_takes_one (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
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

/-- `osp_release` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (it asks; for a block of ours see `drop_takes_one`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem drop_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«tracked_drop» [.int p] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 9
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-! ### `osp_retain` -/

/-- `osp_retain` on a block of ours: one owner more. The largest count pins the block for good, and a parked or pinned one
    stays as it is.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_arc.c#osp_retain (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `retain_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    If false: a new owner isn't counted, so the block is reclaimed under it, or a reclaimed block comes back. -/
theorem retain_adds_one (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (log : Trace) :
    Ends .arc (retained h) p (alone h) (.int 0) (run EmittedArc.«osp_retain» [.int p] h p log) := by
  asks_about fits some' 9
  all_goals
    rw [known, Bool.not_true, if_neg Bool.false_ne_true]
    obtain ⟨after, ran⟩ := hold_adds fits _
    refine .on (jumps (by step_all [to_count fits body rfl rfl, calls rfl ran]) rfl) ?_
    leaves_nothing (retained h)

/-- `osp_retain` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_arc.c#osp_retain (it asks; for a block of ours see `retain_adds_one`)
    If false: a literal or a foreign pointer has its bytes changed as if it had a header. -/
theorem retain_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«osp_retain» [.int p] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 9
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-! ### `osp_retain_body` -/

/-- `osp_retain_body`, which doesn't ask the registry: on a body it does what `osp_retain` does.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given body: src/toolchain/compiler/runtime/list_runtime.c#prepend_covered (it and the other callers in the list runtime hand it nodes that `alloc_node` made)
    If false: a new owner isn't counted, or the count is changed without the lock. -/
theorem retain_body_adds_one (fits : Fits h p) (body : p = h.base + 16) (log : Trace) :
    Ends .arc (retained h) p (alone h) (.int 0) (run EmittedArc.«osp_retain_body» [.int p] h p log) := by
  refine .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) ?_
  rw [real_address (body ▸ Nat.succ_pos _) fits, if_neg Bool.false_ne_true]
  refine takes_lock 4 (by step_all [loads rfl load_threads]) rfl rfl rfl rfl rfl rfl rfl rfl rfl fun log j => ?_
  exact gives_back (h := retained h) (fun log => (hold_adds fits log).elim fun _ ran =>
    ⟨_, by step_all [to_count fits body rfl rfl, calls rfl ran, loads rfl load_threads]⟩) rfl rfl rfl rfl rfl rfl rfl rfl rfl (fun _ => rfl) rfl

/-- `osp_retain_body` on NULL reads and changes nothing.
    If false: a program that copies an absent value crashes. -/
theorem retain_body_null (log : Trace) : Ends .arc h 0 (alone h) (.int 0) (run EmittedArc.«osp_retain_body» [.int 0] h 0 log) :=
  .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))

/-! ### `osp_mem_sole_owner` -/

/-- `osp_mem_sole_owner` says yes exactly when the block has one owner and the layout asked for, and changes nothing.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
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

/-- `osp_mem_set_layout` on a block of ours writes the layout and nothing else of the block. A string's layout also sets the
    mark that a string may hold a NUL.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#osp_mem_set_layout (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `set_layout_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given word: src/toolchain/compiler/runtime/memory_tracked_heap.h#osp_mem_set_layout (the layout is an `int64_t`)
    If false: the reclaim follows words that are no pointers, or a string with a NUL is compared as if it ended there. -/
theorem set_layout_writes (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16)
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

/-- `osp_mem_set_layout` on NULL or on an address that the registry doesn't know changes nothing and gives the lock back.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given other: src/toolchain/compiler/runtime/memory_tracked_heap.h#osp_mem_set_layout (it asks; for a block of ours see `set_layout_writes`)
    If false: 8 bytes before a foreign pointer are overwritten. -/
theorem set_layout_leaves_others (fits : Fits h p) (other : p = 0 ∨ knows h p = false) (layout : Int) (log : Trace) :
    Ends .arc h p (alone h) (.int 0) (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p log) := by
  by_cases null : p = 0
  · subst null
    exact .on (turns (by step_all []) rfl rfl rfl rfl rfl rfl) (.on (answers (by step_all []) rfl) (.now rfl rfl))
  · asks_about fits (Nat.pos_of_ne_zero null) 10
    all_goals
      rw [other.resolve_left null, Bool.not_false, if_pos rfl]
      leaves_nothing h

/-! ### One call after another -/

/-- The heap after those calls. -/
def after : List Call → Heap → Heap
  | [], h => h
  | .retain :: rest, h => after rest (retained h)
  | .drop :: rest, h => after rest (dropped h)

private theorem then_rest {far : Int} {index : Nat} {rest : List Call} {st next : St} {v : Val}
    (ran : call far p index [.int p] st = .ok (v, next)) :
    (do let _ ← call far p index [.int p]; calls far p rest : M Unit) st = calls far p rest next := by
  dsimp only [Bind.bind]
  rw [ran]

/-- Retains and releases of one block, any number in any order: each finds what the one before it left. -/
theorem calls_in_turn (trace : List Call) : ∀ {h : Heap}, Fits h p → 0 < p → knows h p = true → p = h.base + 16 → ∀ log,
    ∃ log', calls h.far p trace (state .arc h p (alone h) log) = .ok ((), state .arc (after trace h) p (alone h) log') := by
  induction trace with
  | nil => exact fun _ _ _ _ log => ⟨log, rfl⟩
  | cons what rest next =>
    intro h fits some' known body log
    cases what with
    | retain =>
      obtain ⟨log, ran⟩ := retain_adds_one fits some' known body log
      obtain ⟨log, on⟩ := next (h := retained h) (fits.counts (oneMore_fits fits)) some' known body log
      exact ⟨log, (then_rest ran).trans on⟩
    | drop =>
      obtain ⟨log, ran⟩ := drop_takes_one fits some' known body log
      obtain ⟨log, on⟩ := next (h := dropped h) { fits.counts (oneLess_fits fits) with } some' known body log
      exact ⟨log, (then_rest ran).trans on⟩

private theorem stays (trace : List Call) {h : Heap} (nobody : h.count ≤ 0) : after trace h = h := by
  have none' : ¬0 < h.count := Int.not_lt.mpr nobody
  have more : retained h = h := by
    rw [retained, oneMore, if_neg fun top : h.count = 2147483647 => none' (top ▸ by decide), if_neg none']
  have less : dropped h = h := by
    rw [dropped, oneLess, if_neg none', if_neg fun one : h.count = 1 => none' (one ▸ by decide)]
  induction trace with
  | nil => rfl
  | cons what rest next => cases what <;> simp only [after, more, less, next]

/-- A block that is parked (0) or pinned (negative) stays so whatever is called on it, and its reclaim isn't asked for.
    After the real reclaim the memory may be gone, and a call on it is undefined in C: this says what the compiled functions
    do while the header can still be read.
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given some': src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks; for any other address see `drop_leaves_others`)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given nobody: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (it asks; for an owned block see `every_trace`)
    If false: a value that lives as long as the program is reclaimed, or a block is reclaimed twice. -/
theorem nobody_brings_it_back (trace : List Call) (fits : Fits h p) (some' : 0 < p) (known : knows h p = true) (body : p = h.base + 16)
    (nobody : h.count ≤ 0) (log : Trace) :
    ∃ log', calls h.far p trace (state .arc h p (alone h) log) = .ok ((), state .arc h p (alone h) log') := by
  have ran := calls_in_turn trace fits some' known body log
  rwa [stays trace nobody] at ran

/-- `ByOwners k trace j`: from `k` owners, only an owner calls, each `retain` adds an owner and each `drop`
    is by one that is left, and `j` remain. Fewer than `2 ^ 31` ever own it: one more makes it immortal. -/
inductive ByOwners : Nat → List Call → Nat → Prop
  | done (k : Nat) : ByOwners k [] k
  | retain {k j : Nat} {rest : List Call} (fits : k + 2 < 2 ^ 31) :
      ByOwners (k + 2) rest j → ByOwners (k + 1) (.retain :: rest) j
  | drop {k j : Nat} {rest : List Call} : ByOwners k rest j → ByOwners (k + 1) (.drop :: rest) j

/-- The heap with `left` of the block's owners left. The last one to go hands it to the reclaim. -/
def owned (h : Heap) (left : Nat) : Heap := { h with count := left, handed := if left = 0 then h.handed + 1 else h.handed }

private theorem owners_left {k j : Nat} {trace : List Call} (byOwners : ByOwners k trace j) : ∀ {h : Heap}, after trace (owned h k) = owned h j := by
  induction byOwners with
  | done k => intro h; rfl
  | @retain k j rest more _ next =>
    intro h
    have grown : retained (owned h (k + 1)) = owned h (k + 2) := by
      have top : ((k + 1 : Nat) : Int) ≠ 2147483647 := fun is => Nat.ne_of_lt (Nat.lt_of_succ_lt_succ more) (Int.natCast_inj.mp is)
      have some' : (0 : Int) < (k + 1 : Nat) := Int.ofNat_lt.mpr (Nat.succ_pos k)
      show { owned h (k + 1) with count := oneMore (k + 1 : Nat) } = _
      rw [oneMore, if_neg top, if_pos some']; rfl
    exact (congrArg (after rest) grown).trans next
  | @drop k j rest _ next =>
    intro h
    have less : dropped (owned h (k + 1)) = owned h k := by
      have some' : (0 : Int) < (k + 1 : Nat) := Int.ofNat_lt.mpr (Nat.succ_pos k)
      show { owned h (k + 1) with count := oneLess (k + 1 : Nat), handed := if ((k + 1 : Nat) : Int) = 1 then h.handed + 1 else h.handed } = _
      have fewer : ((k + 1 : Nat) : Int) - 1 = k := Int.add_sub_cancel (k : Int) 1
      rw [oneLess, if_pos some', fewer, owned, owned]
      cases k with
      | zero => rfl
      | succ k => rw [if_neg (Nat.succ_ne_zero k), if_neg fun one : ((k + 1 + 1 : Nat) : Int) = 1 => Nat.succ_ne_zero k (Nat.succ.inj (Int.natCast_inj.mp one))]
    exact (congrArg (after rest) less).trans next

/-- Whatever its owners do and in whatever order, the count is the number of owners left, and the block's reclaim is asked for
    when the last one goes, once.
    Given byOwners: src/toolchain/crates/osprey-codegen/src/arc.rs#release_operand (the calls that the compiler emits; that they are one for each owner is not proved here)
    Given some': src/toolchain/compiler/runtime/memory_arc_alloc.h#arc_init_body (a new block has one owner)
    Given fits: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_window_open (the first page; the other words are C types, and addresses below 2^20 name globals here)
    Given address: src/toolchain/compiler/runtime/memory_tracked_heap.h#tracked_drop (NULL returns first)
    Given known: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_holds (it asks)
    Given body: src/toolchain/compiler/runtime/memory_arc_registry.h#arc_insert (only bodies are entered, 16 bytes past their header)
    Given count: src/toolchain/compiler/runtime/memory_arc_alloc.h#arc_init_body (it starts at 1)
    If false: a block is reclaimed while somebody still owns it, or it leaks. -/
theorem every_trace {k j : Nat} {trace : List Call} (byOwners : ByOwners k trace j) (some' : 0 < k) (fits : Fits h p) (address : 0 < p)
    (known : knows h p = true) (body : p = h.base + 16) (count : h.count = k) (log : Trace) :
    ∃ log', calls h.far p trace (state .arc h p (alone h) log) = .ok ((), state .arc (owned h j) p (alone h) log') := by
  have ran := calls_in_turn trace fits address known body log
  have same : h = owned h k := by rw [owned, if_neg (Nat.ne_of_gt some'), ← count]
  have left : after trace h = owned h j := (congrArg (after trace) same).trans (owners_left byOwners)
  rwa [left] at ran

private theorem after_append (first second : List Call) : ∀ {h : Heap}, after (first ++ second) h = after second (after first h) := by
  induction first with
  | nil => intro h; rfl
  | cons what rest next => intro h; cases what <;> exact next

/-- Once the last owner has let go, no further call asks for the block's reclaim again.
    Its assumptions are those of `every_trace`.
    If false: a block is reclaimed twice. -/
theorem reclaimed_exactly_once {k : Nat} {trace : List Call} (byOwners : ByOwners k trace 0) (more : List Call) (some' : 0 < k) (fits : Fits h p)
    (address : 0 < p) (known : knows h p = true) (body : p = h.base + 16) (count : h.count = k) (log : Trace) :
    ∃ log', calls h.far p (trace ++ more) (state .arc h p (alone h) log) =
      .ok ((), state .arc { h with count := 0, handed := h.handed + 1 } p (alone h) log') := by
  have ran := calls_in_turn (trace ++ more) fits address known body log
  have same : h = owned h k := by rw [owned, if_neg (Nat.ne_of_gt some'), ← count]
  have left : after (trace ++ more) h = owned h 0 := by
    rw [after_append, (congrArg (after trace) same).trans (owners_left byOwners)]
    exact stays more (Int.le_refl 0)
  rwa [left] at ran

end EmittedArcRuntime
