/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [IR-LEAN-OWNERSHIP-RT] The memory that the compiled functions of `memory_arc.c` and `memory_ownership.c` see, and what each
   load and store in it answers. Both are built around `memory_tracked_heap.h`: the same lock, the same registry of blocks and the same
   header in front of each. The address asked about, every word that the functions read and the place of the block are left open.
   `TrackedHeap/Steps.lean` has the steps that the two runtimes share. -/
import LlvmSubset
import LlvmSubset.Leaf
import LlvmSubset.Placed
namespace TrackedHeap
open LlvmSubset LlvmSubset.Placed

/-- The memory manager that was compiled. Each has one global of its own beside the ones they share. -/
inductive Manager where
  | arc
  | ownership

/-- The words that the compiled functions can read, and how often the block was handed to the reclaim (or a request to the allocator). -/
structure Heap where
  /-- The manager's own word: `g_osp_has_nul_string` of ARC, `g_own_shared` of ownership. -/
  mark : Int
  /-- `g_heap_mt`: not 0 once a second thread has existed. -/
  threads : Int
  /-- `g_arc_window_page`: the first page that the window over the registry covers. -/
  page : Int
  /-- The word of the registry in which the address asked about has its bit. -/
  word : Int
  /-- The number at which the block's header starts. Its body starts 16 bytes later. -/
  base : Nat
  /-- The block's header: `meta`, `rc` and `size`. -/
  layout : Int
  count : Int
  size : Int
  handed : Int
  /-- What `arc_holds_far` answers about the address: it looks in the tree of tables that the window does not reach. -/
  far : Int

/-- Nobody else can touch the heap: no second thread has ever existed. -/
def alone (h : Heap) : Bool := intEq (asSigned 32 h.threads) (asSigned 32 0)

/-- The slot of the window that the address `p` falls in, if the window reaches it. -/
def slot (h : Heap) (p : Nat) : Int := (p / 2 ^ 20 : Nat) - h.page

/-- The words of the block's header that are written, the one written last in front. -/
def header {α : Type} (layoutLast : Bool) (layout count : α) : List (Nat × α) :=
  match layoutLast with
  | true => [(0, layout), (8, count)]
  | false => [(8, count), (0, layout)]

/-- What a run leaves behind that no program can see: which words it touched, and which one of the block's header it wrote last. -/
structure Trace where
  log : Log
  layoutLast : Bool

/-- The trace once a word of allocation `b` was touched. -/
def Trace.saw (t : Trace) (b : Nat) : Trace := { t with log := (b, .read b) :: t.log }

/-- The memory when a function is asked about the address `p`. `mayTouch` says whether the caller may touch the
    heap: it is alone or holds the lock. Nothing but the word `g_heap_mt` can be read or written otherwise. -/
def memory (manager : Manager) (h : Heap) (p : Nat) (mayTouch layoutLast : Bool) : Mem :=
  (match manager with
    | .arc => [⟨mayTouch, false, 1, 0, [(0, .int h.mark)], .global, 1, false, [(0, 1)]⟩, ⟨true, false, 4, 0, [(0, .int h.threads)], .global, 1, false, [(0, 4)]⟩]
    | .ownership => [⟨true, false, 4, 0, [(0, .int h.threads)], .global, 1, false, [(0, 4)]⟩, ⟨mayTouch, false, 8, 0, [(0, .int h.mark)], .global, 1, false, [(0, 8)]⟩]) ++ [
  ⟨mayTouch, false, 8, 0, [(0, .int h.page)], .global, 1, false, [(0, 8)]⟩,
  ⟨mayTouch, false, 32768, 0, [((slot h p).toNat * 8, .ptr 4 0)], .global, 1, false, []⟩,
  ⟨mayTouch, true, 16384, 0, [(p / 2 ^ 9 % 2 ^ 11 * 8, .int h.word)], .raw, 1, false, []⟩,
  ⟨mayTouch, true, 32, 0, header layoutLast (.int h.layout) (.int h.count) ++ [(12, .int h.size)], .placed h.base, 1, false, header layoutLast 8 4 ++ [(12, 4)]⟩,
  ⟨mayTouch, true, 8, 0, [(0, .int h.handed)], .raw, 1, false, [(0, 8)]⟩]

def state (manager : Manager) (h : Heap) (p : Nat) (mayTouch : Bool) (log : Trace) : St :=
  { St.empty with mem := memory manager h p mayTouch log.layoutLast, log := log.log }

/-- Whether the registry knows the address `p`. The window answers for the pages it reaches: the address must be a
    multiple of 8 and its bit must be set in the registry's word. `arc_holds_far` answers for the others. -/
def knows (h : Heap) (p : Nat) : Bool :=
  if 0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat) then decide (p % 2 ^ 3 = 0) && bitSet (bitsOf h.word) (p / 2 ^ 3 % 2 ^ 6)
  else !intEq (asSigned 32 h.far) (asSigned 32 0)

/-- What holds of those words in every run: each fits its C type, the window starts at a page, blocks lie above the numbers that name
    globals here, and the registry knows the bodies of blocks and nothing else (`arc_insert` enters no other address). -/
structure Fits (h : Heap) (p : Nat) : Prop where
  address : p < 2 ^ 63
  page_low : -4097 ≤ h.page
  page_high : h.page < 2 ^ 44
  word : IsInt h.word
  base_low : 2 ^ 20 ≤ h.base
  base_high : h.base + 32 < 2 ^ 63
  layout : IsInt h.layout
  count_low : -2147483648 ≤ h.count
  count_high : h.count < 2147483648
  body : 0 < p → knows h p = true → p = h.base + 16

/-- Another count that fits its word changes nothing of that. -/
theorem Fits.counts {h : Heap} {p : Nat} (fits : Fits h p) {count : Int} (word : -2147483648 ≤ count ∧ count < 2147483648) :
    Fits { h with count } p := { fits with count_low := word.1, count_high := word.2 }

/-- So does another word of the manager's own. -/
theorem Fits.marked {h : Heap} {p : Nat} (fits : Fits h p) (mark : Int) : Fits { h with mark } p := { fits with }

/-- The memory once its caller may touch the heap, or no longer may. -/
def allowed (manager : Manager) (mayTouch : Bool) : Mem → Mem
  | first :: second :: rest =>
    (match manager with
      | .arc => [{ first with live := mayTouch }, second]
      | .ownership => [first, { second with live := mayTouch }]) ++ rest.map ({ · with live := mayTouch })
  | mem => mem

/-- `heap_lock_shared` (`mayTouch`) and `heap_unlock_shared`: a lock that is taken twice, or given back by a
    caller that does not hold it, is a fault. -/
def turnLock (manager : Manager) (mayTouch : Bool) : M Val := fun st =>
  match getBlk st.mem 6 with
  | some probe => if probe.live == mayTouch then .error .badArguments else .ok (.int 0, { st with mem := allowed manager mayTouch st.mem })
  | none => .error .badPointer

/-- `arc_holds_far`, on the address `p` alone and only for a caller that may touch the heap. -/
def holdsFar (far : Int) (p : Nat) (q : Int) : M Val := do
  let _ ← loadAt (.int 64) (.int 196608)
  if intEq q p then pure (.int far) else fault .badArguments

/-- Whether a call on the address `p` is about a block of ours: it isn't NULL and the registry knows it. The code asks both. -/
def isOurs (h : Heap) (p : Nat) : Bool := decide (0 < p) && knows h p

/-- What a call that does `leaves` to a block makes of the heap: any other address leaves it as it is. -/
def onOurs (leaves : Heap → Heap) (h : Heap) (p : Nat) : Heap := if isOurs h p then leaves h else h

/-! ### What each load and store does -/

section Memory
variable {manager : Manager} {h : Heap} {p : Nat} {mayTouch : Bool} {log : Trace}

theorem load_page : loadAt (.int 64) (.int 196608) (state manager h p true log) = .ok (.int h.page, state manager h p true (log.saw 2)) := by cases manager <;> kernel_rfl

theorem load_slot {x : Nat} (is : slot h p = x) (small : x ≤ 4095) :
    loadAt .ptr (.int (262144 + x * 8 : Nat)) (state manager h p true log) = .ok (.ptr 4 0, state manager h p true (log.saw 3)) := by
  have low : x * 8 ≤ 4095 * 8 := Nat.mul_le_mul_right 8 small
  cases manager <;>
  refine (loadAt_number (globalAt_inside (g := 3) rfl rfl (Nat.lt_of_le_of_lt low (by decide)))).trans ?_ <;>
  exact loadFrom_only rfl rfl (.inr rfl) (by rw [is]; rfl) rfl (Nat.add_le_add_right low 8)

theorem load_word : loadAt (.int 64) (.ptr 4 (p / 2 ^ 9 % 2 ^ 11 * 8)) (state manager h p true log) =
    .ok (.int h.word, state manager h p true (log.saw 4)) := by
  cases manager <;>
  exact loadFrom_only rfl rfl (.inl rfl) rfl rfl
    (Nat.add_le_add_right (Nat.mul_le_mul_right 8 (Nat.le_of_lt_succ (Nat.mod_lt _ (by decide)))) 8)

/-- The addresses of the block's own bytes. -/
theorem block_address {layoutLast : Bool} (fits : Fits h p) {off : Nat} (inside : off ≤ 32) :
    globalAt (memory manager h p mayTouch layoutLast) (h.base + off : Nat) = some (5, off) := by
  have past : ((memory manager h p mayTouch layoutLast).length + 1) * 65536 ≤ h.base + off := by
    rw [show (memory manager h p mayTouch layoutLast).length = 7 by cases manager <;> rfl]
    exact Nat.le_trans (by decide : (7 + 1) * 65536 ≤ 2 ^ 20) (Nat.le_trans fits.base_low (Nat.le_add_right _ _))
  rw [globalAt_past past]
  have opened : placedAt (memory manager h p mayTouch layoutLast) 0 (h.base + off) =
      if Nat.ble h.base (h.base + off) && Nat.ble (h.base + off) (h.base + 32) then some (5, h.base + off - h.base) else none := by cases manager <;> rfl
  rw [opened, Nat.ble_eq_true_of_le (Nat.le_add_right _ _), Nat.ble_eq_true_of_le (Nat.add_le_add_left inside _),
    Bool.and_self, if_pos rfl, Nat.add_sub_cancel_left]

theorem same_block {layoutLast : Bool} (fits : Fits h p) {a b : Nat} (ha : a ≤ 32) (hb : b ≤ 32) :
    sameAllocation (memory manager h p mayTouch layoutLast) (h.base + a : Nat) (h.base + b : Nat) = true := by
  unfold sameAllocation
  rw [block_address fits ha, block_address fits hb]
  dsimp only
  rw [show getBlk (memory manager h p mayTouch layoutLast) 5 = some ⟨mayTouch, true, 32, 0, header layoutLast (.int h.layout) (.int h.count) ++ [(12, .int h.size)], .placed h.base, 1, false, header layoutLast 8 4 ++ [(12, 4)]⟩
    by cases manager <;> rfl]
  first | rfl | (dsimp only; rw [Nat.ble_eq_true_of_le ha, Nat.ble_eq_true_of_le hb]; rfl)

theorem load_count (fits : Fits h p) : loadAt (.int 32) (.int (h.base + 8 : Nat)) (state manager h p true log) =
    .ok (.int h.count, state manager h p true (log.saw 5)) :=
  (loadAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases manager <;> cases last <;> kernel_rfl)

theorem load_layout (fits : Fits h p) : loadAt (.int 64) (.int (h.base + 0 : Nat)) (state manager h p true log) =
    .ok (.int h.layout, state manager h p true (log.saw 5)) :=
  (loadAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases manager <;> cases last <;> kernel_rfl)

theorem store_layout (fits : Fits h p) (v : Int) : storeAt (.int 64) (.int v) (.int (h.base + 0 : Nat)) (state manager h p true log) =
    .ok ((), state manager { h with layout := v } p true { log.saw 5 with layoutLast := true }) :=
  (storeAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases manager <;> cases last <;> kernel_rfl)

theorem store_count (fits : Fits h p) (v : Int) : storeAt (.int 32) (.int v) (.int (h.base + 8 : Nat)) (state manager h p true log) =
    .ok ((), state manager { h with count := v } p true { log.saw 5 with layoutLast := false }) :=
  (storeAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases manager <;> cases last <;> kernel_rfl)

theorem lock_taken : turnLock manager true (state manager h p false log) = .ok (.int 0, state manager h p true log) := by cases manager <;> rfl
theorem lock_given : turnLock manager false (state manager h p true log) = .ok (.int 0, state manager h p false log) := by cases manager <;> rfl

end Memory

/-- The run ends with the answer `v` and leaves the heap `h`. What it logged is left open. -/
def Ends (manager : Manager) (h : Heap) (p : Nat) (mayTouch : Bool) (v : Val) (ran : Except Fault (Val × St)) : Prop :=
  ∃ log, ran = .ok (v, state manager h p mayTouch log)

theorem Ends.on {manager : Manager} {h : Heap} {p : Nat} {mayTouch : Bool} {v : Val} {ran next : Except Fault (Val × St)} (goes : ran = next)
    (ends : Ends manager h p mayTouch v next) : Ends manager h p mayTouch v ran := goes ▸ ends

theorem Ends.now {manager : Manager} {h h' : Heap} {p : Nat} {mayTouch : Bool} {v v' : Val} {log : Trace} (same : h' = h) (answer : v' = v) :
    Ends manager h p mayTouch v (.ok (v', state manager h' p mayTouch log)) := same ▸ answer ▸ ⟨log, rfl⟩

end TrackedHeap
