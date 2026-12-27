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

OSP_LIST_RULE bool osp_list_can_fill_flat(bool same_made, bool is_scalar, bool is_flat,
                                          int64_t own, int64_t len, int64_t cap) {
  return same_made & is_scalar & is_flat & (own == OSP_LIST_OWN_SPINE) &
         (len >= 0) & (len < cap);
}

OSP_LIST_RULE int64_t osp_list_flat_next_cap(int64_t cap) {
  // Nothing is multiplied before the capacity is known to be positive and
  // small: the archives trap on signed overflow, and `cap * 4` overflows for a
  // negative capacity below -2^61.
  if (cap <= 0) return OSP_LIST_FLAT_INIT_CAP;
  if (cap < OSP_LIST_FLAT_QUAD_LIMIT) return cap * 4;
  return (cap <= OSP_LIST_FLAT_MAX_CAP) ? (cap * 2) : 0;
}

OSP_LIST_RULE int64_t osp_list_slice_bound(int64_t index, int64_t length) {
  if (index < 0) return 0;
  return index > length ? length : index;
}

OSP_LIST_RULE bool osp_list_can_drop_flat_in_place(bool same_made, bool is_scalar, bool is_flat,
                                                   int64_t own, int64_t n, int64_t len) {
  return same_made & is_scalar & is_flat & (own == OSP_LIST_OWN_SPINE) & (n >= 0) & (n < len);
}

OSP_LIST_RULE int64_t osp_list_can_concat_flat_in_place(bool same_made, bool is_scalar,
                                                        bool is_flat, int64_t own, int64_t offset,
                                                        int64_t len, int64_t cap, int64_t b_len) {
  uint64_t ucap = (uint64_t)cap, uoff = (uint64_t)offset;
  uint64_t ulen = (uint64_t)len, ub = (uint64_t)b_len;
  // cap >= 0 with uoff <= ucap and ulen <= ucap - uoff implies 0 <= offset, 0 <= len, offset + len <= cap.
  bool ok = same_made & is_scalar & is_flat & (own == OSP_LIST_OWN_SPINE) &
            (b_len > 0) & (cap >= 0) & (uoff <= ucap) & (ulen <= ucap - uoff);
  uint64_t rem = ucap - ulen;
  uint64_t spare = rem - uoff;
  int64_t act = (ub <= spare) ? 1 : ((ub <= rem) ? 2 : 0);
  return ok ? act : 0;
}
