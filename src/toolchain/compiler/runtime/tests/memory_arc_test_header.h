// Shared ARC header readers for C runtime test suites.
// Matches memory_arc.c's header at body-16: { int64 meta; int32 rc; uint32 size }.
#ifndef OSPREY_MEMORY_ARC_TEST_HEADER_H
#define OSPREY_MEMORY_ARC_TEST_HEADER_H

#include <stdint.h>
#include <string.h>

static inline uint32_t osp_test_arc_size(const void *body) {
  uint32_t v;
  memcpy(&v, (const char *)body - 4, sizeof v);
  return v;
}

static inline int32_t osp_test_arc_rc(const void *body) {
  int32_t v;
  memcpy(&v, (const char *)body - 8, sizeof v);
  return v;
}

static inline int64_t osp_test_arc_meta(const void *body) {
  int64_t v;
  memcpy(&v, (const char *)body - 16, sizeof v);
  return v;
}

static inline uint64_t osp_test_arc_rnd(uint64_t *s) {
  *s = *s * 6364136223846793005ull + 1442695040888963407ull;
  return *s >> 33;
}

#endif // OSPREY_MEMORY_ARC_TEST_HEADER_H
