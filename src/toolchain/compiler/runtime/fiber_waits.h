// Waiting from a fiber: sleeping without holding up a collection, the
// non-blocking completion probe, and the process awaits. Included once, last,
// by fiber_runtime.c, whose fiber table it shares.
#ifndef OSPREY_FIBER_WAITS_H
#define OSPREY_FIBER_WAITS_H

// Sleep for `milliseconds`, however many: the count never narrows to 32-bit
// microseconds (a day's sleep once wrapped to 500 s). On Linux the profiler's
// directed SIGPROF would cut a sleep short (sleeping calls are exempt from
// SA_RESTART), so it sleeps to an absolute monotonic deadline and re-arms on
// EINTR; elsewhere nanosleep resumes with the time it had left. The wait stays
// exact whether or not sampling is active [PROF-COLLECT-SAMPLER].
#if !OSP_ONE_THREAD && !defined(_WIN32)
static struct timespec span_of(int64_t milliseconds) {
  struct timespec span;
  span.tv_sec = (time_t)(milliseconds / 1000);
  span.tv_nsec = (long)(milliseconds % 1000) * 1000000L;
  return span;
}
#endif

static void sleep_for(int64_t milliseconds) {
#if OSP_ONE_THREAD
  osp_one_thread_sleep(milliseconds > INT64_MAX / 1000000 ? INT64_MAX : milliseconds * 1000000);
#elif defined(_WIN32)
  LARGE_INTEGER freq, start, now;
  QueryPerformanceFrequency(&freq);
  QueryPerformanceCounter(&start);
  uint64_t qpc_freq = freq.QuadPart > 0 ? (uint64_t)freq.QuadPart : 1000ULL;
  uint64_t wait_ticks = fiber_qpc_ms_to_ticks(milliseconds, qpc_freq);
  uint64_t target = wait_ticks > UINT64_MAX - (uint64_t)start.QuadPart
                        ? UINT64_MAX
                        : (uint64_t)start.QuadPart + wait_ticks;
  for (;;) {
    QueryPerformanceCounter(&now);
    if ((uint64_t)now.QuadPart >= target) return;
    int64_t left_ms = fiber_qpc_ticks_to_ms_ceil(target - (uint64_t)now.QuadPart, qpc_freq);
    Sleep((DWORD)(left_ms > (int64_t)UINT32_MAX ? UINT32_MAX : left_ms));
  }
#else
  struct timespec span = span_of(milliseconds);
  struct timespec until;
  if (clock_gettime(CLOCK_MONOTONIC, &until) == 0) {
    until.tv_sec += span.tv_sec;
    until.tv_nsec += span.tv_nsec;
    if (until.tv_nsec >= 1000000000L) {
      until.tv_sec += 1;
      until.tv_nsec -= 1000000000L;
    }
#if defined(__linux__)
    while (clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &until, NULL) == EINTR) {
    }
    return;
#else
    for (;;) {
      struct timespec now;
      if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) break;
      if (now.tv_sec > until.tv_sec ||
          (now.tv_sec == until.tv_sec && now.tv_nsec >= until.tv_nsec)) {
        return;
      }
      struct timespec rem;
      rem.tv_sec = until.tv_sec - now.tv_sec;
      rem.tv_nsec = until.tv_nsec - now.tv_nsec;
      if (rem.tv_nsec < 0) {
        rem.tv_sec -= 1;
        rem.tv_nsec += 1000000000L;
      }
      (void)nanosleep(&rem, NULL);
    }
#endif
  }
  while (nanosleep(&span, &span) == -1 && errno == EINTR) {
  }
#endif
}

// A sleeping fiber holds up no collection.
int64_t fiber_sleep(int64_t milliseconds) {
  int64_t remaining = deadline_remaining();
  if (remaining >= 0 && milliseconds > remaining) milliseconds = remaining;
  if (milliseconds <= 0) {
    return 0;
  }
  // The register spill is setjmp: a value read after it must live in memory,
  // not a register setjmp may clobber (MinGW gcc -Wclobbered).
  volatile int64_t wait = milliseconds;
  OspRegisters registers;
  OSP_SPILL_REGISTERS(registers);
  osp_mem_baton_park(&registers);
  sleep_for(wait);
  osp_mem_baton_unpark();
  return 0;
}

// Runs one synchronous request callback under a per-request deadline
// ([ERR-FIBER-SERVER-DEADLINE]). Returns 1 when committed before expiry,
// 0 when expired; `*out_result` still carries any returned pointer so the
// caller can release it before answering 503.
int fiber_run_with_deadline(int64_t budget_ms, int64_t (*fn)(void *), void *env,
                            int64_t *out_result) {
  Fiber worker;
  memset(&worker, 0, sizeof(worker));
  worker.timed = true;
  worker.cutoff = fiber_deadline_from_budget(budget_ms);
  Fiber *caller = thread_fiber;
  thread_fiber = &worker;
  int committed = 0;
  int64_t result = 0;
  if (fiber_deadline_reached()) {
    worker.expired = true;
  } else {
    result = fn(env);
    committed = fiber_commit_result() != 0;
  }
  thread_fiber = caller;
  if (out_result) *out_result = result;
  return committed;
}

// Non-blocking completion probe. Returns 1 if the fiber has finished, 0 if it
// is still running, -1 for no fiber. Lets a caller animate (sleep + redraw)
// while a fiber does real work, then `fiber_await` it the instant it reports
// done - without ever blocking the animating thread on a join or condvar.
static int64_t fiber_finished(Fiber *fiber) {
  if (!fiber) {
    return -1;
  }
  // Deterministic fibers only run when awaited, so report "ready" immediately;
  // the subsequent fiber_await drives execution. Avoids an infinite spin.
  if (!fiber->uses_thread) {
    return 1;
  }
  pthread_mutex_lock(&fiber->mutex);
  bool done = fiber->completed;
  pthread_mutex_unlock(&fiber->mutex);
  return done ? 1 : 0;
}

// `fiberDone` on a program's handle, holding the fiber while it reads it.
int64_t fiber_done(void *handle) {
  Fiber *fiber = (Fiber *)held_of_handle(handle);
  int64_t done = fiber_finished(fiber);
  fiber_release(fiber);
  return done;
}

// A fiber's spawn number, 1 for the first a process spawns: what a program
// interpolating the fiber shows. -1 for no fiber. [CONCURRENCY-SPAWN-AWAIT]
int64_t fiber_id(void *handle) {
  Fiber *fiber = (Fiber *)held_of_handle(handle);
  int64_t id = fiber ? fiber->id : -1;
  fiber_release(fiber);
  return id;
}

// iOS and wasm32 support fibers but exclude the fork/exec process runtime.
// Keeping these wrappers in their archives would make ordinary fiber programs
// fail to link even when they never spawn an external process.
// [IOS-TARGET-CAPABILITIES] [CONCURRENCY-WASM]
#if !defined(OSPREY_IOS) && !defined(OSPREY_ANDROID) && !defined(__wasi__)
extern int64_t await_process(int64_t process_id);
extern void cleanup_process(int64_t process_id);

int64_t fiber_await_process(int64_t process_id) {
  return await_process(process_id);
}

// Await process completion with stdout callback in fiber context
int64_t fiber_await_process_with_callback(int64_t process_id,
                                          void (*stdout_callback)(char *)) {
  if (!stdout_callback) {
    return await_process(process_id);
  }

  return fiber_await_process(process_id);
}

// Clean up process resources
void fiber_cleanup_process(int64_t process_id) { cleanup_process(process_id); }
#endif

#endif
