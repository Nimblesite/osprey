// Where the calling thread's stack begins and ends. POSIX only, and not under KLEE, which has no such stack.
//
// glibc answers this for the main thread by reading /proc/self/maps, which cost
// a short program a tenth of its whole run, and it was asked by the collector
// and again by the stack guard. The kernel leaves the program's path as the last
// thing on that stack, so its end is known without the file, and its size is the
// limit the stack was given.
#ifndef OSPREY_STACK_BOUNDS_H
#define OSPREY_STACK_BOUNDS_H
#if !defined(__wasm__) && !defined(_WIN32) && !defined(OSP_SYMBOLIC)

#include <pthread.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#if defined(__linux__)
#include <string.h>
#include <sys/auxv.h>
#include <sys/resource.h>
#include <unistd.h>
#endif

typedef struct {
  uintptr_t low;  // lowest address; 0 when unknown
  uintptr_t high; // one past the highest
} OspStackBounds;

#if defined(__linux__)
// The main thread's bounds, or false when `here` is not on that stack or its
// size has no limit.
static bool stack_bounds_main(uintptr_t here, OspStackBounds *out) {
  uintptr_t path = (uintptr_t)getauxval(AT_EXECFN);
  uintptr_t page = (uintptr_t)getauxval(AT_PAGESZ);
  struct rlimit limit;
  if (path == 0 || page == 0 || getrlimit(RLIMIT_STACK, &limit) != 0 || limit.rlim_cur == RLIM_INFINITY) {
    return false;
  }
  uintptr_t high = (path + strlen((const char *)path) + page) & ~(page - 1);
  uintptr_t size = (uintptr_t)limit.rlim_cur & ~(page - 1);
  if (size >= high || here >= high || here < high - size) {
    return false;
  }
  *out = (OspStackBounds){.low = high - size, .high = high};
  return true;
}
#endif

static inline OspStackBounds stack_bounds_self(void) {
  OspStackBounds bounds = {0, 0};
#if defined(__APPLE__)
  pthread_t self = pthread_self();
  const void *top = pthread_get_stackaddr_np(self);
  bounds.high = (uintptr_t)top;
  bounds.low = bounds.high - pthread_get_stacksize_np(self);
#else
#if defined(__linux__)
  const void *here = __builtin_frame_address(0);
  if (stack_bounds_main((uintptr_t)here, &bounds)) {
    return bounds;
  }
#endif
  pthread_attr_t attributes;
  void *low = NULL;
  size_t size = 0;
  if (pthread_getattr_np(pthread_self(), &attributes) != 0) {
    return bounds;
  }
  if (pthread_attr_getstack(&attributes, &low, &size) == 0) {
    bounds = (OspStackBounds){.low = (uintptr_t)low, .high = (uintptr_t)low + size};
  }
  (void)pthread_attr_destroy(&attributes);
#endif
  return bounds;
}

#endif // !__wasm__ && !_WIN32 && !OSP_SYMBOLIC
#endif
