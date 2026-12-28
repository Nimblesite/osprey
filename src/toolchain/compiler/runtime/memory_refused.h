// A refused allocation where the caller has no failure branch [FAILURE-EXPLICIT]
// (docs/specs/compiler/0018-MemoryManagement.md). Shared by the heap ceiling
// and the container runtimes, so every such stop has one status and one shape.
#ifndef OSPREY_MEMORY_REFUSED_H
#define OSPREY_MEMORY_REFUSED_H

#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef OSP_COVERAGE_DUMP
#include "test_gcov.h"
#endif

// Exit status of a program stopped for memory (EX_OSERR in sysexits.h).
#define OSP_HEAP_EXHAUSTED_STATUS 71
// Exit status of a runtime compiler-invariant backstop (never SIGABRT).
#define OSP_RUNTIME_INVARIANT_STATUS 1

// End a process through the native exit status or the symbolic runtime's
// modeled termination [FAILURE-EXPLICIT]. Never calls abort() or exit() in
// non-symbolic builds; dumps gcov counters before _Exit in instrumented suites.
_Noreturn static inline void osp_stop_process(int status) {
  (void)fflush(NULL);
#ifdef OSP_SYMBOLIC
  (void)status;
  abort();
#else
#ifdef OSP_COVERAGE_DUMP
  OSP_GCOV_DUMP();
#endif
  _Exit(status);
#endif
}

// End an allocation refusal through the native memory status or the symbolic
// runtime's modeled termination [FAILURE-EXPLICIT].
_Noreturn static inline void osp_memory_refusal_stop(void) {
  osp_stop_process(OSP_HEAP_EXHAUSTED_STATUS);
}

// End an unreachable runtime invariant violation without SIGABRT or atexit
// handlers [FAILURE-EXPLICIT].
_Noreturn static inline void osp_invariant_stop(void) {
  osp_stop_process(OSP_RUNTIME_INVARIANT_STATUS);
}

// Set by the thread whose refusal ends the run. One flag for the whole program:
// the linker keeps one of the copies this header makes.
#ifdef _WIN32
__declspec(selectany) atomic_flag osp_refusal_told = ATOMIC_FLAG_INIT;
#else
__attribute__((weak)) atomic_flag osp_refusal_told = ATOMIC_FLAG_INIT;
#endif

// [MEM-REFUSED-STOP] The run ends with one line. A second thread that is refused
// before the first has ended the process waits here for that end.
static inline void osp_refusal_first(void) {
  while (atomic_flag_test_and_set(&osp_refusal_told)) {
  }
}

// Broken-code quarantine [FAILURE-EXPLICIT]: builtins such as listSort return a
// value, never a Result, so compiled code has no branch to take when the heap
// refuses one of their blocks. Writing through the NULL would crash with no
// cause; the run ends here instead, naming the builtin and the request, with
// stdout flushed first so what the program printed survives (#409).
_Noreturn static inline void osp_alloc_refused(const char *site, size_t request) {
  osp_refusal_first();
  fprintf(stderr, "osprey: allocation refused: %s request_bytes=%zu\n", site, request);
  osp_memory_refusal_stop();
}

// `block`, or the quarantine stop above when the allocator refused it.
static inline void *osp_alloc_checked(void *block, const char *site, size_t request) {
  if (block == NULL) osp_alloc_refused(site, request);
  return block;
}

// [MEM-REFUSED-STOP] `block` for compiled code, which has no branch for NULL.
static inline void *osp_alloc_for_compiled(void *block, int64_t size) {
  return osp_alloc_checked(block, "compiled code", size > 0 ? (size_t)size : 0);
}

#endif
