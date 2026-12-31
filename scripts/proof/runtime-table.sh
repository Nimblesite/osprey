#!/usr/bin/env bash
# [IR-LEAN-DIFFERENTIAL] Hold the model of the C runtime, which every theorem
# about emitted code runs on, to the runtime that ships. RuntimeTable.lean prints
# scripts of runtime calls with the model's answers, the blocks that live and how
# often each is held. runtime_table.c takes the same steps on the runtime, built
# with AddressSanitizer and UndefinedBehaviorSanitizer: once as programs that
# count references link it, once as programs with one owner do. The runtime has to
# agree with every step, and has to contradict each version of the model that has
# one mistake planted in it.
#   runtime-table.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/runtime-table"
tools="$root/src/toolchain/benchmarks/proof/tools"
runtime="$root/src/toolchain/compiler/runtime"
source "$root/scripts/proof/replay.sh"
cd "$tools"
lake build LlvmSubset
lean_path=$(lake env printenv LEAN_PATH)
# Lean's interpreter follows a list of a few thousand elements through as many calls.
ulimit -s unlimited 2> /dev/null || ulimit -s "$(ulimit -H -s)"
# Freed blocks go back to libc, where the sanitizer sees a use of them, and the
# runtime counts its live blocks.
export OSPREY_SCRIBBLE_FREES=1 OSPREY_ARC_DEBUG=1 OSPREY_OWNERSHIP_DEBUG=1
export ASAN_OPTIONS=detect_leaks=0:detect_stack_use_after_return=0 LC_ALL=C

# build <backend> [flag]: the driver and the runtime units it calls.
build() {
  local dir="$out/$1" unit pids=() pid
  local flags=(-std=gnu11 -D_GNU_SOURCE -g -O1 -fno-omit-frame-pointer -fsanitize=address,undefined
    -fno-sanitize-recover=undefined -Wall -Wextra -Werror "-I$runtime" "${@:2}")
  rm -rf "$dir" && mkdir -p "$dir"
  for unit in list_runtime list_rebuild string_runtime; do
    "${CC:-${OSPREY_PROOF_CLANG:-clang}}" "${flags[@]}" -include "$runtime/osp_arc_shim.h" -c "$runtime/$unit.c" -o "$dir/$unit.o" & pids+=($!)
  done
  for unit in "$runtime"/profiler_{dump,endpoint,runtime,sampler,store,stream}.c "$runtime/float_spelling.c" "$tools/runtime_table.c"; do
    "${CC:-${OSPREY_PROOF_CLANG:-clang}}" "${flags[@]}" -c "$unit" -o "$dir/$(basename "$unit" .c).o" & pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  "${CC:-${OSPREY_PROOF_CLANG:-clang}}" "${flags[@]}" "$dir"/*.o -o "$dir/runtime_table" -pthread
}

# ask <folder> <lean path> <backend> <part>: the runtime's word on one part of the table.
ask() {
  local answers="$1/$3-$4"
  LEAN_PATH=$2 lean -DwarningAsError=true --run RuntimeTable.lean "$3" "$4" 2> "$answers.lean" | "$out/$3/runtime_table" > "$answers.txt" 2> "$answers.log"
}

# agree <backend> <part>: the runtime takes every step the model allows, and answers the same.
agree() {
  if ! ask "$out/answers" "$out/answers:$lean_path" "$1" "$2"; then
    grep -h -m 20 -A 1 'DISAGREE\|ERROR:\|runtime error' "$out/answers/$1-$2".* >&2 || tail -n 5 "$out/answers/$1-$2".* >&2
    echo "$1 $2: the runtime and its model differ" >&2
    return 1
  fi
  echo "AGREE $1 $2: $(awk '/^ran / { steps += $3 } /^refused / { refused += $3 } END { print steps " calls answered alike, " refused " moves refused" }' "$out/answers/$1-$2.txt")"
}

# reached <backend> <entry point>=<least number of calls>...: no entry point goes unasked.
reached() {
  local backend=$1 wanted name least calls
  for wanted in "${@:2}"; do
    name=${wanted%=*} least=${wanted#*=}
    calls=$(awk -v name="$name" '$1 == "ran" && $2 == name { calls += $3 } END { print calls + 0 }' "$out/answers/$backend"-*.txt)
    if (( calls < least )); then
      echo "$backend: $name ran $calls times, at least $least wanted" >&2
      return 1
    fi
    echo "CALLS $backend $name $calls"
  done
}

# reject <fault> <file> <edit> <backend> <part> <what>: the same scripts from a model with
# one mistake planted in it. The runtime must contradict it, in the words of <what>.
reject() {
  local fault=$1 file=$2 edit=$3 backend=$4 part=$5 what=$6 dir="$out/mutations/$1" module from=
  rm -rf "$dir" && mkdir -p "$dir/LlvmSubset"
  ln -s "$tools/.lake/build/lib/lean/LlvmSubset/"*.olean "$dir/LlvmSubset/"
  mutate_lean "LlvmSubset/$file" "$edit" "$dir/LlvmSubset/$file" || { echo "the $fault mutation changed nothing" >&2; return 1; }
  for module in InPlace Runtime OwnedInsert ListCursor StringRuntime Exec; do
    if [[ $module.lean == "$file" ]]; then from=$dir; elif [[ -n $from ]]; then from=$tools; else continue; fi
    rm "$dir/LlvmSubset/$module.olean"
    LEAN_PATH="$dir:$lean_path" lean --root="$from" -o "$dir/LlvmSubset/$module.olean" "$from/LlvmSubset/$module.lean" > "$dir/$module.log" \
      || { cat "$dir/$module.log" >&2; return 1; }
  done
  LEAN_PATH="$dir:$lean_path" lean -o "$dir/RuntimeScript.olean" RuntimeScript.lean
  if ask "$dir" "$dir:$lean_path" "$backend" "$part"; then
    echo "the runtime did not contradict $fault" >&2
    return 1
  fi
  if ! grep -qF "$what" "$dir/$backend-$part.txt" "$dir/$backend-$part.log"; then
    tail -n 5 "$dir/$backend-$part".* >&2
    echo "the runtime contradicted $fault, but not with \"$what\"" >&2
    return 1
  fi
  echo "REJECT $fault: $(sed -n 's/^  //p' "$dir/$backend-$part.txt" | head -n 1 | grep . || echo "$what")"
}

mkdir -p "$out/answers" "$out/mutations"
LEAN_PATH=$lean_path lean -DwarningAsError=true -o "$out/answers/RuntimeScript.olean" RuntimeScript.lean
spawn build arc
spawn build ownership -DRUNTIME_TABLE_OWNERSHIP
await_all
for part in tagged loop managed builders numbers long strings; do
  spawn agree arc "$part"
  spawn agree ownership "$part"
done
await_all

reached arc osp_mem_boot=1000 osp_prof_boot=1000 osp_alloc=1000 osp_alloc_tagged=1000 \
  osp_alloc_tagged_noinit=1000 osp_retain=1000 osp_release=1000 osp_release_unique=1000 osp_reuse=1000 \
  osprey_list_append_of=1000 osprey_list_append_take=1000 osprey_list_append_take_owned=1000 \
  osprey_list_append_take_owned_cursor=1000 osprey_list_read_chunk=1000 osprey_list_length=1000 \
  osprey_list_in_bounds=1000 osprey_list_get=1000 osprey_list_try_get=1000 osprey_list_empty=400 \
  osprey_list_elem_managed=1000 osprey_list_builder_new_of=1000 osprey_list_builder_push_borrowed=1000 \
  osprey_list_builder_push_of=1000 osprey_list_builder_seal=500 osp_strlen=1000 \
  osp_string_compare=1000 osp_string_concat=1000 osp_string_concat_parts=1000 sprintf_i64=400
reached ownership osp_ownership_free=1000 osp_retain=1000 osprey_list_append_of=1000 \
  osprey_list_append_take=1000 osprey_list_append_take_owned=1000 osprey_list_append_take_owned_cursor=1000

# Mistakes in what is counted and what is answered, most of them ones the model has had.
# 1. A sealed builder that can be used again.
spawn reject seal-keeps-builder Runtime.lean 's/^    killBlk builder$/    pure ()/' arc builders 'a reference count: the model says 1, the runtime 0'
# 2. A number written into a buffer too small for it.
spawn reject digits-past-buffer StringRuntime.lean 's/if Nat.ble need blk.size then do/if let _ := need; true then do/' arc strings 'AddressSanitizer: heap-buffer-overflow'
# 3. A dying block that keeps its children.
spawn reject release-keeps-children Runtime.lean 's/freeEach (releaseVal fuel) owned/pure ()/' arc tagged 'a reference count: the model says 1, the runtime 0'
# 4. The same with one owner.
spawn reject free-keeps-children Runtime.lean 's/freeEach (freeVal fuel) owned/pure ()/' ownership tagged 'a reference count: the model says 1, the runtime 0'
# 5. A second owner nobody counts.
spawn reject retain-uncounted Runtime.lean 's/forceNat (blk.rc + 1)/forceNat blk.rc/' arc numbers 'a reference count: the model says 1, the runtime 2'
# 6. A builder that borrows an element without counting it.
spawn reject borrow-uncounted Runtime.lean 's/if retainElem && nextManaged then retainVal v else pure ()/pure ()/' arc builders 'a reference count: the model says 1, the runtime 2'
# 7. A list that keeps the elements it handed over.
spawn reject elements-not-handed-over Runtime.lean 's/(.list elems managed true)/(.list elems managed false)/' arc managed 'a reference count: the model says 1, the runtime 2'
# 8. A list with one owner that is freed and made again, where the runtime fills it in place
#    ([BUILTIN-LIST-APPEND]). The mistake the model had until the table told a new block from a kept one.
spawn reject freed-and-made-again InPlace.lean 's/pure (blk.heap \&\& !blk.immortal \&\& Nat.ble blk.rc 1/pure (false \&\& Nat.ble blk.rc 1/' arc numbers 'a new block, where the runtime kept block'
# 8a. A trie that always has room in place, also when it has to grow a level.
spawn reject trie-always-room InPlace.lean 's/ \&\& trieHasRoom elems.length//' arc long 'the answer: the model says'
# 8b. An address among a list's elements that outlives a fill in place, which may move them.
spawn reject address-outlives-fill InPlace.lean 's/\[(movesKey, .int (Int.ofNat (movesOf blk + 1)))\]/blk.cells/' arc long 'heap-use-after-free'
# 8c. A full run of slots filled in place.
spawn reject full-run-in-place InPlace.lean 's/ \&\& Nat.blt elems.length blk.layout))/ \&\& true))/' arc long 'the answer: the model says'
# 9. A comparison that answers one instead of the difference.
spawn reject compare-answers-one StringRuntime.lean 's/  | \[\], b :: _ => if .*/  | [], _ :: _ => -1/' arc strings 'the answer: the model says -1'
# 10. Plain memory that starts as zeros.
spawn reject raw-block-zeroed Runtime.lean 's/(if Nat.beq (layoutMask ly \* 256) ly then \[\] else zeroed sz)/(zeroed sz)/' arc tagged 'the answer: the model says 0'
# 11. A block dropped before its children were stored.
spawn reject unwritten-child-skipped Runtime.lean '/^def lookupWords /,/^$/ s/| none => .error .uninitialised/| none => lookupWords cells rest/' arc tagged 'a read of memory nobody wrote'
# 12. A number where a drop reads the header in front of a block.
spawn reject number-without-header Runtime.lean 's/  | .int n => intEq n 0 || constantBlock n/  | .int _ => true/' arc tagged 'runtime error: pointer index expression with base 0x000000000005'
# 13. A cursor that gives every run of slots 64.
spawn reject cursor-always-64 OwnedInsert.lean 's/(.int (Int.ofNat blk.layout))/(.int 64)/' arc long 'the answer: the model says 64, the runtime 256'
# 14. A write cursor on a list the runtime keeps in its trie.
spawn reject cursor-on-trie OwnedInsert.lean 's/ && !(Nat.beq blk.layout 0) then/ then/' arc numbers 'a null pointer for block'
# 15. A write past the end of a run of slots.
spawn reject write-past-run Runtime.lean 's/if Nat.ble blk.rc 1 && Nat.blt elems.length blk.layout then/if Nat.ble blk.rc 1 then/' arc long 'AddressSanitizer: heap-buffer-overflow'
# 16. A read cursor that reaches 32 elements of every list.
spawn reject window-always-32 ListCursor.lean 's/  if Nat.beq stored 0 then/  if let _ := stored; true then/' arc long 'the answer: the model says 32'
# 17. Words that survive the text written over them.
spawn reject words-under-digits StringRuntime.lean 's/touch b \[\] (.str bs)/touch b blk.cells (.str bs)/' arc strings 'the answer: the model says 7'
# 18. A list of blocks that takes a number.
spawn reject mixed-elements Runtime.lean 's/if kind == managed || elems.isEmpty then do/if true then do/' arc managed 'DISAGREE'
# 19. An index equal to the length, in bounds.
spawn reject length-in-bounds Runtime.lean '/^def inBoundsOf /,/^$/ s/intLt idx elems.length/intLe idx elems.length/' arc numbers 'the answer: the model says 1, the runtime 0'
# 20. A text that goes on after its zero byte.
spawn reject text-past-zero StringRuntime.lean 's/if Nat.beq b 0 then \[\] else b :: untilZero rest/b :: untilZero rest/' arc strings 'the answer: the model says -1, the runtime 0'
# 21. Words that survive a store over a part of them.
spawn reject overlap-ignored Runtime.lean '/^def rangesOverlap /,/^$/ s/  !(Nat.ble/  false \&\& !(Nat.ble/' arc tagged 'the answer: the model says'
# 22. An append in place to a loop's own list that has a second owner.
spawn reject append-beside-owner OwnedInsert.lean 's/if Nat.ble blk.rc 1 then pure () else fault .movedFrom/if Nat.ble blk.rc 1 then pure () else pure ()/' arc loop 'a new block, where the runtime kept block'
# 23. A read cursor that calls the words of a list bytes.
spawn reject words-called-bytes ListCursor.lean 's/storeAt (.int 64) (.int 0) (.ptr c packedOff)/storeAt (.int 64) (.int 1) (.ptr c packedOff)/' arc numbers 'the answer: the model says 1, the runtime 0'
# 24. A block with two owners handed back to be written in place [MEM-REUSE-RULE].
spawn reject reuse-shared-block Runtime.lean 's/reusesBlock blk.rc blk.layout blk.size ly sz then/true then/' arc tagged 'the answer: the model says'
# 25. A copy that does not hold the children it shares with the old block.
spawn reject reuse-copy-holds-nothing Runtime.lean 's/      freeEach retainVal held$/      pure ()/' arc tagged 'a reference count: the model says 1, the runtime 2'
await_all
