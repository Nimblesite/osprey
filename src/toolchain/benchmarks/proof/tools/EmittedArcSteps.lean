/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] The steps that are ARC's alone: change the count and hand a block to the
   reclaim. `TrackedHeap/Steps.lean` has the ones it shares with ownership, and
   `EmittedArcRuntime.lean` puts the steps together. `EmittedArc` is generated on every run by `scripts/proof/arc-ir-lean.sh` from `memory_arc.c`,
   compiled with the command that builds `bin/memory_arc.o` in the release archives and nothing more.

   STAND-INS for the four compiled functions that these call and that are not proved here:
   - `heap_lock_shared`, `heap_unlock_shared`: a lock that faults when it is taken twice or given back by a stranger.
     Until it is taken, nothing but `g_heap_mt` may be read or written once a second thread has existed.
   - `arc_release_zero_locked`: counts its calls. It faults unless the lock is held and the block's count is 0.
   - `arc_holds_far`: any answer, the same for the same address.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedArc
import EmittedArcHeap
namespace EmittedArcSteps
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Steps EmittedArcHeap

/-! ### The functions that change the count, as compiled -/

section Counts
variable {h : Heap} {p : Nat}

/-- `arc_hold` leaves one owner more in the block and answers nothing. -/
theorem hold_adds (fits : Fits h p) (log : Trace) :
    Ends .arc { h with count := oneMore h.count } p true (.int 0) (step EmittedArc.«arc_hold» [.int (h.base + 8 : Nat)] (state .arc h p true log)) := by
  refine .on (turns (by step_all [loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
  rw [owned_says fits]
  by_cases owned : 0 < h.count
  · rw [decide_eq_true owned, if_pos rfl]
    refine .on (jumps (by step_all [up owned fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
    refine .on (answers (by step_all []) rfl) (.now ?_ rfl)
    rw [count_is fits _ (by kernel_rfl), oneMore, if_pos owned]
    by_cases last : h.count = 2147483647
    · rw [decide_eq_true last, if_pos rfl, if_pos last]
    · rw [decide_eq_false last, if_neg (by decide), if_neg last, if_neg last]
  · rw [decide_eq_false owned, if_neg (by decide)]
    refine .on (answers (by step_all []) rfl) (.now ?_ rfl)
    rw [oneMore, if_neg owned, if_neg fun last : h.count = 2147483647 => owned (last ▸ by decide)]

/-- `arc_let_go` leaves one owner less in the block, and says whether that was the last one. -/
theorem let_go_takes (fits : Fits h p) (log : Trace) :
    Ends .arc { h with count := oneLess h.count } p true (flag (decide (h.count = 1)))
      (step EmittedArc.«arc_let_go» [.int (h.base + 8 : Nat)] (state .arc h p true log)) := by
  refine .on (forks (by step_all [loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl rfl) ?_
  rw [owned_says fits]
  by_cases owned : 0 < h.count
  · rw [decide_eq_true owned, if_pos rfl]
    refine .on (jumps (by step_all [down owned fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
    refine .on (answers (by step_all []) rfl) (.now ?_ (congrArg flag (count_is fits 1 (by kernel_rfl))))
    rw [oneLess, if_pos owned]
  · rw [decide_eq_false owned, if_neg (by decide)]
    refine .on (answers (by step_all []) rfl) (.now ?_ ?_)
    · rw [oneLess, if_neg owned]
    · rw [decide_eq_false fun one : h.count = 1 => owned (one ▸ by decide)]; rfl
theorem oneMore_fits (fits : Fits h p) : -2147483648 ≤ oneMore h.count ∧ oneMore h.count < 2147483648 := by
  unfold oneMore
  by_cases last : h.count = 2147483647
  · rw [if_pos last]; decide
  · rw [if_neg last]
    by_cases owned : 0 < h.count
    · rw [if_pos owned]
      exact ⟨Int.le_trans (by decide) (Int.le_of_lt (Int.lt_trans owned (Int.lt_add_one_of_le (Int.le_refl _)))),
        Int.add_lt_add_right (Int.lt_iff_le_and_ne.mpr ⟨Int.le_of_lt_add_one fits.count_high, last⟩) 1⟩
    · rw [if_neg owned]; exact ⟨fits.count_low, fits.count_high⟩

theorem oneLess_fits (fits : Fits h p) : -2147483648 ≤ oneLess h.count ∧ oneLess h.count < 2147483648 := by
  unfold oneLess
  by_cases owned : 0 < h.count
  · rw [if_pos owned]
    exact ⟨Int.le_trans (by decide) (Int.sub_le_sub_right (Int.le_of_lt owned) 1), Int.lt_trans (Int.sub_lt_self _ (by decide)) fits.count_high⟩
  · rw [if_neg owned]; exact ⟨fits.count_low, fits.count_high⟩

end Counts

section Registry
variable {h : Heap} {p : Nat}

theorem reclaims (fits : Fits h p) (body : p = h.base + 16) (parked : h.count = 0) (log : Trace) :
    runtime h.far p EmittedArc.«arc_release_zero_locked» [.int p] (state .arc h p true log) =
      .ok (.int 0, state .arc { h with handed := h.handed + 1 } p true (((log.saw 5).saw 6).saw 6)) := by
  show reclaim p (state .arc h p true log) = _
  have header : (p : Int) - 8 = (h.base + 8 : Nat) := by
    rw [body]; exact Int.add_sub_cancel ((h.base + 8 : Nat) : Int) 8
  have zero : loadAt (.int 32) (.int (h.base + 8 : Nat)) (state .arc h p true log) = .ok (.int 0, state .arc h p true (log.saw 5)) :=
    (load_count fits).trans (by rw [parked])
  unfold reclaim
  dsimp only [Bind.bind]
  rw [header, zero]
  kernel_rfl

end Registry
end EmittedArcSteps
