#include "collection_runtime.h"
#include "list_trie.h"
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

/* Stack a fresh root over the builder's root and its full tail chunk. Unlike
   grow_root this MOVES both builder references into the new node. */
static void builder_grow_root(OspreyListBuilder *b) {
  OspreyListNode *new_path = wrap_path(b->tail, b->shift);
  OspreyListNode *new_root = alloc_node(NODE_PTRS_LAYOUT);
  new_root->slots[0] = (int64_t)(uintptr_t)b->root;
  new_root->slots[1] = (int64_t)(uintptr_t)new_path;
  b->root = new_root;
  b->shift += OSPREY_LIST_BITS;
}

/* Insert `tail_node` in place into the builder's exclusively-owned internal
   trie nodes, avoiding path-copying and retain/release churn while building. */
static void builder_insert_tail(int32_t level, OspreyListNode *parent,
                                OspreyListNode *tail_node,
                                int64_t in_tree_count) {
  int32_t sub = (int32_t)(((in_tree_count - 1) >> level) & OSPREY_LIST_MASK);
  if (level == OSPREY_LIST_BITS) {
    parent->slots[sub] = (int64_t)(uintptr_t)tail_node;
    return;
  }
  OspreyListNode *child = as_node_ptr(parent->slots[sub]);
  if (child != NULL) {
    builder_insert_tail(level - OSPREY_LIST_BITS, child, tail_node,
                        in_tree_count);
  } else {
    OspreyListNode *wrapped = wrap_path(tail_node, level - OSPREY_LIST_BITS);
    parent->slots[sub] = (int64_t)(uintptr_t)wrapped;
  }
}

/* The builder is a transient it alone owns, so every branch MOVES its root and
   tail references in place without path-copying. */
static void builder_push_tail_to_tree(OspreyListBuilder *b) {
  int64_t in_tree = b->length - (int64_t)b->tail_count;
  int64_t capacity_at_shift = (int64_t)1 << (b->shift + OSPREY_LIST_BITS);
  if (b->root == NULL) {
    b->root = b->tail;
    b->shift = 0;
  } else if (in_tree + OSPREY_LIST_BRANCH > capacity_at_shift) {
    builder_grow_root(b);
  } else {
    builder_insert_tail(b->shift, b->root, b->tail, in_tree + OSPREY_LIST_BRANCH);
  }
  b->tail = NULL;
  b->tail_count = 0;
}

/* TRANSFERS `v`. Every leaf the builder allocates is minted here, so latching
 * the element kind on each push keeps them all stamped alike — which lets a
 * caller that only learns the element type inside its loop (mapList) still
 * build a correctly walked list. */
void osprey_list_builder_push_of(OspreyListBuilder *b, int64_t v, int em) {
  b->elem_managed = em;
  if (b->tail == NULL || b->tail_count == OSPREY_LIST_BRANCH) {
    if (b->tail != NULL) {
      builder_push_tail_to_tree(b);
    }
    b->tail = alloc_node(node_layout(0, em));
    b->tail_count = 0;
  }
  b->tail->slots[b->tail_count] = v;
  b->tail_count++;
  b->length++;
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

/* Locate the contiguous leaf slice of `l` starting at logical index `i`. */
static void list_chunk_at(OspreyList *l, int64_t i, int64_t **slots, int32_t *avail) {
  int64_t j = l->offset + i;
  int64_t off = l->offset + l->length - (int64_t)l->tail_count;
  int64_t rem = l->length - i;
  if (j >= off) {
    int32_t pos = (int32_t)(j - off);
    int32_t n = l->tail_count - pos;
    *slots = &l->tail->slots[pos];
    *avail = rem < n ? (int32_t)rem : n;
    return;
  }
  int32_t pos = (int32_t)(j & OSPREY_LIST_MASK);
  int32_t n = OSPREY_LIST_BRANCH - pos;
  if (l->front != NULL && (j >> OSPREY_LIST_BITS) == (l->offset >> OSPREY_LIST_BITS)) {
    *slots = &l->front->slots[pos];
  } else {
    OspreyListNode *node = l->root;
    for (int32_t s = l->shift; s > 0; s -= OSPREY_LIST_BITS) {
      node = (OspreyListNode *)(uintptr_t)node->slots[(j >> s) & OSPREY_LIST_MASK];
    }
    *slots = &node->slots[pos];
  }
  *avail = rem < n ? (int32_t)rem : n;
}

static void builder_append_slice(OspreyListBuilder *b, const int64_t *slots,
                                 int64_t count) {
  int em = b->elem_managed;
  int64_t copied = 0;
  while (copied < count) {
    if (b->tail == NULL || b->tail_count == OSPREY_LIST_BRANCH) {
      if (b->tail != NULL) builder_push_tail_to_tree(b);
      b->tail = alloc_node(node_layout(0, em));
      b->tail_count = 0;
    }
    int64_t space = (int64_t)(OSPREY_LIST_BRANCH - b->tail_count);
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

/* Copy the first tail before extending it. Both inputs are borrowed and
 * may even be views of the same trie. Each insertion takes its element. */
static OspreyList *append_block(OspreyList *left, OspreyList *block) {
  int em = left->elem_managed;
  OspreyList *made = NULL;
  for (int64_t i = 0; i < block->length; i++) {
    int64_t word = osprey_list_get(block, i);
    retain_elem(word, em);
    if (!i) made = osprey_list_append_of(left, word, em);
    else (void)osprey_list_append_take_owned(made, word, em, &made);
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
  int small = b->length <= OSPREY_LIST_BRANCH || b->length <= a->length / OSPREY_LIST_BRANCH;
  if (small && a->length > OSPREY_LIST_BRANCH &&
      a->offset <= a->length && !osprey_list_byte_data(a)) return append_block(a, b);
  OspreyListBuilder bld = {0};
  bld.elem_managed = osprey_list_elem_managed(a);
  builder_push_all(&bld, a);
  builder_push_all(&bld, b);
  return builder_seal_body(&bld);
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
  if (!osprey_list_in_bounds(l, i)) {
    return 0;
  }
  if (l->shift == OSP_LIST_BYTES) {
    *out = osprey_list_byte_data(l)[i];
    *at = (OspreyListCursor){0};
    return 1;
  }
  int64_t j = l->offset + i, first;
  const OspreyListNode *chunk = chunk_of(l, j, &first);
  *out = chunk->slots[j - first];
  /* Slots before the list's first element or past its last are not its own. */
  int64_t from = first > l->offset ? first : l->offset;
  int64_t end = l->offset + l->length;
  int64_t to = end - first < OSPREY_LIST_BRANCH ? end : first + OSPREY_LIST_BRANCH;
  at->from = from - l->offset;
  at->count = to - from;
  at->slots = &chunk->slots[from - first];
  return 1;
}
