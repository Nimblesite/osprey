import LlvmSubset.Given
import EmittedRuntime
/-! [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] The object that a fiber and a channel begin with, as the compiled `held_init`, `held_hold` and
`held_release` find it: anywhere in any memory, with whatever a fiber or a channel keeps behind its first 24 bytes. `EmittedFiberLifetime.lean`
states its theorems with these words, and `fiber-breaks/Breaks.lean` asks the compiled code with them. -/
namespace EmittedFiberObject
open LlvmSubset LlvmSubset.Given

/-- A held object. -/
structure Held where
  /-- The number of holders, at byte 0. -/
  holders : Int
  /-- The next dead handle, at byte 8. -/
  link : Val
  /-- The address of the function that frees it, at byte 16. -/
  free : Nat
  /-- What was written last: the whole object, as `held_init` does, or its holders alone. -/
  new : Bool

/-- What a fiber or a channel keeps behind the first 24 bytes: how many bytes, and the words in them, each with its distance from there and its width. -/
structure Behind where
  bytes : Nat
  words : List (Nat × Val × Nat)

def Behind.cells (rest : Behind) : List (Nat × Val) := rest.words.map fun word => (word.1 + 24, word.2.1)
def Behind.widths (rest : Behind) : List (Nat × Nat) := rest.words.map fun word => (word.1 + 24, word.2.2)

/-- The block of a held object. -/
def block (o : Held) (rest : Behind) : Blk :=
  if o.new then raw (rest.bytes + 24) ((16, .int o.free) :: (8, o.link) :: (0, .int o.holders) :: rest.cells) ((16, 8) :: (8, 8) :: (0, 8) :: rest.widths)
  else raw (rest.bytes + 24) ((0, .int o.holders) :: (16, .int o.free) :: (8, o.link) :: rest.cells) ((0, 8) :: (16, 8) :: (8, 8) :: rest.widths)

/-- Where the object is: any memory, with the blocks `before` it and those `after` it. -/
structure Place where
  state : St
  before : Mem
  after : Mem
  rest : Behind

/-- The object's address. -/
def Place.address (at_ : Place) : Val := .ptr at_.before.length 0

/-- The memory with the object `o` there, after `count` reads and writes of it. -/
def Place.holding (at_ : Place) (count : Nat) (o : Held) : St :=
  among (touched at_.before.length count at_.state) at_.before at_.after (block o at_.rest)

/-- The memory before `held_init`: the first 24 bytes were never written, or they hold another object. -/
def Place.found (at_ : Place) : Option Held → St
  | none => among at_.state at_.before at_.after (raw (at_.rest.bytes + 24) at_.rest.cells at_.rest.widths)
  | some old => at_.holding 0 old

/-- Run a compiled function. `given` is whatever stands at the address that it calls. -/
def run (given : CallFn) (index : Nat) (args : List Val) : M Val := runGiven EmittedRuntime.module given index args

/-- One call: one more hold on the object, one let go, or a release of nothing (NULL), as after a spawn that was refused. -/
inductive Call where
  | hold
  | release
  | nothing

/-- The compiled functions, called in this order on the object at `address`. -/
def calls (given : CallFn) (address : Val) : List Call → M Unit
  | [] => pure ()
  | .hold :: rest => do
    let _ ← run given EmittedRuntime.«held_hold» [address]
    calls given address rest
  | .release :: rest => do
    let _ ← run given EmittedRuntime.«held_release» [address]
    calls given address rest
  | .nothing :: rest => do
    let _ ← run given EmittedRuntime.«held_release» [.int 0]
    calls given address rest

/-- How many of the calls take a hold. -/
def holds : List Call → Nat
  | [] => 0
  | .hold :: rest => holds rest + 1
  | .release :: rest | .nothing :: rest => holds rest

/-- How many of the calls let go. -/
def releases : List Call → Nat
  | [] => 0
  | .hold :: rest | .nothing :: rest => releases rest
  | .release :: rest => releases rest + 1

/-- The holders word after `done`, from `start`: one up for each hold, one down for each release, as a 64-bit word. -/
def word (start : Int) (done : List Call) : Int := wrap 64 (start + holds done - releases done)

/-- The calls before the last holder lets go, which is the first release that finds one holder, and those after it; `none` if nobody does. -/
def lastRelease (start : Int) : List Call → Option (List Call × List Call)
  | [] => none
  | .release :: rest => if wrap 64 start = 1 then some ([], rest) else (lastRelease (start - 1) rest).map fun (done, late) => (.release :: done, late)
  | .hold :: rest => (lastRelease (start + 1) rest).map fun (done, late) => (.hold :: done, late)
  | .nothing :: rest => (lastRelease start rest).map fun (done, late) => (.nothing :: done, late)

/-- The object `o` once these calls are done: only its holders have changed. -/
def Held.after (o : Held) (done : List Call) : Held :=
  { o with holders := word o.holders done, new := o.new && holds done + releases done == 0 }

end EmittedFiberObject
