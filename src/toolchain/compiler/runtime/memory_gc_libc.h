// The malloc-shaped entry points osp_gc_shim.h maps a container unit's
// allocations onto, included once by memory_gc.c, whose heap lock and table it
// shares. Value-container runtime units (list/map) are compiled against
// osp_gc_shim.h so their nodes live in the managed heap and the collector scans
// the boxed Osprey values they hold. free is a no-op — the collector owns
// reclamation.
#ifndef OSPREY_GC_LIBC_H
#define OSPREY_GC_LIBC_H

#include "memory_calloc.h"

void *osp_gc_malloc(size_t size) { return gc_alloc(size, 0); }

void *osp_gc_calloc(size_t n, size_t size) {
  return managed_calloc(n, size, osp_gc_malloc);
}

// A container unit's block allocated with its layout stamped as it enters the heap,
// zeroed when `clear`: replaces calloc + osp_mem_set_layout (#516). [GC-TRACE-LEAF]
void *osp_gc_alloc_layout(size_t size, int64_t layout, int clear) {
  void *p = gc_alloc(size, gc_layout_flags(layout));
  if (p && clear) {
    memset(p, 0, size);
  }
  return p;
}

void *osp_gc_realloc(void *old, size_t size) {
  if (!old) {
    return osp_gc_malloc(size);
  }
  heap_lock();
  const OspGcMeta *e = gc_lookup_mt((uintptr_t)old);
  size_t oldsize = e ? e->size : 0;
  heap_unlock();
  void *p = gc_alloc(size, 0); // `old` stays reachable on the caller frame
  if (p && oldsize) {
    memcpy(p, old, oldsize < size ? oldsize : size);
  }
  return p; // old block is reclaimed by a later collection
}

void osp_gc_free(void *p) { (void)p; }

#ifdef OSP_TEST_MEMORY_SEAMS
#include "tests/memory_gc_test_seams.h"
#endif

#endif
