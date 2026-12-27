import CompareStops
import WindowsDeadlineCalls
/-! [IR-LEAN-DEADLINE-WINDOWS] What each call does to the fiber, for every fiber and every clock: the facts that
`EmittedWindowsDeadline.lean` puts together over any order of calls. These read the code back, so none of them is a proof
of Osprey by itself. -/
open LlvmSubset
namespace WindowsDeadline

/-- Whether no `finally` is open, as the code finds out. -/
def isOpen (shields : Int) : Bool := intEq (asSigned 32 shields) 0
/-- Whether the clock answered that it failed. -/
def failed (clock : Clock) : Bool := intEq (asSigned 32 clock.answer) 0
def atCutoff (clock : Clock) (cutoff : Int) : Bool := intLe (unsigned 64 cutoff) (unsigned 64 clock.count)
def past (clock : Clock) (cutoff : Int) : Bool := failed clock || atCutoff clock cutoff

/-- The deadline ends the fiber's work now. -/
def over (clock : Clock) (f : Fiber) : Bool :=
  f.timed && !f.committed && isOpen f.shields && (f.expired || past clock f.cutoff)

/-- The number of open `finally` clauses after one more or one less, a word as the code leaves it. -/
def moved (shields by' : Int) : Int := wrap 32 (signedAddFast 33 shields by')

def shielded (f : Fiber) (shields : Int) : Fiber :=
  { f with shields, armed := flag (f.timed && !f.committed && isOpen shields) }

/-- A comparison with a 32-bit word, or of a time with the cutoff. -/
def compares : Instr → Bool
  | .icmp _ .eq (.int 32) _ _ | .icmp _ .uge (.int 64) _ _ => true
  | _ => false

def value (b : Bool) : Val := .int (if b then 1 else 0)

section
variable (op : Op) (clock : Clock)

def entry : Block := (code op).blocks.headD ⟨[], [], .unreachable⟩

/-- To the first comparison. -/
def first : M Halt := go compares (windowsCall clock) 16 (code op) 15 (entry op).body (entry op).term []

/-- To the next one, after the last was named `b`. -/
def next (m : M Halt) (b : Bool) : M Halt := m >>= fun h => goOn compares (windowsCall clock) 16 (code op) (name (value b) h)

def ending (m : M Halt) (b : Bool) : M Val := m >>= fun h => finish (windowsCall clock) 16 (code op) (name (value b) h)

theorem run_is_first (s : St) : run op clock s = (first op clock >>= finish (windowsCall clock) 16 (code op)) s := by
  unfold first
  rw [finish_go]
  cases op <;> kernel_rfl

theorem goOn_finish (h : Halt) : (goOn compares (windowsCall clock) 16 (code op) h >>= finish (windowsCall clock) 16 (code op))
    = finish (windowsCall clock) 16 (code op) h := by
  cases h with
  | inl v => rfl
  | inr s => exact finish_go ..

/-- The comparison at this stop answered `b`, if the run got there. -/
def Named (m : M Halt) (s : St) (b : Bool) : Prop := newest (m s) (value b) = value b

theorem ending_named {m : M Halt} {s : St} {b : Bool} (named : Named m s b) :
    (m >>= finish (windowsCall clock) 16 (code op)) s = ending op clock m b s := by
  rw [M.bind_def, ← name_newest named]
  simp only [ending, M.bind_def]
  cases m s with
  | error e => rfl
  | ok r => cases r; rfl

theorem ending_next (m : M Halt) (b : Bool) (s : St) :
    ending op clock m b s = (next op clock m b >>= finish (windowsCall clock) 16 (code op)) s := by
  simp only [ending, next, M.bind_assoc, goOn_finish]
end

/-- A call, once its comparisons are named. -/
def left (r : Except Fault (Val × St)) : Option (Int × Fiber) :=
  match r with
  | .ok (.int answer, s) => (readFiber s).map fun left => (answer, left)
  | _ => none

theorem call_eq (op : Op) (clock : Clock) (f : Fiber) : call op clock f = left (run op clock (memory f)) := rfl

theorem enter_step (clock : Clock) (f : Fiber) :
    call .enter clock f = some (0, shielded f (moved f.shields 1)) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first .enter clock) (memory ⟨t, c, e, sh, cut, armed⟩) (isOpen (moved sh 1)) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending .enter clock (first .enter clock) z (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (0, ⟨t, c, e, moved sh 1, cut, flag (t && !c && z)⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call_eq, run_is_first, ending_named _ _ (named t c e)]
  exact ends _ t c e

theorem leave_step (clock : Clock) (f : Fiber) :
    call .leave clock f = some (0, shielded f (moved f.shields (-1))) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first .leave clock) (memory ⟨t, c, e, sh, cut, armed⟩) (isOpen (moved sh (-1))) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending .leave clock (first .leave clock) z (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (0, ⟨t, c, e, moved sh (-1), cut, flag (t && !c && z)⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call_eq, run_is_first, ending_named _ _ (named t c e)]
  exact ends _ t c e

theorem ended_step (clock : Clock) (f : Fiber) :
    call .ended clock f = some (flag (f.timed && !f.committed && isOpen f.shields && f.expired), f) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  have named : ∀ t c e, Named (first .ended clock) (memory ⟨t, c, e, sh, cut, armed⟩) (isOpen sh) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have ends : ∀ z t c e, left (ending .ended clock (first .ended clock) z (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (flag (t && !c && z && e), ⟨t, c, e, sh, cut, armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  rw [call_eq, run_is_first, ending_named _ _ (named t c e)]
  exact ends _ t c e

/-- A call that may read the clock, with its three comparisons named. -/
def named3 (op : Op) (clock : Clock) (z u q : Bool) : M Val :=
  ending op clock (next op clock (next op clock (first op clock) z) u) q

theorem three_named {op : Op} {clock : Clock} {s : St} {z u q : Bool} (one : Named (first op clock) s z)
    (two : Named (next op clock (first op clock) z) s u)
    (three : Named (next op clock (next op clock (first op clock) z) u) s q) :
    run op clock s = named3 op clock z u q s := by
  rw [run_is_first, ending_named _ _ one, ending_next, ending_named _ _ two, ending_next, ending_named _ _ three]
  rfl

theorem poll_step (clock : Clock) (f : Fiber) :
    call .poll clock f = some (flag (over clock f), { f with expired := f.expired || over clock f }) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  obtain ⟨answer, count⟩ := clock
  have one : ∀ t c e, Named (first .poll ⟨answer, count⟩) (memory ⟨t, c, e, sh, cut, armed⟩) (isOpen sh) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have two : ∀ z t c e, Named (next .poll ⟨answer, count⟩ (first .poll ⟨answer, count⟩) z)
      (memory ⟨t, c, e, sh, cut, armed⟩) (failed ⟨answer, count⟩) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have three : ∀ z t c e u, Named (next .poll ⟨answer, count⟩ (next .poll ⟨answer, count⟩ (first .poll ⟨answer, count⟩) z) u)
      (memory ⟨t, c, e, sh, cut, armed⟩) (atCutoff ⟨answer, count⟩ cut) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    -- Only a fiber that is open, timed, not committed and not ended asks the clock.
    rotate_left 12
    · refine each ?_ ?_ <;> kernel_rfl
    all_goals (intro u; kernel_rfl)
  have ends : ∀ z t c e u q, left (named3 .poll ⟨answer, count⟩ z u q (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (flag (t && !c && z && (e || (u || q))), ⟨t, c, e || (t && !c && z && (e || (u || q))), sh, cut, armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    rotate_left 12
    · refine each (each ?_ ?_) (each ?_ ?_) <;> kernel_rfl
    all_goals (intro u q; kernel_rfl)
  rw [call_eq, three_named (one t c e) (two _ t c e) (three _ t c e _)]
  exact ends _ t c e _ _

/-- A result is accepted unless the deadline has ended any of the fiber's work, now or before. -/
def accepts (clock : Clock) (f : Fiber) : Bool := !f.timed || !(f.expired || over clock f)

theorem commit_step (clock : Clock) (f : Fiber) :
    call .commit clock f = some (flag (accepts clock f),
      { f with committed := f.committed || (f.timed && accepts clock f), expired := f.expired || over clock f,
               armed := if f.timed && accepts clock f then 0 else f.armed }) := by
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  obtain ⟨answer, count⟩ := clock
  have one : ∀ t c e, Named (first .commit ⟨answer, count⟩) (memory ⟨t, c, e, sh, cut, armed⟩) (isOpen sh) := by
    unfold Named
    iterate 3 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have two : ∀ z t c e, Named (next .commit ⟨answer, count⟩ (first .commit ⟨answer, count⟩) z)
      (memory ⟨t, c, e, sh, cut, armed⟩) (failed ⟨answer, count⟩) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    all_goals kernel_rfl
  have three : ∀ z t c e u, Named (next .commit ⟨answer, count⟩ (next .commit ⟨answer, count⟩ (first .commit ⟨answer, count⟩) z) u)
      (memory ⟨t, c, e, sh, cut, armed⟩) (atCutoff ⟨answer, count⟩ cut) := by
    unfold Named
    iterate 4 all_goals refine each ?_ ?_
    -- Only a fiber that is open, timed, not committed and not ended asks the clock.
    rotate_left 12
    · refine each ?_ ?_ <;> kernel_rfl
    all_goals (intro u; kernel_rfl)
  have ends : ∀ z t c e u q, left (named3 .commit ⟨answer, count⟩ z u q (memory ⟨t, c, e, sh, cut, armed⟩))
      = some (flag (!t || !(e || (t && !c && z && (e || (u || q))))), ⟨t, c || (t && (!t || !(e || (t && !c && z && (e || (u || q)))))), e || (t && !c && z && (e || (u || q))), sh, cut,
        if t && (!t || !(e || (t && !c && z && (e || (u || q))))) then 0 else armed⟩) := by
    iterate 4 all_goals refine each ?_ ?_
    rotate_left 12
    · refine each (each ?_ ?_) (each ?_ ?_) <;> kernel_rfl
    all_goals (intro u q; kernel_rfl)
  rw [call_eq, three_named (one t c e) (two _ t c e) (three _ t c e _)]
  exact ends _ t c e _ _

end WindowsDeadline
