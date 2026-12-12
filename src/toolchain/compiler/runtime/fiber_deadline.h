// Deadline clock helpers for fiber_runtime.c and fiber_channels.h [ERR-DEADLINE].
// On Apple production builds, compares raw mach_continuous_time() ticks (~9 ns,
// zero division) instead of clock_gettime + millisecond division (~34 ns).
// Controlled-clock tests (OSPREY_FIBER_TEST_CLOCK) and non-Apple targets use
// fiber_clock_millis().
#ifndef OSPREY_FIBER_DEADLINE_H
#define OSPREY_FIBER_DEADLINE_H

#if defined(__APPLE__) && !defined(OSPREY_FIBER_TEST_CLOCK)
#include <mach/mach_time.h>

typedef uint64_t FiberDeadline;

static mach_timebase_info_data_t fiber_timebase;
static pthread_once_t fiber_timebase_once = PTHREAD_ONCE_INIT;

static void fiber_timebase_init(void) { (void)mach_timebase_info(&fiber_timebase); }

static uint64_t fiber_ms_to_ticks(int64_t ms) {
  if (ms <= 0) return 0;
  pthread_once(&fiber_timebase_once, fiber_timebase_init);
  __uint128_t num = (__uint128_t)(uint64_t)ms * 1000000ULL * fiber_timebase.denom;
  __uint128_t ticks = (num + fiber_timebase.numer - 1) / fiber_timebase.numer;
  return ticks > UINT64_MAX ? UINT64_MAX : (uint64_t)ticks;
}

static int64_t fiber_ticks_to_ms_ceil(uint64_t ticks) {
  if (ticks == 0) return 0;
  pthread_once(&fiber_timebase_once, fiber_timebase_init);
  uint64_t div = (uint64_t)fiber_timebase.denom * 1000000ULL;
  __uint128_t ms = ((__uint128_t)ticks * fiber_timebase.numer + div - 1) / div;
  return ms > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)ms;
}

static inline FiberDeadline fiber_deadline_from_budget(int64_t budget_ms) {
  uint64_t now = mach_continuous_time();
  uint64_t add = fiber_ms_to_ticks(budget_ms);
  return add > UINT64_MAX - now ? UINT64_MAX : now + add;
}

static inline bool fiber_cutoff_reached(FiberDeadline cutoff) {
  return mach_continuous_time() >= cutoff;
}

static inline int64_t fiber_cutoff_remaining_ms(FiberDeadline cutoff) {
  uint64_t now = mach_continuous_time();
  return now >= cutoff ? 0 : fiber_ticks_to_ms_ceil(cutoff - now);
}
#else
#if defined(OSPREY_FIBER_TEST_CLOCK)
extern int64_t fiber_test_monotonic_millis(void);
#define fiber_clock_millis fiber_test_monotonic_millis
#else
extern int64_t osprey_monotonic_millis(void);
#define fiber_clock_millis osprey_monotonic_millis
#endif

typedef int64_t FiberDeadline;

static inline FiberDeadline fiber_deadline_from_budget(int64_t budget_ms) {
  return fiber_cutoff_ms(fiber_clock_millis(), budget_ms);
}

static inline bool fiber_cutoff_reached(FiberDeadline cutoff) {
  return fiber_ms_left(fiber_clock_millis(), cutoff) == 0;
}

static inline int64_t fiber_cutoff_remaining_ms(FiberDeadline cutoff) {
  return fiber_ms_left(fiber_clock_millis(), cutoff);
}
#endif

typedef struct {
  bool has_local;
  FiberDeadline local;
} SelectCutoff;

static inline SelectCutoff select_cutoff_make(int64_t timeout_ms) {
  if (timeout_ms <= 0) {
    return (SelectCutoff){.has_local = false, .local = 0};
  }
  return (SelectCutoff){.has_local = true, .local = fiber_deadline_from_budget(timeout_ms)};
}

static inline int64_t fiber_state_remaining_ms(bool timed, bool committed, bool *expired,
                                               FiberDeadline cutoff) {
  if (!timed || committed) return -1;
  if (*expired) return 0;
  int64_t remaining = fiber_cutoff_remaining_ms(cutoff);
  if (remaining == 0) *expired = true;
  return remaining;
}

static inline int64_t fiber_state_reached(bool timed, bool committed, bool *expired,
                                          FiberDeadline cutoff) {
  if (!timed || committed) return 0;
  if (*expired) return 1;
  if (fiber_cutoff_reached(cutoff)) {
    *expired = true;
    return 1;
  }
  return 0;
}

#endif // OSPREY_FIBER_DEADLINE_H
