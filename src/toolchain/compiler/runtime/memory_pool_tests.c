// Unit tests for the size-classed recycling pool (memory_pool.h), in isolation
// from any backend. The pool only threads intrusive free-lists through
// caller-owned bodies, so the test mallocs raw blocks and drives cap rounding,
// LIFO reuse at the same address, the intrusive next-free link, size-class
// isolation, and the oversize / retention-ceiling rejections. [MEM-BACKENDS]
//
// Header-only module: nothing to link. Built under the WARN unit-test core.

#include "memory_pool.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static long g_checks = 0;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

// cap rounds up to a positive multiple of GRAIN, is monotone, and never
// under-allocates the request.
static void t_cap_rounding(void) {
  CHECK(osp_pool_cap(0) == OSP_POOL_GRAIN);
  CHECK(osp_pool_cap(1) == OSP_POOL_GRAIN);
  CHECK(osp_pool_cap(OSP_POOL_GRAIN) == OSP_POOL_GRAIN);
  CHECK(osp_pool_cap(OSP_POOL_GRAIN + 1) == 2 * OSP_POOL_GRAIN);
  CHECK(osp_pool_cap(24) == 32);
  CHECK(osp_pool_cap(OSP_POOL_MAX_CAP) == OSP_POOL_MAX_CAP);
  for (size_t s = 1; s <= 4096; s++) {
    size_t cap = osp_pool_cap(s);
    CHECK(cap >= s && cap % OSP_POOL_GRAIN == 0);
    CHECK(cap >= osp_pool_cap(s - 1)); // monotone
  }
}

// An empty class pops NULL; a pushed body pops back at the SAME address and the
// class drains to empty. Bytes accounting tracks both directions.
static void t_push_pop_same_address(void) {
  OspPool pool = {0};
  CHECK(osp_pool_pop(&pool, 32) == NULL);
  void *blk = malloc(32);
  CHECK(blk);
  CHECK(osp_pool_push(&pool, blk, 32) == 1);
  CHECK(pool.bytes == 32);
  CHECK(osp_pool_pop(&pool, 32) == blk); // reuse returns the identical block
  CHECK(pool.bytes == 0);
  CHECK(osp_pool_pop(&pool, 32) == NULL); // drained
  free(blk);
}

// The lists are LIFO and the next-free link lives in the freed body's word 0.
static void t_lifo_and_intrusive_link(void) {
  OspPool pool = {0};
  void *a = malloc(32);
  void *b = malloc(32);
  CHECK(a && b);
  CHECK(osp_pool_push(&pool, a, 32));
  CHECK(osp_pool_push(&pool, b, 32));
  CHECK(*(void **)b == a);              // b links to a (intrusive next-free)
  CHECK(osp_pool_pop(&pool, 32) == b);  // LIFO: last in, first out
  CHECK(osp_pool_pop(&pool, 32) == a);
  free(a);
  free(b);
}

// Different size classes never cross-satisfy a request.
static void t_size_class_isolation(void) {
  OspPool pool = {0};
  void *blk = malloc(64);
  CHECK(blk);
  CHECK(osp_pool_push(&pool, blk, 32));
  CHECK(osp_pool_pop(&pool, 48) == NULL); // wrong class -> miss
  CHECK(osp_pool_pop(&pool, 32) == blk);  // right class -> hit
  free(blk);
}

// Oversized bodies and pushes past the retention ceiling are rejected (0) so the
// caller hands them to libc instead; a rejected push never touches the body.
static void t_reject_oversize_and_ceiling(void) {
  OspPool pool = {0};
  static char big[OSP_POOL_MAX_CAP + OSP_POOL_GRAIN];
  CHECK(osp_pool_push(&pool, big, OSP_POOL_MAX_CAP + OSP_POOL_GRAIN) == 0);
  CHECK(pool.bytes == 0);

  OspPool tiny = {0};
  tiny.cap_bytes = 32; // room for exactly one 32-byte body
  void *a = malloc(32);
  void *b = malloc(32);
  CHECK(a && b);
  CHECK(osp_pool_push(&tiny, a, 32) == 1); // fits
  CHECK(osp_pool_push(&tiny, b, 32) == 0); // over the ceiling -> rejected
  CHECK(tiny.bytes == 32);
  CHECK(osp_pool_pop(&tiny, 32) == a);     // only `a` was parked
  free(a);
  free(b);
}

// [MEM-BACKENDS] cap over a request table: every size maps to the next
// multiple of GRAIN, never below the request, up to the largest class.
static void t_cap_table(void) {
  static const struct { size_t size, cap; } rows[] = {
      {0, 16}, {1, 16}, {8, 16}, {15, 16}, {16, 16}, {17, 32}, {31, 32}, {32, 32}, {33, 48},
      {100, 112}, {1000, 1008}, {4080, 4080}, {4081, 4096}, {4095, 4096}, {4096, 4096}};
  for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
    size_t cap = osp_pool_cap(rows[i].size);
    CHECK(cap == rows[i].cap && cap >= rows[i].size && cap % OSP_POOL_GRAIN == 0);
  }
}

// [GC-ARC-PERCEUS] every bucket 1..256 parks three bodies and pops them back
// LIFO at the SAME addresses, the parked bytes never drift, and the class
// drains to NULL.
static void t_every_bucket_lifo(void) {
  static unsigned char arena[3][OSP_POOL_MAX_CAP];
  OspPool pool = {0};
  for (size_t bucket = 1; bucket <= OSP_POOL_BUCKETS; bucket++) {
    size_t cap = bucket * OSP_POOL_GRAIN;
    for (size_t i = 0; i < 3; i++) {
      CHECK(osp_pool_push(&pool, arena[i], cap) == 1);
      CHECK(pool.bytes == (i + 1) * cap);
    }
    CHECK(osp_pool_pop(&pool, cap) == arena[2] && pool.bytes == 2 * cap);
    CHECK(osp_pool_pop(&pool, cap) == arena[1] && pool.bytes == cap);
    CHECK(osp_pool_pop(&pool, cap) == arena[0] && pool.bytes == 0);
    CHECK(osp_pool_pop(&pool, cap) == NULL && pool.bytes == 0); // no underflow
  }
}

// [MEM-HEAP-CEILING] the retention ceiling counts parked bytes exactly: the
// first push that would pass it is refused and the body stays untouched; the
// default ceiling is 64 MiB and admits a push; a class above MAX_CAP is
// refused whatever the ceiling.
static void t_ceiling_matrix(void) {
  static const struct { size_t cap_bytes, cap, accepted; } rows[] = {
      {16, 16, 1}, {32, 16, 2}, {33, 16, 2}, {48, 16, 3}, {100, 32, 3}, {4096, 4096, 1},
      {4097, 4096, 1}, {8192, 4096, 2}, {1, 16, 0}, {15, 16, 0}, {0, 4096, 4}};
  static unsigned char arena[4][OSP_POOL_MAX_CAP];
  for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
    OspPool pool = {0};
    pool.cap_bytes = rows[i].cap_bytes;
    size_t accepted = 0;
    for (size_t push = 0; push < 4; push++) {
      memset(arena[push], 0x5A, rows[i].cap);
      int ok = osp_pool_push(&pool, arena[push], rows[i].cap);
      CHECK(ok == (accepted < rows[i].accepted));
      if (ok) {
        accepted++;
        CHECK(pool.bytes == accepted * rows[i].cap);
      } else {
        for (size_t b = 0; b < rows[i].cap; b++) CHECK(arena[push][b] == 0x5A);
      }
    }
    CHECK(accepted == rows[i].accepted);
    for (size_t pop = accepted; pop > 0; pop--) CHECK(osp_pool_pop(&pool, rows[i].cap) == arena[pop - 1]);
    CHECK(pool.bytes == 0);
  }
  CHECK(OSP_POOL_DEFAULT_CAP_BYTES == ((size_t)64 << 20));
  OspPool roomy = {0};
  roomy.cap_bytes = SIZE_MAX;
  memset(arena[0], 0, OSP_POOL_MAX_CAP);
  CHECK(osp_pool_push(&roomy, arena[0], OSP_POOL_MAX_CAP + OSP_POOL_GRAIN) == 0);
  CHECK(osp_pool_push(&roomy, arena[0], OSP_POOL_MAX_CAP) == 1 && roomy.bytes == OSP_POOL_MAX_CAP);
  CHECK(osp_pool_pop(&roomy, OSP_POOL_MAX_CAP) == arena[0] && roomy.bytes == 0);
}

int main(void) {
  t_cap_rounding();
  t_cap_table();
  t_push_pop_same_address();
  t_every_bucket_lifo();
  t_lifo_and_intrusive_link();
  t_size_class_isolation();
  t_reject_oversize_and_ceiling();
  t_ceiling_matrix();
  printf("[ok] memory_pool: %ld assertions\n", g_checks);
  return 0;
}
