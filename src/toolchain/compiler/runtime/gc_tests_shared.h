// Shared by the translation units of the memory_gc suite: the backend ABI
// under test, the assertion counter and the word helpers, and the threaded
// cases memory_gc_thread_tests.c contributes.
#ifndef OSPREY_GC_TESTS_SHARED_H
#define OSPREY_GC_TESTS_SHARED_H

#include "memory_hooks.h"
#include <sys/wait.h>
#include <unistd.h>
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// --- backend ABI under test (memory_gc.c) beyond memory_hooks.h -------------
void *osp_alloc(int64_t size);
void *osp_gc_malloc(size_t size);
void *osp_gc_calloc(size_t n, size_t size);
void *osp_gc_alloc_layout(size_t size, int64_t layout, int clear);
void *osp_gc_realloc(void *old, size_t size);
void osp_gc_free(void *p);
size_t osp_gc_live_objects(void);
size_t osp_gc_collections(void);
size_t osp_gc_table_capacity(void);
size_t osp_gc_pages(void);
size_t osp_gc_page_probes(void);
size_t osp_gc_slow_allocs(void);

extern _Atomic long g_checks;
#define CHECK(c)                                                               \
  do {                                                                         \
    atomic_fetch_add_explicit(&g_checks, 1, memory_order_relaxed);             \
    assert(c);                                                                 \
  } while (0)

static const size_t WORD = sizeof(void *);

// Store / load one pointer-sized word at `slot` (no aliasing UB).
static inline void put(void *body, size_t slot, const void *val) {
  memcpy((char *)body + slot * WORD, &val, sizeof(val));
}
static inline void *load(const void *body, size_t slot) {
  void *v;
  memcpy(&v, (const char *)body + slot * WORD, sizeof(v));
  return v;
}

// Force enough allocation to cross the collection budget, keeping no roots to
// the churn: each result overwrites the last, so only the final block stays
// reachable (returned to the caller). osp_alloc has side effects, so the calls
// are never elided even though the intermediate values are dead.
static inline void *alloc_churn(int rounds, size_t size) {
  void *sink = NULL;
  for (int i = 0; i < rounds; i++) {
    sink = osp_alloc(size);
  }
  return sink;
}

// MEMORY GOLDEN / spike guard: with the budget floored at 1 MiB
// (OSPREY_GC_HEAP_MB=1, set in main before the first allocation), unrooted
// churn past the budget MUST fire collections BY ITSELF — no explicit
// osp_collect — and the tracked set must stay bounded. This is the test that
// fails when memory spikes: if the adaptive budget stops triggering, live
// objects grow with the churn count instead of staying under the ceiling.
// Runs FIRST: it also pins that the very first allocation reads the env knob.

// memory_gc_thread_tests.c
void t_scanned_blocks_are_roots(void);
void t_threads_collect_together(void);
void t_multithreaded_alloc_is_lockless(void);
void t_concurrent_tlab_stress(void);
void t_parked_thread_stays_a_root(void);
void t_busy_thread_cannot_block_an_allocator(void);
void t_unregistered_thread_exit_is_a_no_op(void);
void t_multithread_disables_collection(void);
void debug_stats_child(void);
void t_debug_reports(const char *self);
void ceiling_child(const char *mode);
void t_heap_ceiling(const char *self);
void foreign_fault_child(void);
void stdout_overflow_child(void);
void t_stack_guard_outlives_foreign_faults(const char *self);
void t_runner_poll_ends_an_orphan(void);

// memory_gc_tests.c
void scrub_stack(void);

// A word XORed with this mask hides a pointer from every conservative scan;
// the hidden-ref tests hand pointers between frames only in this form.
#define HIDE_MASK ((uintptr_t)0x5A5A5A5A5A5A5A5Aull)

// memory_gc_alloc_tests.c
void t_blocks_do_not_move(void);
void t_interior_address_is_no_root(void);
void t_string_is_a_leaf(void);
void t_hooks_inert(void);
void t_libc_shape_tables(void);
void t_string_length_table(void);
void t_compiled_refusal_stops(void);
void t_live_count_exact(void);
void t_layout_allocation_matches_set_layout(void);
void t_all_small_classes_and_offsets(void);

// memory_gc_page_tests.c
void gc_test_child_prints(const char *self, const char *setup, const char *flag, const char *want);
void pages_off_child(void);
void mark_stack_refused_child(void);
void t_size_class_pages(const char *self);
void t_budget_grows_with_garbage(void);
void t_pages_stay_spread(void);
void pages_given_back_child(void);

#endif
