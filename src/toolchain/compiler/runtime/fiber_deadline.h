// Deadline clock helpers for fiber_runtime.c and fiber_channels.h [ERR-DEADLINE].
// Apple silicon compares raw generic-timer ticks (~0.3 ns); other Apple builds
// compare mach_continuous_time() ticks; both avoid clock_gettime + division.
// Controlled-clock tests (OSPREY_FIBER_TEST_CLOCK) and non-Apple targets use
// fiber_clock_millis().
#ifndef OSPREY_FIBER_DEADLINE_H
#define OSPREY_FIBER_DEADLINE_H

#include "deadline_rules.h"
#include "wait_rules.h"

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

// Overflow-safe portable 64-bit ceil(ms * freq / 1000) for QPC ticks (no __int128).
static inline uint64_t fiber_qpc_ms_to_ticks(int64_t ms, uint64_t freq) {
  if (ms <= 0 || freq == 0) return 0;
  uint64_t u = (uint64_t)ms;
  if (freq == 24000000ULL) {
    return u > UINT64_MAX / 24000ULL ? UINT64_MAX : u * 24000ULL;
  }
  if (freq % 1000ULL == 0) {
    uint64_t per_ms = freq / 1000ULL;
    return u > UINT64_MAX / per_ms ? UINT64_MAX : u * per_ms;
  }
  uint64_t q = u / 1000ULL, r = u % 1000ULL;
  if (q > UINT64_MAX / freq) return UINT64_MAX;
  uint64_t whole = q * freq;
  uint64_t fq = freq / 1000ULL, fr = freq % 1000ULL;
  uint64_t rem_q = r * fq;
  uint64_t rem_r = (r * fr + 999ULL) / 1000ULL;
  uint64_t rem = rem_r > UINT64_MAX - rem_q ? UINT64_MAX : rem_q + rem_r;
  return rem > UINT64_MAX - whole ? UINT64_MAX : whole + rem;
}

// Overflow-safe portable 64-bit ceil(ticks * 1000 / freq) (no __int128).
static inline int64_t fiber_qpc_ticks_to_ms_ceil(uint64_t ticks, uint64_t freq) {
  if (ticks == 0 || freq == 0) return 0;
  uint64_t q = ticks / freq, r = ticks % freq;
  if (q > (uint64_t)INT64_MAX / 1000ULL) return INT64_MAX;
  uint64_t whole = q * 1000ULL;
  uint64_t rem;
  if (freq <= UINT64_MAX / 1001ULL) {
    rem = (r * 1000ULL + (freq - 1ULL)) / freq;
  } else {
    uint64_t d = freq / 1000ULL;
    rem = (r + d - 1ULL) / d;
  }
  uint64_t total = rem > UINT64_MAX - whole ? UINT64_MAX : whole + rem;
  return total > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)total;
}

#if !defined(OSPREY_FIBER_TEST_CLOCK) && (defined(__APPLE__) || defined(__linux__) || defined(_WIN32))
typedef uint64_t FiberDeadline;

// [ERR-DEADLINE] A clock that cannot be read ends every timed wait: it reads as
// the latest tick there is, so each cutoff has passed, and a cutoff set from it
// is 0, which has passed too. Neither can be a real read: 2^64-1 ns is 584 years.
#define FIBER_CLOCK_FAILED UINT64_MAX

#if defined(__APPLE__) && defined(__aarch64__)
// Apple silicon reads the generic timer directly (~0.3 ns against ~5 ns for
// mach_continuous_time), so a timed fiber's per-back-edge poll stays cheap.
// Like Linux CLOCK_MONOTONIC, it does not advance while the machine sleeps.
static inline uint64_t fiber_counter(void) {
  uint64_t ticks;
  __asm__ volatile("mrs %0, cntvct_el0" : "=r"(ticks));
  return ticks;
}

static inline uint64_t fiber_counter_hz(void) {
  uint64_t hz;
  __asm__("mrs %0, cntfrq_el0" : "=r"(hz));
  return hz;
}

static inline uint64_t fiber_ticks_now(void) { return fiber_counter(); }

static inline uint64_t fiber_ticks_from_ms(int64_t ms) {
  return fiber_qpc_ms_to_ticks(ms, fiber_counter_hz());
}

static inline int64_t fiber_ticks_to_ms(uint64_t ticks) {
  return fiber_qpc_ticks_to_ms_ceil(ticks, fiber_counter_hz());
}
#elif defined(__APPLE__)
#include <mach/mach_time.h>

static mach_timebase_info_data_t fiber_timebase;
static pthread_once_t fiber_timebase_once = PTHREAD_ONCE_INIT;

static void fiber_timebase_init(void) { (void)mach_timebase_info(&fiber_timebase); }

static uint64_t fiber_ticks_from_ms(int64_t ms) {
  if (ms <= 0) return 0;
  pthread_once(&fiber_timebase_once, fiber_timebase_init);
  __uint128_t num = (__uint128_t)(uint64_t)ms * 1000000ULL * fiber_timebase.denom;
  __uint128_t ticks = (num + fiber_timebase.numer - 1) / fiber_timebase.numer;
  return ticks > UINT64_MAX ? UINT64_MAX : (uint64_t)ticks;
}

static int64_t fiber_ticks_to_ms(uint64_t ticks) {
  if (ticks == 0) return 0;
  pthread_once(&fiber_timebase_once, fiber_timebase_init);
  uint64_t div = (uint64_t)fiber_timebase.denom * 1000000ULL;
  __uint128_t ms = ((__uint128_t)ticks * fiber_timebase.numer + div - 1) / div;
  return ms > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)ms;
}

static inline uint64_t fiber_ticks_now(void) { return mach_continuous_time(); }
#elif defined(__linux__)
static inline uint64_t fiber_ticks_now(void) {
  struct timespec now;
  return clock_gettime(CLOCK_MONOTONIC, &now) == 0
             ? (uint64_t)now.tv_sec * 1000000000ULL + (uint64_t)now.tv_nsec
             : FIBER_CLOCK_FAILED;
}

static inline uint64_t fiber_ticks_from_ms(int64_t ms) {
  if (ms <= 0) return 0;
  return (uint64_t)ms > UINT64_MAX / 1000000ULL ? UINT64_MAX : (uint64_t)ms * 1000000ULL;
}

static inline int64_t fiber_ticks_to_ms(uint64_t ticks) {
  uint64_t ms = ticks / 1000000ULL + (ticks % 1000000ULL != 0 ? 1ULL : 0ULL);
  return ms > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)ms;
}
#else // _WIN32
static inline uint64_t fiber_ticks_now(void) {
  LARGE_INTEGER count;
  return QueryPerformanceCounter(&count) ? (uint64_t)count.QuadPart : FIBER_CLOCK_FAILED;
}

static inline uint64_t fiber_qpc_freq(void) {
  static volatile LONG64 cached = 0;
  LONG64 freq = InterlockedCompareExchange64(&cached, 0, 0);
  if (freq > 0) return (uint64_t)freq;
  LARGE_INTEGER li;
  QueryPerformanceFrequency(&li);
  LONG64 measured = li.QuadPart > 0 ? (LONG64)li.QuadPart : 1000LL;
  InterlockedCompareExchange64(&cached, measured, 0);
  return (uint64_t)measured;
}

static inline uint64_t fiber_ticks_from_ms(int64_t ms) {
  return fiber_qpc_ms_to_ticks(ms, fiber_qpc_freq());
}

static inline int64_t fiber_ticks_to_ms(uint64_t ticks) {
  return fiber_qpc_ticks_to_ms_ceil(ticks, fiber_qpc_freq());
}
#endif

// Never inlined: it stays a function of its own in the archive, which is what
// the proof of it is about.
static __attribute__((noinline, unused)) FiberDeadline
fiber_deadline_from_budget(int64_t budget_ms) {
  uint64_t now = fiber_ticks_now();
  if (now == FIBER_CLOCK_FAILED) return 0;
  uint64_t add = fiber_ticks_from_ms(budget_ms);
  return add > UINT64_MAX - now ? UINT64_MAX : now + add;
}

static inline FiberDeadline fiber_now(void) { return fiber_ticks_now(); }

static inline bool fiber_deadline_at(FiberDeadline now, FiberDeadline cutoff) {
  return now >= cutoff;
}

static inline bool fiber_cutoff_reached(FiberDeadline cutoff) {
  return fiber_ticks_now() >= cutoff;
}

static inline int64_t fiber_cutoff_remaining_ms(FiberDeadline cutoff) {
  uint64_t now = fiber_ticks_now();
  return now >= cutoff ? 0 : fiber_ticks_to_ms(cutoff - now);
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
  return osp_wait_cutoff_ms(fiber_clock_millis(), budget_ms);
}

static inline FiberDeadline fiber_now(void) { return fiber_clock_millis(); }

static inline bool fiber_deadline_at(FiberDeadline now, FiberDeadline cutoff) {
  return osp_wait_ms_left(now, cutoff) == 0;
}

static inline bool fiber_cutoff_reached(FiberDeadline cutoff) {
  return osp_wait_ms_left(fiber_clock_millis(), cutoff) == 0;
}

static inline int64_t fiber_cutoff_remaining_ms(FiberDeadline cutoff) {
  return osp_wait_ms_left(fiber_clock_millis(), cutoff);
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

// What is left of a fiber's time, -1 when no deadline can end what it runs now.
// Marks the fiber expired once nothing is left.
static inline int64_t fiber_state_remaining_ms(bool may_expire, bool *expired,
                                               FiberDeadline cutoff) {
  if (!may_expire) return -1;
  int64_t left = osp_deadline_asks_clock(may_expire, *expired) ? fiber_cutoff_remaining_ms(cutoff) : 0;
  *expired = osp_deadline_is_over(may_expire, *expired, left == 0);
  return left;
}

// Whether a fiber's deadline ends what it runs now, marked in `expired`.
static inline int64_t fiber_state_reached(bool may_expire, bool *expired, FiberDeadline cutoff) {
  bool past = osp_deadline_asks_clock(may_expire, *expired) && fiber_cutoff_reached(cutoff);
  if (!osp_deadline_is_over(may_expire, *expired, past)) return 0;
  *expired = true;
  return 1;
}

#endif // OSPREY_FIBER_DEADLINE_H
