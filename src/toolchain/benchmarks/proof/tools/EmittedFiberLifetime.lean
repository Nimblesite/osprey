/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME]
   When a fiber or a channel is freed, on the release build's IR.
   `EmittedRuntime` is generated on every run by scripts/proof/ownership-runtime-ir-lean.sh from the fiber runtime as the
   release build compiles it (`held_hold` and `held_release` of handle_lifetime.h), so each statement is about
   those instructions.

   A fiber is a future (Halstead, Multilisp, TOPLAS 1985) whose storage is reclaimed once nothing can reach it
   (Baker and Hewitt, The Incremental Garbage Collection of Processes, MIT AI Memo 454, 1977). The runtime
   keeps that reachability as a count of holders.

   A held object is one allocation: the holders word at byte 0, the dead-list link at 8, the address of its
   `free` at 16. `freeing` stands for that function: it frees the object it is handed, and is the only function
   there is, so a run that ends with the object freed called exactly it, with exactly the object. Memory faults
   on every read, write or free of a freed object, so a run that answers made none.

   WHAT IS SHOWN, for ANY calls of the two functions in ANY order, from ANY 64-bit holders word: the object
   stays while no release has found the word at one, and its word is the start plus the holds minus the
   releases (`stays_while_held`); the release that finds it at one frees it (`last_release_frees`); and every
   call after that faults (`no_call_after_the_free`). The three cover every list of calls. Nothing is assumed
   of who calls.

   NOT SHOWN, so do not read it into the theorems:
   - that the callers are holders. A caller that releases without a hold makes the object's last release come
     early, and these theorems then say exactly that: it is freed under the others. Whether spawn, await, send,
     receive and select each release once for each hold is open
     (docs/plans/safety/memory-safety-and-compile-time-ownership.md);
   - that a spawn starts with two holders and a channel with one: `held_init` is not in any theorem;
   - threads. Calls run one after another here. Each function changes the word through one `atomicrmw`, so calls
     made at once make those steps in some order, but the model has no memory orders: a release whose order
     is weakened from `acq_rel` to `relaxed` leaves every theorem true;
   - `held_release` of no object.

   The IR is what the release build's own command for `bin/fiber_runtime.o` makes (the two are `noinline`, so
   they are functions there), with the gate's clang for Linux. ASSUMED: the strict aliasing clang's !tbaa claims
   of this C. The macOS archives are built with Apple clang: nothing here is about those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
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

/-! ### One call -/

/-- What `held_release` leaves: a count one lower, and the object freed if this was the `last` hold. -/
def afterRelease (word : Int) (last : Bool) (log : Log) : Except Fault (Val × St) :=
  let next := wrap 64 (signedSubFast 65 word 1)
  if last then .ok (.int 0, object false next ((0, .free 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log))
  else .ok (.int 0, object true next ((0, .read 0) :: (0, .read 0) :: log))

/-- A step, not a claim: `held_release` read back for one call. `last_release_frees` and `stays_while_held` say
    what it is for. -/
private theorem release (word : Int) (log : Log) :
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

/-! ### Any calls at all, in any order -/

/-- One call on the object: one more hold, or one let go. -/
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

/-- How many of the calls take a hold. -/
def holds : List Call → Nat
  | [] => 0
  | .hold :: rest => holds rest + 1
  | .release :: rest => holds rest

/-- How many of the calls let go. -/
def releases : List Call → Nat
  | [] => 0
  | .hold :: rest => releases rest
  | .release :: rest => releases rest + 1

/-- The holders word after `done`, from `start`: one up for each hold, one down for each release, as a 64-bit word. -/
def word (start : Int) (done : List Call) : Int := wrap 64 (start + holds done - releases done)

/-- No call of `trace` is a release that finds the holders word at one. -/
def NoneFrees (start : Int) (trace : List Call) : Prop :=
  ∀ before after, trace = before ++ .release :: after → word start before ≠ 1

private theorem wrap_wrap_add (a b : Int) : wrap 64 (wrap 64 a + b) = wrap 64 (a + b) := by
  rw [wrap_eq_bmod 64 (by decide), wrap_eq_bmod 64 (by decide), wrap_eq_bmod 64 (by decide), Int.bmod_add_bmod]

private theorem wrap_wrap (a : Int) : wrap 64 (wrap 64 a) = wrap 64 a := by
  have h := wrap_wrap_add a 0
  rwa [Int.add_zero, Int.add_zero] at h

private theorem word_hold (start : Int) (rest : List Call) :
    word start (.hold :: rest) = word (wrap 64 (start + 1)) rest := by
  unfold word
  rw [Int.add_sub_assoc (wrap 64 (start + 1)), wrap_wrap_add]
  congr 1
  simp only [holds, releases, Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg, Int.add_assoc, Int.add_comm,
    Int.add_left_comm]

private theorem word_release (start : Int) (rest : List Call) :
    word start (.release :: rest) = word (wrap 64 (start - 1)) rest := by
  unfold word
  rw [Int.add_sub_assoc (wrap 64 (start - 1)), wrap_wrap_add]
  congr 1
  simp only [holds, releases, Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg, Int.neg_add, Int.add_assoc,
    Int.add_comm, Int.add_left_comm]

private theorem word_nil (start : Int) : word start [] = wrap 64 start := by
  unfold word holds releases
  rw [Int.natCast_zero, Int.add_zero, Int.sub_zero]

private theorem none_after_hold {start : Int} {rest : List Call} (none : NoneFrees start (.hold :: rest)) :
    NoneFrees (wrap 64 (start + 1)) rest := by
  intro before after split
  rw [← word_hold]
  exact none (.hold :: before) after (by rw [split]; rfl)

private theorem none_after_release {start : Int} {rest : List Call} (none : NoneFrees start (.release :: rest)) :
    wrap 64 start ≠ 1 ∧ NoneFrees (wrap 64 (start - 1)) rest := by
  refine ⟨?_, ?_⟩
  · rw [← word_nil]
    exact none [] rest rfl
  · intro before after split
    rw [← word_release]
    exact none (.release :: before) after (by rw [split]; rfl)

private theorem after_hold (word : Int) (log : Log) (rest : List Call) :
    calls (.hold :: rest) (object true word log)
      = calls rest (object true (wrap 64 (signedAddFast 65 word 1)) ((0, .read 0) :: (0, .read 0) :: log)) := by
  kernel_rfl

private theorem after_release {rest : List Call} {start next : St} {v : Val}
    (ran : run EmittedRuntime.«held_release» [.ptr 0 0] start = .ok (v, next)) :
    calls (.release :: rest) start = calls rest next := by
  have unfolded : calls (.release :: rest) start = (match run EmittedRuntime.«held_release» [.ptr 0 0] start with
    | .ok (_, s) => calls rest s
    | .error e => .error e) := by kernel_rfl
  rw [unfolded, ran]

private theorem after_free (call : Call) (rest : List Call) (word : Int) (log : Log) :
    calls (call :: rest) (object false word log) = .error .useAfterFree := by
  cases call <;> kernel_rfl

private theorem not_one {w : Int} (other : wrap 64 w ≠ 1) : intEq (wrap 64 w) (wrap 64 1) = false := by
  rw [show wrap 64 1 = 1 from by decide]
  cases h : intEq (wrap 64 w) 1
  · rfl
  · exact absurd ((intEq_iff _ _).mp h) other

private theorem is_one {w : Int} (one : wrap 64 w = 1) : intEq (wrap 64 w) (wrap 64 1) = true := by
  rw [one]; decide

private theorem wrap_wrap_sub (a b : Int) : wrap 64 (wrap 64 a - b) = wrap 64 (a - b) := by
  rw [Int.sub_eq_add_neg, wrap_wrap_add, ← Int.sub_eq_add_neg]

private theorem release_more (start : Int) (log : Log) (other : wrap 64 start ≠ 1) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true (wrap 64 start) log)
      = .ok (.int 0, object true (wrap 64 (start - 1)) ((0, .read 0) :: (0, .read 0) :: log)) := by
  have ran := release (wrap 64 start) log
  rw [wrap_wrap, not_one other, afterRelease, signedSubFast_eq_sub, wrap_wrap_sub] at ran
  exact ran

private theorem release_last (start : Int) (log : Log) (one : wrap 64 start = 1) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true (wrap 64 start) log)
      = .ok (.int 0, object false (wrap 64 (start - 1))
          ((0, .free 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log)) := by
  have ran := release (wrap 64 start) log
  rw [wrap_wrap, is_one one, afterRelease, signedSubFast_eq_sub, wrap_wrap_sub] at ran
  exact ran

private theorem last_leaves_zero {start : Int} (one : wrap 64 start = 1) : wrap 64 (start - 1) = 0 := by
  rw [← wrap_wrap_sub, one]; decide

/-- Calls of which none frees: every one answers, the object stays, and its word is the count. -/
private theorem counted (trace : List Call) : ∀ (start : Int) (log : Log), NoneFrees start trace →
    ∃ log', calls trace (object true (wrap 64 start) log) = .ok ((), object true (word start trace) log') := by
  induction trace with
  | nil => intro start log _; exact ⟨log, by rw [word_nil]; rfl⟩
  | cons call rest ih =>
    intro start log none
    cases call with
    | hold =>
      have ⟨log', ran⟩ := ih (wrap 64 (start + 1)) ((0, .read 0) :: (0, .read 0) :: log) (none_after_hold none)
      refine ⟨log', ?_⟩
      rw [after_hold, signedAddFast_eq_add, wrap_wrap_add, word_hold, ← ran, wrap_wrap]
    | release =>
      have ⟨other, more⟩ := none_after_release none
      have ⟨log', ran⟩ := ih (wrap 64 (start - 1)) ((0, .read 0) :: (0, .read 0) :: log) more
      refine ⟨log', ?_⟩
      rw [after_release (release_more start log other), word_release, ← ran, wrap_wrap]

private theorem calls_append (first second : List Call) (start next : St)
    (ran : calls first start = .ok ((), next)) : calls (first ++ second) start = calls second next := by
  induction first generalizing start with
  | nil => cases ran; rfl
  | cons call rest ih =>
    cases call with
    | hold =>
      have unfolded : ∀ more : List Call, calls (.hold :: more) start
          = (match run EmittedRuntime.«held_hold» [.ptr 0 0] start with
            | .ok (_, s) => calls more s
            | .error e => .error e) := fun _ => by kernel_rfl
      rw [List.cons_append, unfolded]
      rw [unfolded] at ran
      cases stepped : run EmittedRuntime.«held_hold» [.ptr 0 0] start with
      | error e => rw [stepped] at ran; cases ran
      | ok pair => rw [stepped] at ran; exact ih _ ran
    | release =>
      have unfolded : ∀ more : List Call, calls (.release :: more) start
          = (match run EmittedRuntime.«held_release» [.ptr 0 0] start with
            | .ok (_, s) => calls more s
            | .error e => .error e) := fun _ => by kernel_rfl
      rw [List.cons_append, unfolded]
      rw [unfolded] at ran
      cases stepped : run EmittedRuntime.«held_release» [.ptr 0 0] start with
      | error e => rw [stepped] at ran; cases ran
      | ok pair => rw [stepped] at ran; exact ih _ ran

/-- The object stays exactly as long as fewer releases than holds have come, counting the holders it started
    with. Any calls at all, from any 64-bit word `start`, in any order, of which no release found the word at
    one: every call answers, the object is not freed, and its word is `start` plus the holds minus the
    releases.
    If false: a fiber or a channel is freed while an await, a send or a receive still reads it, or its count
    of holders is wrong, so it is freed too early or never. -/
theorem stays_while_held (start : Int) (trace : List Call) (log : Log) (none : NoneFrees start trace) :
    seen (calls trace (object true (wrap 64 start) log)) = .ok ⟨true, some (.int (word start trace))⟩ := by
  have ⟨log', ran⟩ := counted trace start log none
  rw [ran]; rfl

/-- The release that finds the word at one frees the object, through the object's own `free`, handed the
    object itself, and leaves the word at zero. Whatever calls came before, in any order, from any word.
    If false: a fiber or a channel that nobody holds any more stays in memory for ever (#359). -/
theorem last_release_frees (start : Int) (before : List Call) (log : Log) (none : NoneFrees start before)
    (one : word start before = 1) :
    seen (calls (before ++ [.release]) (object true (wrap 64 start) log)) = .ok ⟨false, some (.int 0)⟩ := by
  have ⟨log', ran⟩ := counted before start log none
  rw [calls_append _ _ _ _ ran]
  have same : word start before = wrap 64 (word start before) := by unfold word; rw [wrap_wrap]
  rw [same, after_release (release_last _ log' (by rw [← same]; exact one)),
    last_leaves_zero (by rw [← same]; exact one)]
  rfl

/-- After that release both functions still touch the object first: the very next call, whichever it is, is
    a use after free, which the model's memory refuses. So no list of calls that answers frees the object
    twice, and the three theorems cover every list.
    If false: a hold or a release after the last release would answer, and nothing above says what it does
    then: a second release that frees a fiber or a channel again would be among the runs this file is silent on. -/
theorem no_call_after_the_free (start : Int) (before rest : List Call) (next : Call) (log : Log)
    (none : NoneFrees start before) (one : word start before = 1) :
    seen (calls (before ++ .release :: next :: rest) (object true (wrap 64 start) log)) = .error .useAfterFree := by
  have ⟨log', ran⟩ := counted before start log none
  rw [calls_append _ _ _ _ ran]
  have same : word start before = wrap 64 (word start before) := by unfold word; rw [wrap_wrap]
  rw [same, after_release (release_last _ log' (by rw [← same]; exact one)), after_free]
  rfl

end EmittedFiberLifetime
