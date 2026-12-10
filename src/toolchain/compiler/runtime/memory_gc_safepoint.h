// Collection among threads that run at once [MEM-GC-SAFEPOINT]. Included after
// gc_collect_locked; the heap lock is held throughout, and every wait gives it up.
//
// A collection runs only while every other registered thread is parked, and a
// thread parks only where it holds no lock and touches no managed word: blocked
// in the runtime, or here at an allocation. So the collector asks, the others stop
// at their next allocation, and whichever arrives last collects.
//
// Asking must never become a deadlock. A thread can be in a loop that never
// allocates, or in a system call waiting on the very thread that asked, so the
// wait is bounded. Then the collection is put off and retried after more
// allocation, each time further away, which costs memory rather than progress.
#ifndef OSPREY_GC_SAFEPOINT_H
#define OSPREY_GC_SAFEPOINT_H
#ifdef OSP_SYMBOLIC
// Symbolic runs have one thread, so nothing is ever waited for.
static const size_t g_retry_at = 0;
static inline int gc_wanted(void) { return 0; }
static void gc_safepoint(void) {
  if (gc_may_collect()) {
    gc_collect_locked();
  }
}
static void gc_wake_safepoint(void) {}
#else
#include <errno.h>
#include <setjmp.h>
#include <time.h>

#define OSP_GC_SAFEPOINT_WAIT_NS 10000000L
#define OSP_GC_NS_PER_SECOND 1000000000L
#define OSP_GC_RETRY_GAP_MAX ((size_t)256u << 20)

static pthread_cond_t g_safepoint = PTHREAD_COND_INITIALIZER;
static atomic_int g_collection_wanted = 0;
static size_t g_retry_at = 0;  // no collection is attempted below this many bytes
static size_t g_retry_gap = 0; // how far the last put-off moved g_retry_at

static inline int gc_wanted(void) {
  return __builtin_expect(atomic_load_explicit(&g_collection_wanted, memory_order_relaxed), 0);
}

static void gc_safepoint_deadline(struct timespec *deadline) {
  clock_gettime(CLOCK_REALTIME, deadline);
  deadline->tv_nsec += OSP_GC_SAFEPOINT_WAIT_NS;
  if (deadline->tv_nsec >= OSP_GC_NS_PER_SECOND) {
    deadline->tv_sec += 1;
    deadline->tv_nsec -= OSP_GC_NS_PER_SECOND;
  }
}

// Park here until the others have parked too, or the wait runs out. Waiters stay
// parked for each other, so the last to arrive sees that and goes on to collect.
static void gc_safepoint_wait(OspGcBaton *self) {
  jmp_buf registers;
  (void)setjmp(registers);
  self->parked_at = (uintptr_t)&registers;
  struct timespec deadline;
  gc_safepoint_deadline(&deadline);
  int in_time = 1;
  while (in_time && gc_wanted() && !gc_may_collect()) {
    in_time = pthread_cond_timedwait(&g_safepoint, &g_lock, &deadline) != ETIMEDOUT;
  }
  self->parked_at = 0;
}

static void gc_collection_settled(size_t retry_gap) {
  atomic_store_explicit(&g_collection_wanted, 0, memory_order_release);
  g_retry_gap = retry_gap;
  g_retry_at = retry_gap ? g_bytes + retry_gap : 0;
  pthread_cond_broadcast(&g_safepoint);
}

static void gc_put_off_collection(void) {
  size_t doubled = g_retry_gap ? g_retry_gap * 2 : g_min_heap;
  gc_collection_settled(doubled < OSP_GC_RETRY_GAP_MAX ? doubled : OSP_GC_RETRY_GAP_MAX);
}

// Called at an allocation when a collection is due or another thread wants one.
static void gc_safepoint(void) {
  OspGcBaton *self = gc_my_baton();
  if (g_off || self == NULL) {
    return;
  }
  atomic_store_explicit(&g_collection_wanted, 1, memory_order_release);
  if (!gc_may_collect()) {
    gc_safepoint_wait(self);
  }
  if (!gc_wanted()) {
    return; // Another thread collected, or put it off, while this one was parked.
  }
  if (gc_may_collect()) {
    gc_collect_locked();
    gc_collection_settled(0);
  } else {
    gc_put_off_collection();
  }
}

// A thread that stops running may be the last one a waiter needs.
static void gc_wake_safepoint(void) {
  if (gc_wanted()) {
    pthread_cond_broadcast(&g_safepoint);
  }
}
#endif

// [MEM-HEAP-CEILING] `size` more bytes would take the heap past its ceiling. A
// block no heap under the ceiling could hold is refused: 0, and the caller
// answers NULL. Otherwise garbage is collected first, asking again while other
// threads are slow to park, and a heap still full after a collection ends the
// run. Returns 1 once the request fits.
#define OSP_GC_CEILING_ASKS 100
static int gc_make_room(size_t size) {
  if (heap_never_fits(size)) {
    return 0;
  }
  size_t collections = g_ncollect;
  for (int asks = 0; asks < OSP_GC_CEILING_ASKS && g_ncollect == collections && !g_off && gc_my_baton(); asks++) {
    gc_safepoint();
  }
  if (heap_over_limit(g_bytes + g_tlab_reserved, size)) {
    heap_exhausted("gc", g_bytes + g_tlab_reserved, size);
  }
  return 1;
}
#endif
