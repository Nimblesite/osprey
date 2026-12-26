#include "collection_runtime.h"
#include "list_flat.h"
#include "memory_hooks.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/*
 * The transient list builder, and the list operations that rebuild or walk a
 * whole list through the trie's public API (collection_runtime.h): concat,
 * reverse, the stable sort and the iterator. The persistent trie and its O(1)
 * views live in list_runtime.c; the node layout both share is list_trie.h.
 * Compiled with the same memory shim as list_runtime.c in every backend
 * [GC-ARC-PERCEUS].
 *
 * Backs [BUILTIN-LIST-CONCAT], [BUILTIN-LIST-REVERSE] and [BUILTIN-LIST-SORT];
 * the iterator carries the linear scan emitted for [BUILTIN-LIST-CONTAINS] and
 * [BUILTIN-LIST-FOREACH].
 */

/* ===== Builder (transient-style, no sharing during construction) ===== */

/* Allocated with LIST_BUILDER_LAYOUT so ARC / Ownership frame unwinding drops
   an unsealed builder, its trie nodes, and its pushed elements per lexical
   frame without disturbing any enclosing live builder [GC-ARC-PERCEUS]
   [MULTI-COST-ABORT]. */
OspreyListBuilder *osprey_list_builder_new_of(int em) {
  OspreyListBuilder *b = (OspreyListBuilder *)alloc_trie_storage(
      sizeof(OspreyListBuilder), LIST_BUILDER_LAYOUT, 1);
  b->elem_managed = em;
  return b;
}

/* TRANSFERS `v`. Every leaf the builder allocates is minted here, so latching
 * the element kind on each push keeps them all stamped alike — which lets a
 * caller that only learns the element type inside its loop (mapList) still
 * build a correctly walked list. */
void osprey_list_builder_push_of(OspreyListBuilder *b, int64_t v, int em) {
  builder_push_inline(b, v, em);
}

/* Push an element BORROWED from another container: the source keeps its
 * reference, so the builder takes its own. */
void osprey_list_builder_push_borrowed(OspreyListBuilder *b, int64_t v) {
  retain_elem(v, b->elem_managed);
  osprey_list_builder_push_of(b, v, b->elem_managed);
}

static OspreyList *builder_seal_body(OspreyListBuilder *b) {
  if (b->length == 0) {
    return osprey_list_empty();
  }
  return alloc_list(b->length, b->shift, b->tail_count, b->root,
                    b->tail, 0, b->elem_managed, NULL);
}

OspreyList *osprey_list_builder_seal(OspreyListBuilder *b) {
  OspreyList *l = builder_seal_body(b);
  /* Ownership of root and tail moved into `l`; clear both before freeing so
     `osp_arc_free` drops only the builder header. */
  b->root = NULL;
  b->tail = NULL;
  free(b);
  return l;
}

static void builder_append_slice(OspreyListBuilder *b, const int64_t *slots,
                                 int64_t count) {
  int em = b->elem_managed;
  int64_t copied = 0;
  while (copied < count) {
    int64_t space = builder_room(b);
    if (space == 0) {
      space = builder_make_room(b, count - copied);
    }
    int64_t take = (count - copied) < space ? (count - copied) : space;
    memcpy(&b->tail->slots[b->tail_count], &slots[copied],
           (size_t)take * sizeof(int64_t));
    if (em) {
      for (int64_t k = 0; k < take; k++) {
        retain_elem(slots[copied + k], 1);
      }
    }
    b->tail_count += (int32_t)take;
    b->length += take;
    copied += take;
  }
}

/* Copy `src`'s elements into `b` in leaf-sized chunks; BORROWS what it reads. */
static void builder_push_all(OspreyListBuilder *b, OspreyList *src) {
  const unsigned char *bytes = osprey_list_byte_data(src);
  if (bytes) {
    for (int64_t i = 0; i < src->length; i++) osprey_list_builder_push_of(b, bytes[i], 0);
    return;
  }
  if (src != NULL && src->shift == OSP_LIST_FLAT) {
    builder_append_slice(b, flat_slots(src), src->length);
    return;
  }
  int64_t n = osprey_list_length(src);
  for (int64_t i = 0; i < n;) {
    int64_t *slots = NULL;
    int32_t avail = 0;
    list_chunk_at(src, i, &slots, &avail);
    builder_append_slice(b, slots, avail);
    i += avail;
  }
}

int osprey_list_int_equal(OspreyList *a, OspreyList *b) {
  int64_t n = osprey_list_length(a);
  if (n != osprey_list_length(b)) return 0;
  const unsigned char *x = osprey_list_byte_data(a), *y = osprey_list_byte_data(b);
  if (x && y) return memcmp(x, y, (size_t)n) == 0;
  if (a && b && a->shift == OSP_LIST_FLAT && b->shift == OSP_LIST_FLAT) {
    return memcmp(flat_slots(a), flat_slots(b), (size_t)n * sizeof(int64_t)) == 0;
  }
  for (int64_t i = 0; i < n; i++) {
    if (osprey_list_get(a, i) != osprey_list_get(b, i)) return 0;
  }
  return 1;
}

static OspreyList *join_bytes(OspreyList *a, OspreyList *b) {
  size_t left = (size_t)a->length, right = (size_t)b->length;
  if (left > SIZE_MAX - right) osp_alloc_refused("byte concat", SIZE_MAX);
  unsigned char *data;
  OspreyList *joined = osprey_list_byte_buffer(left + right, &data);
  memcpy(data, osprey_list_byte_data(a), left);
  memcpy(data + left, osprey_list_byte_data(b), right);
  return joined;
}

/* Bulk-append `count` borrowed elements from `slots` onto `made`, copying full
 * runs into `made->tail` via memcpy and stepping across 32-slot boundaries via
 * `osprey_list_append_take_owned` (#565). */
static OspreyList *append_slice_owned(OspreyList *left, OspreyList *made,
                                      const int64_t *slots, int64_t count, int em) {
  int64_t pos = 0;
  if (made == NULL && count > 0) {
    retain_elem(slots[0], em);
    made = osprey_list_append_of(left, slots[0], em);
    pos = 1;
  }
  while (pos < count) {
    int32_t room = tail_room_for(made->root, made->tail_count) - made->tail_count;
    if (room > 0) {
      int64_t take = (count - pos) < (int64_t)room ? (count - pos) : (int64_t)room;
      memcpy(&made->tail->slots[made->tail_count], &slots[pos],
             (size_t)take * sizeof(int64_t));
      if (em) {
        for (int64_t k = 0; k < take; k++) retain_elem(slots[pos + k], 1);
      }
      made->tail_count += (int32_t)take;
      made->length += take;
      pos += take;
    } else {
      retain_elem(slots[pos], em);
      made = osprey_list_append_take_owned(made, slots[pos], em, &made);
      pos++;
    }
  }
  return made;
}

/* Copy the first tail before extending it. Both inputs are borrowed and
 * may even be views of the same trie. Copies chunk slices directly into tail. */
static OspreyList *append_block(OspreyList *left, OspreyList *block) {
  int em = left->elem_managed;
  OspreyList *made = NULL;
  const unsigned char *bytes = osprey_list_byte_data(block);
  if (bytes) {
    int64_t buf[OSPREY_LIST_BRANCH];
    for (int64_t i = 0; i < block->length;) {
      int64_t rem = block->length - i;
      int64_t take = rem < OSPREY_LIST_BRANCH ? rem : OSPREY_LIST_BRANCH;
      for (int64_t k = 0; k < take; k++) buf[k] = bytes[i + k];
      made = append_slice_owned(left, made, buf, take, em);
      i += take;
    }
    return made;
  }
  if (block->shift == OSP_LIST_FLAT) {
    return append_slice_owned(left, NULL, flat_slots(block), block->length, em);
  }
  for (int64_t i = 0; i < block->length;) {
    int64_t *slots = NULL;
    int32_t avail = 0;
    list_chunk_at(block, i, &slots, &avail);
    made = append_slice_owned(left, made, slots, avail, em);
    i += avail;
  }
  return made;
}

OspreyList *osprey_list_concat(OspreyList *a, OspreyList *b) {
  if (osprey_list_byte_data(a) && osprey_list_byte_data(b)) return join_bytes(a, b);
  /* Alias returns carry a fresh +1 (retain-on-return): the caller owns every
   * returned handle, aliased or not [GC-ARC-PERCEUS]. */
  if (osprey_list_length(a) == 0) {
    if (b == NULL) {
      return osprey_list_empty();
    }
    osp_list_share_spine(b);
    osp_retain(b);
    return (OspreyList *)b;
  }
  if (osprey_list_length(b) == 0) {
    osp_list_share_spine(a);
    osp_retain(a);
    return (OspreyList *)a;
  }
  /* Periodically rebuild a sliding window to discard its trimmed history. */
  if (osp_list_concat_uses_append(a->length, b->length, a->offset, a->shift >= 0)) {
    return append_block(a, b);
  }
  OspreyListBuilder bld = {0};
  bld.elem_managed = osprey_list_elem_managed(a);
  builder_push_all(&bld, a);
  builder_push_all(&bld, b);
  return builder_seal_body(&bld);
}

OspreyList *osprey_list_drop_take_owned(OspreyList *l, int64_t n, OspreyList **made) {
  return flat_drop_take_owned(l, n, made);
}

OspreyList *osprey_list_concat_take_owned(OspreyList *a, OspreyList *b, OspreyList **made) {
  if (osprey_list_length(a) == 0) {
    *made = NULL;
    if (b == NULL || b == a) {
      // Empty ++ itself is empty; `a` may be freed only after its last read.
      osp_release(a);
      return osprey_list_empty();
    }
    osp_list_share_spine(b);
    osp_retain(b);
    osp_release(a);
    return b;
  }
  if (osprey_list_length(b) == 0) return (a != *made ? (*made = NULL) : NULL), a;
  if (a->elem_managed == 0 && b->elem_managed == 0 && a->shift != OSP_LIST_BYTES &&
      b->shift != OSP_LIST_BYTES) {
    OspreyList *flat = flat_concat_scalar(a, b, made);
    if (flat != NULL) return flat;
  }
  OspreyList *res = osprey_list_concat(a, b);
  osp_release(a);
  *made = NULL;
  return res;
}

OspreyList *osprey_list_flat_reserve(int64_t cap, OspreyListAppendCursor *at) {
  return flat_reserve(cap, at);
}

/* A copy of `node`'s path to the leaf block at physical `first`, without that
 * block or any after it, as a fresh +1. A prefix's tree holds nothing past its
 * tail chunk, so an append in place never meets a node another list reads. */
static OspreyListNode *trim_right(const OspreyListNode *node, int32_t level, int64_t first) {
  int32_t at = (int32_t)((first >> level) & OSPREY_LIST_MASK);
  OspreyListNode *copy = alloc_node(NODE_PTRS_LAYOUT);
  for (int32_t i = 0; i < at; i++) {
    copy->slots[i] = node->slots[i];
    osp_retain(as_node_ptr(node->slots[i]));
  }
  if (level > OSPREY_LIST_BITS && node->slots[at] != 0) {
    OspreyListNode *child = trim_right(as_node_ptr(node->slots[at]), level - OSPREY_LIST_BITS, first);
    copy->slots[at] = (int64_t)(uintptr_t)child;
  }
  return copy;
}

/* A fresh copy of `src`'s slots for physical [from, end), the chunk starting at
 * `first`. The slots after a list's last element must be empty for append to
 * stay valid, so a prefix never borrows a chunk that runs past it. */
static OspreyListNode *cut_chunk(const OspreyListNode *src, int64_t first, int64_t from,
                                 int64_t end, int em) {
  OspreyListNode *tail = alloc_node(node_layout(0, em));
  for (int64_t j = from; j < end; j++) {
    tail->slots[j - first] = src->slots[j - first];
    retain_elem(src->slots[j - first], em);
  }
  return tail;
}

/* [BUILTIN-LIST-SLICE] The first `n` elements of `l`, 0 < n < length: the chunk
 * holding element n-1 becomes the tail chunk, cut at n, over `l`'s tree up to it. */
static OspreyList *list_prefix(OspreyList *l, int64_t n) {
  int em = l->elem_managed;
  int64_t end = l->offset + n, first;
  const OspreyListNode *src = chunk_of(l, end - 1, &first);
  int32_t count = (int32_t)(end - first);
  /* A tail chunk that covers element 0 holds the whole prefix: a list with no
   * tree, counted from that chunk's first slot. */
  if (first <= l->offset) {
    return alloc_list(n, 0, count, NULL, cut_chunk(src, first, l->offset, end, em),
                      l->offset - first, em, NULL);
  }
  OspreyListNode *root = l->root;
  if (src == l->tail) osp_retain_body(root);
  else root = trim_right(root, l->shift, first);
  osp_retain_body(l->front);
  return alloc_list(n, l->shift, count, root, cut_chunk(src, first, first, end, em),
                    l->offset, em, l->front);
}

/* Packed bytes have no chunks: a shorter length over the same buffer. */
static OspreyList *bytes_prefix(OspreyList *l, int64_t n) {
  osp_retain_body(l->root);
  return alloc_list(n, l->shift, l->tail_count, l->root, NULL, l->offset, 0, NULL);
}

OspreyList *osprey_list_slice(OspreyList *l, int64_t start, int64_t stop) {
  int64_t length = osprey_list_length(l);
  int64_t lo = osp_list_slice_bound(start, length), hi = osp_list_slice_bound(stop, length);
  if (hi <= lo) return osprey_list_empty();
  if (hi == length) return osprey_list_drop(l, lo);
  OspreyList skipped;
  OspreyList *rest = osprey_list_view_into(&skipped, l, lo);
  return rest->shift < 0 ? bytes_prefix(rest, hi - lo) : list_prefix(rest, hi - lo);
}

OspreyList *osprey_list_reverse(OspreyList *l) {
  OspreyListBuilder b = {0};
  b.elem_managed = osprey_list_elem_managed(l);
  for (int64_t i = osprey_list_length(l) - 1; i >= 0; i--) {
    osprey_list_builder_push_borrowed(&b, osprey_list_get(l, i));
  }
  return builder_seal_body(&b);
}

/* Natural ascending order for [BUILTIN-LIST-SORT]: strings compare by byte
   content, integers by signed value. Codegen guarantees the element type is
   one of those two, so the elem_managed flag alone selects the comparison and
   no other element kind can reach this branch. */
static int64_t list_sort_less(OspreyList *l, int64_t a, int64_t b) {
  if (osprey_list_elem_managed(l)) {
    return strcmp((const char *)(uintptr_t)a, (const char *)(uintptr_t)b) < 0;
  }
  return a < b;
}

/* Merge the two sorted halves [lo, mid) and [mid, hi) into `scratch`, then
   copy the merged run back over `src`. Taking the LEFT element on a tie keeps
   equal elements in their original relative order, making the whole sort
   stable [BUILTIN-LIST-SORT]. */
static void list_sort_merge(OspreyList *l, int64_t *src, int64_t *scratch,
                            int64_t lo, int64_t mid, int64_t hi) {
  int64_t i = lo;
  int64_t j = mid;
  int64_t k = lo;
  while (i < mid && j < hi) {
    scratch[k++] = list_sort_less(l, src[j], src[i]) ? src[j++] : src[i++];
  }
  while (i < mid) {
    scratch[k++] = src[i++];
  }
  while (j < hi) {
    scratch[k++] = src[j++];
  }
  memcpy(src + lo, scratch + lo, (size_t)(hi - lo) * sizeof(int64_t));
}

static void list_sort_range(OspreyList *l, int64_t *src, int64_t *scratch,
                            int64_t lo, int64_t hi) {
  if (hi - lo < 2) {
    return;
  }
  int64_t mid = lo + (hi - lo) / 2;
  list_sort_range(l, src, scratch, lo, mid);
  list_sort_range(l, src, scratch, mid, hi);
  if (!list_sort_less(l, src[mid], src[mid - 1])) {
    return; /* the halves already follow each other */
  }
  list_sort_merge(l, src, scratch, lo, mid, hi);
}

/* Stable ascending sort of List<int> / List<string>. The borrowed elements are
   copied into a scratch pair, merge-sorted in place, then pushed through the
   builder (which dups each borrowed element) so the result owns its elements
   exactly as `listReverse`'s does. */
OspreyList *osprey_list_sort(OspreyList *l) {
  int64_t n = osprey_list_length(l);
  if (n < 2) {
    osp_list_share_spine(l);
    osp_retain(l); /* alias return: +1 to the caller (see concat) */
    return (OspreyList *)l;
  }
  size_t bytes = (size_t)n * sizeof(int64_t);
  int64_t *src = (int64_t *)osp_alloc_checked(malloc(bytes), "listSort", bytes);
  int64_t *scratch = (int64_t *)osp_alloc_checked(malloc(bytes), "listSort", bytes);
  for (int64_t i = 0; i < n; i++) {
    src[i] = osprey_list_get(l, i);
  }
  list_sort_range(l, src, scratch, 0, n);
  OspreyListBuilder b = {0};
  b.elem_managed = osprey_list_elem_managed(l);
  builder_append_slice(&b, src, n);
  free(src);
  free(scratch);
  return builder_seal_body(&b);
}

/* ---- A loop's cursor over one list [BUILTIN-LIST-GET] ---- */

int osprey_list_read_chunk(OspreyList *l, int64_t i, int64_t *out, OspreyListCursor *at) {
  if (l == NULL || !osp_list_chunk_readable(i, l->length, l->offset)) {
    return 0;
  }
  if (l->shift == OSP_LIST_BYTES) {
    const unsigned char *bytes = (const unsigned char *)l->root + l->offset;
    *out = bytes[i];
    /* A byte needs no alignment; the loop reads these as bytes. */
    *at = (OspreyListCursor){.count = l->length, .slots = (const int64_t *)(const void *)bytes, .packed = 1};
    return 1;
  }
  if (l->shift == OSP_LIST_FLAT) {
    const int64_t *base = flat_slots(l);
    *out = base[i];
    at->from = 0;
    at->count = l->length;
    at->slots = base;
    at->packed = 0;
    return 1;
  }
  int64_t j = l->offset + i, first;
  const OspreyListNode *chunk = chunk_of(l, j, &first);
  *out = chunk->slots[j - first];
  /* Slots before the list's first element or past its last are not its own. */
  int64_t from = osp_list_chunk_from(first, l->offset);
  int64_t to = osp_list_chunk_to(first, l->offset + l->length);
  at->from = from - l->offset;
  at->count = to - from;
  at->slots = &chunk->slots[from - first];
  at->packed = 0;
  return 1;
}
