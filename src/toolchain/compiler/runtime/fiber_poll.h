// Deadline polls for fiber_runtime.c, included after `thread_fiber` [ERR-DEADLINE].
// `osp_fiber_poll_armed` is 1 only while this thread runs an uncommitted timed
// fiber. Emitted `div` code fetches its address once per function entry, loads
// it at every poll and calls `fiber_deadline_reached` only when it is set, so
// untimed threads never pay the call; a timed fiber still reads the clock at
// every back-edge, call and commit.
#ifndef OSPREY_FIBER_POLL_H
#define OSPREY_FIBER_POLL_H

static _Thread_local uint8_t osp_fiber_poll_armed;

uint8_t *osp_fiber_poll_armed_ptr(void) { return &osp_fiber_poll_armed; }

// Whether a deadline can end what `f` runs now.
static inline bool fiber_can_expire(const Fiber *f) {
  return f && osp_deadline_can_expire(f->timed, f->committed, f->shields);
}

static inline void enter_fiber(Fiber *f) {
  thread_fiber = f;
  osp_fiber_poll_armed = fiber_can_expire(f);
}

Fiber *fiber_current(void) { return thread_fiber; }

void fiber_continue_as(Fiber *fiber) { enter_fiber(fiber); }

void fiber_shield_enter(void) {
  Fiber *f = thread_fiber;
  if (!f) return;
  f->shields = (int)osp_deadline_shields_after_enter(f->shields);
  osp_fiber_poll_armed = fiber_can_expire(f);
}

void fiber_shield_leave(void) {
  Fiber *f = thread_fiber;
  if (!f) return;
  f->shields = (int)osp_deadline_shields_after_leave(f->shields);
  osp_fiber_poll_armed = fiber_can_expire(f);
}

// Asked without reading the clock.
static inline bool fiber_expired_fast(const Fiber *f) {
  return f && osp_deadline_is_over(fiber_can_expire(f), f->expired, false);
}

static inline bool fiber_is_expired(Fiber *f) {
  return f && fiber_state_reached(fiber_can_expire(f), &f->expired, f->cutoff) != 0;
}

static inline bool fiber_deadline_expired_fast(void) { return fiber_expired_fast(thread_fiber); }

static int64_t deadline_remaining(void) {
  Fiber *f = thread_fiber;
  return f ? fiber_state_remaining_ms(fiber_can_expire(f), &f->expired, f->cutoff) : -1;
}

int64_t fiber_deadline_reached(void) { return fiber_is_expired(thread_fiber) ? 1 : 0; }

int64_t fiber_deadline_remaining_ms(void) { return deadline_remaining(); }

int64_t fiber_deadline_expired(void) { return fiber_deadline_expired_fast() ? 1 : 0; }

#endif // OSPREY_FIBER_POLL_H
