/- [IR-LEAN-ATOMIC] [CONCURRENCY-FIBER-LIFETIME] The holder count, proved of the
   code that runs. `EmittedRuntime` is generated on every run by
   scripts/proof/fiber-ir-lean.sh from the fiber runtime as clang compiles it
   (`held_hold` and `held_release` of handle_lifetime.h), so each statement is
   about those instructions, for every count at once.

   A held object is one allocation: the holders word at byte 0, the dead-list
   link at 8, the address of its `free` at 16. `freeing` stands for that
   function: it frees the object it is handed, and is the only function there
   is, so a run that ends with the object freed called exactly it, with
   exactly the object.

   `hold` and the three `release` theorems say what the compiled code does to
   the word and the object. The `_is_step` theorems say that this is
   `FiberLifetime.step`: the compiled `held_hold` is the model's `acquire`,
   the compiled `held_release` its `release`. Each compiled function touches
   the word through one `atomicrmw` and nowhere else, which the model takes as
   one step, so `FiberLifetime`'s theorems about every interleaving of steps
   are theorems about every interleaving of these functions. -/
import LlvmSubset
import FiberLifetime
import EmittedRuntime
namespace EmittedFiberLifetime
open LlvmSubset
open FiberLifetime (Fiber step ofHolders)

/-- The number the object's `free` field holds: its function's address. -/
def freeAt : Nat := 7

/-- The object's `free`: frees what it is handed. No other function exists. -/
def freeing : CallFn := fun index args =>
  match args with
  | [v] => if index = freeAt then do
      freeVal 2 v
      pure (.int 0)
    else fault .noFunction
  | _ => fault .badArguments

/-- A held object whose holders word is `word`, at allocation 0. -/
def held (word : Int) : St :=
  St.empty.allocated true 24 0 [(0, .int word), (8, .int 0), (16, .int freeAt)] .raw

/-- Run the compiled function numbered `index` on `args`. -/
def run (index : Nat) (args : List Val) : M Val :=
  match EmittedRuntime.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks freeing 4 ⟨entry :: rest⟩ 8 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- What is left: whether the object is still allocated, and its holders word. -/
structure Seen where
  alive : Bool
  word : Option Val
  deriving DecidableEq, Repr

def seen (ran : Except Fault (Val × St)) : Except Fault Seen :=
  ran.map fun (_, s) =>
    match s.mem[0]? with
    | some blk => ⟨blk.live, blk.cells.lookup 0⟩
    | none => ⟨false, none⟩

theorem hold_raw (word : Int) :
    seen (run EmittedRuntime.«held_hold» [.ptr 0 0] (held word))
      = .ok ⟨true, some (.int (wrap 64 (signedAddFast 65 word 1)))⟩ := by kernel_rfl

/-- `held_hold`: the count goes up by one, wrapped to the 64-bit word, and the
    object stays. -/
theorem hold (count : Nat) :
    seen (run EmittedRuntime.«held_hold» [.ptr 0 0] (held count))
      = .ok ⟨true, some (.int (wrap 64 ((count : Int) + 1)))⟩ := by kernel_rfl

/-- `held_release` by the last holder: the object is freed, through its own
    `free`, handed the object itself. -/
theorem release_last :
    seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held 1))
      = .ok ⟨false, some (.int 0)⟩ := by kernel_rfl

private def afterRmw (word : Int) : St :=
  { held word with
      mem := [⟨true, true, 24, 0,
        [(0, .int (wrap 64 (signedSubFast 65 word 1))), (8, .int 0), (16, .int freeAt)],
        .raw, 1, false, [(0, 8), (8, 8), (16, 8)]⟩]
      log := [(0, .read 0), (0, .read 0), (0, .alloc 0)] }

private def finishRelease (word cmp : Int) : Except Fault Seen :=
  let branch := leave EmittedRuntime.fn0
    [(6, .int cmp), (5, .int word), (4, .int 0), (3, .int 16), (2, .int 1), (1, .int 0), (0, .ptr 0 0)]
    (.condBr 6 2 [] 3 [])
  let finish : M Val := do
    let next ← liftM branch
    match next with
    | .inl v => pure v
    | .inr (block, env) => runBlocks freeing 4 EmittedRuntime.fn0 6 block env
  seen (finish (afterRmw word))

theorem split_release (word : Int) :
    seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held word)) =
      finishRelease word (if intEq (wrap 64 word) (wrap 64 1) then 1 else 0) := by kernel_rfl

private theorem finish_release_live (word : Int) :
    finishRelease word 0 = .ok ⟨true, some (.int (wrap 64 (signedSubFast 65 word 1)))⟩ := by kernel_rfl

private theorem finish_release_dead (word : Int) :
    finishRelease word 1 = .ok ⟨false, some (.int (wrap 64 (signedSubFast 65 word 1)))⟩ := by kernel_rfl

theorem release_raw (word : Int) :
    seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held word))
      = .ok ⟨!(intEq (wrap 64 word) 1), some (.int (wrap 64 (signedSubFast 65 word 1)))⟩ := by
  have wrapOne : wrap 64 1 = 1 := rfl
  rw [split_release, wrapOne]
  cases h : intEq (wrap 64 word) 1
  · exact finish_release_live word
  · exact finish_release_dead word

/-- `held_release` of no object touches nothing. -/
theorem release_null (word : Int) :
    seen (run EmittedRuntime.«held_release» [.int 0] (held word))
      = .ok ⟨true, some (.int word)⟩ := by kernel_rfl

/-- A count that fits the word is the word: `wrap`'s in-range branch, decided by
    `Nat.ble` against `2 ^ 63`, which the kernel computes, never `Int.bmod`'s
    division of a 64-bit literal, which it would unfold one successor at a time. -/
theorem wrap_count (count : Nat) (fits : count < 2 ^ 63) : wrap 64 (count : Int) = count := by
  have below : Nat.ble (2 ^ 63) count = false := by
    cases h : Nat.ble (2 ^ 63) count
    · rfl
    · exact absurd (Nat.le_of_ble_eq_true h) (Nat.not_le_of_gt fits)
  have inRange : (intLe (Int.negOfNat (2 ^ (64 - 1))) (count : Int)
      && intLt (count : Int) (Int.ofNat (2 ^ (64 - 1)))) = true := by
    change (true && !(Nat.ble (2 ^ 63) count)) = true
    rw [below]
    rfl
  rw [wrap, if_neg (by decide), forceNat_eq]
  exact if_pos inRange

theorem release_more (others : Nat) (fits : others + 2 < 2 ^ 63) :
    seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held ((others + 2 : Nat) : Int)))
      = .ok ⟨true, some (.int (wrap 64 (signedSubFast 65 ((others + 2 : Nat) : Int) 1)))⟩ := by
  rw [release_raw, wrap_count (others + 2) fits]
  rfl

private theorem count_decrement (others : Nat) :
    signedSubFast 65 ((others + 2 : Nat) : Int) 1 = ((others + 1 : Nat) : Int) := by
  change Int.ofNat (natSubAt 65 (others + 2) 1) = Int.ofNat (others + 1)
  rw [natSubAt_eq_sub, show others + 2 = (others + 1) + 1 from rfl, Nat.add_sub_cancel]

/-- The model state a result stands for. -/
def model : Seen → Option Fiber
  | ⟨false, _⟩ => some .freed
  | ⟨true, some (.int word)⟩ => some (ofHolders word.toNat)
  | ⟨true, _⟩ => none

/-- The compiled `held_hold` is the model's `acquire`. -/
theorem hold_is_step (others : Nat) (fits : others + 2 < 2 ^ 63) :
    (seen (run EmittedRuntime.«held_hold» [.ptr 0 0] (held ((others + 1 : Nat) : Int)))).map model
      = .ok (step (ofHolders (others + 1)) .acquire) := by
  rw [hold (others + 1), show ((others + 1 : Nat) : Int) + 1 = ((others + 2 : Nat) : Int) from rfl,
    wrap_count (others + 2) fits]
  exact congrArg Except.ok (FiberLifetime.acquire_one others).symm

/-- The compiled `held_release` by the last holder is the model's last `release`. -/
theorem release_last_is_step :
    (seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held 1))).map model
      = .ok (step (ofHolders 1) .release) := by
  rw [release_last]
  exact congrArg Except.ok (FiberLifetime.release_one 0).symm

/-- The compiled `held_release` by any other holder is the model's `release`. -/
theorem release_more_is_step (others : Nat) (fits : others + 2 < 2 ^ 63) :
    (seen (run EmittedRuntime.«held_release» [.ptr 0 0] (held ((others + 2 : Nat) : Int)))).map model
      = .ok (step (ofHolders (others + 2)) .release) := by
  rw [release_more others fits, count_decrement, wrap_count (others + 1) (Nat.lt_of_succ_lt fits)]
  exact congrArg Except.ok (FiberLifetime.release_one (others + 1)).symm

end EmittedFiberLifetime
