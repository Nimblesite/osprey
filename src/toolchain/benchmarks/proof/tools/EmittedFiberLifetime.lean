/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME]
   When a fiber or a channel is freed, on the release build's IR.
   `EmittedRuntime` is generated on every run by scripts/proof/fiber-ir-lean.sh
   from the fiber runtime as the release build compiles it (`held_init`, `held_hold` and
   `held_release` of handle_lifetime.h), so each statement is about those
   instructions, for every count at once.

   A fiber is a future (Halstead, Multilisp, TOPLAS 1985) whose storage is
   reclaimed once nothing can reach it (Baker and Hewitt, The Incremental
   Garbage Collection of Processes, MIT AI Memo 454, 1977). The runtime keeps
   that reachability as a count of holders.

   A held object is one allocation: the holders word at byte 0, the dead-list
   link at 8, the address of its `free` at 16. `freeing` stands for that
   function: it frees the object it is handed, and is the only function there
   is, so a run that ends with the object freed called exactly it, with
   exactly the object. Memory faults on every read, write or free of a freed
   object, so a run that answers made none.

   `init`, `hold` and the `release` theorems say what one call does. The last
   four run the compiled functions one after another: whatever holders do, the
   object is freed when the last of them lets go and is not touched again.

   Two things are assumed of the callers, not proved: that only a holder calls
   (`ByHolders`), and that a spawn starts with two holders and a channel with
   one. Calls run one after another here. Each function touches the word through
   one `atomicrmw`, so threads that call at once make those steps in some order,
   but no theorem in this file is about threads.

   The IR is what the release build's own command for `bin/fiber_runtime.o` makes (the three are `noinline`, so
   they are functions there), with clang 21 for Linux. ASSUMED: the strict aliasing clang's !tbaa claims of this C.
   The published Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here
   is about those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
/- WITHDRAWN, do not sign: every theorem but `every_trace`. THE MIRROR RULE: `init`, `hold`, `release`,
   `release_last` and `release_null` read the three functions back instruction by instruction, and `freed_is_final`
   is about how the model's memory faults. They remain only as steps of `every_trace`. `spawned_fiber_is_freed` and
   `used_channel_is_freed` pick the starting count themselves: no spawn or channel code is in them, so a spawn that
   started with three holders would leave them true. -/
import LlvmSubset
import EmittedRuntime
namespace EmittedFiberLifetime
open LlvmSubset

/-- The number the object's `free` field holds: its function's address. -/
def freeAt : Nat := 7

/-- The object's `free`: frees what it is handed. No other function exists. -/
def freeing : CallFn := fun index args =>
  match args with
  | [v] => if index = freeAt then do
      freeVal 2 v
      pure (.int 0)
    else fault .noFunction
  | _ => fault .badArguments

/-- A held object with holders word `word`, at allocation 0, after the steps in `log`. -/
def object (alive : Bool) (word : Int) (log : Log) : St :=
  { St.empty with
    mem := [⟨alive, true, 24, 0, [(0, .int word), (16, .int freeAt), (8, .int 0)], .raw, 1, false,
      [(0, 8), (16, 8), (8, 8)]⟩]
    log := log }

/-- A held object that nobody has called anything on yet. -/
def held (word : Int) : St := object true word [(0, .alloc 0)]

/-- Run the compiled function numbered `index` on `args`. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedRuntime.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks freeing 4 ⟨entry :: rest⟩ 8 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- What is left: whether the object is still allocated, and its holders word. -/
structure Seen where
  alive : Bool
  word : Option Val
  deriving DecidableEq, Repr

def seen {α : Type} (ran : Except Fault (α × St)) : Except Fault Seen :=
  ran.map fun (_, s) =>
    match s.mem[0]? with
    | some blk => ⟨blk.live, blk.cells.lookup 0⟩
    | none => ⟨false, none⟩

/-- 24 fresh bytes, as the allocator hands them out. -/
def fresh : St := St.empty.allocated true 24 0 [] .raw

/-! ### One call -/

/-- `held_init` writes the count it is given, no link, and the object's `free`. -/
theorem init (holders : Int) :
    (run EmittedRuntime.«held_init» [.ptr 0 0, .int holders, .int freeAt] fresh).map
      (fun (_, s) => s.mem[0]?.map (·.cells))
      = .ok (some [(16, .int freeAt), (8, .int 0), (0, .int holders)]) := by kernel_rfl

/-- `held_hold`: the count goes up by one, wrapped to the 64-bit word, and the object stays. -/
theorem hold (count : Nat) :
    seen (run EmittedRuntime.«held_hold» [.ptr 0 0] (held count))
      = .ok ⟨true, some (.int (wrap 64 ((count : Int) + 1)))⟩ := by kernel_rfl

/-- `held_release` by the last holder: the object is freed, through its own
    `free`, handed the object itself. -/
theorem release_last :
    seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held 1)) = .ok ⟨false, some (.int 0)⟩ := by kernel_rfl

/-- `held_release` of no object touches nothing. -/
theorem release_null (word : Int) :
    seen (run EmittedRuntime.«held_release» [.int 0] (held word)) = .ok ⟨true, some (.int word)⟩ := by kernel_rfl

/-- A call on a freed object is the use after free the runtime must never make: the run faults. -/
theorem freed_is_final (word : Int) (log : Log) :
    run EmittedRuntime.«held_hold» [.ptr 0 0] (object false word log) = .error .useAfterFree
    ∧ run EmittedRuntime.«held_release» [.ptr 0 0] (object false word log) = .error .useAfterFree := by
  constructor <;> kernel_rfl

/-- What `held_release` leaves: a count one lower, and the object freed if this was the `last` hold. -/
def afterRelease (word : Int) (last : Bool) (log : Log) : Except Fault (Val × St) :=
  let next := wrap 64 (signedSubFast 65 word 1)
  if last then .ok (.int 0, object false next ((0, .free 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log))
  else .ok (.int 0, object true next ((0, .read 0) :: (0, .read 0) :: log))

/-- `held_release` for every word: it frees exactly when it finds the count at one. -/
theorem release (word : Int) (log : Log) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true word log)
      = afterRelease word (intEq (wrap 64 word) (wrap 64 1)) log := by
  have finish : ∀ last : Bool, (do
      let next ← liftM (leave EmittedRuntime.fn0 [(6, flag last), (5, .int word), (4, .int 0), (3, .int 16),
        (2, .int 1), (1, .int 0), (0, .ptr 0 0)] (.condBr 6 2 [] 3 []))
      match next with
      | .inl v => pure v
      | .inr (block, env) => runBlocks freeing 4 EmittedRuntime.fn0 6 block env : M Val)
      (object true (wrap 64 (signedSubFast 65 word 1)) ((0, .read 0) :: (0, .read 0) :: log))
      = afterRelease word last log := by
    intro last
    cases last <;> kernel_rfl
  refine Eq.trans ?_ (finish _)
  kernel_rfl

/-- A count that fits the word is the word: `wrap`'s in-range branch, decided by
    `Nat.ble` against `2 ^ 63`, which the kernel computes, never `Int.bmod`'s
    division of a 64-bit literal, which it would unfold one successor at a time. -/
theorem wrap_count (count : Nat) (fits : count < 2 ^ 63) : wrap 64 (count : Int) = count := by
  have below : Nat.ble (2 ^ 63) count = false := by
    cases h : Nat.ble (2 ^ 63) count
    · rfl
    · exact absurd (Nat.le_of_ble_eq_true h) (Nat.not_le_of_gt fits)
  have inRange : (intLe (Int.negOfNat (2 ^ (64 - 1))) (count : Int)
      && intLt (count : Int) (Int.ofNat (2 ^ (64 - 1)))) = true := by
    change (true && !(Nat.ble (2 ^ 63) count)) = true
    rw [below]
    rfl
  rw [wrap, if_neg (by decide), forceNat_eq]
  exact if_pos inRange

private theorem one_less (others : Nat) : signedSubFast 65 ((others + 1 : Nat) : Int) 1 = (others : Int) := by
  cases others with
  | zero => rfl
  | succ others =>
    change Int.ofNat (natSubAt 65 (others + 2) 1) = Int.ofNat (others + 1)
    rw [natSubAt_eq_sub, show others + 2 = (others + 1) + 1 from rfl, Nat.add_sub_cancel]

private theorem last_of_one (others : Nat) (fits : others + 1 < 2 ^ 63) :
    intEq (wrap 64 ((others + 1 : Nat) : Int)) (wrap 64 1) = Nat.beq others 0 := by
  rw [wrap_count (others + 1) fits]
  rfl

/-! ### One call after another -/

/-- What a holder does: take one more hold for a new holder, or let go of its own. -/
inductive Call where
  | hold
  | release

/-- The compiled functions, called in this order on the object. -/
def calls : List Call → M Unit
  | [] => pure ()
  | .hold :: rest => do
    let _ ← run EmittedRuntime.«held_hold» [.ptr 0 0]
    calls rest
  | .release :: rest => do
    let _ ← run EmittedRuntime.«held_release» [.ptr 0 0]
    calls rest

/-- `ByHolders k trace j`: from `k` holders, only a holder calls, each `hold` adds
    a holder and each `release` is by one that is left, and `j` remain. No more
    than `2 ^ 63 - 1` ever hold it: the word is 64 bits. -/
inductive ByHolders : Nat → List Call → Nat → Prop
  | done (k : Nat) : ByHolders k [] k
  | hold {k j : Nat} {rest : List Call} (fits : k + 2 < 2 ^ 63) :
      ByHolders (k + 2) rest j → ByHolders (k + 1) (.hold :: rest) j
  | release {k j : Nat} {rest : List Call} :
      ByHolders k rest j → ByHolders (k + 1) (.release :: rest) j

private theorem one_release {rest : List Call} {start next : St} {v : Val}
    (ran : run EmittedRuntime.«held_release» [.ptr 0 0] start = .ok (v, next)) :
    calls (.release :: rest) start = calls rest next := by
  have unfolded : calls (.release :: rest) start = (match run EmittedRuntime.«held_release» [.ptr 0 0] start with
    | .ok (_, s) => calls rest s
    | .error e => .error e) := by kernel_rfl
  rw [unfolded, ran]

/-- Whether anybody is left. -/
def anybody : Nat → Bool
  | 0 => false
  | _ + 1 => true

/- CANNOT COUNT, do not sign. It assumes two things.
   One call at a time: the shipped code makes each change to the holders word one `atomicrmw`, so racing calls
   order those steps, but no theorem here is about threads.
   Only a holder calls (`ByHolders`): NOTHING in the shipped code checks it, and no theorem shows that the spawn,
   channel, await or select code follows it. -/
/-- Whatever holders do and in whatever order, every call answers, so none of
    them touches a freed object or frees it twice, and the object is freed
    exactly when nobody holds it any more. -/
theorem every_trace {k j : Nat} {trace : List Call} (byHolders : ByHolders k trace j) (fits : k < 2 ^ 63)
    (log : Log) :
    seen (calls trace (object (anybody k) k log)) = .ok ⟨anybody j, some (.int j)⟩ := by
  induction byHolders generalizing log with
  | done k => rfl
  | @hold k j rest more _ ih =>
    have step : ∀ word : Int, calls (.hold :: rest) (object true word log)
        = calls rest (object true (wrap 64 (signedAddFast 65 word 1)) ((0, .read 0) :: (0, .read 0) :: log)) := by
      intro word; kernel_rfl
    refine Eq.trans (congrArg seen (step _)) ?_
    have next : wrap 64 (signedAddFast 65 ((k + 1 : Nat) : Int) 1) = ((k + 2 : Nat) : Int) := wrap_count (k + 2) more
    rw [next]
    exact ih more _
  | @release k j rest _ ih =>
    have ran := release ((k + 1 : Nat) : Int) log
    rw [last_of_one k fits, afterRelease, one_less, wrap_count k (Nat.lt_of_succ_lt fits)] at ran
    cases k with
    | zero => exact Eq.trans (congrArg seen (one_release ran)) (ih (by decide) _)
    | succ others => exact Eq.trans (congrArg seen (one_release ran)) (ih (Nat.lt_of_succ_lt fits) _)

/-- Any number of uses, each holding the object while it reads: an await, a
    probe, a send, a receive. -/
def uses : Nat → List Call
  | 0 => []
  | n + 1 => .hold :: .release :: uses n

/-- The compiled life of an object: `held_init` with `holders` holders, then `trace`. -/
def life (holders : Int) (trace : List Call) : M Unit := do
  let _ ← run EmittedRuntime.«held_init» [.ptr 0 0, .int holders, .int freeAt]
  calls trace

/-- #359: a fiber starts with two holders, its handle and its runner. Awaited any
    number of times, it is freed once both have let go. -/
theorem spawned_fiber_is_freed (awaits : Nat) :
    seen (life 2 (uses awaits ++ [.release, .release]) fresh) = .ok ⟨false, some (.int 0)⟩ := by
  have used : ∀ n log, seen (calls (uses n ++ [.release, .release]) (object true 2 log))
      = .ok ⟨false, some (.int 0)⟩ := by
    intro n
    induction n with
    | zero => intro log; kernel_rfl
    | succ n ih =>
      intro log
      refine Eq.trans ?_ (ih ((0, .read 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log))
      kernel_rfl
  cases awaits with
  | zero => kernel_rfl
  | succ n =>
    refine Eq.trans ?_ (used n [(0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0),
      (0, .read 0), (0, .alloc 0)])
    kernel_rfl

/-- A channel starts with one holder, its handle. Sent to, received from and
    selected on any number of times, it is freed once its handle dies. -/
theorem used_channel_is_freed (n : Nat) :
    seen (life 1 (uses n ++ [.release]) fresh) = .ok ⟨false, some (.int 0)⟩ := by
  have used : ∀ n log, seen (calls (uses n ++ [.release]) (object true 1 log)) = .ok ⟨false, some (.int 0)⟩ := by
    intro n
    induction n with
    | zero => intro log; kernel_rfl
    | succ n ih =>
      intro log
      refine Eq.trans ?_ (ih ((0, .read 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log))
      kernel_rfl
  cases n with
  | zero => kernel_rfl
  | succ n =>
    refine Eq.trans ?_ (used n [(0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0), (0, .read 0),
      (0, .read 0), (0, .alloc 0)])
    kernel_rfl

end EmittedFiberLifetime
