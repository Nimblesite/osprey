#include "collection_runtime.h"
#include "memory_hooks.h"

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/*
 * Immutable 32-way bitmapped vector trie for List<T> (Bagwell / Clojure
 * PersistentVector): tail optimisation for amortised O(1) append/length,
 * node+element ARC refcounting under [GC-ARC-PERCEUS], [TYPE-LIST],
 * [TYPE-LIST-OPS], [BUILTIN-LIST], [BUILTIN-LIST-GET], [BUILTIN-LIST-APPEND],
 * [BUILTIN-COLLECTION-LENGTH]. Builder/rebuilds live in list_rebuild.c; shared
 * layout in list_trie.h.
 */

#include "list_trie.h"
#ifdef OSP_PROOF_NOINLINE
#include "list_rules_def.h"
#endif

_Static_assert(sizeof(OspreyList) <= 56, "OspreyList exceeds stack view slot");
_Static_assert(offsetof(OspreyList, length) == 0,
               "OspreyList length must sit at offset 0");

static OspreyList *singleton_empty = NULL;

OspreyList *osprey_list_empty(void) {
  if (singleton_empty == NULL) {
    /* Returned from many sites and owned by many callers at once: under ARC
     * it must never be freed by any of them [GC-ARC-PERCEUS]. */
    singleton_empty = alloc_list(0, 0, 0, NULL, NULL, 0, 0, NULL);
    osp_mem_immortal(singleton_empty);
  }
  return singleton_empty;
}

OspreyList *osprey_list_byte_buffer(size_t length, unsigned char **data) {
  *data = NULL;
  if (!length) return osprey_list_empty();
  if ((uint64_t)length > INT64_MAX) osp_alloc_refused("byte list", length);
  void *root = alloc_trie_storage(length, NODE_SCALAR_LAYOUT, 0);
  OspreyList *list = alloc_list((int64_t)length, OSP_LIST_BYTES, 0, root, NULL, 0, 0, NULL);
  *data = root;
  return list;
}

const unsigned char *osprey_list_byte_data(const OspreyList *list) {
  if (!list || list->shift != OSP_LIST_BYTES) return NULL;
  return (const unsigned char *)list->root + list->offset;
}

/* Arbitrary List<int> inserts can exceed a byte. Widen directly into a fresh
 * trie header so append_of/prepend_of keep a direct allocator origin. */
static OspreyList *widen_insert(OspreyList *list, int64_t value, int prepend) {
  const unsigned char *bytes = osprey_list_byte_data(list);
  OspreyListBuilder b = {0};
  if (prepend) builder_push_inline(&b, value, 0);
  for (int64_t i = 0; i < list->length; i++) builder_push_inline(&b, bytes[i], 0);
  if (!prepend) builder_push_inline(&b, value, 0);
  OspreyList *fresh =
      alloc_list(b.length, b.shift, b.tail_count, b.root, b.tail, 0, 0, NULL);
  osp_list_set_own(fresh, OSP_LIST_OWN_SPINE);
  return fresh;
}

int64_t osprey_list_length(OspreyList *l) { return l ? l->length : 0; }

int osprey_list_elem_managed(OspreyList *l) { return l ? l->elem_managed : 0; }
int osprey_list_in_bounds(OspreyList *l, int64_t i) { return (l != NULL && i >= 0 && i < l->length) ? 1 : 0; }

/* PHYSICAL index where the tail chunk starts (public API speaks logical indices). */
static int64_t tail_offset(OspreyList *l) { return l->offset + l->length - (int64_t)l->tail_count; }

/* Whether PHYSICAL index `j`, before the tail chunk, is in `front`'s block. */
static int in_front(OspreyList *l, int64_t j) {
  return l->front != NULL && (j >> OSPREY_LIST_BITS) == (l->offset >> OSPREY_LIST_BITS);
}

static inline int list_try_get_inline(OspreyList *l, int64_t i, int64_t *out) {
  if (l == NULL || i < 0 || i >= l->length) return 0;
  if (l->shift == OSP_LIST_BYTES) {
    *out = osprey_list_byte_data(l)[i];
    return 1;
  }
  int64_t j = l->offset + i, first;
  const OspreyListNode *chunk = chunk_of(l, j, &first);
  *out = chunk->slots[j - first];
  return 1;
}

/* Single-call bounds-checked extraction (#520): BORROWED element to `*out`, 1 iff in range. */
int osprey_list_try_get(OspreyList *l, int64_t i, int64_t *out) { return list_try_get_inline(l, i, out); }

/* Extraction hands back a BORROWED element: the list keeps its reference, so
 * every reader must keep the source alive and dup before storing it elsewhere.
 * Out-of-range indices return 0 rather than walking the trie with garbage
 * shifts. */
int64_t osprey_list_get(OspreyList *l, int64_t i) {
  int64_t out = 0;
  (void)list_try_get_inline(l, i, &out);
  return out;
}

/* Copy one path from its leaf back to the root. Each parent takes the
   replacement child directly, leaving the old edge owned by its source. */
static OspreyListNode *replace_path(OspreyListNode *src, int32_t shift,
                                    int32_t level, int64_t index, int64_t value, int em) {
  int32_t slot = (int32_t)((index >> shift) & OSPREY_LIST_MASK);
  if (shift > level) {
    OspreyListNode *child = src ? as_node_ptr(src->slots[slot]) : NULL;
    child = replace_path(child, shift - OSPREY_LIST_BITS, level, index, value, em);
    value = (int64_t)(uintptr_t)child;
  }
  return replace_slot(src, node_layout(shift, em), OSPREY_LIST_BRANCH, slot, value);
}

/* A fresh single-element leaf chunk holding a TRANSFERRED `v` at `slot`. */
static OspreyListNode *leaf_at(int32_t slot, int64_t v, int em) {
  OspreyListNode *n = alloc_node(node_layout(0, em));
  n->slots[slot] = v;
  return n;
}

static OspreyListNode *leaf_of(int64_t v, int em) { return leaf_at(0, v, em); }

/* Prepend TRANSFERRED `v` into the tail or front chunk covering index `j`.
   The copied chunk holds the new element. The untouched nodes are retained. */
static OspreyList *prepend_covered(OspreyList *h, int64_t j, int64_t v) {
  int em = h->elem_managed;
  int64_t off = tail_offset(h);
  OspreyListNode *tail = h->tail, *front = h->front;
  bool into_tail = j >= off;
  if (into_tail) {
    tail = replace_path(tail, 0, 0, j - off, v, em);
  } else {
    front = replace_path(front, 0, 0, j, v, em);
  }
  osp_retain_body(h->root);
  if (tail == h->tail) osp_retain_body(tail);
  if (front == h->front) osp_retain_body(front);
  OspreyList *next = alloc_list(h->length + 1, h->shift, h->tail_count, h->root,
                                tail, j, em, front);
  osp_list_set_own(next, osp_list_own_after_prepend(false, into_tail));
  return next;
}

/* Open room before physical index 0 of `h`, a by-value header copy: a tree one
   level taller holds the old root in slot 1, so every element moves up by the
   old capacity and slot 0 is free; a tail-only list gains an empty leaf root.
   The old root's reference, which the caller holds, moves into the fresh root
   instead of being taken a second time: a second take of one node is a second
   owner under [MEM-OWNERSHIP-STATIC-SHARING]. Returns the fresh root (+1),
   which `h` now borrows. */
static OspreyListNode *open_front(OspreyList *h) {
  int32_t shift = (h->root == NULL) ? 0 : h->shift + OSPREY_LIST_BITS;
  OspreyListNode *fresh = alloc_node(node_layout(shift, h->elem_managed));
  if (h->root != NULL) {
    fresh->slots[1] = (int64_t)(uintptr_t)h->root;
  }
  h->offset = (int64_t)1 << (h->shift + OSPREY_LIST_BITS);
  h->shift = shift;
  h->root = fresh;
  return fresh;
}

/* `h`'s root with its front chunk installed as the tree leaf of its block, as
   a fresh +1. */
static OspreyListNode *settle_front(OspreyList *h) {
  osp_retain_body(h->front);
  if (h->shift == 0) {
    return h->front;
  }
  return replace_path(h->root, h->shift, OSPREY_LIST_BITS, h->offset,
                      (int64_t)(uintptr_t)h->front, h->elem_managed);
}

/* The tree leaf holding PHYSICAL index `j`, BORROWED; NULL where front room
   has not been filled yet. */
static OspreyListNode *tree_leaf(OspreyList *h, int64_t j) {
  OspreyListNode *node = h->root;
  for (int32_t s = h->shift; s > 0 && node != NULL; s -= OSPREY_LIST_BITS) {
    node = (OspreyListNode *)(uintptr_t)node->slots[(j >> s) & OSPREY_LIST_MASK];
  }
  return node;
}

/* Prepend into a block no chunk covers yet: the current front chunk settles
   into the tree, room opens when the list starts at physical 0, and a fresh
   front chunk over the block before the first element takes `v`. */
static OspreyList *prepend_new_front(OspreyList h, int64_t v) {
  int em = h.elem_managed;
  OspreyListNode *root = h.root; /* held at +1 from here on */
  if (h.front != NULL) root = settle_front(&h);
  else osp_retain_body(root);
  h.root = root;
  if (h.offset == 0) {
    root = open_front(&h); /* the fresh root holds the old one now */
  }
  int64_t j = h.offset - 1;
  OspreyListNode *front = replace_path(tree_leaf(&h, j), 0, 0, j, v, em);
  osp_retain_body(h.tail);
  OspreyList *next = alloc_list(h.length + 1, h.shift, h.tail_count, root,
                                h.tail, j, em, front);
  osp_list_set_own(next, osp_list_own_after_prepend(false, false));
  return next;
}

OspreyList *osprey_list_prepend_of(OspreyList *l, int64_t v, int em) {
  if (osprey_list_byte_data(l)) return widen_insert(l, v, 1);
  if (l == NULL || l->length == 0) {
    /* Place the first prepended element at slot 31 so prepends 2..32 fill
     * slots 30..0 in place without allocating an extra root and front node. */
    OspreyList *fresh = alloc_list(1, 0, OSPREY_LIST_BRANCH, NULL,
                                   leaf_at(OSPREY_LIST_MASK, v, em),
                                   OSPREY_LIST_MASK, em, NULL);
    osp_list_set_own(fresh, osp_list_own_after_prepend(true, true));
    return fresh;
  }
  osp_list_share_spine(l);
  OspreyList h = {0};
  memcpy(&h, l, offsetof(OspreyList, owned_spine));
  h.elem_managed = em;
  int64_t j = h.offset - 1;
  if (j >= 0 && (j >= tail_offset(&h) || in_front(&h, j))) {
    return prepend_covered(&h, j, v);
  }
  return prepend_new_front(h, v);
}

/* `l`'s root with its full tail chunk folded in, as a fresh +1; *shift grows
   when the tree gains a level. `l` keeps its own references. */
static OspreyListNode *grow_root(OspreyList *l, int32_t *shift) {
  int64_t in_tree = tail_offset(l);
  int64_t capacity_at_shift = (int64_t)1 << (l->shift + OSPREY_LIST_BITS);
  if (l->root == NULL) {
    *shift = 0;
    osp_retain_body(l->tail);
    return l->tail;
  }
  if (in_tree + OSPREY_LIST_BRANCH <= capacity_at_shift) {
    return push_tail(l->shift, l->root, l->tail, in_tree + OSPREY_LIST_BRANCH);
  }
  osp_retain_body(l->tail);
  OspreyListNode *new_path = wrap_path(l->tail, l->shift);
  OspreyListNode *new_root = alloc_node(NODE_PTRS_LAYOUT);
  osp_retain_body(l->root);
  new_root->slots[0] = (int64_t)(uintptr_t)l->root;
  new_root->slots[1] = (int64_t)(uintptr_t)new_path;
  *shift = l->shift + OSPREY_LIST_BITS;
  return new_root;
}

/* Insertion TRANSFERS the caller's reference on `v` (codegen dups before
 * erasing it into the i64 element ABI), so nothing here retains it again.
 * [GC-ARC-PERCEUS] */
OspreyList *osprey_list_append_of(OspreyList *l, int64_t v, int em) {
  if (osprey_list_byte_data(l)) return widen_insert(l, v, 0);
  if (l == NULL || l->length == 0) {
    OspreyList *fresh = alloc_list(1, 0, 1, NULL, leaf_of(v, em), 0, em, NULL);
    osp_list_set_own(fresh, osp_list_own_after_append(true, false));
    return fresh;
  }
  if (l->tail_count < OSPREY_LIST_BRANCH) {
    OspreyListNode *new_tail = replace_slot(l->tail, node_layout(0, em),
                                            l->tail_count, l->tail_count, v);
    osp_list_share_spine(l);
    osp_retain_body(l->root);
    osp_retain_body(l->front);
    OspreyList *next = alloc_list(l->length + 1, l->shift, l->tail_count + 1, l->root,
                                  new_tail, l->offset, em, l->front);
    osp_list_set_own(next, osp_list_own_after_append(false, false));
    return next;
  }
  osp_list_share_spine(l);
  int32_t new_shift = l->shift;
  OspreyListNode *new_root = grow_root(l, &new_shift);
  osp_retain_body(l->front);
  OspreyList *grown = alloc_list(l->length + 1, new_shift, 1, new_root,
                                 leaf_of(v, em), l->offset, em, l->front);
  osp_list_set_own(grown, osp_list_own_after_append(false, true));
  return grown;
}

/* [GC-ARC-PERCEUS] Reuse (Perceus TR §2.4): whether `l`'s header and `chunk`
   have this caller as their only owner, so a slot no reader can see may be
   written in place. A lent view never passes: its header carries no list
   layout. */
static int solely_owned(OspreyList *l, OspreyListNode *chunk) {
  return chunk != NULL && osp_mem_sole_owner(l, LIST_HDR_LAYOUT) &&
         osp_mem_sole_owner(chunk, node_layout(0, l->elem_managed));
}

/* Move `v` into `slot`, which lies outside every live list: a stale element a
   trimmed view left there is the chunk's to release. */
static inline void fill_slot(int64_t *slot, int64_t v, int em) {
  int64_t stale = *slot;
  *slot = v;
  release_elem(stale, em);
}

/* The chunk holding the free slot before `l`'s first element, or NULL. */
static OspreyListNode *front_room(OspreyList *l) {
  if (l == NULL || l->length == 0 || l->offset == 0 || l->shift == OSP_LIST_BYTES) return NULL;
  int64_t j = l->offset - 1;
  return j >= tail_offset(l) ? l->tail : (in_front(l, j) ? l->front : NULL);
}

/* Write `v` before the first element of `l`, in `chunk`, its front_room. */
static OspreyList *fill_front(OspreyList *l, OspreyListNode *chunk, int64_t v) {
  int64_t j = --l->offset;
  l->length++;
  fill_slot(&chunk->slots[j & OSPREY_LIST_MASK], v, l->elem_managed);
  return l;
}

/* osprey_list_prepend_of on a list the caller gives up. */
OspreyList *osprey_list_prepend_take(OspreyList *l, int64_t v, int em) {
  OspreyListNode *chunk = front_room(l);
  if (chunk != NULL && em == l->elem_managed && solely_owned(l, chunk)) {
    return fill_front(l, chunk, v);
  }
  OspreyList *grown = osprey_list_prepend_of(l, v, em);
  osp_release(l);
  return grown;
}

OspreyList *osprey_list_prepend_take_owned(OspreyList *l, int64_t v, int em, OspreyList **made) {
  if (l != NULL) {
    OspreyListNode *chunk = front_room(l);
    if (osp_list_can_fill_front(l == *made, em == l->elem_managed,
                                l->shift != OSP_LIST_BYTES, osp_list_get_own(l),
                                chunk != NULL, chunk == l->tail)) {
      return fill_front(l, chunk, v);
    }
  }
  return *made = osprey_list_prepend_take(l, v, em);
}

static int64_t *tail_room(OspreyList *l, int32_t *level, int owned_spine) {
  int64_t j = tail_offset(l);
  OspreyListNode *node = l->root;
  if (node == NULL || (j >> OSPREY_LIST_BITS) >> l->shift != 0) return NULL;
  for (*level = l->shift; node != NULL && *level > 0; *level -= OSPREY_LIST_BITS) {
    if (!owned_spine && !osp_mem_sole_owner(node, NODE_PTRS_LAYOUT)) return NULL;
    int64_t *slot = &node->slots[(j >> *level) & OSPREY_LIST_MASK];
    if (*level == OSPREY_LIST_BITS || *slot == 0) return slot;
    node = as_node_ptr(*slot);
  }
  return NULL;
}

/* Append `v` to `l`, which has one owner and a full tail chunk, by moving that
   chunk into the tree and opening a new one. Whether there was room for it. */
static int append_chunk(OspreyList *l, int64_t v, int owned_spine) {
  int32_t level = 0;
  int64_t *slot = tail_room(l, &level, owned_spine);
  if (slot == NULL) return 0;
  OspreyListNode *path = wrap_path(l->tail, level - OSPREY_LIST_BITS);
  fill_slot(slot, (int64_t)(uintptr_t)path, 1);
  l->tail = leaf_of(v, l->elem_managed);
  l->tail_count = 1;
  l->length++;
  return 1;
}

/* Write `v` after the last element of `l`, whose tail chunk has room. */
static inline OspreyList *fill_tail(OspreyList *l, int64_t v, int em) {
  int32_t tc = l->tail_count;
  fill_slot(&l->tail->slots[tc], v, em);
  l->tail_count = tc + 1;
  l->length++;
  return l;
}

/* osprey_list_append_of on a list the caller gives up. */
OspreyList *osprey_list_append_take(OspreyList *l, int64_t v, int em) {
  if (l != NULL && l->length > 0 && em == l->elem_managed && solely_owned(l, l->tail)) {
    if (l->tail_count < OSPREY_LIST_BRANCH) return fill_tail(l, v, em);
    if (append_chunk(l, v, 0)) return l;
  }
  OspreyList *grown = osprey_list_append_of(l, v, em);
  osp_release(l);
  return grown;
}

/* Cold path (managed elements, chunk boundary, or shared header) kept
   out-of-line so scalar fast-path appends stay a leaf with zero spills (#617). */
static __attribute__((noinline)) OspreyList *
append_take_owned_slow(OspreyList *l, int64_t v, int em, OspreyList **made) {
  if (l != NULL && l == *made && em == l->elem_managed && l->shift != OSP_LIST_BYTES) {
    int64_t own = osp_list_get_own(l);
    if (osp_list_can_fill_tail(true, true, true, own, l->tail_count)) return fill_tail(l, v, em);
    if (osp_list_can_append_chunk(true, true, true, own, l->tail_count) &&
        append_chunk(l, v, 1)) {
      return l;
    }
  }
  return *made = osprey_list_append_take(l, v, em);
}

/* Byte lists always have owned_spine == OSP_LIST_OWN_SHARED (0), so
   own >= OSP_LIST_OWN_TAIL implies l->shift != OSP_LIST_BYTES and l->tail != NULL. */
OspreyList *osprey_list_append_take_owned(OspreyList *l, int64_t v, int em, OspreyList **made) {
  if (__builtin_expect(l != NULL && l == *made && em == 0, 1)) {
    int32_t tc = l->tail_count;
    if (__builtin_expect(osp_list_can_fill_tail(true, l->elem_managed == 0, true,
                                                osp_list_get_own(l), tc),
                         1)) {
      l->tail->slots[tc] = v;
      l->tail_count = tc + 1;
      l->length++;
      return l;
    }
  }
  return append_take_owned_slow(l, v, em, made);
}

/* Drop the first `n` elements as an O(1) VIEW: a fresh header sharing `l`'s
   whole skeleton with `offset` bumped, which makes `[head, ...tail]` recursion
   linear. Node RC (the +1s below) makes it safe: last one out frees. */
OspreyList *osprey_list_drop(OspreyList *l, int64_t n) {
  if (l == NULL || n <= 0) {
    osp_list_share_spine(l);
    osp_retain(l); /* alias return: +1 to the caller (see concat) */
    return (OspreyList *)l;
  }
  if (n >= l->length) {
    return osprey_list_empty();
  }
  /* The front chunk follows the view while its block still holds element 0. */
  OspreyListNode *front = in_front(l, l->offset + n) ? l->front : NULL;
  osp_list_share_spine(l);
  osp_retain_body(l->root);
  osp_retain_body(l->tail);
  osp_retain_body(front);
  return alloc_list(l->length - n, l->shift, l->tail_count, l->root, l->tail,
                    l->offset + n, l->elem_managed, front);
}

static void set_view_fields(OspreyList *dst, OspreyList *l, int64_t len, int32_t shift,
                            int32_t tc, OspreyListNode *root, OspreyListNode *tail,
                            OspreyListNode *front, int64_t off, int32_t em) {
  dst->length = len;
  dst->shift = shift;
  dst->tail_count = tc;
  dst->root = root;
  dst->tail = tail;
  dst->front = front;
  dst->offset = off;
  dst->elem_managed = em;
  if (dst == l) osp_list_set_own(dst, OSP_LIST_OWN_SHARED);
  else atomic_init(&dst->owned_spine, OSP_LIST_OWN_SHARED);
}

/* Populate `dst` as a non-owning view over `l` after its first `n` elements.
 * Alias-safe when `dst == l` (self-TCO borrowed-view loops). */
OspreyList *osprey_list_view_into(OspreyList *dst, OspreyList *l, int64_t n) {
  int64_t skip = n < 0 ? 0 : n;
  if (l == NULL || skip >= l->length) {
    set_view_fields(dst, l, 0, 0, 0, NULL, NULL, NULL, 0, l ? l->elem_managed : 0);
    return dst;
  }
  int64_t new_offset = l->offset + skip;
  OspreyListNode *front = in_front(l, new_offset) ? l->front : NULL;
  osp_list_share_spine(l);
  set_view_fields(dst, l, l->length - skip, l->shift, l->tail_count, l->root,
                  l->tail, front, new_offset, l->elem_managed);
  return dst;
}

/* [MEM-OWNERSHIP-STATIC-SHARING] The list after its first `n` elements, lent
 * rather than owned: the header points into `l`'s nodes without taking a
 * reference to any of them, and its layout names no child, so releasing it
 * frees the header alone. The compiler emits it only under ownership, for a
 * `...rest` pattern binding it keeps inside `l`'s lifetime. */
OspreyList *osprey_list_view(OspreyList *l, int64_t n) {
  int64_t skip = n < 0 ? 0 : n;
  if (l == NULL || skip >= l->length) {
    return osprey_list_empty();
  }
#ifdef OSP_GC_SHIM_H
  /* Under tracing GC a view must stay traced so root/tail/front survive if l dies. */
  int64_t layout = LIST_HDR_LAYOUT;
#else
  int64_t layout = OSP_MEM_RAW;
#endif
  OspreyList *view = alloc_trie_storage(sizeof(*view), layout, 0);
  return osprey_list_view_into(view, l, skip);
}
