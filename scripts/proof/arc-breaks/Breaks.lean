import EmittedArcHeap
/-! [IR-LEAN-ARC] Runs the compiled ARC runtime on ordinary inputs and compares each answer, and the memory left behind, with what
the theorem of that name in `EmittedArcRuntime.lean` claims. `arc-ir-lean.sh` runs it on the runtime as it ships, where every line has
to say `true`, and on broken versions of the C code, where the theorems that the break makes false have to say `false`. It is no proof:
it shows that a broken runtime makes the claim itself false, and not only its proof stale. -/
open LlvmSubset LlvmSubset.Placed EmittedArcHeap

/-- The run ended with `v` and left the heap `h`, whichever word of the header was written last. -/
def ended (h : Heap) (p : Nat) (v : Val) : Except Fault (Val × St) → Bool
  | .ok (answer, st) => answer == v && [true, false].any fun last => st.mem == memory h p (alone h) last
  | .error _ => false

def base : Nat := 5368754176
def body : Nat := base + 16
def stranger : Nat := body + 24


/-- A window that starts 1024 pages before the block's page, as the runtime opens it, and one that doesn't reach it. -/
def pages : List Int := [5120 - 1024, 5120 + 77]

def counts : List Int := [0, 1, 2, 5, 40, 2147483646, 2147483647, -1, -7, -2147483648]
def layouts : List Int := [0, 3, 7, 263, 513, -9]

/-- Every heap of those words, seen from the address `p`. The word's bit for `p` is set or not, and so is the far answer. -/
def heaps (p : Nat) : List Heap :=
  [0, 1].flatMap fun threads => pages.flatMap fun page => counts.flatMap fun count => [true, false].flatMap fun known => [0, 7].map fun layout =>
    let mine := (2 : Int) ^ (p / 8 % 64)
    { nul := 0, threads, page, word := if known then 5 * mine else 4 * mine, base, layout, count, size := 48, reclaimed := 6,
      far := if known then 1 else 0 }

def ours : List Heap := (heaps body).filter (knows · body)

def others : List (Heap × Nat) :=
  [body, stranger, body + 4, 0].flatMap fun p => ((heaps p).filter fun h => h.count == 5 && (p == 0 || !knows h p)).map (·, p)

def trace : Trace := ⟨[], false⟩

def nothing : Val := .int 0

def called (h : Heap) (calls' : List Call) (wanted : Heap) : Bool :=
  ended wanted body nothing ((calls h.far body calls' (state h body (alone h) trace)).map fun (_, st) => (nothing, st))

def mixed : List Call := [.retain, .drop, .retain, .retain, .drop, .drop, .drop]

def claims : List (String × Bool) := [
  ("drop_takes_one", ours.all fun h => ended (dropped h) body nothing (run EmittedArc.«tracked_drop» [.int body] h body trace)),
  ("drop_leaves_others", others.all fun (h, p) => ended h p nothing (run EmittedArc.«tracked_drop» [.int p] h p trace)),
  ("retain_adds_one", ours.all fun h => ended (retained h) body nothing (run EmittedArc.«osp_retain» [.int body] h body trace)),
  ("retain_leaves_others", others.all fun (h, p) => ended h p nothing (run EmittedArc.«osp_retain» [.int p] h p trace)),
  ("retain_body_adds_one", (heaps body).all fun h => ended (retained h) body nothing (run EmittedArc.«osp_retain_body» [.int body] h body trace)),
  ("retain_body_null", (heaps 0).all fun h => ended h 0 nothing (run EmittedArc.«osp_retain_body» [.int 0] h 0 trace)),
  ("sole_owner_says", (heaps body).all fun h => layouts.all fun layout =>
    ended h body (flag (h.count == 1 && h.layout == layout)) (run EmittedArc.«osp_mem_sole_owner» [.int body, .int layout] h body trace)),
  ("set_layout_writes", ours.all fun h => layouts.all fun layout =>
    ended (laidOut h layout) body nothing (run EmittedArc.«osp_mem_set_layout» [.int body, .int layout] h body trace)),
  ("set_layout_leaves_others", others.all fun (h, p) => layouts.all fun layout =>
    ended h p nothing (run EmittedArc.«osp_mem_set_layout» [.int p, .int layout] h p trace)),
  ("nobody_brings_it_back", (ours.filter (·.count ≤ 0)).all fun h => called h mixed h),
  ("every_trace", (ours.filter (·.count == 2)).all fun h => called h mixed { h with count := 1 } &&
    called h (mixed ++ [.drop]) { h with count := 0, reclaimed := h.reclaimed + 1 }),
  ("reclaimed_exactly_once", (ours.filter (·.count == 2)).all fun h =>
    called h (mixed ++ .drop :: mixed) { h with count := 0, reclaimed := h.reclaimed + 1 })]

def main : IO Unit := do
  for (name, holds) in claims do IO.println s!"{name} {holds}"
