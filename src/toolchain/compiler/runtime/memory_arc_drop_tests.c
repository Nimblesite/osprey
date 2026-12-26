// What a dying block gives back, over random layouts [GC-ARC-PERCEUS]
// [MEM-BACKENDS]: each word its layout names is dropped once and no other word
// is, whatever that word holds, and the live counters follow a model down to
// where they started. Part of the memory_arc suite; see arc_tests_shared.h.
#include "arc_tests_shared.h"

#define SLOTS 64 // more words than a mask has bits
#define ROUNDS 4000

static void *g_child[SLOTS];
static int32_t g_owed[SLOTS]; // what each child's count has to be

static void fresh_children(void) {
  for (int i = 0; i < SLOTS; i++) {
    g_child[i] = witness();
    g_owed[i] = 1;
  }
}

// Every word of the parent holds some child, sometimes the same one, or NULL,
// so a word wrongly read as owned moves a count. `named` says the layout owns it.
static void fill(void *parent, size_t words, uint64_t named, uint64_t *seed) {
  for (size_t i = 0; i < words; i++) {
    int at = (int)(rnd(seed) % SLOTS);
    int empty = rnd(seed) % 9 == 0;
    put(parent, i, empty ? NULL : g_child[at]);
    if (!empty && (named >> i & 1)) osp_retain(g_child[at]);
  }
}

static void release_children(void) {
  for (int i = 0; i < SLOTS; i++) {
    CHECK(rc_of(g_child[i]) == g_owed[i]);
    osp_release(g_child[i]);
  }
}

// A random layout of each kind; `named` answers the words it owns.
static int64_t random_layout(size_t words, uint64_t *seed, uint64_t *named) {
  uint64_t bits = (rnd(seed) << 31 ^ rnd(seed) ^ rnd(seed) << 50) & (((uint64_t)1 << MASK_BITS) - 1);
  uint64_t inside = words >= 64 ? ~(uint64_t)0 : ((uint64_t)1 << words) - 1;
  *named = bits & inside; // a bit past the end of the block names nothing
  switch (rnd(seed) % 4) {
  case 0: return OSP_MEM_LAYOUT(bits);
  case 1: return OSP_MEM_LAYOUT_DIRECT(bits);
  case 2: *named = inside; return OSP_MEM_PTR_ARRAY;
  default: *named = 0; return OSP_MEM_RAW;
  }
}

static void check_random_record(uint64_t *seed) {
  size_t words = rnd(seed) % SLOTS;
  uint64_t named;
  int64_t layout = random_layout(words, seed, &named);
  void *parent = mk(words * W, layout);
  fresh_children();
  fill(parent, words, named, seed);
  osp_release(parent);
  release_children();
}

// --- counters ----------------------------------------------------------------
static size_t g_start_objects, g_start_bytes, g_sizes[SLOTS];
static void *g_block[SLOTS];
static int32_t g_owners[SLOTS];

static void check_counters(void) {
  size_t objects = g_start_objects, bytes = g_start_bytes;
  for (int i = 0; i < SLOTS; i++) {
    objects += g_block[i] != NULL;
    bytes += g_block[i] != NULL ? g_sizes[i] : 0;
  }
  CHECK(osp_arc_live_objects() == objects && osp_arc_live_bytes() == bytes);
}

static void allocate(int at, uint64_t *seed) {
  size_t size = rnd(seed) % (rnd(seed) % 8 == 0 ? 9000 : 200);
  switch (rnd(seed) % 3) {
  case 0: g_block[at] = osp_alloc_tagged((int64_t)size, OSP_MEM_RAW); break;
  case 1: g_block[at] = osp_arc_calloc(1, size); break;
  default: g_block[at] = osp_alloc_string(++size); break;
  }
  CHECK(g_block[at] != NULL);
  g_sizes[at] = size;
  g_owners[at] = 1;
}

static void change(int at, uint64_t *seed) {
  uint64_t choice = rnd(seed) % 6;
  if (choice == 0) {
    osp_retain(g_block[at]);
    g_owners[at]++;
  } else if (choice == 1) {
    g_sizes[at] = 1 + rnd(seed) % 3000;
    g_block[at] = osp_arc_realloc(g_block[at], g_sizes[at]);
    CHECK(g_block[at] != NULL);
    g_owners[at] = 1;
  } else if (choice == 2 || --g_owners[at] == 0) { // osp_arc_free ends a block whoever holds it
    if (choice == 2) osp_arc_free(g_block[at]);
    else osp_release(g_block[at]);
    g_block[at] = NULL;
  } else {
    osp_release(g_block[at]);
  }
}

static void check_random_counters(uint64_t seed) {
  g_start_objects = osp_arc_live_objects();
  g_start_bytes = osp_arc_live_bytes();
  for (int step = 0; step < 10 * ROUNDS; step++) {
    int at = (int)(rnd(&seed) % SLOTS);
    if (g_block[at] == NULL) allocate(at, &seed);
    else change(at, &seed);
    osp_release(NULL);
    osp_arc_free(NULL);
    check_counters();
  }
  for (int at = 0; at < SLOTS; at++) {
    osp_arc_free(g_block[at]);
    g_block[at] = NULL;
    check_counters();
  }
  CHECK(osp_arc_live_objects() == g_start_objects && osp_arc_live_bytes() == g_start_bytes);
}

void t_random_drops_and_counters(void) {
  uint64_t seed = 97;
  size_t live = osp_arc_live_objects();
  for (int i = 0; i < ROUNDS; i++) {
    check_random_record(&seed);
    CHECK(osp_arc_live_objects() == live);
  }
  for (uint64_t run = 1; run <= 4; run++) check_random_counters(run);
}
