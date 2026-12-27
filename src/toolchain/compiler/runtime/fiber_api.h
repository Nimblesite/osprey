// The fiber runtime's C entry points, for the runtime's own units and their
// tests. A Fiber is reached through a hold ([CONCURRENCY-FIBER-LIFETIME]):
// fiber_spawn_env returns the caller's, fiber_join reads a fiber the caller
// holds, and fiber_release ends a hold. Compiled programs hold fibers through
// managed handles instead (fiber_spawn_env_owned, fiber_await, fiber_done).
// A channel is always reached through its managed handle
// ([CONCURRENCY-CHANNEL-LIFETIME]).
#ifndef OSPREY_FIBER_API_H
#define OSPREY_FIBER_API_H

#include "ownership_mark.h"
#include <stddef.h>
#include <stdint.h>

typedef struct Fiber Fiber;

Fiber *fiber_spawn_env(int64_t (*fn)(void *), void *env);
int64_t fiber_join(Fiber *fiber);
OSP_OWNERSHIP void fiber_release(Fiber *fiber);

// What every spawn asks for first: one fiber record.
extern const size_t fiber_record_bytes;

void *fiber_spawn_env_owned(int64_t (*fn)(void *), void *env, int64_t result_managed);
void *fiber_spawn_env_timed(int64_t (*fn)(void *), void *env, int64_t result_managed,
                            int64_t budget_ms, int64_t (*deadline_failure)(void));
int64_t fiber_deadline_reached(void);
int64_t fiber_deadline_remaining_ms(void);
int64_t fiber_deadline_expired(void);
uint8_t *osp_fiber_poll_armed_ptr(void);
// Between the two, this thread's fiber has no deadline: a `finally` runs whole
// even after the fiber expired [CANCEL-FINALLY]. They nest.
void fiber_shield_enter(void);
void fiber_shield_leave(void);
// The fiber this thread runs, NULL for none, and a thread that runs a part of
// one: a handled body has the deadline of the fiber that entered its `handle`.
Fiber *fiber_current(void);
void fiber_continue_as(Fiber *fiber);
int64_t fiber_commit_result(void);
int fiber_run_with_deadline(int64_t budget_ms, int64_t (*fn)(void *), void *env,
                            int64_t *out_result);

// [ERR-MODEL-GAPS-CLOCK] Nonpositive budgets have no time left at the first poll.
static inline int64_t fiber_cutoff_ms(int64_t now, int64_t budget) {
  if (now < 0 || budget <= 0) return now;
  return now > INT64_MAX - budget ? INT64_MAX : now + budget;
}

static inline int64_t fiber_ms_left(int64_t now, int64_t cutoff) {
  return now < 0 || now >= cutoff ? 0 : cutoff - now;
}

// What this thread gives up while it waits and takes back on waking; all NULL for none.
typedef struct {
  void (*give)(void *owner);
  void (*take)(void *owner);
  void *owner;
} FiberTurn;
OSP_OWNERSHIP void fiber_turn_hold(FiberTurn turn);
// No thread gives its turn up from here on. A program calls it when it hands C an Osprey
// function: a wait inside that function is a wait inside the C library that called it.
void fiber_turn_pin(void);

int64_t fiber_await(void *handle);
int64_t fiber_sleep(int64_t milliseconds);
int64_t fiber_done(void *handle);
int64_t fiber_id(void *handle);

void *channel_create(int64_t capacity);
int64_t channel_send(void *handle, int64_t value, int64_t managed);
int64_t channel_recv(void *handle);
int64_t channel_select(int64_t count, const int64_t *kinds, void *const *channels,
                       const int64_t *words, int64_t *received, int64_t timeout_ms);

#endif
