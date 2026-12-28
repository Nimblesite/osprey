/*
 * Flat contiguous scalar storage (`shift == OSP_LIST_FLAT`) for exclusive
 * append-accumulator loops [BUILTIN-LIST-APPEND] (#619). Included only by
 * list_runtime.c and list_rebuild.c alongside list_trie.h.
 *
 * Invariant [FLAT-IMMUTABLE-BUFFER]: a live `OspreyList` header's `root`
 * buffer NEVER moves in place. Capacity growth allocates a fresh `OspreyList`
 * header BEFORE releasing the old one, guaranteeing `next != prev` (zero ABA
 * and zero UAF for growing-accumulator read cursors). Sharing via drop, slice,
 * view, concat, sort, append_of, or prepend_of revokes `owned_spine` to 0.
 */
#ifndef OSPREY_LIST_FLAT_H
#define OSPREY_LIST_FLAT_H

#include "list_trie.h"

static inline int64_t *flat_slots(const OspreyList *l) {
  return (int64_t *)l->root + l->offset;
}

/* A flat list of capacity `cap`, or NULL when its buffer could never fit under
 * the heap ceiling: the caller grows a trie instead, so a list that only grows
 * ends at the ceiling with the heap-limit record, not one refused doubling. */
static inline OspreyList *flat_try_alloc_cap(int64_t cap, int64_t len) {
  int64_t *buf = try_alloc_trie_storage((size_t)cap * sizeof(int64_t), NODE_SCALAR_LAYOUT, 0);
  if (buf == NULL) return NULL;
  OspreyList *fresh =
      alloc_list(len, OSP_LIST_FLAT, (int32_t)cap, (OspreyListNode *)buf, NULL, 0, 0, NULL);
  osp_list_set_own(fresh, OSP_LIST_OWN_SPINE);
  return fresh;
}

static inline OspreyList *flat_alloc_cap(int64_t cap, int64_t len) {
  return osp_alloc_checked(flat_try_alloc_cap(cap, len), "list", (size_t)cap * sizeof(int64_t));
}

static inline OspreyList *flat_alloc_one(int64_t v) {
  OspreyList *fresh = flat_alloc_cap(OSP_LIST_FLAT_INIT_CAP, 1);
  ((int64_t *)fresh->root)[0] = v;
  return fresh;
}

static inline OspreyList *widen_seal_trie(OspreyListBuilder *b, int em) {
  OspreyList *fresh =
      alloc_list(b->length, b->shift, b->tail_count, b->root, b->tail, 0, em, NULL);
  osp_list_set_own(fresh, OSP_LIST_OWN_SPINE);
  return fresh;
}

/* Widen a packed byte list plus `v` into a fresh 32-way persistent trie. */
static inline OspreyList *widen_bytes_insert(OspreyList *list, int64_t value, int prepend) {
  const unsigned char *bytes = osprey_list_byte_data(list);
  OspreyListBuilder b = {0};
  if (prepend) builder_push_inline(&b, value, 0);
  for (int64_t i = 0; i < list->length; i++) builder_push_inline(&b, bytes[i], 0);
  if (!prepend) builder_push_inline(&b, value, 0);
  return widen_seal_trie(&b, 0);
}

/* Widen a flat scalar list plus `v` into a fresh 32-way persistent trie,
 * revoking spine ownership on `l` so any sharer stays immutable. */
static inline OspreyList *widen_flat_insert(OspreyList *l, int64_t v, int em, int prepend) {
  osp_list_share_spine(l);
  const int64_t *src = flat_slots(l);
  OspreyListBuilder b = {0};
  if (prepend) builder_push_inline(&b, v, em);
  for (int64_t i = 0; i < l->length; i++) builder_push_inline(&b, src[i], em);
  if (!prepend) builder_push_inline(&b, v, em);
  return widen_seal_trie(&b, em);
}

/* Grow an exclusively-owned flat list to the next proved capacity, allocating
 * the new header BEFORE releasing `l` so `next != l` holds unconditionally. */
static inline OspreyList *flat_grow_take(OspreyList *l, int64_t v) {
  int64_t next_cap = osp_list_flat_next_cap((int64_t)l->tail_count);
  bool sized = next_cap != 0 && (uint64_t)next_cap <= SIZE_MAX / sizeof(int64_t);
  OspreyList *next = sized ? flat_try_alloc_cap(next_cap, l->length + 1) : NULL;
  if (next == NULL) {
    OspreyList *widened = widen_flat_insert(l, v, 0, 0);
    osp_release(l);
    return widened;
  }
  int64_t *buf = (int64_t *)next->root;
  memcpy(buf, flat_slots(l), (size_t)l->length * sizeof(int64_t));
  buf[l->length] = v;
  osp_release(l);
  return next;
}

static inline OspreyList *flat_append_take_owned_slow(OspreyList *l, int64_t v, bool same_made) {
  int64_t own = osp_list_get_own(l);
  int64_t cap_rem = (int64_t)l->tail_count - l->offset;
  if (l->offset >= 0 &&
      osp_list_can_fill_flat(same_made, l->elem_managed == 0, true, own, l->length, cap_rem)) {
    flat_slots(l)[l->length++] = v;
    return l;
  }
  if (l->elem_managed == 0 && l->offset >= 0 && own == OSP_LIST_OWN_SPINE &&
      l->length == cap_rem) {
    return flat_grow_take(l, v);
  }
  return NULL;
}

static inline OspreyList *flat_append_take(OspreyList *l, int64_t v, int em) {
  if (em == 0 && l->offset >= 0 && l->elem_managed == 0 &&
      osp_mem_sole_owner(l, LIST_HDR_LAYOUT) &&
      osp_mem_sole_owner(l->root, NODE_SCALAR_LAYOUT)) {
    osp_list_set_own(l, OSP_LIST_OWN_SPINE);
    if (l->length < (int64_t)l->tail_count - l->offset) {
      flat_slots(l)[l->length++] = v;
      return l;
    }
    return flat_grow_take(l, v);
  }
  return NULL;
}

static inline void flat_fill_cursor(OspreyList *res, OspreyListAppendCursor *at) {
  if (res != NULL && res->shift == OSP_LIST_FLAT && res->offset >= 0 &&
      res->offset <= (int64_t)res->tail_count && res->elem_managed == 0 &&
      osp_list_get_own(res) == OSP_LIST_OWN_SPINE) {
    at->owner = res;
    at->slots = flat_slots(res);
    at->len = res->length;
    at->cap = (int64_t)res->tail_count - res->offset;
  } else {
    at->owner = NULL;
    at->slots = NULL;
    at->len = 0;
    at->cap = 0;
  }
}

static inline OspreyList *flat_drop_take_owned(OspreyList *l, int64_t n, OspreyList **made) {
  if (l == NULL) return *made = NULL, osprey_list_empty();
  if (n <= 0) {
    if (l != *made) *made = NULL;
    return l;
  }
  if (n >= l->length) {
    osp_release(l);
    *made = NULL;
    return osprey_list_empty();
  }
  if (__builtin_expect(osp_list_can_drop_flat_in_place(l == *made, l->elem_managed == 0,
                                                       l->shift == OSP_LIST_FLAT,
                                                       osp_list_get_own(l), n, l->length),
                       1)) {
    l->offset += n;
    l->length -= n;
    return l;
  }
  OspreyList *res = osprey_list_drop(l, n);
  osp_release(l);
  *made = NULL;
  return res;
}

static inline void flat_copy_from(int64_t *dst, OspreyList *src) {
  const unsigned char *bytes = osprey_list_byte_data(src);
  if (bytes) {
    for (int64_t i = 0; i < src->length; i++) dst[i] = bytes[i];
    return;
  }
  if (src->shift == OSP_LIST_FLAT) {
    memcpy(dst, flat_slots(src), (size_t)src->length * sizeof(int64_t));
    return;
  }
  for (int64_t i = 0; i < src->length;) {
    int64_t *slots = NULL;
    int32_t avail = 0;
    list_chunk_at(src, i, &slots, &avail);
    memcpy(dst + i, slots, (size_t)avail * sizeof(int64_t));
    i += avail;
  }
}

static inline OspreyList *flat_concat_grow(OspreyList *a, OspreyList *b, OspreyList **made) {
  if (a->length > OSP_LIST_FLAT_MAX_CAP - b->length) return NULL;
  int64_t total = a->length + b->length;
  int64_t cap = total <= 65536 ? total * 4 : total * 2;
  if (cap < OSP_LIST_FLAT_INIT_CAP) cap = OSP_LIST_FLAT_INIT_CAP;
  if ((uint64_t)cap > SIZE_MAX / sizeof(int64_t)) return NULL;
  OspreyList *next = flat_try_alloc_cap(cap, total);
  if (next == NULL) return NULL;
  int64_t *buf = (int64_t *)next->root;
  flat_copy_from(buf, a);
  flat_copy_from(buf + a->length, b);
  osp_release(a);
  return *made = next;
}

static inline OspreyList *flat_concat_scalar(OspreyList *a, OspreyList *b, OspreyList **made) {
  int64_t act = osp_list_can_concat_flat_in_place(
      a == *made, true, a->shift == OSP_LIST_FLAT, osp_list_get_own(a), a->offset, a->length,
      (int64_t)a->tail_count, b->length);
  if (__builtin_expect(act != 0, 1)) {
    if (act == 2) {
      memmove(a->root, flat_slots(a), (size_t)a->length * sizeof(int64_t));
      a->offset = 0;
    }
    flat_copy_from(flat_slots(a) + a->length, b);
    a->length += b->length;
    return a;
  }
  return flat_concat_grow(a, b, made);
}

static inline OspreyList *flat_reserve(int64_t cap, OspreyListAppendCursor *at) {
  if (cap <= 0 || cap > INT32_MAX || (uint64_t)cap > SIZE_MAX / sizeof(int64_t)) {
    flat_fill_cursor(NULL, at);
    return osprey_list_empty();
  }
  OspreyList *fresh = flat_try_alloc_cap(cap, 0);
  if (fresh == NULL) {
    flat_fill_cursor(NULL, at);
    return osprey_list_empty();
  }
  flat_fill_cursor(fresh, at);
  return fresh;
}

#endif /* OSPREY_LIST_FLAT_H */
