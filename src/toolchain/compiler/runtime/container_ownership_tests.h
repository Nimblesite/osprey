// Shared by the two files of the container ownership suite.
#ifndef OSPREY_CONTAINER_OWNERSHIP_TESTS_H
#define OSPREY_CONTAINER_OWNERSHIP_TESTS_H

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory_hooks.h"

extern long g_checks;
#define CHECK(c) do { g_checks++; assert(c); } while (0)

size_t osp_arc_live_objects(void);

// The header memory_arc.c puts at body-16: { int64 meta; int32 rc; uint32 size }.
// The bytes of a block, from the last word of the same header.
static inline uint32_t size_of(const void *body) {
  uint32_t size;
  memcpy(&size, (const char *)body - 4, sizeof size);
  return size;
}
static inline int32_t rc_of(const void *body) {
  int32_t v;
  memcpy(&v, (const char *)body - 8, sizeof v);
  return v;
}

static inline uint64_t rnd(uint64_t *s) {
  *s = *s * 6364136223846793005ull + 1442695040888963407ull;
  return *s >> 33;
}

// Counts live blocks exactly, and hands a freed block back to libc so that
// AddressSanitizer sees a late read of it.
void arm_exact_counts(void);
// A fresh string that spells `number`, and whether a string spells it.
char *spelled(int64_t number);
int spells(const char *text, int64_t number);
// Key number `key` of a set in which keys 4n to 4n+3 share one 32-bit hash.
char *colliding_string(int key);
int64_t colliding_int(int key);

void t_text_is_never_an_argument(void);

#endif
