// How many bytes the tracing collector lets a program allocate before the next
// collection [MEM-BACKENDS-GC-BUDGET] (docs/specs/compiler/0018-MemoryManagement.md),
// included once by memory_gc.c, whose static state it shares.
#ifndef OSPREY_GC_BUDGET_H
#define OSPREY_GC_BUDGET_H

// Lower bounds on the heap a collection leaves room for. A collection has a fixed
// cost, so a program that makes garbage for long gets room for OSP_GC_FULL_FLOOR:
// 4 MiB is the measured knee for allocation churn (binarytrees). Most programs are
// short, though, and there the same floor only means more page faults and a bigger
// footprint, so the floor starts at OSP_GC_FIRST_FLOOR and follows what the
// program has thrown away: one byte of room for every OSP_GC_FLOOR_SHARE freed.
// OSPREY_GC_HEAP_MB fixes it instead.
#define OSP_GC_FIRST_FLOOR ((size_t)192u << 10)
#define OSP_GC_FULL_FLOOR ((size_t)4u << 20)
#define OSP_GC_FLOOR_SHARE ((size_t)16)

static size_t g_min_heap = OSP_GC_FIRST_FLOOR;      // floor for the adaptive budget
static size_t g_full_heap = OSP_GC_FULL_FLOOR;      // what that floor grows to
static size_t g_freed = 0;                          // bytes every collection so far has freed
static size_t g_thresh = OSP_GC_FIRST_FLOOR;        // next-collection budget

// How far the heap may grow before the next collection. A collection costs what
// it walks, so the room it buys is as large as what it walked: the live set
// without the big blocks that hold no references, such as the text of a file,
// each of which costs one mark however long it is [GC-TRACE-CONSERVATIVE].
static size_t gc_next_threshold(size_t leaves) {
  size_t earned = g_freed / OSP_GC_FLOOR_SHARE;
  if (earned > g_min_heap) {
    g_min_heap = earned < g_full_heap ? earned : g_full_heap;
  }
  size_t least = g_min_heap / 2;
  size_t room = g_bytes - leaves > least ? g_bytes - leaves : least;
  return g_bytes + room > g_min_heap ? g_bytes + room : g_min_heap;
}

// A collection left g_bytes of the `held` bytes it found, `leaves` of them in
// blocks it need not scan: what it freed raises the floor of the next budget.
static void gc_budget_rearm(size_t leaves, size_t held) {
  g_freed += held > g_bytes ? held - g_bytes : 0;
  g_thresh = gc_next_threshold(leaves);
}

#endif
