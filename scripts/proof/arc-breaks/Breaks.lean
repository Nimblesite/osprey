import EmittedArcHeap
import TrackedHeap.Samples
/-! [IR-LEAN-ARC] Runs the compiled ARC runtime on ordinary inputs and compares each answer, and the memory left behind, with what
the theorem of that name in `EmittedArcRuntime.lean` claims. `arc-ir-lean.sh` runs it on the runtime as it ships, where every line has
to say `true`, and on broken versions of the C code, where the theorems that the break makes false have to say `false`. It is no proof:
it shows that a broken runtime makes the claim itself false, and not only its proof stale. -/
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Samples EmittedArcHeap

def counts : List Int := [0, 1, 2, 5, 40, 2147483646, 2147483647, -1, -7, -2147483648]
def layouts : List Int := [0, 3, 7, 263, 513, -9]
def blocks : List Heap := heaps counts [0, 7] body
def ours : List Heap := blocks.filter (knows · body)
def strangers : List (Heap × Nat) := others [0, 7]

def ends := ended .arc

def called (h : Heap) (calls' : List Call) (wanted : Heap) : Bool :=
  ends wanted body nothing ((calls h.far body calls' (state .arc h body (alone h) trace)).map fun (_, st) => (nothing, st))

def mixed : List Call := [.retain, .drop, .retain, .retain, .drop, .drop, .drop]

def claims : List (String × Bool) := [
  ("EmittedArcRuntime.drop_takes_one", ours.all fun h => ends (dropped h) body nothing (run EmittedArc.«tracked_drop» [.int body] h body trace)),
  ("EmittedArcRuntime.drop_leaves_others", strangers.all fun (h, p) => ends h p nothing (run EmittedArc.«tracked_drop» [.int p] h p trace)),
  ("EmittedArcRuntime.retain_adds_one", ours.all fun h => ends (retained h) body nothing (run EmittedArc.«osp_retain» [.int body] h body trace)),
  ("EmittedArcRuntime.retain_leaves_others", strangers.all fun (h, p) => ends h p nothing (run EmittedArc.«osp_retain» [.int p] h p trace)),
  ("EmittedArcRuntime.retain_body_adds_one", blocks.all fun h => ends (retained h) body nothing (run EmittedArc.«osp_retain_body» [.int body] h body trace)),
  ("EmittedArcRuntime.retain_body_null", (heaps counts [0, 7] 0).all fun h => ends h 0 nothing (run EmittedArc.«osp_retain_body» [.int 0] h 0 trace)),
  ("EmittedArcRuntime.sole_owner_says", blocks.all fun h => layouts.all fun layout =>
    ends h body (flag (h.count == 1 && h.layout == layout)) (run EmittedArc.«osp_mem_sole_owner» [.int body, .int layout] h body trace)),
  ("EmittedArcRuntime.set_layout_writes", ours.all fun h => layouts.all fun layout =>
    ends (laidOut h layout) body nothing (run EmittedArc.«osp_mem_set_layout» [.int body, .int layout] h body trace)),
  ("EmittedArcRuntime.set_layout_leaves_others", strangers.all fun (h, p) => layouts.all fun layout =>
    ends h p nothing (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p trace)),
  ("EmittedArcRuntime.nobody_brings_it_back", (ours.filter (·.count ≤ 0)).all fun h => called h mixed h),
  ("EmittedArcRuntime.every_trace", (ours.filter (·.count == 2)).all fun h => called h mixed { h with count := 1 } &&
    called h (mixed ++ [.drop]) { h with count := 0, handed := h.handed + 1 }),
  ("EmittedArcRuntime.reclaimed_exactly_once", (ours.filter (·.count == 2)).all fun h =>
    called h (mixed ++ .drop :: mixed) { h with count := 0, handed := h.handed + 1 })]

def main : IO Unit := report claims
