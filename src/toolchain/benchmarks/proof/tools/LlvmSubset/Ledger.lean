/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-GENERAL] Every run follows the ownership ledger.

   The interpreter changes memory only through `allocBlk`, `liveBlk`, `touch`
   and `killBlk`, and each of those is a step the ledger accepts
   (LlvmSubset/Memory.lean). Everything else is those four composed, so the
   property passes up through every definition to `runFn`. -/
import LlvmSubset.RuntimeLedger
namespace LlvmSubset
-- From here on `Preserves` is used only through its lemmas.
attribute [local irreducible] Preserves

theorem callExt_preserves (fuel : Nat) (name : Ext) (args : List Val) :
    Preserves (callExt fuel name args) := by
  have free := freeVal_preserves fuel
  have retain := retainVal_preserves
  have release := releaseVal_preserves fuel
  have made := allocated_preserves
  have appended := appendTo_preserves
  have grows := grownRun_preserves
  have owned := extListAppendTakeOwned_preserves fuel
  have ownedCursor := extListAppendTakeOwnedCursor_preserves fuel
  have chunk := extListReadChunk_preserves
  have counted := lengthOf_preserves
  have bounded := inBoundsOf_preserves
  have indexed := getAt_preserves
  have elemManaged := elemManagedOf_preserves
  have pushed := builderPush_preserves
  have sealed := builderSeal_preserves
  have tried := tryGetAt_preserves
  have slen := strLenCall_preserves
  have scmp := strCompareCall_preserves
  have sconcat := strConcatCall_preserves
  have sparts := strConcatPartsCall_preserves
  have sf := sprintfI64Call_preserves
  cases name <;> (simp only [callExt, extAlloc, extAllocTagged, extAllocTaggedNoinit, extFree,
    extRetain, extRelease, extListAppendOf, extListAppendTake, extListLength, extListInBounds,
    extListGet, extNullaryOk, extListEmpty, extListElemManaged,
    extBuilderNewOf, extBuilderPushBorrowed, extBuilderPushOf, extBuilderSeal, extListTryGet, extStrlen, extStrCompare, extStrConcat,
    extStrConcatParts, extSprintfI64, forceNat_eq]; preserve)

theorem rmwAt_preserves (op : RmwOp) (ty : Ty) (p operand : Val) :
    Preserves (rmwAt op ty p operand) := by
  have loaded := loadAt_preserves
  have stored := storeAt_preserves
  unfold rmwAt; preserve

theorem callAt_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (values : List Val) (target : Val) : Preserves (callAt callFn values target) := by
  cases target <;> (unfold callAt; preserve)

theorem execCall_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (env : Env) (dst : Option Nat) (args : List Nat) (callee : Callee) :
    Preserves (execCall callFn fuel env dst args callee) := by
  have external := callExt_preserves
  have indirect := callAt_preserves callFn called
  unfold execCall; preserve

theorem stayInside_preserves (p q : Val) : Preserves (stayInside p q) := by
  have snapshot := currentMem_preserves
  cases p <;> cases q <;> (unfold stayInside; preserve)

theorem execInstr_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (env : Env) (instr : Instr) : Preserves (execInstr callFn fuel env instr) := by
  have loaded := loadAt_preserves
  have stored := storeAt_preserves
  have atomic := rmwAt_preserves
  have calls := execCall_preserves callFn called fuel
  have inside := stayInside_preserves
  have lived := marked_preserves
  unfold execInstr; simp only [forceNat_eq]; preserve

theorem execBody_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (body : List Instr) : ∀ env, Preserves (execBody callFn fuel body env) := by
  have one := execInstr_preserves callFn called fuel
  induction body with
  | nil => intro env; unfold execBody; preserve
  | cons instr rest ih => intro env; unfold execBody; simp only [forcePrefix_eq]; preserve

theorem runBlocks_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (f : Func) (steps : Nat) :
    ∀ block env, Preserves (runBlocks callFn fuel f steps block env) := by
  have body := execBody_preserves callFn called fuel
  induction steps with
  | zero => intro block env; unfold runBlocks; preserve
  | succ n ih => intro block env; unfold runBlocks; rw [forcePrefix_eq]; preserve

theorem runFn_preserves (m : Module) (fuel : Nat) :
    ∀ index args, Preserves (runFn m fuel index args) := by
  induction fuel with
  | zero => intro index args; unfold runFn; preserve
  | succ n ih =>
    intro index args
    have blocks := runBlocks_preserves (runFn m n) ih n
    unfold runFn; preserve

/-- The general theorem. For every module the translator can write, every
    function in it, every argument list and every amount of fuel: a run that
    starts from a state the ledger accepts and answers at all took only steps
    the ledger accepts. It does not say that a run answers: a faulting run, a
    double free included, satisfies it. `answers_by_ledger` puts the two
    together for one function. -/
theorem run_follows_ledger (m : Module) (fuel index : Nat) (args : List Val) (s next : St)
    (v : Val) (good : Good s) (ran : runFn m fuel index args s = .ok (v, next)) : Good next := by
  exact (runFn_preserves m fuel index args).follows s v next ran good

/-- What the general theorem says of a function that is known to answer. `answers` is what a theorem about
    emitted code shows, for every input: the run ends, and what is observed of it is `result`. Then its log,
    which holds every allocation, read, write and free on the way, the runtime's included, is clean: nothing
    touches an allocation once it was freed. -/
theorem answers_by_ledger {α : Type} (observe : Val × St → α) {result : α} {m : Module} {fuel index : Nat}
    {args : List Val} {s : St} (good : Good s) (answers : (runFn m fuel index args s).map observe = .ok result) :
    ∃ v next, runFn m fuel index args s = .ok (v, next) ∧ observe (v, next) = result ∧
      OwnershipLedger.Clean next.log := by
  cases ran : runFn m fuel index args s with
  | error e => rw [ran] at answers; cases answers
  | ok found =>
    obtain ⟨v, next⟩ := found
    rw [ran] at answers
    exact ⟨v, next, rfl, Except.ok.inj answers, (run_follows_ledger m fuel index args s next v good ran).clean⟩

/-- [MEM-REFUSED-STOP] The general theorem about memory running out. For every
    module the translator can write, every function, every argument list and
    every start state: if a run answers from a heap with room for `room`
    blocks, it took some number `used` of them, and from every heap with at
    least `used` blocks it gives the same answer, and from every smaller heap
    it ends out of room: the runtime ended the run before anything was
    written for the refused block (`.memoryStop`), or a runtime function that
    answers NULL did so and this description follows the run no further
    (`.memoryNull`). No theorem that rests on this assumes that memory is
    there. -/
theorem run_for_every_heap (m : Module) (fuel index : Nat) (args : List Val) (s next : St) (room : Nat)
    (v : Val) (ran : runFn m fuel index args (s.withRoom room) = .ok (v, next)) :
    ∃ used, room = next.room + used ∧
      (∀ spare, runFn m fuel index args (s.withRoom (spare + used)) = .ok (v, next.withRoom spare)) ∧
      (∀ less, less < used → OutOfRoom (runFn m fuel index args (s.withRoom less))) :=
  (runFn_preserves m fuel index args).metered s room v next ran

/-- What `run_for_every_heap` says of a theorem about emitted code. Such a
    theorem shows that what is observed of a run from one heap is `result`.
    Where the observation does not look at the room and no faulting run is
    observed as `result`, the same holds from EVERY heap, or the run ended out
    of room. So the theorem assumes nothing about how much memory there is. -/
theorem every_heap {α : Type} (observe : Except Fault (Val × St) → α) {result : α} {m : Module}
    {fuel index : Nat} {args : List Val} {s : St} {room : Nat}
    (blind : ∀ v t n, observe (.ok (v, t.withRoom n)) = observe (.ok (v, t)))
    (answered : ∀ e, observe (.error e) ≠ result)
    (seen : observe (runFn m fuel index args (s.withRoom room)) = result) (heap : Nat) :
    observe (runFn m fuel index args (s.withRoom heap)) = result ∨
      OutOfRoom (runFn m fuel index args (s.withRoom heap)) := by
  cases ran : runFn m fuel index args (s.withRoom room) with
  | error e => rw [ran] at seen; exact absurd seen (answered e)
  | ok found =>
    obtain ⟨v, next⟩ := found
    rw [ran] at seen
    obtain ⟨used, _, up, down⟩ := run_for_every_heap m fuel index args s next room v ran
    cases Nat.lt_or_ge heap used with
    | inl short => exact .inr (down heap short)
    | inr enough =>
      left
      rw [← Nat.sub_add_cancel enough, up (heap - used), blind]
      exact seen

end LlvmSubset
