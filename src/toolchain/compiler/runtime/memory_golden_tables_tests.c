// Exact-counter tables for the ARC backend: every request size and layout
// kind, shared structure, a binary tree, and the calloc / realloc / strdup
// entry points [GC-ARC-PERCEUS] [MEM-ACYCLIC] [MEM-BACKENDS-CUSTOM], plus the
// heap ceiling under ARC in child programs [MEM-HEAP-CEILING]. Part of the
// memory_golden suite; see memory_golden_tests_shared.h.
#include "memory_golden_tests_shared.h"

#include <sys/wait.h>

// [GC-ARC-PERCEUS] Every request size moves the live counters by exactly its
// bytes: zero, the word and pool-bucket boundaries and a large body alike.
// The header records the request, not the rounded block, and one release
// returns every counter to the floor.
void t_size_table_exact(void) {
  static const size_t sizes[] = {0, 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65,
                                 127, 128, 129, 4095, 4096, 4097, 65536, 1u << 20};
  for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
    osp_arc_peak_reset();
    void *p = osp_alloc((int64_t)sizes[i]);
    CHECK(p != NULL && body_size(p) == sizes[i]);
    CHECK(osp_arc_live_objects() == g_floor_objs + 1);
    CHECK(osp_arc_live_bytes() == g_floor_bytes + sizes[i]);
    CHECK(osp_arc_peak_bytes() == g_floor_bytes + sizes[i]);
    osp_release(p);
    at_floor();
  }
}

// [GC-ARC-PERCEUS] Every layout kind accounts once and returns to the floor
// through the drop walk of its drop-safety zeroed body; a STRING of 0 bytes
// is refused with no drift, and a one-byte STRING is the empty text.
void t_kind_table_exact(void) {
  static const int64_t kinds[] = {
      OSP_MEM_RAW, OSP_MEM_LAYOUT(OSP_MEM_WORD(0)), OSP_MEM_LIST_HDR_PTR,
      OSP_MEM_LIST_HDR_SCALAR, OSP_MEM_PTR_ARRAY, OSP_MEM_LAYOUT_DIRECT(OSP_MEM_WORD(8)),
      OSP_MEM_LIST_HDR_EXTERN};
  for (size_t i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
    unsigned char *p = osp_alloc_tagged((int64_t)(3 * W), kinds[i]);
    CHECK(p != NULL && body_size(p) == 3 * W);
    if (kinds[i] != OSP_MEM_RAW) {
      for (size_t b = 0; b < 3 * W; b++) CHECK(p[b] == 0); // pre-zeroed for the walk
    }
    CHECK(osp_arc_live_objects() == g_floor_objs + 1);
    CHECK(osp_arc_live_bytes() == g_floor_bytes + 3 * W);
    osp_release(p);
    at_floor();
  }
  CHECK(osp_alloc_tagged(0, OSP_MEM_STRING) == NULL);
  CHECK(osp_alloc_tagged(-1, OSP_MEM_STRING) == NULL);
  at_floor();
  char *text = osp_alloc_tagged(1, OSP_MEM_STRING);
  CHECK(text != NULL && osp_mem_string_length(text) == 0);
  CHECK(osp_arc_live_bytes() == g_floor_bytes + 1);
  osp_release(text);
  at_floor();
}

// [MEM-ACYCLIC] [GC-ARC-PERCEUS] shared structure counts once: a child two
// parents own stays live through the first parent's death and goes with the
// last one, and the peak sees exactly the three bodies.
void t_shared_child_exact(void) {
  osp_arc_peak_reset();
  void *child = osp_alloc_tagged((int64_t)W, OSP_MEM_RAW);
  void *a = osp_alloc_tagged((int64_t)W, NODE_META), *b = osp_alloc_tagged((int64_t)W, NODE_META);
  CHECK(child != NULL && a != NULL && b != NULL);
  put(a, 0, child); // a takes the caller's reference
  put(b, 0, child);
  osp_retain(child); // b takes a new one
  CHECK(osp_arc_live_objects() == g_floor_objs + 3);
  CHECK(osp_arc_live_bytes() == g_floor_bytes + 3 * W);
  CHECK(osp_arc_peak_bytes() == g_floor_bytes + 3 * W);
  osp_release(a);
  CHECK(osp_arc_live_objects() == g_floor_objs + 2);
  CHECK(osp_arc_live_bytes() == g_floor_bytes + 2 * W);
  osp_release(b);
  at_floor();
  CHECK(osp_arc_peak_bytes() == g_floor_bytes + 3 * W);
}

// [MEM-ACYCLIC] a 4095-node binary tree (two masked children per node) comes
// back to the floor from ONE release: the worklist walk never needs the C
// stack, the peak is exactly the tree, and it stays after the teardown.
void t_binary_tree_teardown(void) {
  enum { DEPTH = 12, NODES = (1 << DEPTH) - 1 };
  int64_t meta = OSP_MEM_LAYOUT(OSP_MEM_WORD(0) | OSP_MEM_WORD(W));
  void **nodes = calloc(NODES, sizeof *nodes);
  CHECK(nodes != NULL);
  osp_arc_peak_reset();
  for (size_t i = 0; i < NODES; i++) {
    nodes[i] = osp_alloc_tagged((int64_t)(2 * W), meta);
    CHECK(nodes[i] != NULL);
  }
  for (size_t i = 0; i < NODES; i++) {
    size_t left = 2 * i + 1, right = left + 1;
    if (left < NODES) { put(nodes[i], 0, nodes[left]); osp_retain(nodes[left]); }
    if (right < NODES) { put(nodes[i], 1, nodes[right]); osp_retain(nodes[right]); }
  }
  for (size_t i = 1; i < NODES; i++) osp_release(nodes[i]); // each node is its parent's alone
  CHECK(osp_arc_live_objects() == g_floor_objs + NODES);
  CHECK(osp_arc_live_bytes() == g_floor_bytes + NODES * 2 * W);
  CHECK(osp_arc_peak_bytes() == g_floor_bytes + NODES * 2 * W);
  osp_release(nodes[0]);
  at_floor();
  CHECK(osp_arc_peak_bytes() == g_floor_bytes + NODES * 2 * W);
  free(nodes);
}

// [MEM-BACKENDS-CUSTOM] calloc over (n, size) pairs: n*size bytes exactly,
// zeroed; a product past the uint32 body ceiling, or an overflow, is refused
// with no counter drift.
void t_calloc_table_exact(void) {
  static const struct { size_t n, size, bytes; } rows[] = {
      {0, 0, 0}, {1, 0, 0}, {0, 8, 0}, {1, 1, 1}, {3, 7, 21}, {8, 8, 64}, {100, 4096, 409600},
      {65536, 65536, 0}, {SIZE_MAX, 1, 0}, {1, SIZE_MAX, 0}, {SIZE_MAX, 2, 0}, {536870912, 8, 0}};
  for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
    int ok = rows[i].bytes != 0;
    unsigned char *p = osp_arc_calloc(rows[i].n, rows[i].size);
    if (!ok && rows[i].n && rows[i].size) {
      CHECK(p == NULL);
      at_floor();
      continue;
    }
    CHECK(p != NULL && body_size(p) == rows[i].bytes);
    for (size_t b = 0; b < rows[i].bytes; b++) CHECK(p[b] == 0);
    CHECK(osp_arc_live_objects() == g_floor_objs + 1);
    CHECK(osp_arc_live_bytes() == g_floor_bytes + rows[i].bytes);
    osp_arc_free(p);
    at_floor();
  }
}

// [MEM-BACKENDS-CUSTOM] realloc over (old, new) pairs: the result accounts for
// exactly the new size, the peak for old + new while both are live, and the
// prefix bytes survive growth and shrink alike.
void t_realloc_table_exact(void) {
  static const struct { size_t old_size, new_size; } rows[] = {
      {0, 16}, {16, 0}, {16, 16}, {16, 64}, {64, 16}, {33, 31}, {31, 33}, {1, 4096}, {4097, 4095}, {128, 0}};
  for (size_t i = 0; i < sizeof rows / sizeof rows[0]; i++) {
    osp_arc_peak_reset();
    unsigned char *p = osp_arc_malloc(rows[i].old_size);
    CHECK(p != NULL);
    for (size_t b = 0; b < rows[i].old_size; b++) p[b] = (unsigned char)(b * 7 + 1);
    unsigned char *q = osp_arc_realloc(p, rows[i].new_size);
    CHECK(q != NULL && body_size(q) == rows[i].new_size);
    size_t keep = rows[i].old_size < rows[i].new_size ? rows[i].old_size : rows[i].new_size;
    for (size_t b = 0; b < keep; b++) CHECK(q[b] == (unsigned char)(b * 7 + 1));
    CHECK(osp_arc_live_objects() == g_floor_objs + 1);
    CHECK(osp_arc_live_bytes() == g_floor_bytes + rows[i].new_size);
    CHECK(osp_arc_peak_bytes() == g_floor_bytes + rows[i].old_size + rows[i].new_size);
    osp_arc_free(q);
    at_floor();
  }
}

// [MEM-BACKENDS-CUSTOM] strdup accounts strlen + 1 exactly for empty, short,
// word-boundary and long text, and copies byte for byte.
void t_strdup_table_exact(void) {
  static const size_t lengths[] = {0, 1, 7, 8, 9, 15, 16, 17, 100, 4096};
  char *text = malloc(4097);
  CHECK(text != NULL);
  for (size_t i = 0; i < sizeof lengths / sizeof lengths[0]; i++) {
    memset(text, 'x', lengths[i]);
    text[lengths[i]] = '\0';
    char *copy = osp_arc_strdup(text);
    CHECK(copy != NULL && strlen(copy) == lengths[i]);
    CHECK(memcmp(copy, text, lengths[i] + 1) == 0 && copy != text);
    CHECK(osp_arc_live_objects() == g_floor_objs + 1);
    CHECK(osp_arc_live_bytes() == g_floor_bytes + lengths[i] + 1);
    osp_arc_free(copy);
    at_floor();
  }
  free(text);
}

// --- [MEM-HEAP-CEILING] the ARC heap under a ceiling the parent sets ----------
#define CEILING_BYTES ((size_t)1 << 20)
#define CEILING_BLOCK ((size_t)48) // inside the pool: a dead block is parked, not returned
#define CEILING_FILL 40000        // about two ceilings' worth of blocks
#define HEAP_EXHAUSTED_STATUS 71

static void *blocks[CEILING_FILL]; // every block a fill made, for the parked mode to free by index

// One program per case, under OSPREY_HEAP_MAX_MB=1: `retained` keeps all it
// allocates until the heap is full of live blocks, `churn` keeps nothing,
// `parked` holds 16000 blocks, frees half (the dead ones stay parked in the
// pool) and then grows by 8000 live blocks, which fits only if the parked
// dead blocks go back to the system first, and `oversized` asks for single
// blocks no heap under the ceiling could hold.
void ceiling_child(const char *mode) {
  if (strcmp(mode, "oversized") == 0) {
    void *small = osp_alloc((int64_t)CEILING_BLOCK);
    CHECK(small != NULL);
    CHECK(osp_alloc((int64_t)(2 * CEILING_BYTES)) == NULL);
    CHECK(osp_arc_malloc(2 * CEILING_BYTES) == NULL);
    CHECK(osp_arc_calloc(CEILING_BYTES, 2) == NULL);
    CHECK(osp_arc_realloc(small, 2 * CEILING_BYTES) == NULL);
    CHECK(body_size(small) == CEILING_BLOCK); // the refused growth left it whole
    osp_release(small); // parked: its 64 resident bytes must go back before the next fit
    void *edge = osp_alloc((int64_t)(CEILING_BYTES - 64)); // just under the whole ceiling
    CHECK(edge != NULL);
    osp_release(edge);
    CHECK(osp_alloc((int64_t)CEILING_BYTES) == NULL); // its header pushes it over
  }
  printf("filling\n");
  int parked = strcmp(mode, "parked") == 0;
  for (int i = 0; i < CEILING_FILL; i++) {
    blocks[i] = osp_alloc((int64_t)CEILING_BLOCK);
    CHECK(blocks[i] != NULL);
    if (strcmp(mode, "retained") != 0 && !parked) osp_release(blocks[i]); // only `retained` keeps its fill
    if (parked && i == 15999) {
      for (int k = 0; k < 8000; k++) osp_release(blocks[k]); // parked, not returned yet
    }
    if (parked && i == 23999) {
      printf("survived\n"); // 16000 live blocks (1024000 bytes): fits only once the parked 8000 are returned
      return;
    }
  }
  printf("survived\n");
}

typedef struct {
  const char *limit_mb; // OSPREY_HEAP_MAX_MB as the child sees it
  const char *mode;
  int dies;
} CeilingCase;

// A run that dies names the backend, the limit, a peak within one block of it
// and the request it refused, exits with the heap status and still delivers
// what it printed. A run that fits, or whose knob is not a size, finishes
// untouched.
void check_ceiling_case(const char *self, const CeilingCase *c) {
  char command[4096], line[256];
  int length = snprintf(command, sizeof command, "OSPREY_HEAP_MAX_MB='%s' '%s' --ceiling %s 2>&1",
                        c->limit_mb, self, c->mode);
  CHECK(length > 0 && (size_t)length < sizeof command);
  FILE *child = popen(command, "r");
  CHECK(child != NULL);
  int filling = 0, survived = 0, records = 0;
  size_t limit = 0, peak = 0, request = 0;
  while (fgets(line, sizeof line, child)) {
    filling += strcmp(line, "filling\n") == 0;
    survived += strcmp(line, "survived\n") == 0;
    records += sscanf(line, "osprey: heap limit exceeded: backend=arc limit_bytes=%zu peak_bytes=%zu request_bytes=%zu",
                      &limit, &peak, &request) == 3;
  }
  int status = pclose(child);
  CHECK(WIFEXITED(status) && WEXITSTATUS(status) == (c->dies ? HEAP_EXHAUSTED_STATUS : 0));
  CHECK(filling == 1 && survived == !c->dies && records == c->dies);
  if (c->dies) {
    CHECK(limit == CEILING_BYTES && request == CEILING_BLOCK);
    CHECK(peak <= limit && peak > limit - 64);
  }
}

void t_arc_ceiling(const char *self) {
  const CeilingCase cases[] = {
      {"1", "retained", 1}, {"1", "churn", 0}, {"1", "parked", 0}, {"1", "oversized", 0},
      {"", "retained", 0},   {"0", "retained", 0}, {"-8", "retained", 0}, {"junk", "retained", 0},
      {"99999999999999999999", "retained", 0}, {"1024", "retained", 0},
  };
  for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    check_ceiling_case(self, &cases[i]);
  }
  at_floor();
}
