/- [IR-LEAN-SOUNDNESS] What a loop may and may not do with the list it appends to
   ([BUILTIN-LIST-APPEND]) and the list it reads ([BUILTIN-LIST-GET]). -/
import LlvmSubset.Exec
namespace LlvmSubset

/-- A loop's second append to its own list, after the instructions `between`. -/
private def ownedAppendFn (between : List Instr) : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 10,
    .alloca 2 .ptr,
    .store .ptr 0 2,
    .call (some 3) (.ext .osprey_list_append_take_owned) [0, 1, 0, 2]
  ] ++ between ++ [
    .call (some 4) (.ext .osprey_list_append_take_owned) [3, 1, 0, 2],
    .call (some 5) (.ext .osprey_list_length) [4]
  ], .ret (some 5)⟩
]⟩

theorem owned_append_needs_a_sole_owner :
    ([[], [.call none (.ext .osp_retain) [3]]].map fun between =>
      match runFn ⟨[ownedAppendFn between]⟩ 6 0 [] St.empty with
      | .ok (v, _) => .inl v
      | .error e => .inr e) = [Sum.inl (Val.int 2), Sum.inr .movedFrom] := rfl

/-- Read index `at'` of `[10, 20]` through an empty cursor, then, after `between`,
    load the element one word past the run the cursor names. -/
private def cursorFn (at' : Int) (between : List Instr) : Func := ⟨[
  ⟨[], [
    .const 0 0,
    .const 1 10,
    .const 2 20,
    .const 3 at',
    .call (some 4) (.ext .osprey_list_append_of) [0, 1, 0],
    .call (some 5) (.ext .osprey_list_append_take) [4, 2, 0],
    .alloca 6 (.struct [.int 64, .int 64, .ptr]),
    .alloca 7 (.int 64),
    .gep 8 (.struct [.int 64, .int 64, .ptr]) 6 [.const 0, .const 1],
    .gep 9 (.struct [.int 64, .int 64, .ptr]) 6 [.const 0, .const 2],
    .store (.int 64) 0 6,
    .store (.int 64) 0 8,
    .call (some 10) (.ext .osprey_list_read_chunk) [5, 3, 7, 6]
  ] ++ between ++ [
    .load 11 (.int 64) 8,
    .load 12 .ptr 9,
    .gep 13 (.int 64) 12 [.const 1],
    .load 14 (.int 64) 13,
    .bin 15 .add (.int 64) 11 14
  ], .ret (some 15)⟩
]⟩

private def cursorRun (at' : Int) (between : List Instr) : Sum Val Fault :=
  match runFn ⟨[cursorFn at' between]⟩ 6 0 [] St.empty with
  | .ok (v, _) => .inl v
  | .error e => .inr e

/-- A filled cursor counts both elements and reaches the second one. -/
theorem cursor_reads_its_list : cursorRun 0 [] = .inl (.int 22) := rfl

/-- Reading through the cursor once its list is freed is a use after free. -/
theorem cursor_faults_once_its_list_is_freed :
    cursorRun 0 [.call none (.ext .osp_release) [5]] = .inr .useAfterFree := rfl

/-- A read out of range leaves an empty cursor empty: it names no elements. -/
theorem cursor_stays_empty_out_of_range :
    [cursorRun 2 [], cursorRun (-1) []] = [.inr .uninitialised, .inr .uninitialised] := rfl

/-- Initial heap containing a single 40-element list `[0..39]` at block 0. -/
private def fortyElemSt : St :=
  let elems := (List.range 40).map fun i => Val.int (Int.ofNat i)
  let blk : Blk := {
    live := true, heap := true, size := 56, layout := 0, cells := [],
    obj := .list elems false false
  }
  { St.empty with mem := [blk] }

/-- Refill across a 32-slot chunk boundary on a 40-element list (arg 0):
    take a view skipping `skipCount`, fill cursor at `firstIdx`, read `count0`
    & `slotA`, then refill at `secondIdx` and read `from1`, `count1`, & `slotB`,
    returning register `resultReg` (one of 9, 12, 15, 16, 19) (#617). -/
private def chunkBoundaryFn (skipCount firstIdx secondIdx slotA slotB : Int) (resultReg : Nat) :
    Func := ⟨[
  ⟨[0], [
    .const 1 skipCount,
    .call (some 2) (.ext .osprey_list_view) [0, 1],
    .alloca 3 (.struct [.int 64, .int 64, .ptr]),
    .alloca 4 (.int 64),
    .gep 5 (.struct [.int 64, .int 64, .ptr]) 3 [.const 0, .const 1],
    .gep 6 (.struct [.int 64, .int 64, .ptr]) 3 [.const 0, .const 2],
    .const 7 firstIdx,
    .call (some 8) (.ext .osprey_list_read_chunk) [2, 7, 4, 3],
    .load 9 (.int 64) 5,         -- count0
    .load 10 .ptr 6,
    .gep 11 (.int 64) 10 [.const slotA],
    .load 12 (.int 64) 11,       -- elemA
    .const 13 secondIdx,
    .call (some 14) (.ext .osprey_list_read_chunk) [2, 13, 4, 3],
    .load 15 (.int 64) 3,        -- from1
    .load 16 (.int 64) 5,        -- count1
    .load 17 .ptr 6,
    .gep 18 (.int 64) 17 [.const slotB],
    .load 19 (.int 64) 18        -- elemB
  ], .ret (some resultReg)⟩
]⟩

private def runChunkBoundary (skipCount firstIdx secondIdx slotA slotB : Int) :
    List (Sum Val Fault) :=
  [9, 12, 15, 16, 19].map fun r =>
    match runFn ⟨[chunkBoundaryFn skipCount firstIdx secondIdx slotA slotB r]⟩ 10 0 [.ptr 0 0]
        fortyElemSt with
    | .ok (v, _) => .inl v
    | .error e => .inr e

/-- Chunk 0 has 32 slots (`elem[31] = 31`); refilling at index 32 moves `from`
    to 32 with `count = 8` and reads `elem[39] = 39` (#617). -/
theorem cursor_refills_across_32_slot_boundary :
    runChunkBoundary 0 0 32 31 7 =
    [.inl (.int 32), .inl (.int 31), .inl (.int 32), .inl (.int 8), .inl (.int 39)] := rfl

/-- A drop view of 5 elements on a 40-element list clamps chunk 0 to 27 slots
    (physical `[5..31]`, reading logical `26` = `31`), and refilling at logical
    27 opens chunk 1 at `from = 27`, `count = 8`, reading logical `34` = `39`
    without exposing any dropped prefix slot (#617). -/
theorem cursor_drop_view_clamps_first_chunk :
    runChunkBoundary 5 0 27 26 7 =
    [.inl (.int 27), .inl (.int 31), .inl (.int 27), .inl (.int 8), .inl (.int 39)] := rfl

end LlvmSubset
