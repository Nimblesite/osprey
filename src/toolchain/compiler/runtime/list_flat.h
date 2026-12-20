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

static inline OspreyList *flat_alloc_one(int64_t v) {
  int64_t cap = OSP_LIST_FLAT_INIT_CAP;
  int64_t *buf = alloc_trie_storage((size_t)cap * sizeof(int64_t), NODE_SCALAR_LAYOUT, 0);
  buf[0] = v;
  OspreyList *fresh =
      alloc_list(1, OSP_LIST_FLAT, (int32_t)cap, (OspreyListNode *)buf, NULL, 0, 0, NULL);
  osp_list_set_own(fresh, OSP_LIST_OWN_SPINE);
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
  if (next_cap == 0 || (uint64_t)next_cap > SIZE_MAX / sizeof(int64_t)) {
    OspreyList *widened = widen_flat_insert(l, v, 0, 0);
    osp_release(l);
    return widened;
  }
  int64_t *buf = alloc_trie_storage((size_t)next_cap * sizeof(int64_t), NODE_SCALAR_LAYOUT, 0);
  memcpy(buf, l->root, (size_t)l->length * sizeof(int64_t));
  buf[l->length] = v;
  OspreyList *next = alloc_list(l->length + 1, OSP_LIST_FLAT, (int32_t)next_cap,
                                (OspreyListNode *)buf, NULL, 0, 0, NULL);
  osp_list_set_own(next, OSP_LIST_OWN_SPINE);
  osp_release(l);
  return next;
}

static inline OspreyList *flat_append_take_owned_slow(OspreyList *l, int64_t v) {
  int64_t own = osp_list_get_own(l);
  if (osp_list_can_fill_flat(true, l->elem_managed == 0, true, own, l->length,
                             (int64_t)l->tail_count)) {
    ((int64_t *)l->root)[l->length++] = v;
    return l;
  }
  if (l->elem_managed == 0 && l->offset == 0 && own == OSP_LIST_OWN_SPINE &&
      l->length == (int64_t)l->tail_count) {
    return flat_grow_take(l, v);
  }
  return NULL;
}

static inline OspreyList *flat_append_take(OspreyList *l, int64_t v, int em) {
  if (em == 0 && l->offset == 0 && l->elem_managed == 0 &&
      osp_mem_sole_owner(l, LIST_HDR_LAYOUT) &&
      osp_mem_sole_owner(l->root, NODE_SCALAR_LAYOUT)) {
    osp_list_set_own(l, OSP_LIST_OWN_SPINE);
    if (l->length < (int64_t)l->tail_count) {
      ((int64_t *)l->root)[l->length++] = v;
      return l;
    }
    return flat_grow_take(l, v);
  }
  return NULL;
}

static inline void flat_fill_cursor(OspreyList *res, OspreyListAppendCursor *at) {
  if (res != NULL && res->shift == OSP_LIST_FLAT && res->offset == 0 &&
      res->elem_managed == 0 && osp_list_get_own(res) == OSP_LIST_OWN_SPINE) {
    at->owner = res;
    at->slots = (int64_t *)res->root;
    at->len = res->length;
    at->cap = (int64_t)res->tail_count;
  } else {
    at->owner = NULL;
    at->slots = NULL;
    at->len = 0;
    at->cap = 0;
  }
}

#endif /* OSPREY_LIST_FLAT_H */
