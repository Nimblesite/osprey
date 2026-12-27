// Generated from list_rules.lean by osprey-lean [MATH-CODE-C]. Do not edit: change the Lean source.

static inline int64_t osp_list_lean_div(int64_t a, int64_t b) {
  if (b == 0) return 0;
  if (b == -1) return (int64_t)(UINT64_C(0) - (uint64_t)a);
  return a / b;
}

// Shared: no write in place. Zero, so a zeroed header cannot be written.
#define OSP_LIST_OWN_SHARED INT64_C(0)

// The header and the front leaf are private.
#define OSP_LIST_OWN_FRONT INT64_C(1)

// The header and the tail leaf are private.
#define OSP_LIST_OWN_TAIL INT64_C(2)

// The header, the tail and the right spine are private.
#define OSP_LIST_OWN_SPINE INT64_C(3)

// How many slots a leaf holds.
#define OSP_LIST_BRANCH INT64_C(32)

// The first capacity of a flat scalar list.
#define OSP_LIST_FLAT_INIT_CAP INT64_C(64)

// Below this capacity a flat list grows four times, from it twice.
#define OSP_LIST_FLAT_QUAD_LIMIT INT64_C(4096)

// The largest capacity that may still double and fit 32 bits.
#define OSP_LIST_FLAT_MAX_CAP INT64_C(1073741823)

// Sharing a list takes every right to write in place away.
OSP_LIST_RULE int64_t osp_list_own_after_share(int64_t own) {
  (void)own;
  return OSP_LIST_OWN_SHARED;
}

// What a fresh header from an append owns.
OSP_LIST_RULE int64_t osp_list_own_after_append(bool was_empty, bool tail_full) {
  if ((was_empty | tail_full)) {
    return OSP_LIST_OWN_SPINE;
  }
  return OSP_LIST_OWN_TAIL;
}

// What a fresh header from a prepend owns.
OSP_LIST_RULE int64_t osp_list_own_after_prepend(bool was_empty, bool into_tail) {
  if (was_empty) {
    return OSP_LIST_OWN_SPINE;
  }
  if (into_tail) {
    return OSP_LIST_OWN_TAIL;
  }
  return OSP_LIST_OWN_FRONT;
}

// Whether an append may write the next slot of the tail in place.
OSP_LIST_RULE bool osp_list_can_fill_tail(bool same_made, bool same_kind, bool not_bytes, int64_t own, int64_t tail_count) {
  return ((((same_made & same_kind) & not_bytes) & (own >= OSP_LIST_OWN_TAIL)) & (tail_count < OSP_LIST_BRANCH));
}

// Whether an append may hang a full tail on the tree without counting owners.
OSP_LIST_RULE bool osp_list_can_append_chunk(bool same_made, bool same_kind, bool not_bytes, int64_t own, int64_t tail_count) {
  return ((((same_made & same_kind) & not_bytes) & (own == OSP_LIST_OWN_SPINE)) & (tail_count == OSP_LIST_BRANCH));
}

// Whether a prepend may write the front leaf in place.
OSP_LIST_RULE bool osp_list_can_fill_front(bool same_made, bool same_kind, bool not_bytes, int64_t own, bool has_front_room, bool front_is_tail) {
  const bool own_ok = (front_is_tail ? (own >= OSP_LIST_OWN_TAIL) : (own == OSP_LIST_OWN_FRONT));
  return ((((same_made & same_kind) & not_bytes) & has_front_room) & own_ok);
}

// Whether joining two lists appends a small right one instead of rebuilding.
OSP_LIST_RULE bool osp_list_concat_uses_append(int64_t a_len, int64_t b_len, int64_t a_offset, bool a_not_bytes) {
  const bool small = ((b_len <= OSP_LIST_BRANCH) | (b_len <= osp_list_lean_div(a_len, OSP_LIST_BRANCH)));
  return (((small & (a_len > OSP_LIST_BRANCH)) & (a_offset <= a_len)) & a_not_bytes);
}

// Whether an append may write slot `len` of a flat scalar list in place.
OSP_LIST_RULE bool osp_list_can_fill_flat(bool same_made, bool is_scalar, bool is_flat, int64_t own, int64_t len, int64_t cap) {
  return (((((same_made & is_scalar) & is_flat) & (own == OSP_LIST_OWN_SPINE)) & (len >= INT64_C(0))) & (len < cap));
}

// The next capacity of a flat list, or 0 when it may not grow.
OSP_LIST_RULE int64_t osp_list_flat_next_cap(int64_t cap) {
  if ((cap <= INT64_C(0))) {
    return OSP_LIST_FLAT_INIT_CAP;
  }
  if ((cap < OSP_LIST_FLAT_QUAD_LIMIT)) {
    return (int64_t)((uint64_t)cap * (uint64_t)INT64_C(4));
  }
  if ((cap <= OSP_LIST_FLAT_MAX_CAP)) {
    return (int64_t)((uint64_t)cap * (uint64_t)INT64_C(2));
  }
  return INT64_C(0);
}

// A slice bound brought into `0` to `length`.
OSP_LIST_RULE int64_t osp_list_slice_bound(int64_t index, int64_t length) {
  if ((index < INT64_C(0))) {
    return INT64_C(0);
  }
  if ((index > length)) {
    return length;
  }
  return index;
}

// Whether dropping `n` elements may move the start of a flat list in place.
OSP_LIST_RULE bool osp_list_can_drop_flat_in_place(bool same_made, bool is_scalar, bool is_flat, int64_t own, int64_t n, int64_t len) {
  return (((((same_made & is_scalar) & is_flat) & (own == OSP_LIST_OWN_SPINE)) & (n >= INT64_C(0))) & (n < len));
}

// How a flat list takes `bLen` more elements in place:
// 0 grow or rebuild, 1 write after the last, 2 move to the start and write.
OSP_LIST_RULE int64_t osp_list_can_concat_flat_in_place(bool same_made, bool is_scalar, bool is_flat, int64_t own, int64_t offset, int64_t len, int64_t cap, int64_t b_len) {
  const bool mine = (((same_made & is_scalar) & is_flat) & (own == OSP_LIST_OWN_SPINE));
  const bool inside = (((((cap >= INT64_C(0)) & (offset >= INT64_C(0))) & (offset <= cap)) & (len >= INT64_C(0))) & (len <= (int64_t)((uint64_t)cap - (uint64_t)offset)));
  const int64_t room = (int64_t)((uint64_t)cap - (uint64_t)len);
  const int64_t spare = (int64_t)((uint64_t)room - (uint64_t)offset);
  if (((mine & (b_len > INT64_C(0))) & inside)) {
    if ((b_len <= spare)) {
      return INT64_C(1);
    }
    if ((b_len <= room)) {
      return INT64_C(2);
    }
    return INT64_C(0);
  }
  return INT64_C(0);
}
