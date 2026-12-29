import EmittedFiberObject
import TrackedHeap.Samples
/-! [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] Runs the compiled holder count on ordinary inputs and compares each answer with what the theorem of
that name in `EmittedFiberLifetime.lean` claims. `ownership-runtime-ir-lean.sh --fiber` runs it on the runtime as it ships, where every line has to
say `true`, and on broken versions of the C code, where the theorems that the break makes false have to say `false`. It is no proof. -/
open LlvmSubset LlvmSubset.Given EmittedFiberObject

deriving instance DecidableEq for OwnershipLedger.Action

def words : List Int := [0, 1, 2, 3, -5, 9223372036854775807, -9223372036854775808]
/-- No handle behind this one, one that is a number, and one in a block. -/
def links : List Val := [.int 0, .int 4096, .ptr 5 0]
def frees : List Nat := [7, 0, 4198400]

/-- Every list of up to three calls. -/
def traces : List (List Call) :=
  let longer := fun shorter => [] :: shorter.flatMap fun trace => [Call.hold :: trace, .release :: trace, .nothing :: trace]
  longer (longer (longer [[]]))

/-- An object alone in memory, and one between two others with a word behind it. -/
def places : List Place :=
  let other := raw 8 [(0, .int 9)] [(0, 8)]
  [⟨⟨[], [], none, [], 0⟩, [], [], ⟨0, []⟩⟩, ⟨⟨[], [], none, [], 0⟩, [other], [other], ⟨16, [(8, .int 77, 8)]⟩⟩]

/-- What may stand at an address: a function that notes who was called with what, one that frees its object as well, and one that fails. -/
def functions : List CallFn :=
  let noted : CallFn := fun f args s => .ok (.int 0, { s with mem := s.mem ++ [raw 0 ((0, .int f) :: args.map (0, ·)) []] })
  let gone : CallFn := fun f args s => (noted f args s).map fun (v, s) =>
    (v, { s with mem := match args with | [.ptr b _] => (s.mem[b]?.map fun blk => s.mem.set b { blk with live := false }).getD s.mem | _ => s.mem })
  [noted, gone, fun _ _ _ => .error .badArguments]

/-- The same answer, and the same memory with the same reads and writes behind it, or the same fault. -/
def same {α : Type} [DecidableEq α] : Except Fault (α × St) → Except Fault (α × St) → Bool
  | .ok (a, s), .ok (b, t) => decide (a = b ∧ s.mem = t.mem ∧ s.log = t.log)
  | .error e, .error f => decide (e = f)
  | _, _ => false

/-- What the claim says of each object, wherever it lies and whatever stands at the address in it. -/
def objects (claim : CallFn → Place → Int → Val → Nat → Bool) : Bool :=
  functions.all fun given => places.all fun at_ => words.all fun w => links.all fun link => frees.all fun free => claim given at_ w link free

def claims : List (String × Bool) := [
  ("EmittedFiberLifetime.made_with_its_holders", objects fun given at_ w link free => [1, 2].all fun holders =>
    [none, some ⟨w, link, 5, true⟩, some ⟨w, link, 5, false⟩].all fun old =>
      same (run given EmittedRuntime.«held_init» [at_.address, .int holders, .int free] (at_.found old)) (.ok (.int 0, at_.holding 3 ⟨holders, .int 0, free, true⟩))),
  ("EmittedFiberLifetime.lives_until_the_last_release", objects fun given at_ w link free => traces.all fun trace =>
    same (calls given at_.address trace (at_.holding 0 ⟨w, link, free, true⟩)) (match lastRelease w trace with
      | none => .ok ((), at_.holding (2 * (holds trace + releases trace)) (Held.after ⟨w, link, free, true⟩ trace))
      | some (done, late) =>
        (given free [at_.address] >>= fun _ => calls given at_.address late) (at_.holding (2 * (holds done + releases done) + 3) ⟨0, link, free, false⟩)))]

def main : IO Unit := TrackedHeap.Samples.report claims
