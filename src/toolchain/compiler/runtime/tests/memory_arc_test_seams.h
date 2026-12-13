// Test-only ARC/ownership high-water-mark seams (reads/resets file-static
// g_peak_bytes under heap_lock). Included from memory_tracked_heap.h ONLY when
// built with -DOSP_TEST_MEMORY_SEAMS by the C unit-test profile; never
// compiled into shipped runtime archives.
#ifndef OSPREY_MEMORY_ARC_TEST_SEAMS_H
#define OSPREY_MEMORY_ARC_TEST_SEAMS_H

// High-water mark of live bytes since arming (or the last reset). A memory
// spike between two checkpoints is visible here even when the live set has
// already returned to baseline — the property RSS assertions cannot give.
size_t osp_arc_peak_bytes(void) {
  heap_lock();
  size_t n = g_peak_bytes;
  heap_unlock();
  return n;
}

// Restart the high-water mark at the current live level, so a test can bound
// one workload's transient footprint in isolation.
void osp_arc_peak_reset(void) {
  heap_lock();
  g_peak_bytes = g_live_bytes;
  heap_unlock();
}

#endif
