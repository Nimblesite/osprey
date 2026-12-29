/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] The memory that the ARC runtime's compiled functions see, and what each load and store in it
   answers. The address asked about, every word that the functions read and the place of the block are left open.
   `EmittedArcSteps.lean` runs the code on it and `EmittedArcRuntime.lean` says what whole functions do. -/
import LlvmSubset
import LlvmSubset.Leaf
import LlvmSubset.Placed
import EmittedArc
namespace EmittedArcHeap
open LlvmSubset LlvmSubset.Placed

/-- The words that the compiled functions can read, and how often the block was handed to the reclaim. -/
structure Heap where
  /-- `g_osp_has_nul_string` -/
  nul : Int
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
  reclaimed : Int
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
def memory (h : Heap) (p : Nat) (mayTouch layoutLast : Bool) : Mem := [
  ⟨mayTouch, false, 1, 0, [(0, .int h.nul)], .global, 1, false, [(0, 1)]⟩,
  ⟨true, false, 4, 0, [(0, .int h.threads)], .global, 1, false, [(0, 4)]⟩,
  ⟨mayTouch, false, 8, 0, [(0, .int h.page)], .global, 1, false, [(0, 8)]⟩,
  ⟨mayTouch, false, 32768, 0, [((slot h p).toNat * 8, .ptr 4 0)], .global, 1, false, []⟩,
  ⟨mayTouch, true, 16384, 0, [(p / 2 ^ 9 % 2 ^ 11 * 8, .int h.word)], .raw, 1, false, []⟩,
  ⟨mayTouch, true, 32, 0, header layoutLast (.int h.layout) (.int h.count) ++ [(12, .int h.size)], .placed h.base, 1, false, header layoutLast 8 4 ++ [(12, 4)]⟩,
  ⟨mayTouch, true, 8, 0, [(0, .int h.reclaimed)], .raw, 1, false, [(0, 8)]⟩]

def state (h : Heap) (p : Nat) (mayTouch : Bool) (log : Trace) : St :=
  { St.empty with mem := memory h p mayTouch log.layoutLast, log := log.log }

/-- What holds of those words in every run. -/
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

/-- Another count that fits its word changes nothing of that. -/
theorem Fits.counts {h : Heap} {p : Nat} (fits : Fits h p) {count : Int} (word : -2147483648 ≤ count ∧ count < 2147483648) :
    Fits { h with count } p := { fits with count_low := word.1, count_high := word.2 }

/-- So does the mark that a string may hold a NUL. -/
theorem Fits.marked {h : Heap} {p : Nat} (fits : Fits h p) (nul : Int) : Fits { h with nul } p := { fits with }

/-! ### Running the compiled functions in it -/

/-- `arc_let_go` or `arc_hold`, which call nothing. -/
def step (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- The count with one owner more. The largest count pins the block for good; a parked (0) or pinned one stays. -/
def oneMore (count : Int) : Int := if count = 2147483647 then -1 else if 0 < count then count + 1 else count

/-- The count with one owner less. A parked or pinned one stays. -/
def oneLess (count : Int) : Int := if 0 < count then count - 1 else count

/-- The memory once its caller may touch the heap, or no longer may. -/
def allowed (mayTouch : Bool) : Mem → Mem
  | [nul, threads, page, window, leaf, block, probe] =>
    [{ nul with live := mayTouch }, threads, { page with live := mayTouch }, { window with live := mayTouch },
      { leaf with live := mayTouch }, { block with live := mayTouch }, { probe with live := mayTouch }]
  | mem => mem

/-- `heap_lock_shared` (`mayTouch`) and `heap_unlock_shared`: a lock that is taken twice, or given back by a
    caller that does not hold it, is a fault. -/
def turnLock (mayTouch : Bool) : M Val := fun st =>
  match getBlk st.mem 6 with
  | some probe => if probe.live == mayTouch then .error .badArguments else .ok (.int 0, { st with mem := allowed mayTouch st.mem })
  | none => .error .badPointer

/-- `arc_release_zero_locked`, on the body at `q`: a fault unless the caller may touch the heap and the block's count is 0. -/
def reclaim (q : Int) : M Val := do
  match ← loadAt (.int 32) (.int (q - 8)) with
  | .int 0 =>
    match ← loadAt (.int 64) (.ptr 6 0) with
    | .int before =>
      storeAt (.int 64) (.int (before + 1)) (.ptr 6 0)
      pure (.int 0)
    | _ => fault .badPointer
  | _ => fault .badArguments

/-- `arc_holds_far`, on the address `p` alone and only for a caller that may touch the heap. -/
def holdsFar (far : Int) (p : Nat) (q : Int) : M Val := do
  let _ ← loadAt (.int 64) (.int 196608)
  if intEq q p then pure (.int far) else fault .badArguments

/-- What the compiled functions call. `arc_let_go` and `arc_hold` run as compiled; the other four are stand-ins. -/
def runtime (far : Int) (p : Nat) : CallFn := fun index args =>
  if Nat.beq index EmittedArc.«arc_let_go» || Nat.beq index EmittedArc.«arc_hold» then step index args
  else match args with
    | [] =>
      if Nat.beq index EmittedArc.«heap_lock_shared» then turnLock true
      else if Nat.beq index EmittedArc.«heap_unlock_shared» then turnLock false
      else fault .noFunction
    | [.int q] =>
      if Nat.beq index EmittedArc.«arc_holds_far» then holdsFar far p q
      else if Nat.beq index EmittedArc.«arc_release_zero_locked» then reclaim q
      else fault .noFunction
    | _ => fault .noFunction

/-- Call compiled function `index` on `args`, where `arc_holds_far` answers `far` about the address `p`. -/
def call (far : Int) (p : Nat) (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks (runtime far p) 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- That call in the heap `h`, by a caller that does not hold the lock. -/
def run (index : Nat) (args : List Val) (h : Heap) (p : Nat) (log : Trace) : Except Fault (Val × St) :=
  call h.far p index args (state h p (alone h) log)

/-- What owners do with a block: there is a new one (`osp_retain`), or one lets go (`tracked_drop`). -/
inductive Call where
  | retain
  | drop

/-- The compiled functions, called in this order on the block with the body `p`. -/
def calls (far : Int) (p : Nat) : List Call → M Unit
  | [] => pure ()
  | .retain :: rest => do let _ ← call far p EmittedArc.«osp_retain» [.int p]; calls far p rest
  | .drop :: rest => do let _ ← call far p EmittedArc.«tracked_drop» [.int p]; calls far p rest

/-! ### What the functions are for -/

/-- Whether the registry knows the address `p`. The window answers for the pages it reaches: the address must be a
    multiple of 8 and its bit must be set in the registry's word. `arc_holds_far` answers for the others. -/
def knows (h : Heap) (p : Nat) : Bool :=
  if 0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat) then decide (p % 2 ^ 3 = 0) && bitSet (bitsOf h.word) (p / 2 ^ 3 % 2 ^ 6)
  else !intEq (asSigned 32 h.far) (asSigned 32 0)

/-- The heap once an owner let go of the block. -/
def dropped (h : Heap) : Heap :=
  { h with count := oneLess h.count, reclaimed := if h.count = 1 then h.reclaimed + 1 else h.reclaimed }

/-- The heap once the block has one owner more. -/
def retained (h : Heap) : Heap := { h with count := oneMore h.count }

/-- The heap once the block has the layout `layout`: a string (kind 7, its lowest byte) also sets the mark that a
    string may hold an embedded NUL, unless it is set. -/
def laidOut (h : Heap) (layout : Int) : Heap :=
  { h with layout, nul := if bitsOf layout % 2 ^ 8 = 7 ∧ asSigned 8 h.nul = 0 then 1 else h.nul }

/-! ### What each load and store does -/

section Memory
variable {h : Heap} {p : Nat} {mayTouch : Bool} {log : Trace}

theorem load_threads : loadAt (.int 32) (.int 131072) (state h p mayTouch log) =
    .ok (.int h.threads, state h p mayTouch (log.saw 1)) := by kernel_rfl
theorem load_nul : loadAt (.int 8) (.int 65536) (state h p true log) = .ok (.int h.nul, state h p true (log.saw 0)) := by kernel_rfl
theorem store_nul (v : Int) : storeAt (.int 8) (.int v) (.int 65536) (state h p true log) =
    .ok ((), state { h with nul := v } p true (log.saw 0)) := by kernel_rfl
theorem load_page : loadAt (.int 64) (.int 196608) (state h p true log) = .ok (.int h.page, state h p true (log.saw 2)) := by kernel_rfl

theorem load_slot {x : Nat} (is : slot h p = x) (small : x ≤ 4095) :
    loadAt .ptr (.int (262144 + x * 8 : Nat)) (state h p true log) = .ok (.ptr 4 0, state h p true (log.saw 3)) := by
  have low : x * 8 ≤ 4095 * 8 := Nat.mul_le_mul_right 8 small
  refine (loadAt_number (globalAt_inside (g := 3) rfl rfl (Nat.lt_of_le_of_lt low (by decide)))).trans ?_
  exact loadFrom_only rfl rfl (.inr rfl) (by rw [is]; rfl) rfl (Nat.add_le_add_right low 8)

theorem load_word : loadAt (.int 64) (.ptr 4 (p / 2 ^ 9 % 2 ^ 11 * 8)) (state h p true log) =
    .ok (.int h.word, state h p true (log.saw 4)) :=
  loadFrom_only rfl rfl (.inl rfl) rfl rfl
    (Nat.add_le_add_right (Nat.mul_le_mul_right 8 (Nat.le_of_lt_succ (Nat.mod_lt _ (by decide)))) 8)

/-- The addresses of the block's own bytes. -/
theorem block_address {layoutLast : Bool} (fits : Fits h p) {off : Nat} (inside : off ≤ 32) :
    globalAt (memory h p mayTouch layoutLast) (h.base + off : Nat) = some (5, off) := by
  have past : ((memory h p mayTouch layoutLast).length + 1) * 65536 ≤ h.base + off := by
    rw [show (memory h p mayTouch layoutLast).length = 7 from rfl]
    exact Nat.le_trans (by decide : (7 + 1) * 65536 ≤ 2 ^ 20) (Nat.le_trans fits.base_low (Nat.le_add_right _ _))
  rw [globalAt_past past]
  have opened : placedAt (memory h p mayTouch layoutLast) 0 (h.base + off) =
      if Nat.ble h.base (h.base + off) && Nat.ble (h.base + off) (h.base + 32) then some (5, h.base + off - h.base) else none := rfl
  rw [opened, Nat.ble_eq_true_of_le (Nat.le_add_right _ _), Nat.ble_eq_true_of_le (Nat.add_le_add_left inside _),
    Bool.and_self, if_pos rfl, Nat.add_sub_cancel_left]

theorem same_block {layoutLast : Bool} (fits : Fits h p) {a b : Nat} (ha : a ≤ 32) (hb : b ≤ 32) :
    sameAllocation (memory h p mayTouch layoutLast) (h.base + a : Nat) (h.base + b : Nat) = true := by
  unfold sameAllocation
  rw [block_address fits ha, block_address fits hb]
  dsimp only
  rw [show getBlk (memory h p mayTouch layoutLast) 5 = some _ from rfl]
  first | rfl | (dsimp only; rw [Nat.ble_eq_true_of_le ha, Nat.ble_eq_true_of_le hb]; rfl)

theorem load_count (fits : Fits h p) : loadAt (.int 32) (.int (h.base + 8 : Nat)) (state h p true log) =
    .ok (.int h.count, state h p true (log.saw 5)) :=
  (loadAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases last <;> kernel_rfl)

theorem load_layout (fits : Fits h p) : loadAt (.int 64) (.int (h.base + 0 : Nat)) (state h p true log) =
    .ok (.int h.layout, state h p true (log.saw 5)) :=
  (loadAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases last <;> kernel_rfl)

theorem store_layout (fits : Fits h p) (v : Int) : storeAt (.int 64) (.int v) (.int (h.base + 0 : Nat)) (state h p true log) =
    .ok ((), state { h with layout := v } p true { log.saw 5 with layoutLast := true }) :=
  (storeAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases last <;> kernel_rfl)

theorem store_count (fits : Fits h p) (v : Int) : storeAt (.int 32) (.int v) (.int (h.base + 8 : Nat)) (state h p true log) =
    .ok ((), state { h with count := v } p true { log.saw 5 with layoutLast := false }) :=
  (storeAt_number (block_address fits (by decide))).trans (by obtain ⟨log, last⟩ := log; cases last <;> kernel_rfl)

end Memory

/-- The run ends with the answer `v` and leaves the heap `h`. What it logged is left open. -/
def Ends (h : Heap) (p : Nat) (mayTouch : Bool) (v : Val) (ran : Except Fault (Val × St)) : Prop :=
  ∃ log, ran = .ok (v, state h p mayTouch log)

theorem Ends.on {h : Heap} {p : Nat} {mayTouch : Bool} {v : Val} {ran next : Except Fault (Val × St)} (goes : ran = next)
    (ends : Ends h p mayTouch v next) : Ends h p mayTouch v ran := goes ▸ ends

theorem Ends.now {h h' : Heap} {p : Nat} {mayTouch : Bool} {v v' : Val} {log : Trace} (same : h' = h) (answer : v' = v) :
    Ends h p mayTouch v (.ok (v', state h' p mayTouch log)) := same ▸ answer ▸ ⟨log, rfl⟩

end EmittedArcHeap
