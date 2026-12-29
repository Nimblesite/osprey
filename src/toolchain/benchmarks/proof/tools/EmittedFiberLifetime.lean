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

   A held object is the first 24 bytes of a block: the holders word at byte 0, the link to the next dead handle at 8, the address of its
   `free` at 16. The rest of the fiber or the channel lies behind it, and other blocks lie before and after it. `given` is what stands at
   any address: every statement holds for EVERY such function, whatever it does with the object, the memory or the program.

   WHAT IS SHOWN, for any memory, any block, any 64-bit holders word, any link, any `free` and any function there: a new object has the
   holders it was made with (`made_with_its_holders`); under any calls of the two functions in any order nothing changes but its word,
   until a release finds the word at one, which calls exactly the address in the object, once, with the object, and before that no
   call reaches any address. A release of nothing does nothing at any time (`lives_until_the_last_release`).

   NOT SHOWN, so do not read it into the theorems:
   - that the callers are holders. Whether spawn, await, send, receive and select each release once for each hold is open
     (docs/plans/safety/memory-safety-and-compile-time-ownership.md);
   - what the `free` does with the object. That belongs to a theorem about each `free` that ships, and none is proved here;
   - that nobody calls after the last release. The theorem says that such calls run on whatever the `free` left, not that there are none;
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
import LlvmSubset.Counts
namespace EmittedFiberLifetime
open LlvmSubset LlvmSubset.Given EmittedFiberObject

/-! ### One call -/

private theorem touched_more (b : Nat) (s : St) : ∀ count, touched b 1 (touched b count s) = touched b (count + 1) s
  | 0 => rfl
  | count + 1 => touched_more b { s with log := (b, .read b) :: s.log } count

private theorem inside {off : Nat} (bytes : Nat) (small : off ≤ 24) : Nat.ble off (bytes + 24) = true :=
  Nat.ble_eq_true_of_le (Nat.le_trans small (Nat.le_add_left 24 bytes))

/-- What lies behind the first 24 bytes is out of the way of a word written into them. -/
private theorem behind_stays {β : Type} {off sz : Nat} (within_ : off + sz ≤ 24) : ∀ (words : List (Nat × Val × Nat)) (k : List (Nat × Val) → List (Nat × Nat) → β),
    pruneOverlapK off sz (Behind.cells ⟨0, words⟩) (Behind.widths ⟨0, words⟩) k = k (Behind.cells ⟨0, words⟩) (Behind.widths ⟨0, words⟩)
  | [], _ => rfl
  | (at_, v, w) :: rest, k => by
    have apart : rangesOverlap off sz (at_ + 24) w = false := by
      unfold rangesOverlap
      rw [Nat.ble_eq_true_of_le (Nat.le_trans within_ (Nat.le_add_left 24 at_)), Bool.or_true]; rfl
    show pruneOverlapK off sz ((at_ + 24, v) :: Behind.cells ⟨0, rest⟩) ((at_ + 24, w) :: Behind.widths ⟨0, rest⟩) k = _
    unfold pruneOverlapK
    dsimp only
    rw [Nat.beq_refl, if_pos rfl, apart, if_neg Bool.false_ne_true]
    exact behind_stays within_ rest _

section Calls
variable (given : CallFn) (at_ : Place) (count : Nat) (o : Held)

/-- One word of the object is counted up or down in one step. -/
private theorem counted {op : RmwOp} {left : Int} (made : rmw op 64 (.int o.holders) (.int 1) = .ok (.int left)) {dst pointer operand : Nat} {env : Env} {rest : List Instr}
    (to : evalOp env pointer = .ok at_.address) (one : evalOp env operand = .ok (.int 1)) :
    execBody given 4 (.atomicrmw dst op (.int 64) pointer operand :: rest) env (at_.holding count o) =
      execBody given 4 rest ((dst, .int o.holders) :: env) (at_.holding (count + 2) { o with holders := left, new := false }) := by
  obtain ⟨holders, link, free, new⟩ := o
  refine step_rmw to one (mid := at_.holding (count + 1) ⟨holders, link, free, new⟩) ?_ made ?_
  · rw [Place.holding, Place.holding, ← touched_more]
    cases new <;> exact reads (inside _ (by decide)) rfl rfl
  · rw [Place.holding, Place.holding, ← touched_more _ _ (count + 1)]
    cases new <;> exact writes (ty := .int 64) (inside _ (by decide)) (fun k => behind_stays (by decide) at_.rest.words _)

/-- A step, not a claim: `held_hold` for one call. -/
private theorem hold_does : run given EmittedRuntime.«held_hold» [at_.address] (at_.holding count o) =
    .ok (.int 0, at_.holding (count + 2) { o with holders := wrap 64 (o.holders + 1), new := false }) := by
  refine answers (step_const.trans (counted given at_ count o ?_ rfl rfl)) rfl
  rw [← signedAddFast_eq_add 65]; rfl

/-- A step, not a claim: a release of nothing, in any memory. -/
private theorem nothing_does (s : St) : run given EmittedRuntime.«held_release» [.int 0] s = .ok (.int 0, s) := by kernel_rfl

/-- A step, not a claim: `held_release` for one call. It calls the address in the object once, with the object, when it found one holder. -/
private theorem release_does : run given EmittedRuntime.«held_release» [at_.address] (at_.holding count o) =
    if wrap 64 o.holders = 1 then (given o.free [at_.address] >>= fun _ => pure (.int 0)) (at_.holding (count + 3) { o with holders := wrap 64 (o.holders - 1), new := false })
    else .ok (.int 0, at_.holding (count + 2) { o with holders := wrap 64 (o.holders - 1), new := false }) := by
  have less : rmw .sub 64 (.int o.holders) (.int 1) = .ok (.int (wrap 64 (o.holders - 1))) := by rw [← signedSubFast_eq_sub 65]; rfl
  let env : Env := [(5, .int o.holders), (4, .int 0), (3, .int 16), (2, .int 1), (1, .int 0), (0, at_.address)]
  let last : Block := ⟨[], [.gepInbounds 7 (.int 8) 0 [.reg 3], .load 8 .ptr 7, .call none (.reg 8) [0]], .br 3 []⟩
  let done : Block := ⟨[], [], .ret none⟩
  have asks : run given EmittedRuntime.«held_release» [at_.address] (at_.holding count o) =
      runBlocks given 4 EmittedRuntime.fn0 14 (if intEq (wrap 64 o.holders) (wrap 64 1) then last else done)
        ((6, flag (intEq (wrap 64 o.holders) (wrap 64 1))) :: env)
        (at_.holding (count + 2) { o with holders := wrap 64 (o.holders - 1), new := false }) := by
    refine (jumps (f := EmittedRuntime.fn0) (block := ⟨[0], [.const 1 0, .const 2 1, .const 3 16, .icmp 4 .eq .ptr 0 1], .condBr 4 3 [] 1 []⟩) (next := ⟨[], [.atomicrmw 5 .sub (.int 64) 0 2, .icmp 6 .eq (.int 64) 5 2], .condBr 6 2 [] 3 []⟩) (after := env.tail) (entered := env.tail)
      (step_const.trans (step_const.trans (step_const.trans (step_val (v := .int 0) rfl rfl)))) rfl).trans ?_
    exact turns ((counted given at_ count o less rfl rfl).trans (step_val rfl rfl)) rfl rfl rfl rfl rfl rfl
  rw [asks, show wrap 64 1 = 1 from by decide]
  by_cases one : wrap 64 o.holders = 1
  · rw [(intEq_iff _ _).mpr one, if_pos rfl, if_pos one]
    have body : execBody given 4 last.body ((6, flag true) :: env) (at_.holding (count + 2) { o with holders := wrap 64 (o.holders - 1), new := false }) =
        (given o.free [at_.address] >>= fun _ => pure ((8, .int o.free) :: (7, .ptr at_.before.length 16) :: (6, flag true) :: env))
          (at_.holding (count + 3) { o with holders := wrap 64 (o.holders - 1), new := false }) := by
      refine (step_inbounds (from' := 0) (to' := 16) rfl (by kernel_rfl) (inside _ (by decide)) (inside _ (by decide))).trans ((step_load (st' := at_.holding (count + 3) { o with holders := wrap 64 (o.holders - 1), new := false }) (dst := 8) (p := .ptr at_.before.length 16) (v := .int o.free) rfl ?_).trans (step_call rfl rfl))
      rw [Place.holding, ← touched_more _ _ (count + 2)]
      exact reads (inside _ (by decide)) rfl rfl
    dsimp only [Bind.bind] at body ⊢
    cases ran : given o.free [at_.address] (at_.holding (count + 3) { o with holders := wrap 64 (o.holders - 1), new := false }) with
    | error e => rw [ran] at body; exact stops body
    | ok answer =>
      obtain ⟨v, next⟩ := answer
      rw [ran] at body
      exact (jumps (f := EmittedRuntime.fn0) (block := last) (next := done) (entered := (8, .int o.free) :: (7, .ptr at_.before.length 16) :: (6, flag true) :: env) body rfl).trans (answers rfl rfl)
  · have no : intEq (wrap 64 o.holders) 1 = false := by
      cases is : intEq (wrap 64 o.holders) 1
      · rfl
      · exact absurd ((intEq_iff _ _).mp is) one
    rw [no, if_neg Bool.false_ne_true, if_neg one]
    exact answers rfl rfl

end Calls

/-! ### A new object -/

/-- One word of the first 24 bytes is written. -/
private theorem written (given : CallFn) (at_ : Place) (count : Nat) {cells kept : List (Nat × Val)} {widths left : List (Nat × Nat)} {value pointer off : Nat} {ty : Ty}
    {v : Val} {env : Env} {rest : List Instr} (what : evalOp env value = .ok v) (to : evalOp env pointer = .ok (.ptr at_.before.length off)) (small : off + ty.size ≤ 24)
    (pruned : ∀ k : List (Nat × Val) → List (Nat × Nat) → M Unit, pruneOverlapK off ty.size cells widths k = k kept left) :
    execBody given 4 (.store ty value pointer :: rest) env (among (touched at_.before.length count at_.state) at_.before at_.after (raw (at_.rest.bytes + 24) cells widths)) =
      execBody given 4 rest env (among (touched at_.before.length (count + 1) at_.state) at_.before at_.after
        (raw (at_.rest.bytes + 24) ((off, v) :: kept) ((off, ty.size) :: left))) := by
  refine step_store what to ?_
  rw [← touched_more _ _ count]
  exact writes (inside _ small) pruned

/-- [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME] A new object has exactly the holders it is made with, is in no list of dead handles
    and keeps the `free` it is given, wherever it lies and whatever that memory held before. Nothing else changes, neither behind the object nor in
    any other block.
    If false: a fiber is freed before its runner or its handle has let go, or never, or by the function of a channel; or the first drain of the dead
    handles runs on into memory that is no handle. -/
theorem made_with_its_holders (given : CallFn) (at_ : Place) (old : Option Held) (holders : Int) (free : Nat) :
    run given EmittedRuntime.«held_init» [at_.address, .int holders, .int free] (at_.found old) =
      .ok (.int 0, at_.holding 3 ⟨holders, .int 0, free, true⟩) := by
  have steps : ∀ {cells kept less : List (Nat × Val)} {widths left fewer : List (Nat × Nat)},
      (∀ k : List (Nat × Val) → List (Nat × Nat) → M Unit, pruneOverlapK 0 8 cells widths k = k kept left) →
      (∀ k : List (Nat × Val) → List (Nat × Nat) → M Unit, pruneOverlapK 8 8 ((0, .int holders) :: kept) ((0, 8) :: left) k = k less fewer) →
      (∀ k : List (Nat × Val) → List (Nat × Nat) → M Unit, pruneOverlapK 16 8 ((8, .int 0) :: less) ((8, 8) :: fewer) k =
        k ((8, .int 0) :: (0, .int holders) :: at_.rest.cells) ((8, 8) :: (0, 8) :: at_.rest.widths)) →
      run given EmittedRuntime.«held_init» [at_.address, .int holders, .int free] (among at_.state at_.before at_.after (raw (at_.rest.bytes + 24) cells widths)) =
        .ok (.int 0, at_.holding 3 ⟨holders, .int 0, free, true⟩) := by
    intro cells kept less widths left fewer first second third
    refine answers (step_const.trans (step_const.trans (step_const.trans ((written given at_ 0 (ty := .int 64) rfl rfl (by decide) first).trans
      ((step_inbounds (from' := 0) (to' := 8) rfl (by kernel_rfl) (inside _ (by decide)) (inside _ (by decide))).trans
        ((written given at_ 1 (ty := .ptr) (v := .int 0) rfl rfl (by decide) second).trans
          ((step_inbounds (from' := 0) (to' := 16) rfl (by kernel_rfl) (inside _ (by decide)) (inside _ (by decide))).trans
            (written given at_ 2 (ty := .ptr) (v := .int free) rfl rfl (by decide) third)))))))) rfl
  have clear : ∀ (off : Nat) (k : List (Nat × Val) → List (Nat × Nat) → M Unit), off + 8 ≤ 24 → pruneOverlapK off 8 at_.rest.cells at_.rest.widths k = k at_.rest.cells at_.rest.widths :=
    fun _ k small => behind_stays small at_.rest.words k
  match old with
  | none => exact steps (fun _ => clear 0 _ (by decide)) (fun _ => clear 8 _ (by decide)) (fun _ => clear 16 _ (by decide))
  | some ⟨_, _, _, true⟩ => exact steps (fun _ => clear 0 _ (by decide)) (fun _ => clear 8 _ (by decide)) (fun _ => clear 16 _ (by decide))
  | some ⟨_, _, _, false⟩ => exact steps (fun _ => clear 0 _ (by decide)) (fun _ => clear 8 _ (by decide)) (fun _ => clear 16 _ (by decide))

/-! ### Any calls at all, in any order -/

private theorem wrap_wrap_add (a b : Int) : wrap 64 (wrap 64 a + b) = wrap 64 (a + b) := by
  rw [wrap_eq_bmod 64 (by decide), wrap_eq_bmod 64 (by decide), wrap_eq_bmod 64 (by decide), Int.bmod_add_bmod]

private theorem wrap_wrap (a : Int) : wrap 64 (wrap 64 a) = wrap 64 a := by
  have h := wrap_wrap_add a 0
  rwa [Int.add_zero, Int.add_zero] at h

private theorem wrap_wrap_sub (a b : Int) : wrap 64 (wrap 64 a - b) = wrap 64 (a - b) := by
  rw [Int.sub_eq_add_neg, wrap_wrap_add, ← Int.sub_eq_add_neg]

private theorem word_hold (start : Int) (rest : List Call) : word start (.hold :: rest) = word (start + 1) rest := by
  unfold word
  congr 1
  simp only [holds, releases, Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg, Int.add_comm, Int.add_left_comm]

private theorem word_release (start : Int) (rest : List Call) : word start (.release :: rest) = word (start - 1) rest := by
  unfold word
  congr 1
  simp only [holds, releases, Int.natCast_add, Int.natCast_one, Int.sub_eq_add_neg, Int.neg_add, Int.add_assoc, Int.add_comm, Int.add_left_comm]

private theorem word_nil (start : Int) : word start [] = wrap 64 start := by
  unfold word holds releases
  rw [Int.natCast_zero, Int.add_zero, Int.sub_zero]

private theorem two_more (count n : Nat) : count + 2 + 2 * n = count + 2 * (n + 1) := by
  rw [Nat.mul_succ, Nat.add_assoc, Nat.add_comm 2]

/-- [CONCURRENCY-FIBER-LIFETIME] [CONCURRENCY-CHANNEL-LIFETIME] What becomes of an object under any calls of the two functions, in any
    order, from any holders word, wherever it lies, and whatever function stands at any address. While no release has found one holder, every
    call answers, no function is called and nothing in memory changes but the word: `start` plus the holds minus the releases. The release that
    finds one holder leaves the word at zero and calls the address in the object, exactly once, with the object itself and nothing else. The
    calls after it run on whatever that function left. A release of nothing never does anything.
    If false: a fiber or a channel is freed while an await, a send or a receive still reads it; or one that nobody holds any more stays in
    memory for ever (#359); or another function than its own frees it, or its own frees it twice; or a hold or a release cuts the list of dead
    handles, and every handle behind it is never let go; or a spawn that was refused, and so holds nothing, crashes the program when its holder
    lets go. -/
theorem lives_until_the_last_release (given : CallFn) (at_ : Place) (count : Nat) (start : Int) (link : Val) (free : Nat) (new : Bool) (trace : List Call) :
    calls given at_.address trace (at_.holding count ⟨wrap 64 start, link, free, new⟩) =
      match lastRelease start trace with
      | none => .ok ((), at_.holding (count + 2 * (holds trace + releases trace)) (Held.after ⟨start, link, free, new⟩ trace))
      | some (done, late) =>
        (given free [at_.address] >>= fun _ => calls given at_.address late) (at_.holding (count + 2 * (holds done + releases done) + 3) ⟨0, link, free, false⟩) := by
  induction trace generalizing start count new with
  | nil =>
    show _ = Except.ok ((), at_.holding count ⟨word start [], link, free, new && true⟩)
    rw [word_nil, Bool.and_true]; rfl
  | cons call rest ih =>
    cases call with
    | hold =>
      dsimp only [calls, Bind.bind]
      rw [hold_does]
      dsimp only
      rw [wrap_wrap_add, ih]
      dsimp only [lastRelease]
      cases lastRelease (start + 1) rest with
      | none =>
        dsimp only [Option.map, holds, releases, Held.after]
        rw [word_hold, two_more, Nat.succ_add]; cases new <;> rfl
      | some found =>
        dsimp only [Option.map, holds, releases]
        rw [two_more, Nat.succ_add]; rfl
    | release =>
      dsimp only [calls, Bind.bind]
      rw [release_does]
      dsimp only [lastRelease]
      rw [wrap_wrap, wrap_wrap_sub]
      by_cases one : wrap 64 start = 1
      · rw [if_pos one, if_pos one, ← wrap_wrap_sub, one]
        dsimp only [Bind.bind, holds, releases]
        rw [show wrap 64 (1 - 1) = 0 from by decide]
        cases given free [at_.address] (at_.holding (count + 3) ⟨0, link, free, false⟩) with
        | error e => rfl
        | ok answer => cases answer; rfl
      · rw [if_neg one, if_neg one]
        dsimp only
        rw [ih]
        cases lastRelease (start - 1) rest with
        | none =>
          dsimp only [Option.map, holds, releases, Held.after]
          rw [word_release, two_more]; cases new <;> rfl
        | some found =>
          dsimp only [Option.map, holds, releases]
          rw [two_more]; rfl
    | nothing =>
      dsimp only [calls, Bind.bind]
      rw [nothing_does]
      dsimp only
      rw [ih]
      dsimp only [lastRelease]
      cases lastRelease start rest <;> rfl

end EmittedFiberLifetime
