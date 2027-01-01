// Which addresses are bodies of this heap: exact, and callers hold the ARC lock.
//
// Every dup and drop asks "is this a managed body?", since a pointer slot can also
// carry rodata, a static C string or foreign memory. One bit for each 8 bytes of
// address space answers it, kept in leaves of 1 MiB of addresses that exist only where
// the heap has bodies [MEM-ARC-REGISTRY]. The answer costs three loads whatever the size
// of the heap, and the bits cost 1/64 of it. (A hash table of the bodies cost 32 bytes
// or more for each one, more than most of the bodies, and a cache miss for each answer.)
#ifndef OSPREY_MEMORY_ARC_REGISTRY_H
#define OSPREY_MEMORY_ARC_REGISTRY_H

#include <stddef.h>

_Static_assert(_Alignof(max_align_t) >= 8 && OSP_ARC_HDR % 8 == 0,
               "ARC membership requires aligned malloc bodies");

#define ARC_GRAIN_SHIFT 3
#define ARC_LEAF_SHIFT 20
#define ARC_LEAF_WORDS ((size_t)1 << (ARC_LEAF_SHIFT - ARC_GRAIN_SHIFT - 6))
#define ARC_NODE_SHIFT 14
#define ARC_NODE_SLOTS ((size_t)1 << ARC_NODE_SHIFT)

// 14 + 14 + 20 bits find the leaf. The 16 above them are part of the address too, so each
// slot of the root keeps those of its bodies, and an address that differs there is a stranger,
// whose header is nobody's memory. 64-bit ARM ignores the top byte of an address: allocators
// keep a tag in it (Android), and it never tells two bodies apart there.
#define ARC_TABLE_BITS (ARC_LEAF_SHIFT + 2 * ARC_NODE_SHIFT)
#if defined(__aarch64__)
#define ARC_ABOVE_MASK 0xffU
#else
#define ARC_ABOVE_MASK 0xffffU
#endif
#define ARC_ABOVE(body) ((uint16_t)(((uint64_t)(body) >> ARC_TABLE_BITS) & ARC_ABOVE_MASK))
typedef struct { uint64_t bits[ARC_LEAF_WORDS]; } ArcLeaf;
typedef struct { ArcLeaf *leaves[ARC_NODE_SLOTS]; } ArcNode;
static ArcNode *g_arc_root[ARC_NODE_SLOTS];
static uint16_t g_arc_above[ARC_NODE_SLOTS];
static size_t g_present = 0; // bodies registered, live and pooled

static inline size_t arc_root_slot(uintptr_t body) {
  return (size_t)(((uint64_t)body >> (ARC_LEAF_SHIFT + ARC_NODE_SHIFT)) & (ARC_NODE_SLOTS - 1));
}
static inline size_t arc_node_slot(uintptr_t body) {
  return (size_t)((body >> ARC_LEAF_SHIFT) & (ARC_NODE_SLOTS - 1));
}
static inline size_t arc_grain(uintptr_t body) {
  return (size_t)((body & (((uintptr_t)1 << ARC_LEAF_SHIFT) - 1)) >> ARC_GRAIN_SHIFT);
}

static inline ArcLeaf *arc_leaf(uintptr_t body) {
  ArcNode *node = g_arc_root[arc_root_slot(body)];
  return node ? node->leaves[arc_node_slot(body)] : NULL;
}

// The leaves of 4 GiB around most bodies, so that most answers skip the walk from the root.
// Allocators keep blocks of different sizes many GiB apart, and the first body says nothing
// of where the others will be, so the window moves to where they are [MEM-ARC-REGISTRY-WINDOW].
// Every slot points at a leaf: at the one of no bodies until its own is made.
#define ARC_WINDOW_SLOTS ((size_t)1 << 12)
static ArcLeaf g_arc_no_bodies;
static const ArcLeaf *g_arc_window[ARC_WINDOW_SLOTS];
// Its first page. Until there is a body, no page is less than ARC_WINDOW_SLOTS above this.
#define ARC_NO_WINDOW (UINTPTR_MAX - ARC_WINDOW_SLOTS)
static uintptr_t g_arc_window_page = ARC_NO_WINDOW;

static inline int arc_bit(const ArcLeaf *leaf, uintptr_t body) {
  size_t grain = arc_grain(body);
  return ((leaf->bits[grain >> 6] >> (grain & 63)) & 1) != 0 && (body & 7) == 0;
}

static __attribute__((noinline)) int arc_holds_far(uintptr_t body) {
  const ArcLeaf *leaf = arc_leaf(body);
  return leaf && g_arc_above[arc_root_slot(body)] == ARC_ABOVE(body) && arc_bit(leaf, body);
}

static inline int arc_holds(uintptr_t body) {
  uintptr_t slot = (body >> ARC_LEAF_SHIFT) - g_arc_window_page;
  if (__builtin_expect(slot < ARC_WINDOW_SLOTS, 1)) {
    return arc_bit(g_arc_window[slot], body);
  }
  return arc_holds_far(body);
}

static void arc_window_open(uintptr_t page) {
  g_arc_window_page = page > ARC_WINDOW_SLOTS / 4 ? page - ARC_WINDOW_SLOTS / 4 : 0;
  for (size_t i = 0; i < ARC_WINDOW_SLOTS; i++) {
    uintptr_t first = (g_arc_window_page + i) << ARC_LEAF_SHIFT;
    const ArcLeaf *leaf = arc_leaf(first);
    int ours = leaf && g_arc_above[arc_root_slot(first)] == ARC_ABOVE(first);
    g_arc_window[i] = ours ? leaf : &g_arc_no_bodies;
  }
}

// The bodies registered since the window opened, by whether it reaches them. It moves to
// the body that makes the others outnumber its own, and each move takes twice as many as the
// one before, so the moves of a run cost next to nothing.
#define ARC_WINDOW_MOVES_AT ((size_t)256)
static size_t g_arc_window_inside = 0;
static size_t g_arc_window_outside = 0;
static size_t g_arc_window_moves_at = ARC_WINDOW_MOVES_AT;

static __attribute__((noinline)) void arc_window_follow(uintptr_t page) {
  if (++g_arc_window_outside < g_arc_window_moves_at || g_arc_window_outside <= g_arc_window_inside) {
    return;
  }
  arc_window_open(page);
  g_arc_window_inside = 0;
  g_arc_window_outside = 0;
  if (g_arc_window_moves_at <= SIZE_MAX / 2) {
    g_arc_window_moves_at *= 2;
  }
}

// Broken-code quarantine: returning an unregistered body would prevent its release.
static void *arc_registry_page(size_t bytes) {
  return osp_alloc_checked(calloc(1, bytes), "block registry", bytes);
}

static __attribute__((noinline)) ArcLeaf *arc_leaf_made(uintptr_t body) {
  ArcNode **node = &g_arc_root[arc_root_slot(body)];
  if (!*node) {
    *node = arc_registry_page(sizeof(ArcNode));
    g_arc_above[arc_root_slot(body)] = ARC_ABOVE(body);
  }
  ArcLeaf *leaf = arc_registry_page(sizeof(ArcLeaf));
  (*node)->leaves[arc_node_slot(body)] = leaf;
  if (g_arc_window_page == ARC_NO_WINDOW) {
    arc_window_open(body >> ARC_LEAF_SHIFT);
  }
  uintptr_t slot = (body >> ARC_LEAF_SHIFT) - g_arc_window_page;
  if (slot < ARC_WINDOW_SLOTS) {
    g_arc_window[slot] = leaf;
  }
  return leaf;
}

static void arc_insert(uintptr_t body) {
  ArcLeaf *leaf = arc_leaf(body);
  if (__builtin_expect(!leaf, 0)) {
    leaf = arc_leaf_made(body);
  }
  size_t grain = arc_grain(body);
  leaf->bits[grain >> 6] |= (uint64_t)1 << (grain & 63);
  g_present++;
  uintptr_t page = body >> ARC_LEAF_SHIFT;
  if (__builtin_expect(page - g_arc_window_page < ARC_WINDOW_SLOTS, 1)) {
    g_arc_window_inside++;
  } else {
    arc_window_follow(page);
  }
}

// `body` is registered.
static void arc_remove(uintptr_t body) {
  size_t grain = arc_grain(body);
  arc_leaf(body)->bits[grain >> 6] &= ~((uint64_t)1 << (grain & 63));
  g_present--;
}

static inline OspArcHdr *arc_lookup_body(uintptr_t body) {
  return arc_holds(body) ? arc_hdr((void *)body) : NULL;
}

// Every registered body, for the leak report.
static void arc_each_in_leaf(const ArcLeaf *leaf, uintptr_t base, void (*visit)(void *, void *), void *env) {
  for (size_t word = 0; word < ARC_LEAF_WORDS; word++) {
    for (uint64_t left = leaf->bits[word]; left != 0; left &= left - 1) {
      size_t grain = word * 64 + (size_t)__builtin_ctzll(left);
      visit((void *)(base + (grain << ARC_GRAIN_SHIFT)), env);
    }
  }
}

static void arc_each_body(void (*visit)(void *, void *), void *env) {
  for (size_t i = 0; i < ARC_NODE_SLOTS; i++) {
    for (size_t j = 0; g_arc_root[i] && j < ARC_NODE_SLOTS; j++) {
      if (g_arc_root[i]->leaves[j]) {
        uint64_t base = ((uint64_t)g_arc_above[i] << ARC_TABLE_BITS) | (((uint64_t)i << ARC_NODE_SHIFT | j) << ARC_LEAF_SHIFT);
        arc_each_in_leaf(g_arc_root[i]->leaves[j], (uintptr_t)base, visit, env);
      }
    }
  }
}

#endif
