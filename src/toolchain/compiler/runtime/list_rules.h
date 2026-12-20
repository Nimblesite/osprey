// list_rules.h — the pure ownership decisions behind in-place List<T>
// persistence (#617), defined in list_rules_def.h (compiled into list_runtime.c)
// and proved on their compiled LLVM IR by scripts/proof/list-rules-ir-lean.sh
// (src/toolchain/benchmarks/proof/tools/EmittedListRules.lean)
// [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING].
#ifndef OSPREY_LIST_RULES_H
#define OSPREY_LIST_RULES_H

#include <stdbool.h>
#include <stdint.h>

#ifdef OSP_PROOF_NOINLINE
#define OSP_LIST_RULE __attribute__((noinline))
#else
#define OSP_LIST_RULE static inline __attribute__((always_inline))
#endif

// Four mutually exclusive ownership levels stored in OspreyList.owned_spine.
// Zero is fail-closed SHARED so zero-initialized and view headers cannot mutate.
#define OSP_LIST_OWN_SHARED 0 // aliased/shared: no in-place writes via made
#define OSP_LIST_OWN_FRONT 1  // header + front leaf private; tail/root shared
#define OSP_LIST_OWN_TAIL 2   // header + tail leaf private; front/root shared
#define OSP_LIST_OWN_SPINE 3  // header + tail + right spine private; front shared

// Revoking ownership on any share/alias clears every level to SHARED (0).
OSP_LIST_RULE int64_t osp_list_own_after_share(int64_t own);

// Ownership granted to a fresh header returned by osprey_list_append_of.
OSP_LIST_RULE int64_t osp_list_own_after_append(bool was_empty, bool tail_full);

// Ownership granted to a fresh header returned by osprey_list_prepend_of.
OSP_LIST_RULE int64_t osp_list_own_after_prepend(bool was_empty, bool into_tail);

// Whether append_take_owned may write the next slot in l->tail in place (fill_tail).
OSP_LIST_RULE bool osp_list_can_fill_tail(bool same_made, bool same_kind, bool not_bytes,
                                          int64_t own, int64_t tail_count);

// Whether append_take_owned may install a full tail chunk into l->root
// without per-node RC probes (append_chunk with owned_spine = 1).
OSP_LIST_RULE bool osp_list_can_append_chunk(bool same_made, bool same_kind, bool not_bytes,
                                             int64_t own, int64_t tail_count);

// Whether prepend_take_owned may mutate front_room(l) in place (fill_front).
OSP_LIST_RULE bool osp_list_can_fill_front(bool same_made, bool same_kind, bool not_bytes,
                                           int64_t own, bool has_front_room,
                                           bool front_is_tail);

// Whether osprey_list_concat (#565) appends a small right block onto a's trie
// instead of rebuilding (always compacts when a_offset > a_len, never byte lists).
OSP_LIST_RULE bool osp_list_concat_uses_append(int64_t a_len, int64_t b_len,
                                               int64_t a_offset, bool a_not_bytes);

// Flat scalar list growth limits (#619): fit in OspreyList.tail_count (int32_t).
#define OSP_LIST_FLAT_INIT_CAP 64
#define OSP_LIST_FLAT_QUAD_LIMIT 4096
#define OSP_LIST_FLAT_MAX_CAP 1073741823

// Whether append_take_owned may write l->root[len] in place on a flat scalar list (#619).
OSP_LIST_RULE bool osp_list_can_fill_flat(bool same_made, bool is_scalar, bool is_flat,
                                          int64_t own, int64_t len, int64_t cap);

// Next flat-buffer capacity in elements, or 0 if growing would exceed int32_t (#619).
OSP_LIST_RULE int64_t osp_list_flat_next_cap(int64_t cap);

// A listSlice bound clamped into [0, length] [BUILTIN-LIST-SLICE] (#511).
OSP_LIST_RULE int64_t osp_list_slice_bound(int64_t index, int64_t length);

// Whether drop_take_owned may bump offset in place on an owned flat scalar list (#565).
OSP_LIST_RULE bool osp_list_can_drop_flat_in_place(bool same_made, bool is_scalar, bool is_flat,
                                                   int64_t own, int64_t n, int64_t len);

// In-place concat action for an owned flat scalar list (#565):
//   0 = grow/rebuild, 1 = append at offset + len, 2 = memmove to 0 then append.
OSP_LIST_RULE int64_t osp_list_can_concat_flat_in_place(bool same_made, bool is_scalar,
                                                        bool is_flat, int64_t own, int64_t offset,
                                                        int64_t len, int64_t cap, int64_t b_len);

#ifndef OSP_PROOF_NOINLINE
#include "list_rules_def.h"
#endif

#endif // OSPREY_LIST_RULES_H
