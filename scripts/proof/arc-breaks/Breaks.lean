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

/-- What the function does to each block of ours, and to each address that is none. -/
def does (index : Nat) (more : List Val) (leaves : Heap → Heap) : Bool :=
  ((ours.map (·, body)) ++ strangers).all fun (h, p) => ends (onOurs leaves h p) p nothing (run index (.int p :: more) h p trace)

def called (h : Heap) (p : Nat) (calls' : List Call) : Bool :=
  ends (onOurs (lifetime calls') h p) p nothing ((calls h.far p calls' (state .arc h p (alone h) trace)).map fun (_, st) => (nothing, st))

def mixed : List Call := [.retain, .drop, .retain, .retain, .drop, .drop, .drop]
/-- Two owners stay, or leave one, or none, or none long before the last call. -/
def traces : List (List Call) := [[], mixed, mixed ++ [.drop], mixed ++ .drop :: mixed]

def claims : List (String × Bool) := [
  ("EmittedArcRuntime.drop_does", does EmittedArc.«tracked_drop» [] dropped),
  ("EmittedArcRuntime.retain_does", does EmittedArc.«osp_retain» [] retained),
  ("EmittedArcRuntime.retain_body_does", (blocks.all fun h => ends (retained h) body nothing (run EmittedArc.«osp_retain_body» [.int body] h body trace)) &&
    (heaps counts [0, 7] 0).all fun h => ends h 0 nothing (run EmittedArc.«osp_retain_body» [.int 0] h 0 trace)),
  ("EmittedArcRuntime.sole_owner_says", blocks.all fun h => layouts.all fun layout =>
    ends h body (flag (h.count == 1 && h.layout == layout)) (run EmittedArc.«osp_mem_sole_owner» [.int body, .int layout] h body trace)),
  ("EmittedArcRuntime.set_layout_does", layouts.all fun layout => does EmittedArc.«osp_mem_set_layout» [.int layout] (laidOut · layout)),
  ("EmittedArcRuntime.lives_until_the_last_release", traces.all fun calls' =>
    ((ours.map (·, body)) ++ strangers).all fun (h, p) => called h p calls')]

def main : IO Unit := report claims
