# [IR-LEAN-ARC] One wrong rule of C at a time, and the theorems of `EmittedArcRuntime.lean` that it makes false. `arc-ir-lean.sh` reads
# this. Every theorem has a break here.
heap=memory_tracked_heap.h
in_function() { printf '/%s\\(/,/^}/ %s' "$1" "$2"; }

# The count: two owners taken for the last, a drop that forgets nobody, a pin one owner early, an owner who isn't counted, a parked
# block that comes back.
spawn broken frees-at-two arc_count.h "$(in_function osp_count_frees 's/INT64_C\(1\)/INT64_C(2)/')" drop_takes_one every_trace reclaimed_exactly_once
spawn broken leaks arc_count.h "$(in_function osp_count_drop 's/\(uint64_t\)INT64_C\(1\)/(uint64_t)INT64_C(0)/')" drop_takes_one every_trace reclaimed_exactly_once
spawn broken pins-early arc_count.h "$(in_function osp_count_dup 's/2147483647/2147483646/')" retain_adds_one retain_body_adds_one
spawn broken adds-two arc_count.h "$(in_function osp_count_dup 's/\(uint64_t\)INT64_C\(1\)/(uint64_t)INT64_C(2)/')" retain_adds_one retain_body_adds_one every_trace
spawn broken brings-back memory_arc.c "$(in_function arc_hold 's/if \(osp_count_counted/if (was == 0) *rc = 1; else if (osp_count_counted/')" \
  retain_adds_one retain_body_adds_one nobody_brings_it_back reclaimed_exactly_once
# The registry: its no ignored, asked about the neighbour's bit, asked about an address between two blocks. (The broken `tracked_drop`
# is one that clang would inline everywhere, so it is told to keep it.)
ignored='s/(arc_lookup_body\(\(uintptr_t\)([a-z]+)\))/\1 ?: arc_hdr(\2)/'
kept='s/^static void (tracked_drop\(void \*body\) \{)/static __attribute__((noinline)) void \1/'
spawn broken drop-ignores-registry $heap "$(in_function tracked_drop "$ignored"); $kept" drop_leaves_others
spawn broken retain-ignores-registry memory_arc.c "$(in_function osp_retain "$ignored")" retain_leaves_others
spawn broken layout-ignores-registry $heap "$(in_function osp_mem_set_layout "$ignored")" set_layout_leaves_others
spawn broken wrong-bit memory_arc_registry.h "$(in_function arc_bit 's/\(grain \& 63\)/((grain + 1) \& 63)/')" drop_takes_one retain_adds_one set_layout_writes
spawn broken between-blocks memory_arc_registry.h "$(in_function arc_bit 's/body \& 7/body \& 3/')" drop_leaves_others retain_leaves_others set_layout_leaves_others
# NULL: read as if it were a block.
spawn broken null-is-read memory_arc.c "$(in_function osp_retain_body 's/!o\b/!((char *)o + 16)/')" retain_body_null
# The lock: not taken, not given back.
spawn broken no-lock memory_arc.c "$(in_function osp_retain_body 's/heap_lock\(\);//; s/heap_unlock\(\);//')" retain_body_adds_one
spawn broken lock-kept $heap "$(in_function tracked_drop 's/heap_unlock\(\);//')" drop_takes_one drop_leaves_others
# Writing in place: with a second owner, whatever the layout.
spawn broken shared-in-place $heap "$(in_function osp_mem_sole_owner 's/rc == 1/rc <= 2/')" sole_owner_says
# The layout: cut to its kind, and a string without its mark.
spawn broken layout-cut $heap "$(in_function osp_mem_set_layout 's/h->meta = meta/h->meta = meta \& 0xFF/')" set_layout_writes
spawn broken string-unmarked $heap "$(in_function osp_mem_set_layout 's/== OSP_MEM_STRING/!= OSP_MEM_STRING/')" set_layout_writes
