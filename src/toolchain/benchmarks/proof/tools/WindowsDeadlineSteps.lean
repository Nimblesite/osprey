/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
import FiberDeadlineProofs
import WindowsDeadlineCalls
/-! [IR-LEAN-DEADLINE-RELEASE] What each call of the Windows release does to the fiber, for every fiber and every clock: the premise
of `FiberDeadlineProofs.lean`. These read the code back, so none of them is a proof of Osprey by itself. -/
open LlvmSubset FiberDeadline
namespace WindowsDeadline

/-- What the code asks of the clock's answer: whether it is 0, and so whether the clock failed. -/
def answered (clock : Clock) : Bool := isZero 32 clock.answer
def reads (clock : Clock) (cutoff : Int) (_failed : Bool) : Bool := intLe (unsigned 64 cutoff) (unsigned 64 clock.count)
/-- The code finds that the time is up. -/
def past (clock : Clock) (cutoff : Int) : Bool := answered clock || reads clock cutoff (answered clock)

theorem enter_step (clock : Clock) (f : Fiber) :
    call .enter clock f = some (0, shielded f (moved f.shields 1)) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first (clockCall clock) (code .enter) []) (memory ⟨t, c, e, sh, cut, armed⟩) (value (isOpen (moved sh 1))) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending (clockCall clock) (code .enter) (first (clockCall clock) (code .enter) []) (value z)
      (memory ⟨t, c, e, sh, cut, armed⟩)) = some (0, ⟨t, c, e, moved sh 1, cut, oneIf (t && !c && z)⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call, one_named (named t c e)]
  exact ends _ t c e

theorem leave_step (clock : Clock) (f : Fiber) :
    call .leave clock f = some (0, shielded f (moved f.shields (-1))) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first (clockCall clock) (code .leave) []) (memory ⟨t, c, e, sh, cut, armed⟩) (value (isOpen (moved sh (-1)))) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending (clockCall clock) (code .leave) (first (clockCall clock) (code .leave) []) (value z)
      (memory ⟨t, c, e, sh, cut, armed⟩)) = some (0, ⟨t, c, e, moved sh (-1), cut, oneIf (t && !c && z)⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call, one_named (named t c e)]
  exact ends _ t c e

theorem ended_step (clock : Clock) (f : Fiber) :
    call .ended clock f = some (oneIf (f.timed && !f.committed && isOpen f.shields && f.expired), f) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first (clockCall clock) (code .ended) []) (memory ⟨t, c, e, sh, cut, armed⟩) (value (isOpen sh)) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending (clockCall clock) (code .ended) (first (clockCall clock) (code .ended) []) (value z)
      (memory ⟨t, c, e, sh, cut, armed⟩)) = some (oneIf (t && !c && z && e), ⟨t, c, e, sh, cut, armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call, one_named (named t c e)]
  exact ends _ t c e

theorem poll_step (clock : Clock) (f : Fiber) :
    call .poll clock f = some (oneIf (over past clock f), { f with expired := f.expired || over past clock f }) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have one : ∀ t c e, Named (first (clockCall clock) (code .poll) []) (memory ⟨t, c, e, sh, cut, armed⟩) (value (isOpen sh)) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have two : ∀ z t c e, Named (second (clockCall clock) (code .poll) (value z)) (memory ⟨t, c, e, sh, cut, armed⟩) (value (answered clock)) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have three : ∀ z t c e u, Named (third (clockCall clock) (code .poll) (value z) (value u)) (memory ⟨t, c, e, sh, cut, armed⟩)
      (value (reads clock cut u)) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    -- Only a fiber that is open, timed, not committed and not ended asks the clock.
    rotate_left 12
    · refine each ?_ ?_ <;> kernel_rfl
    all_goals (intro u; kernel_rfl)
  have ends : ∀ z t c e u q, left (ending (clockCall clock) (code .poll) (third (clockCall clock) (code .poll) (value z) (value u)) (value q) (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (oneIf (t && !c && z && (e || (u || q))), ⟨t, c, e || (t && !c && z && (e || (u || q))), sh, cut, armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    rotate_left 12
    · refine each (each ?_ ?_) (each ?_ ?_) <;> kernel_rfl
    all_goals (intro u q; kernel_rfl)
  rw [call, three_named (one t c e) (two _ t c e) (three _ t c e _)]
  exact ends _ t c e _ _

theorem commit_step (clock : Clock) (f : Fiber) :
    call .commit clock f = some (oneIf (accepts past clock f),
      { f with committed := f.committed || (f.timed && accepts past clock f), expired := f.expired || over past clock f,
               armed := if f.timed && accepts past clock f then 0 else f.armed }) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have one : ∀ t c e, Named (first (clockCall clock) (code .commit) []) (memory ⟨t, c, e, sh, cut, armed⟩) (value (isOpen sh)) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have two : ∀ z t c e, Named (second (clockCall clock) (code .commit) (value z)) (memory ⟨t, c, e, sh, cut, armed⟩) (value (answered clock)) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have three : ∀ z t c e u, Named (third (clockCall clock) (code .commit) (value z) (value u)) (memory ⟨t, c, e, sh, cut, armed⟩)
      (value (reads clock cut u)) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    -- Only a fiber that is open, timed, not committed and not ended asks the clock.
    rotate_left 12
    · refine each ?_ ?_ <;> kernel_rfl
    all_goals (intro u; kernel_rfl)
  have ends : ∀ z t c e u q, left (ending (clockCall clock) (code .commit) (third (clockCall clock) (code .commit) (value z) (value u)) (value q) (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (oneIf (!t || !(e || (t && !c && z && (e || (u || q))))),
        ⟨t, c || (t && (!t || !(e || (t && !c && z && (e || (u || q)))))), e || (t && !c && z && (e || (u || q))), sh, cut,
          if t && (!t || !(e || (t && !c && z && (e || (u || q))))) then 0 else armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    rotate_left 12
    · refine each (each ?_ ?_) (each ?_ ?_) <;> kernel_rfl
    all_goals (intro u q; kernel_rfl)
  rw [call, three_named (one t c e) (two _ t c e) (three _ t c e _)]
  exact ends _ t c e _ _

theorem started_step (f : Fiber) : started f = some (shielded f f.shields) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first alone begins
      [.ptr 2 0]) (memoryWith (.int 0) ⟨t, c, e, sh, cut, armed⟩) (value (isOpen sh)) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, (left (ending alone begins
      (first alone begins [.ptr 2 0]) (value z)
      (memoryWith (.int 0) ⟨t, c, e, sh, cut, armed⟩))).map (·.2) = some ⟨t, c, e, sh, cut, oneIf (t && !c && z)⟩ := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [started, one_named (named t c e)]
  exact ends _ t c e

theorem steps (op : Op) (clock : Clock) (f : Fiber) :
    call op clock f = some (said past op clock f, stepped past op clock f) := by
  cases op with
  | enter => exact enter_step clock f
  | leave => exact leave_step clock f
  | poll => exact poll_step clock f
  | ended => exact ended_step clock f
  | commit => exact commit_step clock f

/-! ### The clock -/

theorem early_is_not_past {clock : Clock} {cutoff : Int} (early : clock.early cutoff) : past clock cutoff = false := by
  have read : answered clock = false := (isZero_iff (by decide) (fun _ => rfl) clock.answer).trans (decide_eq_false early.1)
  have before : reads clock cutoff false = false := by
    rw [← Bool.not_eq_true, reads, intLe_iff]; exact Int.not_le.mpr early.2
  rw [past, read, before]; rfl

theorem late_is_past {clock : Clock} {cutoff : Int} (late : ¬clock.early cutoff) : past clock cutoff = true := by
  cases unread : answered clock with
  | true => rw [past, unread]; rfl
  | false =>
    have read := of_decide_eq_false ((isZero_iff (by decide) (fun _ => rfl) clock.answer).symm.trans unread)
    have passed : reads clock cutoff false = true := (intLe_iff _ _).mpr (Int.not_lt.mp fun before => late ⟨read, before⟩)
    rw [past, unread, passed]; rfl

end WindowsDeadline
