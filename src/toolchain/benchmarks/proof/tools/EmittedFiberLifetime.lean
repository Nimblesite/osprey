/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME]
   When a fiber or a channel is freed, on the release build's IR.
   `EmittedRuntime` is generated on every run by scripts/proof/ownership-runtime-ir-lean.sh from the fiber runtime as the
   release build compiles it (`held_init`, `held_hold` and `held_release` of handle_lifetime.h), so each statement is about
   those instructions.

   A fiber is a future (Halstead, Multilisp, TOPLAS 1985) whose storage is reclaimed once nothing can reach it
   (Baker and Hewitt, The Incremental Garbage Collection of Processes, MIT AI Memo 454, 1977). The runtime
   keeps that reachability as a count of holders.

   A held object is one allocation: the holders word at byte 0, the link to the next dead handle at 8, the address of its
   `free` at 16. `freeing` stands for the function at that address, whichever it is: it frees the object it is handed and
   writes down which function was called. Memory faults on every read, write or free of a freed object, so a run that
   answers made none.

   WHAT IS SHOWN, for any 64-bit holders word, any link and any `free`: a new object has the holders it was made with
   (`made_with_its_holders`); under any calls of the two functions in any order it stays while no release has found the word
   at one, and nothing but its word changes (`stays_while_held`); the release that finds it at one frees it, through its own
   `free` (`last_release_frees`); and a release of nothing does nothing (`release_of_nothing`).

   NOT SHOWN, so do not read it into the theorems:
   - that the callers are holders. Whether spawn, await, send, receive and select each release once for each hold is open
     (docs/plans/safety/memory-safety-and-compile-time-ownership.md);
   - what a call after the last release does: it reads memory that is gone, which the model refuses;
   - threads. Calls run one after another here. Each function changes the word through one `atomicrmw`, so calls made at
     once make those steps in some order, but the model has no memory orders: a release whose order is weakened from
     `acq_rel` to `relaxed` leaves every theorem true;
   - the list of dead handles itself (docs/plans/proofs/error-model-theorems.md).

   The IR is what the release build's own command for `bin/fiber_runtime.o` makes (the three are `noinline`, so
   they are functions there), with the gate's clang for Linux. ASSUMED: the strict aliasing clang's !tbaa claims
   of this C. The macOS archives are built with Apple clang: nothing here is about those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedFiberObject
namespace EmittedFiberLifetime
open LlvmSubset EmittedFiberObject

/-! ### One call -/

/-- What `held_release` leaves: a count one lower, and the object freed if this was the `last` hold. -/
def afterRelease (word : Int) (link : Val) (free : Nat) (last : Bool) (log : Log) : Except Fault (Val × St) :=
  let next := wrap 64 (signedSubFast 65 word 1)
  if last then .ok (.int 0, freed next link free
    ((1, .read 1) :: (0, .free 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log))
  else .ok (.int 0, object true next link free ((0, .read 0) :: (0, .read 0) :: log))

/-- A step, not a claim: `held_release` read back for one call. `last_release_frees` and `stays_while_held` say
    what it is for. -/
private theorem release (word : Int) (link : Val) (free : Nat) (log : Log) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true word link free log)
      = afterRelease word link free (intEq (wrap 64 word) (wrap 64 1)) log := by
  have finish : ∀ last : Bool, (do
      let next ← liftM (leave EmittedRuntime.fn0 [(6, flag last), (5, .int word), (4, .int 0), (3, .int 16),
        (2, .int 1), (1, .int 0), (0, .ptr 0 0)] (.condBr 6 2 [] 3 []))
      match next with
      | .inl v => pure v
      | .inr (block, env) => runBlocks freeing 4 EmittedRuntime.fn0 6 block env : M Val)
      (object true (wrap 64 (signedSubFast 65 word 1)) link free ((0, .read 0) :: (0, .read 0) :: log))
      = afterRelease word link free last log := by
    intro last
    cases last
    · kernel_rfl
    · cases free <;> kernel_rfl
  refine Eq.trans ?_ (finish _)
  kernel_rfl

/-- [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME] A new object has exactly the holders it is made with, is in no
    list of dead handles and keeps the `free` it is given, whatever was in that memory before.
    If false: a fiber is freed before its runner or its handle has let go, or never, or by the function of a channel; or the
    first drain of the dead handles runs on into memory that is no handle. -/
theorem made_with_its_holders (holders : Int) (free : Nat) (word : Int) (link : Val) (old : Nat) (log : Log) :
    seen (run EmittedRuntime.«held_init» [.ptr 0 0, .int holders, .int free] (object true word link old log))
      = .ok ⟨true, some (.int holders), some (.int 0), some (.int free), none⟩ := by kernel_rfl

/-- [CONCURRENCY-FIBER-LIFETIME] A release of nothing changes nothing, for any object that is there.
    If false: a spawn or a channel whose creation was refused, and which so holds nothing, crashes the program when its
    holder lets go, or the release lands on somebody's object. -/
theorem release_of_nothing (word : Int) (link : Val) (free : Nat) (log : Log) :
    seen (run EmittedRuntime.«held_release» [.int 0] (object true word link free log))
      = .ok ⟨true, some (.int word), some link, some (.int free), none⟩ := by kernel_rfl

/-! ### Any calls at all, in any order -/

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

private theorem after_hold (word : Int) (link : Val) (free : Nat) (log : Log) (rest : List Call) :
    calls (.hold :: rest) (object true word link free log)
      = calls rest (object true (wrap 64 (signedAddFast 65 word 1)) link free ((0, .read 0) :: (0, .read 0) :: log)) := by
  kernel_rfl

private theorem after_release {rest : List Call} {start next : St} {v : Val}
    (ran : run EmittedRuntime.«held_release» [.ptr 0 0] start = .ok (v, next)) :
    calls (.release :: rest) start = calls rest next := by
  have unfolded : calls (.release :: rest) start = (match run EmittedRuntime.«held_release» [.ptr 0 0] start with
    | .ok (_, s) => calls rest s
    | .error e => .error e) := by kernel_rfl
  rw [unfolded, ran]

private theorem not_one {w : Int} (other : wrap 64 w ≠ 1) : intEq (wrap 64 w) (wrap 64 1) = false := by
  rw [show wrap 64 1 = 1 from by decide]
  cases h : intEq (wrap 64 w) 1
  · rfl
  · exact absurd ((intEq_iff _ _).mp h) other

private theorem is_one {w : Int} (one : wrap 64 w = 1) : intEq (wrap 64 w) (wrap 64 1) = true := by
  rw [one]; decide

private theorem wrap_wrap_sub (a b : Int) : wrap 64 (wrap 64 a - b) = wrap 64 (a - b) := by
  rw [Int.sub_eq_add_neg, wrap_wrap_add, ← Int.sub_eq_add_neg]

private theorem release_more (start : Int) (link : Val) (free : Nat) (log : Log) (other : wrap 64 start ≠ 1) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true (wrap 64 start) link free log)
      = .ok (.int 0, object true (wrap 64 (start - 1)) link free ((0, .read 0) :: (0, .read 0) :: log)) := by
  have ran := release (wrap 64 start) link free log
  rw [wrap_wrap, not_one other, afterRelease, signedSubFast_eq_sub, wrap_wrap_sub] at ran
  exact ran

private theorem release_last (start : Int) (link : Val) (free : Nat) (log : Log) (one : wrap 64 start = 1) :
    run EmittedRuntime.«held_release» [.ptr 0 0] (object true (wrap 64 start) link free log)
      = .ok (.int 0, freed (wrap 64 (start - 1)) link free
          ((1, .read 1) :: (0, .free 0) :: (0, .read 0) :: (0, .read 0) :: (0, .read 0) :: log)) := by
  have ran := release (wrap 64 start) link free log
  rw [wrap_wrap, is_one one, afterRelease, signedSubFast_eq_sub, wrap_wrap_sub] at ran
  exact ran

private theorem last_leaves_zero {start : Int} (one : wrap 64 start = 1) : wrap 64 (start - 1) = 0 := by
  rw [← wrap_wrap_sub, one]; decide

/-- Calls of which none frees: every one answers, the object stays, and only its word has changed. -/
private theorem counted (link : Val) (free : Nat) (trace : List Call) : ∀ (start : Int) (log : Log),
    NoneFrees start trace →
    ∃ log', calls trace (object true (wrap 64 start) link free log)
      = .ok ((), object true (word start trace) link free log') := by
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
      rw [after_release (release_more start link free log other), word_release, ← ran, wrap_wrap]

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

/-- [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME] An object stays while it is held: under any calls in any order,
    of which no release finds the word at one, every call answers, the object is not freed and its `free` is not called. Its
    word is `start` plus the holds minus the releases, and nothing else in it changes.
    Given none: src/toolchain/compiler/runtime/handle_lifetime.h#held_release (it asks; for the release that finds one see `last_release_frees`)
    If false: a fiber or a channel is freed while an await, a send or a receive still reads it; or its count of holders is
    wrong, so it is freed too early or never; or a hold or a release cuts the list of dead handles, and every handle behind
    it is never let go. -/
theorem stays_while_held (start : Int) (link : Val) (free : Nat) (trace : List Call) (log : Log)
    (none : NoneFrees start trace) :
    seen (calls trace (object true (wrap 64 start) link free log))
      = .ok ⟨true, some (.int (word start trace)), some link, some (.int free), Option.none⟩ := by
  have ⟨log', ran⟩ := counted link free trace start log none
  rw [ran]; rfl

/-- [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME] The release that finds the word at one frees the object: it calls
    the function that the object's `free` names, whichever that is, and hands it the object itself. This holds after any
    calls in any order, from any word, with any link.
    Given none: src/toolchain/compiler/runtime/handle_lifetime.h#held_release (it asks; until then see `stays_while_held`)
    Given one: src/toolchain/compiler/runtime/handle_lifetime.h#held_release (it asks)
    If false: a fiber or a channel that nobody holds any more stays in memory for ever (#359), also when it sits in the list
    of dead handles with another behind it; or another function than its own frees it. -/
theorem last_release_frees (start : Int) (link : Val) (free : Nat) (before : List Call) (log : Log)
    (none : NoneFrees start before) (one : word start before = 1) :
    seen (calls (before ++ [.release]) (object true (wrap 64 start) link free log))
      = .ok ⟨false, some (.int 0), some link, some (.int free), some (.int free)⟩ := by
  have ⟨log', ran⟩ := counted link free before start log none
  rw [calls_append _ _ _ _ ran]
  have same : word start before = wrap 64 (word start before) := by unfold word; rw [wrap_wrap]
  rw [same, after_release (release_last _ link free log' (by rw [← same]; exact one)),
    last_leaves_zero (by rw [← same]; exact one)]
  rfl

end EmittedFiberLifetime
