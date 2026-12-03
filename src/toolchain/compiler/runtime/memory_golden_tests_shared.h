// Shared by the translation units of the memory_golden suite: the ARC entry
// points under test, the assertion counter, the word helpers and the live
// floor every workload must return to.
#ifndef OSPREY_GOLDEN_TESTS_SHARED_H
#define OSPREY_GOLDEN_TESTS_SHARED_H

#include "memory_hooks.h"
#include "io_error.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

// Not declared in memory_hooks.h: the raw allocator, the shim entry points,
// the ARC diagnostics under test, the GPU buffer ABI (gpu_runtime.c) and the
// raw weight loader (gpu_host.c).
void *osp_alloc(int64_t size);
void *osp_arc_malloc(size_t size);
void *osp_arc_calloc(size_t n, size_t size);
void *osp_arc_realloc(void *old, size_t size);
void osp_arc_free(void *p);
char *osp_arc_strdup(const char *s);
size_t osp_arc_live_objects(void);
size_t osp_arc_live_bytes(void);
size_t osp_arc_peak_bytes(void);
void osp_arc_peak_reset(void);
void *osprey_gpu_alloc(int64_t length, int64_t elem_bytes);
int64_t osprey_gpu_len(void *buffer);
void osprey_gpu_set(void *buffer, int64_t index, int64_t word);
int64_t osprey_gpu_get(void *buffer, int64_t index);
void *osprey_gpu_load_f32(const char *path, int64_t offset, int64_t count);

extern long g_checks;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

#define W ((size_t)8)                  // managed word size
#define NODE_META OSP_MEM_LAYOUT(OSP_MEM_WORD(0)) // one managed child at word 0
#define CHURN_ITERS 100000
#define CHURN_BODY ((size_t)48)
#define CHAIN_LEN ((size_t)50000)
#define GPU_LEN ((int64_t)10)
#define GPU_HDR_BYTES ((size_t)40)     // { len, data, device, state in one slot, elem_bytes }
#define REALLOC_OLD ((size_t)32)
#define REALLOC_NEW ((size_t)128)

// The permanent live floor: immortalised singletons never leave the counters.
extern size_t g_floor_objs;
extern size_t g_floor_bytes;

static inline void at_floor(void) {
  CHECK(osp_arc_live_objects() == g_floor_objs);
  CHECK(osp_arc_live_bytes() == g_floor_bytes);
}

static inline void put(void *body, size_t word, const void *val) {
  memcpy((char *)body + word * W, &val, sizeof val);
}

// The body size the header records, read the way the drop walk reads it.
static inline uint32_t body_size(const void *body) {
  uint32_t v;
  memcpy(&v, (const char *)body - 4, sizeof v);
  return v;
}

// memory_golden_tables_tests.c
void t_size_table_exact(void);
void t_kind_table_exact(void);
void t_calloc_table_exact(void);
void t_realloc_table_exact(void);
void t_strdup_table_exact(void);
void t_shared_child_exact(void);
void t_binary_tree_teardown(void);
void t_arc_ceiling(const char *self);
void ceiling_child(const char *mode);

#endif
