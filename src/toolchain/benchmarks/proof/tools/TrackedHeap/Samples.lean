import TrackedHeap
/-! [IR-LEAN-ARC] [IR-LEAN-OWNERSHIP-RT] Ordinary inputs for the compiled runtimes, on which `arc-breaks/Breaks.lean` and
`ownership-breaks/Breaks.lean` compare what the code does with what the theorems claim. No proof: it shows that a broken runtime makes a claim
itself false, and not only its proof stale. -/
namespace TrackedHeap.Samples
open LlvmSubset

/-- The run ended with `v` and left the heap `h`, whichever word of the header was written last. -/
def ended (manager : Manager) (h : Heap) (p : Nat) (v : Val) : Except Fault (Val × St) → Bool
  | .ok (answer, st) => answer == v && [true, false].any fun last => st.mem == memory manager h p (alone h) last
  | .error _ => false

/-- One block, and an address that is none. -/
def base : Nat := 5368754176
def body : Nat := base + 16
def stranger : Nat := body + 24

/-- A window that starts 1024 pages before the block's page, as the runtime opens it, and one that doesn't reach it. -/
def pages : List Int := [5120 - 1024, 5120 + 77]

/-- Every heap of those words, seen from the address `p`. The word's bit for `p` is set or not, and so is the far answer. -/
def heaps (counts layouts : List Int) (p : Nat) : List Heap :=
  [0, 1].flatMap fun threads => pages.flatMap fun page => counts.flatMap fun count => [true, false].flatMap fun known => layouts.map fun layout =>
    let mine := (2 : Int) ^ (p / 8 % 64)
    { mark := 0, threads, page, word := if known then 5 * mine else 4 * mine, base, layout, count, size := 48, handed := 6,
      far := if known then 1 else 0 }

/-- Addresses that the registry doesn't know, each with a heap that says so: NULL is one whatever its bit is. -/
def others (layouts : List Int) : List (Heap × Nat) :=
  [body, stranger, body + 4, 0].flatMap fun p => ((heaps [5] layouts p).filter fun h => p == 0 || !knows h p).map (·, p)

def trace : Trace := ⟨[], false⟩

def nothing : Val := .int 0

/-- A line for each theorem: its name, and whether the code does what it claims. -/
def report (claims : List (String × Bool)) : IO Unit := do
  for (name, holds) in claims do IO.println s!"{name} {holds}"

end TrackedHeap.Samples
