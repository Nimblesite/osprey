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

static inline void enter_fiber(Fiber *f) {
  thread_fiber = f;
  osp_fiber_poll_armed = f && f->timed && !f->committed;
}

static inline bool fiber_expired_fast(Fiber *f) {
  return f && f->timed && !f->committed && f->expired;
}

static inline bool fiber_is_expired(Fiber *f) {
  return f && fiber_state_reached(f->timed, f->committed, &f->expired, f->cutoff) != 0;
}

static inline bool fiber_deadline_expired_fast(void) { return fiber_expired_fast(thread_fiber); }

static int64_t deadline_remaining(void) {
  Fiber *f = thread_fiber;
  return f ? fiber_state_remaining_ms(f->timed, f->committed, &f->expired, f->cutoff) : -1;
}

int64_t fiber_deadline_reached(void) { return fiber_is_expired(thread_fiber) ? 1 : 0; }

int64_t fiber_deadline_remaining_ms(void) { return deadline_remaining(); }

int64_t fiber_deadline_expired(void) { return fiber_deadline_expired_fast() ? 1 : 0; }

#endif // OSPREY_FIBER_POLL_H
