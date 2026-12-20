// [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] Compiled into
// list_runtime.c and proved directly on its LLVM IR by
// scripts/proof/list-rules-ir-lean.sh (#617).
#include "list_rules.h"

OSP_LIST_RULE int64_t osp_list_own_after_share(int64_t own) {
  (void)own;
  return OSP_LIST_OWN_SHARED;
}

OSP_LIST_RULE int64_t osp_list_own_after_append(bool was_empty, bool tail_full) {
  return (was_empty || tail_full) ? OSP_LIST_OWN_SPINE : OSP_LIST_OWN_TAIL;
}

OSP_LIST_RULE int64_t osp_list_own_after_prepend(bool was_empty, bool into_tail) {
  if (was_empty) return OSP_LIST_OWN_SPINE;
  return into_tail ? OSP_LIST_OWN_TAIL : OSP_LIST_OWN_FRONT;
}

OSP_LIST_RULE bool osp_list_can_fill_tail(bool same_made, bool same_kind, bool not_bytes,
                                          int64_t own, int64_t tail_count) {
  return same_made & same_kind & not_bytes &
         (own >= OSP_LIST_OWN_TAIL) & (tail_count < OSPREY_LIST_BRANCH);
}

OSP_LIST_RULE bool osp_list_can_append_chunk(bool same_made, bool same_kind, bool not_bytes,
                                             int64_t own, int64_t tail_count) {
  return same_made & same_kind & not_bytes &
         (own == OSP_LIST_OWN_SPINE) & (tail_count == OSPREY_LIST_BRANCH);
}

OSP_LIST_RULE bool osp_list_can_fill_front(bool same_made, bool same_kind, bool not_bytes,
                                           int64_t own, bool has_front_room,
                                           bool front_is_tail) {
  bool own_ok = front_is_tail ? (own >= OSP_LIST_OWN_TAIL) : (own == OSP_LIST_OWN_FRONT);
  return same_made & same_kind & not_bytes & has_front_room & own_ok;
}

OSP_LIST_RULE bool osp_list_concat_uses_append(int64_t a_len, int64_t b_len,
                                               int64_t a_offset, bool a_not_bytes) {
  bool small = (b_len <= OSPREY_LIST_BRANCH) | (b_len <= (int64_t)((uint64_t)a_len >> 5));
  return small & (a_len > OSPREY_LIST_BRANCH) & (a_offset <= a_len) & a_not_bytes;
}

OSP_LIST_RULE int64_t osp_list_slice_bound(int64_t index, int64_t length) {
  if (index < 0) return 0;
  return index > length ? length : index;
}
