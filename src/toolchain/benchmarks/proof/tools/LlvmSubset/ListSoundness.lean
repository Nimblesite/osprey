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

end LlvmSubset
