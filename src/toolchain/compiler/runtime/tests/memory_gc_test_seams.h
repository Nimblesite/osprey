// Test-only GC observability seams (read-only snapshots of file-static
// collector state under heap_lock). Included from memory_gc_libc.h ONLY when
// built with -DOSP_TEST_MEMORY_SEAMS by the C unit-test profile; never
// compiled into shipped runtime archives.
#ifndef OSPREY_MEMORY_GC_TEST_SEAMS_H
#define OSPREY_MEMORY_GC_TEST_SEAMS_H

static size_t gc_snapshot(const size_t *counter) {
  heap_lock();
  size_t n = *counter;
  heap_unlock();
  return n;
}

size_t osp_gc_live_objects(void) {
  heap_lock();
  size_t n = g_count + atomic_load_explicit(&g_main_baton.tlab_count, memory_order_relaxed);
  for (const OspGcBaton *b = g_batons; b; b = b->next) {
    n += atomic_load_explicit(&b->tlab_count, memory_order_relaxed);
  }
  heap_unlock();
  return n;
}

size_t osp_gc_table_capacity(void) { return gc_snapshot(&g_cap); }
size_t osp_gc_pages(void) { return gc_snapshot(&g_npages); }
size_t osp_gc_collections(void) { return gc_snapshot(&g_ncollect); }
size_t osp_gc_slow_allocs(void) { return gc_snapshot(&g_slow_allocs); }

#endif
