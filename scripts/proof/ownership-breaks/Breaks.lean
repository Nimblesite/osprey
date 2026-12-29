import EmittedOwnershipHeap
import TrackedHeap.Samples
/-! [IR-LEAN-OWNERSHIP-RT] Runs the compiled ownership runtime on ordinary inputs and compares each answer, and the memory left behind, with what the
theorem of that name in `EmittedOwnershipRuntime.lean` or `EmittedOwnershipLives.lean` claims. `ownership-runtime-ir-lean.sh` runs it on the runtime as
it ships, where every line has to say `true`, and on broken versions of the C code, where the theorems that the break makes false have to say
`false`. It is no proof: it shows that a broken runtime makes the claim itself false, and not only its proof stale. -/
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Samples EmittedOwnershipHeap

def counts : List Int := [0, 1, 2, 3, 9, 17, 18, 2147483646, 2147483647, -1, -2147483648]
/-- A block without pointers, a handle of a fiber, a handle of a channel, and an `EXTERN` block that is no handle. -/
def layouts : List Int := [0, 518, 774, 262]
def blocks : List Heap := heaps counts layouts body
def ours : List Heap := blocks.filter (knows · body)
def strangers : List (Heap × Nat) := others [0, 518]

def ends := ended .ownership

/-- What the function does to each block of ours, and to each address that is none. -/
def does (index : Nat) (leaves : Heap → Heap) (heaps : List Heap) : Bool :=
  heaps.all fun h => ends (leaves h) body nothing (run index [.int body] h body trace)
def spares (index : Nat) : Bool := strangers.all fun (h, p) => ends h p nothing (run index [.int p] h p trace)

def called (h : Heap) (calls' : List Call) (wanted : Heap) : Bool :=
  ends wanted body nothing ((calls h.far body calls' (state .ownership h body (alone h) trace)).map fun (_, st) => (nothing, st))

def mixed : List Call := [.take, .free, .share, .hold, .free, .free]
def owners (count : Int) (handle : Bool) : List Heap := ours.filter fun h => h.count == count && isHandle h.layout == handle

def sizes : List Int := [-9, -1, 0, 1, 64, 4294967295, 4294967296, 9223372036854775807]
def allocates : Allocator := fun size layout zero => if size < 0 then 1 else 1000 + size % 4096 + layout + zero
def requests : Bool := [0, 1].all fun threads => sizes.all fun size => [0, 7, 263].all fun layout =>
  let h : Heap := { mark := 0, threads, page := 0, word := 0, base, layout := 0, count := 1, size := 48, handed := 6, far := 0 }
  let (answer, left) := requested allocates h size layout 1
  ends left body (.int answer) (call allocates h.far body EmittedOwnRt.«arc_request» [.int size, .int layout, .int 1] (state .ownership h body (alone h) trace))

def claims : List (String × Bool) := [
  ("EmittedOwnershipRuntime.free_lets_go", does EmittedOwnRt.«tracked_drop» freed ours),
  ("EmittedOwnershipRuntime.free_leaves_others", spares EmittedOwnRt.«tracked_drop»),
  ("EmittedOwnershipRuntime.retain_takes", does EmittedOwnRt.«osp_retain» taken ours),
  ("EmittedOwnershipRuntime.retain_leaves_others", spares EmittedOwnRt.«osp_retain»),
  ("EmittedOwnershipRuntime.retain_body_takes", does EmittedOwnRt.«osp_retain_body» taken blocks),
  ("EmittedOwnershipRuntime.retain_body_null", (heaps counts [0] 0).all fun h => ends h 0 nothing (run EmittedOwnRt.«osp_retain_body» [.int 0] h 0 trace)),
  ("EmittedOwnershipRuntime.share_adds_sharer", does EmittedOwnRt.«osp_ownership_share» shared ours),
  ("EmittedOwnershipRuntime.share_leaves_others", spares EmittedOwnRt.«osp_ownership_share»),
  ("EmittedOwnershipRuntime.hold_adds_sharer", does EmittedOwnRt.«osp_mem_snapshot_hold» held ours),
  ("EmittedOwnershipRuntime.hold_leaves_others", spares EmittedOwnRt.«osp_mem_snapshot_hold»),
  ("EmittedOwnershipRuntime.request_answers", requests),
  ("EmittedOwnershipLives.nobody_frees_it", (ours.filter (·.count ≤ 0)).all fun h => called h mixed h),
  ("EmittedOwnershipLives.handover", (owners 1 false).all fun h => called h [.take, .free] h),
  ("EmittedOwnershipLives.taken_twice_is_kept", (owners 1 false).all fun h => [[], mixed].all fun more => called h (.take :: .take :: more) (keptForGood h)),
  -- Two owners more than the first, then three frees.
  ("EmittedOwnershipLives.freed_by_the_last", (owners 1 true).all fun h => called h [.share, .hold, .free, .free] h &&
    called h [.hold, .take, .free, .free, .free] { h with handed := h.handed + 1 })]

def main : IO Unit := report claims
