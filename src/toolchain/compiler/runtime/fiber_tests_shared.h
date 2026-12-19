// The fiber and channel runtime entry points the fiber_runtime_tests suite
// calls, and the cases each of its translation units contributes:
// fiber_runtime_tests.c (fibers, sleep, yield, processes), fiber_channel_tests.c
// (channels, select, handle guards and cleanup) and fiber_handle_tests.c
// (handle capacity and sequential mode).
#ifndef OSPREY_FIBER_TESTS_SHARED_H
#define OSPREY_FIBER_TESTS_SHARED_H

#include <stdbool.h>
#include <stdint.h>

#include "fiber_api.h"

extern int64_t fiber_yield(int64_t value);
extern int64_t fiber_set_deterministic_mode(bool enabled);
extern void fiber_cleanup_results(void);
extern int64_t fiber_await_process(int64_t process_id);
extern void fiber_cleanup_process(int64_t process_id);
extern int64_t fiber_kill_process(int64_t process_id);
extern int64_t spawn_process_with_handler(const char *command,
                                          void (*handler)(int64_t, int64_t,
                                                          char *));

// Collections run so far (memory_gc.c, the collector this suite links): what a
// case that needs a collection waits on.
size_t osp_gc_collections(void);
// Blocks the collector holds: what a case that must allocate none compares.
size_t osp_gc_live_objects(void);

// A fiber body that sleeps 100 ms and answers 999 (fiber_runtime_tests.c).

// A compiled program's `spawn` of a scalar body: the managed handle it holds.
static inline void *spawn_fiber(int64_t (*fn)(void *), void *env) {
  return fiber_spawn_env_owned(fn, env, 0);
}

// fiber_handle_tests.c
void run_fiber_handle_tests(void);
void test_fiber_handle_allocation_permutations(void);

// Cross-TU forwarders for the allocation injector (fiber_handle_tests.c, the
// one TU of this suite that includes test_alloc.h): arm it and read its count.
long test_alloc_live(void);
void test_alloc_fail_after(long successes);
void test_alloc_fail_off(void);

// Cross-TU test clock helpers (fiber_runtime_tests.c): high-resolution
// monotonic ns for sleep lower bounds and deterministic frozen clock for
// zero-wait checks.
uint64_t fiber_test_monotonic_ns(void);
int64_t fiber_test_clock_now(void);
// Collects exactly once, retrying while a fiber thread leaving its baton
// keeps the collector from stopping the world (fiber_runtime_tests.c).
void fiber_test_collect_once(void);
void fiber_test_clock_freeze(int64_t tick);
void fiber_test_clock_unfreeze(void);

// fiber_channel_tests.c
void test_channel_allocation_permutations(void); // fiber_channel_spec_tests.h
void test_channel_spec_permutations(void); // fiber_channel_spec_tests.h
void test_channel_fifo_and_wraparound(void);
void test_channel_capacity_is_the_buffered_count(void);
void test_channel_capacity_rejections(void);
void test_channel_handle_guards(void);
void test_channel_blocks_both_directions(void);
void test_cleanup_defers_while_a_fiber_runs(void);
void test_cleanup_keeps_what_a_held_channel_buffers(void);
void test_rejected_managed_send_releases_its_value(void);
void test_channel_select(void);
void test_fibers_blocked_for_ever_are_found(void);

#endif
