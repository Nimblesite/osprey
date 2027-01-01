#ifndef OSPREY_LIST_TRIE_H
#define OSPREY_LIST_TRIE_H

/*
 * The List<T> trie's private layout and node primitives, shared by
 * list_runtime.c (the persistent operations) and list_rebuild.c (the
 * transient builder). Nothing outside those two files may include this:
 * everyone else speaks collection_runtime.h. [TYPE-LIST], [GC-ARC-PERCEUS].
 */

#include "collection_runtime.h"
#include "list_rules.h"
#include "memory_hooks.h"
#include "memory_refused.h"

#include <stddef.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct OspreyListNode {
  int64_t slots[OSPREY_LIST_BRANCH];
} OspreyListNode;

/* ARC layout words: which 8-byte words hold managed pointers (via offsetof).
 * A header's three nodes are NULL or blocks alloc_trie_storage made, never
 * rodata or foreign memory, so its drop reads their headers directly instead
 * of probing the registry three times per header. */
#define LIST_HDR_LAYOUT                                                        \
  OSP_MEM_LAYOUT_DIRECT(OSP_MEM_WORD(offsetof(OspreyList, root)) |             \
                        OSP_MEM_WORD(offsetof(OspreyList, tail)) |             \
                        OSP_MEM_WORD(offsetof(OspreyList, front)))
/* A transient builder owns its root and tail trie nodes identically to a
 * header: if a frame aborts before sealing, releasing the builder walks both
 * nodes and every managed element already pushed; sealing clears both slots
 * before freeing the builder header [GC-ARC-PERCEUS] [MULTI-COST-ABORT]. */
#define LIST_BUILDER_LAYOUT                                                    \
  OSP_MEM_LAYOUT_DIRECT(OSP_MEM_WORD(offsetof(OspreyListBuilder, root)) |      \
                        OSP_MEM_WORD(offsetof(OspreyListBuilder, tail)))
/* All 32 slots are managed pointers: true of every internal node (children)
 * AND of a leaf whose ELEMENTS are managed — one layout word, so the clone's
 * dup loop and the drop walk serve both. Internal-vs-leaf is intrinsic: growth
 * stacks internals above a subtree, push_tail installs the tail chunk (a leaf)
 * at OSPREY_LIST_BITS — kinds never change. */
#define NODE_PTRS_LAYOUT ((int64_t)OSP_MEM_PTR_ARRAY)
/* A scalar-element leaf: type-blind int64s whose bits may collide with a live
 * heap address, so the drop walk must never touch them. */
#define NODE_SCALAR_LAYOUT ((int64_t)OSP_MEM_RAW)

/* A node at `shift` holds children while shift > 0, elements at 0 — and
 * elements are walked only when the list's element type is managed. */
static inline int64_t node_layout(int32_t shift, int em) {
  return (shift > 0 || em) ? NODE_PTRS_LAYOUT : NODE_SCALAR_LAYOUT;
}

static inline void *as_node_ptr(int64_t slot) { return (void *)(uintptr_t)slot; }

/* Element dup / drop, gated on the element kind. */
static inline void retain_elem(int64_t v, int em) {
  if (em) osp_retain(as_node_ptr(v));
}
static inline void release_elem(int64_t v, int em) {
  if (em) osp_release(as_node_ptr(v));
}

/* Negative shifts distinguish flat contiguous roots with no trie nodes:
 * -1 = packed bytes [BUILTIN-FILE-BYTES], -2 = flat scalar i64 buffer (#619).
 * Views keep the same root and offset convention. */
#define OSP_LIST_BYTES (-1)
#define OSP_LIST_FLAT (-2)

struct OspreyList {
  int64_t length;    /* LOGICAL length (elements visible through this header) */
  int32_t shift;     /* 0 == root is a leaf; 5, 10, … one level deeper each */
  int32_t tail_count;
  OspreyListNode *root; /* NULL iff in-tree count == 0 */
  OspreyListNode *tail; /* NULL iff physical count == 0 */
  /* The prepend chunk, or NULL: a leaf standing in for the tree's leaf over
   * the 32-slot block that holds logical element 0, so a prepend copies one
   * leaf, not a tree path. That block always lies before the tail chunk, and
   * the tree's own leaf there is never read while `front` is set. */
  OspreyListNode *front;
  /* Physical index of logical element 0. osprey_list_drop returns an O(1)
   * VIEW — a fresh header sharing root/tail with offset bumped — so
   * `[head, ...tail]` recursion allocates n headers, not n²/2 nodes. Invariant:
   * offset + length == the physical count (views only trim the FRONT), so the
   * tail always ends at the logical end and append stays valid on a view. */
  int64_t offset;
  /* 1 when the element slots hold managed pointers, 0 for scalars. */
  int32_t elem_managed;
  /* Ownership level from list_rules.h: 0 = SHARED (fail-closed), 1 = FRONT,
   * 2 = TAIL, 3 = SPINE. Fits in the 4-byte tail padding (sizeof == 56) (#617). */
  _Atomic int32_t owned_spine;
};

/* The chunk holding PHYSICAL index `j` of a list that has it: the tail, the
 * prepend chunk, or a leaf of the tree. *first is the physical index of its
 * slot 0. */
static inline const OspreyListNode *chunk_of(const OspreyList *l, int64_t j, int64_t *first) {
  int64_t tail = l->offset + l->length - (int64_t)l->tail_count;
  *first = osp_list_chunk_start(j, tail);
  if (*first == tail) {
    return l->tail;
  }
  if (l->front != NULL && *first <= l->offset) {
    return l->front;
  }
  const OspreyListNode *node = l->root;
  for (int32_t s = l->shift; s > 0; s -= OSPREY_LIST_BITS) {
    node = (const OspreyListNode *)(uintptr_t)node->slots[(j >> s) & OSPREY_LIST_MASK];
  }
  return node;
}

struct OspreyListBuilder {
  int64_t length;
  int32_t shift;
  int32_t tail_count;
  OspreyListNode *root;
  OspreyListNode *tail;
  int32_t elem_managed;
};

/* ARC can publish the layout at allocation. Fresh nodes need empty slots;
 * a copied node and a list header are initialized in full by their caller.
 * Every caller writes the block at once, so a refusal stops by name (#409). */
/* List storage, or NULL when no heap under the ceiling could ever hold `size`
 * bytes [MEM-HEAP-CEILING]; a heap merely full still ends the run there. */
static inline void *try_alloc_trie_storage(size_t size, int64_t layout, int clear) {
#ifdef OSP_ARC_SHIM_H
  void *body = osp_try_alloc_tagged_noinit((int64_t)size, layout);
  if (body != NULL && clear) memset(body, 0, size);
#elif defined(OSP_GC_SHIM_H)
  void *body = osp_gc_alloc_layout(size, layout, clear);
#else
  (void)clear;
  void *body = calloc(1, size);
  if (body != NULL) osp_mem_set_layout(body, layout);
#endif
  return body;
}

static inline void *alloc_trie_storage(size_t size, int64_t layout, int clear) {
  return osp_alloc_checked(try_alloc_trie_storage(size, layout, clear), "list", size);
}

static inline OspreyListNode *alloc_node(int64_t layout) {
  return alloc_trie_storage(sizeof(OspreyListNode), layout, 1);
}

/* Most lists hold a few elements, so the tail of a list that is all tail is a short
 * chunk that doubles as it fills [BUILTIN-LIST-SHORT-TAIL]. Every node of a tree and the
 * tail behind one have all their slots. The room follows from what the header says, so a
 * chunk holds at least this many slots, whoever shares it. */
#define OSP_LIST_SHORT_TAIL 4
static inline int32_t tail_room_for(const OspreyListNode *root, int32_t count) {
  int32_t room = root != NULL ? OSPREY_LIST_BRANCH : OSP_LIST_SHORT_TAIL;
  while (room < count) {
    room *= 2;
  }
  return room;
}

static inline OspreyListNode *alloc_tail(int64_t layout, int32_t room) {
  return alloc_trie_storage((size_t)room * sizeof(int64_t), layout, 1);
}

/* A chunk of `room` slots with the first `used` of `src`, whose owners gain this one, but
 * for the one in `slot`: the source owns that, and `value` moves into the copy's
 * [MEM-OWNERSHIP-STATIC-SHARING]. */
static inline OspreyListNode *replace_in(OspreyListNode *src, int64_t layout, int32_t room,
                                         int32_t used, int32_t slot, int64_t value) {
  int32_t copied = src != NULL ? used : 0;
  int64_t *slots = alloc_trie_storage((size_t)room * sizeof(int64_t), layout, 0);
  for (int32_t i = 0; i < copied; i++) {
    slots[i] = src->slots[i];
    if (layout == NODE_PTRS_LAYOUT && i != slot) osp_retain(as_node_ptr(slots[i]));
  }
  for (int32_t i = copied; i < room; i++) {
    slots[i] = 0;
  }
  slots[slot] = value;
  return (OspreyListNode *)slots;
}

static inline OspreyListNode *replace_slot(OspreyListNode *src, int64_t layout, int32_t slot,
                                           int64_t value) {
  return replace_in(src, layout, OSPREY_LIST_BRANCH, OSPREY_LIST_BRANCH, slot, value);
}

/* Wrap `node` in fresh internal nodes down to the leaf level, moving the
 * caller's reference into the innermost wrapper. */
static inline OspreyListNode *wrap_path(OspreyListNode *node, int32_t level) {
  for (int32_t lvl = level; lvl > 0; lvl -= OSPREY_LIST_BITS) {
    OspreyListNode *wrap = alloc_node(NODE_PTRS_LAYOUT);
    wrap->slots[0] = (int64_t)(uintptr_t)node;
    node = wrap;
  }
  return node;
}

static inline void init_list_fields(OspreyList *dst, int64_t length, int32_t shift,
                                    int32_t tail_count, OspreyListNode *root,
                                    OspreyListNode *tail, int64_t offset,
                                    int elem_managed, OspreyListNode *front) {
  dst->length = length;
  dst->shift = shift;
  dst->tail_count = tail_count;
  dst->root = root;
  dst->tail = tail;
  dst->front = front;
  dst->offset = offset;
  dst->elem_managed = elem_managed;
}

/* Build a header owning `root`, `tail` and `front` — each reference is MOVED
   in. */
static inline OspreyList *alloc_list(int64_t length, int32_t shift, int32_t tail_count,
                              OspreyListNode *root, OspreyListNode *tail,
                              int64_t offset, int elem_managed,
                              OspreyListNode *front) {
  OspreyList *l = alloc_trie_storage(sizeof(*l), LIST_HDR_LAYOUT, 0);
  init_list_fields(l, length, shift, tail_count, root, tail, offset, elem_managed, front);
  atomic_init(&l->owned_spine, OSP_LIST_OWN_SHARED);
  return l;
}

static inline int64_t osp_list_get_own(const OspreyList *l) {
  return (int64_t)atomic_load_explicit(&l->owned_spine, memory_order_relaxed);
}

static inline void osp_list_set_own(OspreyList *l, int64_t own) {
  atomic_store_explicit(&l->owned_spine, (int32_t)own, memory_order_relaxed);
}

/* Any operation that aliases `l` or its nodes revokes in-place ownership via
 * the generated rule so no later take_owned can mutate shared state (#617). */
static inline void osp_list_share_spine(OspreyList *l) {
  if (l != NULL) {
    int64_t own = osp_list_get_own(l);
    if (own != OSP_LIST_OWN_SHARED) {
      osp_list_set_own(l, osp_list_own_after_share(own));
    }
  }
}

/* Insert the tail chunk at `level`, path-copying as it descends; returns the
   new node (+1). `tail_node` is BORROWED and gains a reference where it lands.
   `level` is never 0: appending to a shift-0 list grows the tree first. */
static inline OspreyListNode *push_tail(int32_t level, OspreyListNode *parent,
                                 OspreyListNode *tail_node,
                                 int64_t in_tree_count) {
  int32_t sub_index =
      (int32_t)(((in_tree_count - 1) >> level) & OSPREY_LIST_MASK);
  OspreyListNode *child = parent ? as_node_ptr(parent->slots[sub_index]) : NULL;
  OspreyListNode *node_to_insert;
  if (level == OSPREY_LIST_BITS) {
    osp_retain_body(tail_node);
    node_to_insert = tail_node;
  } else if (child != NULL) {
    node_to_insert =
        push_tail(level - OSPREY_LIST_BITS, child, tail_node, in_tree_count);
  } else {
    osp_retain_body(tail_node);
    node_to_insert = wrap_path(tail_node, level - OSPREY_LIST_BITS);
  }
  return replace_slot(parent, NODE_PTRS_LAYOUT, sub_index,
                      (int64_t)(uintptr_t)node_to_insert);
}

/* Stack a fresh root over a transient builder's root and full tail chunk,
   moving both references into the new node without extra retains. */
static inline void builder_grow_root(OspreyListBuilder *b) {
  OspreyListNode *new_path = wrap_path(b->tail, b->shift);
  OspreyListNode *new_root = alloc_node(NODE_PTRS_LAYOUT);
  new_root->slots[0] = (int64_t)(uintptr_t)b->root;
  new_root->slots[1] = (int64_t)(uintptr_t)new_path;
  b->root = new_root;
  b->shift += OSPREY_LIST_BITS;
}

/* Insert `tail_node` in place into a transient builder's exclusively-owned
   internal trie nodes without path-copying or retain/release churn. */
static inline void builder_insert_tail(int32_t level, OspreyListNode *parent,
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

static inline void builder_push_tail_to_tree(OspreyListBuilder *b) {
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

/* Opens room at the end of `b`, whose tail is missing or full, for `coming` elements when one
 * chunk can hold them. Answers how many it now has room for. */
static inline int32_t builder_make_room(OspreyListBuilder *b, int64_t coming) {
  int32_t held = b->tail != NULL ? b->tail_count : 0;
  if (held == OSPREY_LIST_BRANCH) {
    builder_push_tail_to_tree(b);
    held = 0;
  }
  int64_t wanted = coming < OSPREY_LIST_BRANCH - held ? held + coming : OSPREY_LIST_BRANCH;
  int32_t room = tail_room_for(b->root, (int32_t)wanted);
  OspreyListNode *grown = alloc_tail(node_layout(0, b->elem_managed), room);
  if (b->tail != NULL) {
    memcpy(grown->slots, b->tail->slots, (size_t)held * sizeof(int64_t));
    memset(b->tail->slots, 0, (size_t)held * sizeof(int64_t)); /* the elements moved */
    osp_release(b->tail);
  }
  b->tail = grown;
  b->tail_count = held;
  return room - held;
}

/* How many more elements fit in `b`'s tail as it is. */
static inline int32_t builder_room(const OspreyListBuilder *b) {
  return b->tail == NULL ? 0 : tail_room_for(b->root, b->tail_count) - b->tail_count;
}

/* Push TRANSFERRED `v` into transient builder `b`. Shared by list_rebuild.c
   and list_runtime.c::widen_insert so widening never recurses through append_of. */
static inline void builder_push_inline(OspreyListBuilder *b, int64_t v, int em) {
  b->elem_managed = em;
  if (builder_room(b) == 0) {
    (void)builder_make_room(b, 1);
  }
  b->tail->slots[b->tail_count++] = v;
  b->length++;
}

/* [GC-ARC-PERCEUS] Reuse (Perceus TR §2.4): whether `l`'s header and `chunk`
   have this caller as their only owner, so a slot no reader can see may be
   written in place. A lent view never passes: its header carries no list
   layout. */
static inline int solely_owned(OspreyList *l, OspreyListNode *chunk) {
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

/* Locate the contiguous leaf slice of `l` starting at logical index `i`. */
static inline void list_chunk_at(OspreyList *l, int64_t i, int64_t **slots, int32_t *avail) {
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

/* `l`'s tail with room for one more and TRANSFERRED `v` at `slot`: a copy. */
static inline OspreyListNode *tail_with(OspreyList *l, int32_t slot, int64_t v, int em) {
  int32_t count = slot < l->tail_count ? l->tail_count : slot + 1;
  return replace_in(l->tail, node_layout(0, em), tail_room_for(l->root, count),
                    l->tail_count, slot, v);
}

/* `l`'s tail as a +1 for a list that gets a tree in front of it: a short one is copied
 * into one with all its slots. */
static inline OspreyListNode *whole_tail(OspreyList *l) {
  if (l->root != NULL || tail_room_for(NULL, l->tail_count) == OSPREY_LIST_BRANCH) {
    osp_retain_body(l->tail);
    return l->tail;
  }
  osp_retain(l->elem_managed ? as_node_ptr(l->tail->slots[0]) : NULL);
  return replace_in(l->tail, node_layout(0, l->elem_managed), OSPREY_LIST_BRANCH,
                    l->tail_count, 0, l->tail->slots[0]);
}

/* A short tail chunk that is full, of a list with one owner, doubles: its elements move
   into the new chunk with no owner gained or lost. */
static inline void grow_tail(OspreyList *l) {
  size_t held = (size_t)l->tail_count * sizeof(int64_t);
  OspreyListNode *grown = alloc_tail(node_layout(0, l->elem_managed), l->tail_count * 2);
  memcpy(grown->slots, l->tail->slots, held);
  memset(l->tail->slots, 0, held);
  osp_release(l->tail);
  l->tail = grown;
}

#endif /* OSPREY_LIST_TRIE_H */
