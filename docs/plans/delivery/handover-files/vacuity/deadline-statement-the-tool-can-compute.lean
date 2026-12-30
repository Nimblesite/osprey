import EmittedLinuxDeadline
open LlvmSubset FiberDeadline LinuxDeadline
namespace Try
theorem joined (f : Fiber) (events : List (Op × Clock)) (now : Clock) (armed : Int) :
  ((started f).bind (history call events)).map (fun (heard, g) =>
      decide (Exact f events heard (¬now.early f.cutoff) (fun op => (call op now g).map (·.1)) g.armed)) = some true ∧
    (run (clockCall now) (code .poll) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .ended) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .commit) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 1, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .enter) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .leave) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) := by
  obtain ⟨⟨heard, g, ran, exact'⟩, outside⟩ := deadline_ends_exactly_the_late_work f events now armed
  refine ⟨?_, outside .poll, outside .ended, outside .commit, outside .enter, outside .leave⟩
  rw [ran]
  exact congrArg some (decide_eq_true exact')
end Try
