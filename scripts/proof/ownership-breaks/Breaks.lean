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
def does (index : Nat) (leaves : Heap → Heap) : Bool :=
  ((ours.map (·, body)) ++ strangers).all fun (h, p) => ends (onOurs leaves h p) p nothing (run index [.int p] h p trace)

def left (h : Heap) (p : Nat) (calls' : List Call) (wanted : Heap) : Bool :=
  ends wanted p nothing ((calls h.far p calls' (state .ownership h p (alone h) trace)).map fun (_, st) => (nothing, st))
def called (h : Heap) (p : Nat) (calls' : List Call) : Bool := left h p calls' (onOurs (after calls') h p)
def leaves (h : Heap) (calls' : List Call) (wanted : Heap) : Bool := left h body calls' wanted
def owners (count : Int) (handle : Bool) : List Heap := ours.filter fun h => h.count == count && isHandle h.layout == handle

def mixed : List Call := [.take, .free, .share, .hold, .free, .free]
/-- A handover, a block taken twice, a block that a snapshot holds, and a handle whose sharers all let go. -/
def traces : List (List Call) := [mixed, [.take, .free], .take :: .take :: mixed, [.hold, .free, .free], [.share, .hold, .free, .free], [.share, .hold, .free, .free, .free]]

def sizes : List Int := [-9, -1, 0, 1, 64, 4294967295, 4294967296, 9223372036854775807]
def allocates : Allocator := fun size layout zero => if size < 0 then 1 else 1000 + size % 4096 + layout + zero
def requests : Bool := [0, 1].all fun threads => sizes.all fun size => [0, 7, 263].all fun layout =>
  let h : Heap := { mark := 0, threads, page := 0, word := 0, base, layout := 0, count := 1, size := 48, handed := 6, far := 0 }
  let (answer, left) := requested allocates h size layout 1
  ends left body (.int answer) (call allocates h.far body EmittedOwnRt.«arc_request» [.int size, .int layout, .int 1] (state .ownership h body (alone h) trace))

def claims : List (String × Bool) := [
  ("EmittedOwnershipRuntime.free_does", does EmittedOwnRt.«tracked_drop» freed),
  ("EmittedOwnershipRuntime.retain_does", does EmittedOwnRt.«osp_retain» taken),
  ("EmittedOwnershipRuntime.retain_body_does", (blocks.all fun h => ends (taken h) body nothing (run EmittedOwnRt.«osp_retain_body» [.int body] h body trace)) &&
    (heaps counts [0] 0).all fun h => ends h 0 nothing (run EmittedOwnRt.«osp_retain_body» [.int 0] h 0 trace)),
  ("EmittedOwnershipRuntime.share_does", does EmittedOwnRt.«osp_ownership_share» shared),
  ("EmittedOwnershipRuntime.hold_does", does EmittedOwnRt.«osp_mem_snapshot_hold» held),
  ("EmittedOwnershipRuntime.request_answers", requests),
  ("EmittedOwnershipLives.any_calls", traces.all fun calls' => ((ours.map (·, body)) ++ strangers).all fun (h, p) => called h p calls'),
  ("EmittedOwnershipLives.nobody_frees_it", (ours.filter (·.count ≤ 0)).all fun h => leaves h mixed h),
  ("EmittedOwnershipLives.handover", (owners 1 false).all fun h => leaves h [.take, .free] h),
  ("EmittedOwnershipLives.taken_twice_is_kept", (owners 1 false).all fun h => [[], mixed].all fun more => leaves h (.take :: .take :: more) (keptForGood h)),
  -- Two owners more than the first, then three frees.
  ("EmittedOwnershipLives.freed_by_the_last", (owners 1 true).all fun h => leaves h [.share, .hold, .free, .free] h &&
    leaves h [.hold, .take, .free, .free, .free] { h with handed := h.handed + 1 })]

def main : IO Unit := report claims
