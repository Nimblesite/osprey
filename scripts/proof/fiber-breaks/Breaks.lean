import EmittedFiberObject
import TrackedHeap.Samples
/-! [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] Runs the compiled holder count on ordinary inputs and compares each answer with what the theorem of
that name in `EmittedFiberLifetime.lean` claims. `ownership-runtime-ir-lean.sh --fiber` runs it on the runtime as it ships, where every line has to
say `true`, and on broken versions of the C code, where the theorems that the break makes false have to say `false`. It is no proof. -/
open LlvmSubset EmittedFiberObject

def words : List Int := [0, 1, 2, 3, -5, 9223372036854775807, -9223372036854775808]
/-- No handle behind this one, one that is a number, and one in a block. -/
def links : List Val := [.int 0, .int 4096, .ptr 5 0]
def frees : List Nat := [7, 0, 4198400]

/-- Every list of up to four calls. -/
def traces : List (List Call) :=
  let longer := fun shorter => [] :: shorter.flatMap fun trace => [Call.hold :: trace, Call.release :: trace]
  longer (longer (longer (longer [[]])))

/-- Whether no release of the calls finds the word at one. -/
def noneFrees (start : Int) (trace : List Call) : Bool :=
  (List.range trace.length).all fun i => match trace.drop i with
    | .release :: _ => word start (trace.take i) != 1
    | _ => true

def answers (ran : Except Fault Seen) (claimed : Seen) : Bool :=
  match ran with
  | .ok left => decide (left = claimed)
  | .error _ => false

/-- What the claim says of each object. -/
def objects (claim : Int → Val → Nat → Bool) : Bool := words.all fun w => links.all fun link => frees.all fun free => claim w link free

def claims : List (String × Bool) := [
  ("EmittedFiberLifetime.made_with_its_holders", objects fun w link free => [1, 2].all fun holders =>
    answers (seen (run EmittedRuntime.«held_init» [.ptr 0 0, .int holders, .int free] (object true w link 5 [])))
      ⟨true, some (.int holders), some (.int 0), some (.int free), none⟩),
  ("EmittedFiberLifetime.release_of_nothing", objects fun w link free =>
    answers (seen (run EmittedRuntime.«held_release» [.int 0] (object true w link free []))) ⟨true, some (.int w), some link, some (.int free), none⟩),
  ("EmittedFiberLifetime.stays_while_held", objects fun w link free => (traces.filter (noneFrees w)).all fun trace =>
    answers (seen (calls trace (object true w link free []))) ⟨true, some (.int (word w trace)), some link, some (.int free), none⟩),
  ("EmittedFiberLifetime.last_release_frees", objects fun w link free => (traces.filter fun t => noneFrees w t && word w t == 1).all fun before =>
    answers (seen (calls (before ++ [.release]) (object true w link free []))) ⟨false, some (.int 0), some link, some (.int free), some (.int free)⟩)]

def main : IO Unit := TrackedHeap.Samples.report claims
