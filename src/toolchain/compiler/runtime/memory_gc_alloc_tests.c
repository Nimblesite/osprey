// Block properties and the libc-shaped allocation surface of the tracing
// backend: storage that never moves, roots by base address only, leaves,
// the inert refcount hooks and exact live counts [GC-TRACE-CONSERVATIVE]
// [GC-TRACE-LEAF] [MEM-OPAQUE] [MEM-BACKENDS-CUSTOM] [MEM-BACKENDS-GC-HEAP]
// [PORT-STRING-NUL-OWNERSHIP]. Part of the memory_gc suite; see
// gc_tests_shared.h.
#include "gc_tests_shared.h"

// [GC-TRACE-CONSERVATIVE] "the collector is non-moving": a block rooted by its
// base address keeps both its address and its bytes through churn and explicit
// collections, at every size from a one-byte cell to a table block, and a
// second block of the same size is a distinct address.
void t_blocks_do_not_move(void) {
  static const size_t sizes[] = {0, 1, 8, 16, 17, 32, 100, 1024, 1025, 4096, 65536, 1u << 20};
  for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
    unsigned char *p = osp_alloc((int64_t)sizes[i]), *q = osp_alloc((int64_t)sizes[i]);
    CHECK(p != NULL && q != NULL && p != q);
    for (size_t b = 0; b < sizes[i]; b++) p[b] = (unsigned char)(b * 13 + i);
    (void)alloc_churn(20000, 48);
    osp_collect();
    osp_collect();
    for (size_t b = 0; b < sizes[i]; b++) CHECK(p[b] == (unsigned char)(b * 13 + i));
  }
}

// Keep only an INTERIOR address of a string, masked; the base dies with the frame.
__attribute__((noinline)) static void make_interior_only(volatile uintptr_t *interior) {
  char *base = osp_alloc_tagged(6, OSP_MEM_STRING);
  CHECK(base != NULL);
  memcpy(base, "ghost", 6);
  *interior = (uintptr_t)(base + 2) ^ HIDE_MASK;
}

// [GC-TRACE-CONSERVATIVE] "a word is a root only when it equals a registered
// allocation base": a block whose base is on no stack, only an address inside
// it, is reclaimed like any other garbage.
void t_interior_address_is_no_root(void) {
  volatile uintptr_t interior = 0;
  make_interior_only(&interior);
  scrub_stack();
  (void)alloc_churn(100000, 48);
  scrub_stack();
  osp_collect();
  osp_collect();
  char *base = (char *)((interior ^ HIDE_MASK) - 2);
  CHECK(osp_mem_string_length(base) == -1);
}

// A pinned string whose bytes are another string's address, and that other
// string, both handed back masked so nothing else keeps them.
__attribute__((noinline)) static void make_string_holder(volatile uintptr_t *holder, volatile uintptr_t *victim) {
  char *held = osp_alloc_tagged(6, OSP_MEM_STRING);
  char *h = osp_alloc_tagged(WORD, OSP_MEM_STRING);
  CHECK(held != NULL && h != NULL);
  memcpy(held, "victim", 6);
  memcpy(h, &held, WORD);
  osp_mem_immortal(h);
  *holder = (uintptr_t)h ^ HIDE_MASK;
  *victim = (uintptr_t)held ^ HIDE_MASK;
}

// [GC-TRACE-LEAF] "strings are leaves": the holder's bytes, which equal the
// victim's address, retain nothing once no root names the victim; the pinned
// holder itself survives with its bytes intact.
void t_string_is_a_leaf(void) {
  volatile uintptr_t holder = 0, victim = 0;
  make_string_holder(&holder, &victim);
  scrub_stack();
  (void)alloc_churn(100000, 48);
  scrub_stack();
  osp_collect();
  osp_collect();
  char *h = (char *)(holder ^ HIDE_MASK);
  CHECK(osp_mem_string_length(h) == (int64_t)WORD - 1);            // the pinned holder survives
  CHECK(osp_mem_string_length((char *)(victim ^ HIDE_MASK)) == -1); // the leaf retained nothing
}

// [MEM-OPAQUE] retain, retain_body, release and release_unique change no byte
// and no count under tracing; sole_owner is always false, NULL included; an
// immortal block survives hidden from every root.
__attribute__((noinline)) static void make_hidden_immortal(volatile uintptr_t *out) {
  char *s = osp_alloc_tagged(6, OSP_MEM_STRING);
  CHECK(s != NULL);
  memcpy(s, "fixed", 6);
  osp_mem_immortal(s);
  *out = (uintptr_t)s ^ HIDE_MASK;
}

void t_hooks_inert(void) {
  size_t before = osp_gc_live_objects();
  unsigned char *p = osp_alloc(32);
  CHECK(p != NULL);
  memset(p, 7, 32);
  osp_retain(p);
  osp_retain_body(p);
  osp_release(p);
  osp_release_unique(p);
  CHECK(osp_gc_live_objects() == before + 1);
  for (size_t b = 0; b < 32; b++) CHECK(p[b] == 7);
  CHECK(osp_mem_sole_owner(p, OSP_MEM_RAW) == 0);
  CHECK(osp_mem_sole_owner(p, OSP_MEM_PTR_ARRAY) == 0);
  CHECK(osp_mem_sole_owner(NULL, 0) == 0);
  volatile uintptr_t hidden = 0;
  make_hidden_immortal(&hidden);
  scrub_stack();
  (void)alloc_churn(100000, 48);
  scrub_stack();
  osp_collect();
  osp_collect();
  char *s = (char *)(hidden ^ HIDE_MASK);
  CHECK(osp_mem_string_length(s) == 5 && strcmp(s, "fixed") == 0);
}

// [MEM-BACKENDS-CUSTOM] the libc-shaped surface: malloc at every size is a
// distinct writable block; calloc is n*size zeroed bytes and refuses every
// overflow; realloc carries the common prefix across grow and shrink; free
// leaves the block readable.
void t_libc_shape_tables(void) {
  static const size_t sizes[] = {0, 1, 8, 15, 16, 17, 31, 32, 33, 64, 1000, 4096, 4097, 65536};
  static const struct { size_t n, size, bytes; } products[] = {
      {0, 0, 0}, {1, 0, 0}, {0, 8, 0}, {1, 1, 1}, {3, 7, 21}, {8, 8, 64}, {100, 4096, 409600},
      {SIZE_MAX, 1, 0}, {SIZE_MAX, 2, 0}, {2, SIZE_MAX, 0}, {SIZE_MAX / 2 + 1, 2, 0}};
  static const struct { size_t old_size, new_size; } pairs[] = {
      {0, 16}, {16, 0}, {16, 16}, {16, 64}, {64, 16}, {33, 31}, {31, 33}, {1, 4096}, {4097, 4095}};
  unsigned char *previous = NULL;
  for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
    unsigned char *m = osp_gc_malloc(sizes[i]);
    CHECK(m != NULL && m != previous);
    if (sizes[i]) { m[0] = (unsigned char)i; m[sizes[i] - 1] = (unsigned char)~i; }
    previous = m;
  }
  for (size_t i = 0; i < sizeof products / sizeof products[0]; i++) {
    unsigned char *c = osp_gc_calloc(products[i].n, products[i].size);
    if (products[i].bytes == 0 && products[i].n && products[i].size) {
      CHECK(c == NULL);
      continue;
    }
    CHECK(c != NULL);
    for (size_t b = 0; b < products[i].bytes; b++) CHECK(c[b] == 0);
  }
  for (size_t i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
    unsigned char *a = osp_gc_malloc(pairs[i].old_size);
    CHECK(a != NULL);
    for (size_t b = 0; b < pairs[i].old_size; b++) a[b] = (unsigned char)(b * 7 + 1);
    unsigned char *r = osp_gc_realloc(a, pairs[i].new_size);
    CHECK(r != NULL);
    size_t keep = pairs[i].old_size < pairs[i].new_size ? pairs[i].old_size : pairs[i].new_size;
    for (size_t b = 0; b < keep; b++) CHECK(r[b] == (unsigned char)(b * 7 + 1));
  }
  unsigned char *freed = osp_gc_malloc(16);
  CHECK(freed != NULL);
  memset(freed, 0x5C, 16);
  osp_gc_free(freed);
  for (size_t b = 0; b < 16; b++) CHECK(freed[b] == 0x5C);
}

// The two entries a string comes through: the tagged one, which answers NULL
// for a refused size (compiled code reaches it through osp_alloc_tagged, which
// ends the run instead), and the direct one of the string runtime.
static char *string_through(int direct, int64_t size) {
  return direct ? osp_alloc_string((size_t)size) : osp_try_alloc_tagged(size, OSP_MEM_STRING);
}

// `fill` in every byte but a NUL in the middle: the length has to come from
// the allocation, never from the text.
static void string_fill(char *text, int64_t length, char fill) {
  memset(text, fill, (size_t)length);
  text[length / 2] = '\0';
}

#define LONGEST_STRING 4096

static void check_string_keeps_length_and_bytes(int direct, int64_t length, char fill) {
  char expected[LONGEST_STRING];
  char *owned = string_through(direct, length);
  CHECK(owned != NULL && osp_mem_string_length(owned) == length - 1);
  string_fill(owned, length, fill);
  string_fill(expected, length, fill);
  osp_collect();
  CHECK(osp_mem_string_length(owned) == length - 1);
  CHECK(memcmp(owned, expected, (size_t)length) == 0);
}

// [MEM-REFUSED-STOP] Compiled code stores into its block with no branch for a
// refusal, so both of its entries end the run with the memory status, naming
// the request, for every size the heap refuses; nothing is handed back.
static int compiled_refusal_status(int entry, int64_t size, int64_t meta) {
  int status = 0;
  (void)fflush(NULL);
  pid_t child = fork();
  CHECK(child >= 0);
  if (child == 0) {
    (void)fclose(stderr);
    void *block = entry == 2 ? osp_alloc(size) : entry ? osp_alloc_tagged_noinit(size, meta) : osp_alloc_tagged(size, meta);
    _exit(block == NULL ? 2 : 0); // reached only when the entry returned
  }
  CHECK(waitpid(child, &status, 0) == child);
  return WIFEXITED(status) ? WEXITSTATUS(status) : -1;
}
void t_compiled_refusal_stops(void) {
  static const int64_t refused[] = {0, -1, INT64_MIN, INT64_MAX, (int64_t)UINT32_MAX + 1};
  for (size_t i = 0; i < 2 * (sizeof refused / sizeof refused[0]); i++) {
    CHECK(compiled_refusal_status(i % 2, refused[i / 2], OSP_MEM_STRING) == 71);
  }
  CHECK(compiled_refusal_status(0, 24, OSP_MEM_RAW) == 0 && compiled_refusal_status(1, 9, OSP_MEM_STRING) == 0);
  CHECK(compiled_refusal_status(2, 24, OSP_MEM_RAW) == 0 && compiled_refusal_status(2, -1, OSP_MEM_RAW) == 0);
  if (SIZE_MAX < INT64_MAX) CHECK(compiled_refusal_status(2, INT64_MAX, OSP_MEM_RAW) == 71);
}

// [PORT-STRING-NUL-OWNERSHIP] a STRING block's extent is its allocation minus
// the terminator, for every length through both entries, and survives
// collection with every byte; NULL, a literal, the stack, the libc heap,
// another kind and a refused size all answer -1.
void t_string_length_table(void) {
  static const int64_t lengths[] = {1, 2, 3, 8, 9, 10, 100, LONGEST_STRING};
  static const int64_t refused[] = {0, -1, INT64_MIN, INT64_MAX, (int64_t)UINT32_MAX + 1};
  char stack_text[8] = "stack";
  void *libc_text = malloc(8);
  CHECK(libc_text != NULL);
  for (size_t i = 0; i < 2 * (sizeof lengths / sizeof lengths[0]); i++) {
    check_string_keeps_length_and_bytes(i % 2, lengths[i / 2], (char)('a' + i));
  }
  CHECK(osp_mem_string_length(NULL) == -1 && osp_mem_string_length("literal") == -1);
  CHECK(osp_mem_string_length(stack_text) == -1 && osp_mem_string_length(libc_text) == -1);
  CHECK(osp_mem_string_length(osp_alloc_tagged(10, OSP_MEM_RAW)) == -1);
  CHECK(osp_mem_string_length(osp_alloc_tagged(16, OSP_MEM_PTR_ARRAY)) == -1);
  for (size_t i = 0; i < sizeof refused / sizeof refused[0]; i++)
    CHECK(string_through(0, refused[i]) == NULL && string_through(1, refused[i]) == NULL);
  free(libc_text);
}

// [MEM-BACKENDS-GC-HEAP] every allocation is one tracked block, whatever its
// size class: the live count rises by exactly one per allocation while the
// blocks are rooted, stays there through a collection, and returns to the
// baseline once the only roots are gone.
// Fill the static root array; the pointers never enter the caller's frame.
__attribute__((noinline)) static void fill_roots(void **blocks, size_t base) {
  enum { N = 5000 };
  for (size_t i = 0; i < N; i++) {
    blocks[i] = osp_alloc((int64_t)((i % 7) * 16 + 1));
    CHECK(osp_gc_live_objects() == base + i + 1);
  }
}

void t_live_count_exact(void) {
  enum { N = 5000 };
  static void *blocks[N];
  scrub_stack();
  osp_collect();
  osp_collect();
  size_t base = osp_gc_live_objects();
  fill_roots(blocks, base);
  osp_collect();
  CHECK(osp_gc_live_objects() == base + N);
  memset(blocks, 0, sizeof blocks);
  for (size_t i = 0; i < N; i++) CHECK(blocks[i] == NULL); // read back: no root names a block
  scrub_stack();
  osp_collect();
  osp_collect();
  CHECK(osp_gc_live_objects() <= base);
}

// [GC-TRACE-LEAF] (#516) A container unit's block allocated with its layout in one
// call: zeroed when asked, a RAW leaf never traced and a PTR_ARRAY block traced.
__attribute__((noinline)) static void make_layout_pair(
    volatile uintptr_t *holder_out, volatile uintptr_t *traced_out, volatile uintptr_t *ignored_out) {
  char *traced = osp_alloc_tagged(7, OSP_MEM_STRING);
  char *ignored = osp_alloc_tagged(8, OSP_MEM_STRING);
  void **holder = osp_gc_alloc_layout(2 * WORD, OSP_MEM_PTR_ARRAY, 1);
  void **leaf = osp_gc_alloc_layout(2 * WORD, OSP_MEM_RAW, 1);
  CHECK(traced && ignored && holder && leaf);
  CHECK(holder[0] == NULL && holder[1] == NULL && leaf[0] == NULL && leaf[1] == NULL);
  memcpy(traced, "traced", 7);
  memcpy(ignored, "ignored", 8);
  holder[0] = traced;
  leaf[0] = ignored;
  osp_mem_immortal(holder);
  osp_mem_immortal(leaf);
  *holder_out = (uintptr_t)holder ^ HIDE_MASK;
  *traced_out = (uintptr_t)traced ^ HIDE_MASK;
  *ignored_out = (uintptr_t)ignored ^ HIDE_MASK;
}

static void t_tagged_raw_and_zero_mask_trace_children(void);

void t_layout_allocation_matches_set_layout(void) {
  volatile uintptr_t holder = 0, traced = 0, ignored = 0;
  make_layout_pair(&holder, &traced, &ignored);
  scrub_stack();
  (void)alloc_churn(100000, 48);
  scrub_stack();
  osp_collect();
  osp_collect();
  CHECK(holder != 0);
  CHECK(osp_mem_string_length((const char *)(traced ^ HIDE_MASK)) == 6);
  CHECK(strcmp((const char *)(traced ^ HIDE_MASK), "traced") == 0);
  CHECK(osp_mem_string_length((const char *)(ignored ^ HIDE_MASK)) == -1);
  for (size_t size = 1; size <= 4096; size = size * 3 + 1) {
    unsigned char *zeroed = osp_gc_alloc_layout(size, OSP_MEM_PTR_ARRAY, 1);
    CHECK(zeroed != NULL);
    for (size_t i = 0; i < size; i++) CHECK(zeroed[i] == 0);
    memset(zeroed, 0xA5, size);
    CHECK(osp_gc_alloc_layout(size, OSP_MEM_RAW, 0) != NULL);
  }
  t_tagged_raw_and_zero_mask_trace_children();
}

// [GC-TRACE-CONSERVATIVE] osp_alloc_tagged must NEVER stamp GC_LEAF on
// OSP_MEM_RAW or zero-mask layouts: ARC uses OSP_MEM_RAW when an owner drops
// children (e.g. osp_string_list.items char*[]) or when a struct exceeds the
// 56-word mask / stores boxed pointers in Word slots. Every tagged non-string
// allocation must trace its managed children across GC collections.
static uintptr_t tagged_victim_for(int64_t meta, int noinit) {
  char *victim = osp_alloc_tagged(7, OSP_MEM_STRING);
  void **holder = noinit ? osp_alloc_tagged_noinit(2 * WORD, meta)
                         : osp_alloc_tagged(2 * WORD, meta);
  CHECK(victim && holder);
  memcpy(victim, "victim", 7);
  holder[0] = victim;
  holder[1] = NULL;
  osp_mem_immortal(holder);
  return (uintptr_t)victim ^ HIDE_MASK;
}

__attribute__((noinline)) static void make_tagged_holders(volatile uintptr_t out[5]) {
  out[0] = tagged_victim_for(OSP_MEM_RAW, 0);
  out[1] = tagged_victim_for(OSP_MEM_LAYOUT(0), 0);
  out[2] = tagged_victim_for(OSP_MEM_LAYOUT_DIRECT(0), 1);
  out[3] = tagged_victim_for(OSP_MEM_LAYOUT(1), 0);
  out[4] = tagged_victim_for(OSP_MEM_PTR_ARRAY, 1);
}

static void t_tagged_raw_and_zero_mask_trace_children(void) {
  volatile uintptr_t victims[5] = {0};
  make_tagged_holders(victims);
  scrub_stack();
  (void)alloc_churn(100000, 48);
  scrub_stack();
  osp_collect();
  osp_collect();
  for (int i = 0; i < 5; i++) {
    CHECK(osp_mem_string_length((const char *)(victims[i] ^ HIDE_MASK)) == 6);
  }
}

// (#516, #565) Every small size class (16..2048) maps cell bases exactly via reciprocal
// division and rejects every non-base interior offset (aligned or misaligned).
void t_all_small_classes_and_offsets(void) {
  static char *kept[128 * 4];
  int n = 0;
  for (size_t bucket = 1; bucket <= 128; bucket++) {
    size_t cell = bucket * 16;
    for (int k = 0; k < 4; k++) {
      size_t sz = cell - (size_t)(k % 3);
      char *s = osp_alloc_tagged((int64_t)sz, OSP_MEM_STRING);
      CHECK(s != NULL && ((uintptr_t)s & 15) == 0);
      memset(s, (char)('a' + (bucket % 26)), sz - 1);
      s[sz - 1] = '\0';
      kept[n++] = s;
    }
  }
  osp_collect();
  for (int i = 0; i < n; i++) {
    size_t cell = (size_t)(i / 4 + 1) * 16;
    size_t sz = cell - (size_t)((i % 4) % 3);
    uintptr_t base = (uintptr_t)kept[i];
    CHECK(osp_mem_string_length(kept[i]) == (int64_t)sz - 1);
    CHECK(osp_mem_string_length((const char *)(base + 1)) == -1);
    CHECK(osp_mem_string_length((const char *)(base + 8)) == -1);
    CHECK(osp_mem_string_length((const char *)(base + cell - 1)) == -1);
    if (cell > 16) CHECK(osp_mem_string_length((const char *)(base + cell / 2)) == -1);
  }
  memset(kept, 0, sizeof kept);
  osp_collect();
}

// (#516) On a multithreaded heap, small allocations use per-thread lockless TLAB
// pages instead of acquiring the global heap mutex on every allocation.
void t_multithreaded_alloc_is_lockless(void) {
  osp_mem_notify_multithreaded();
  osp_mem_baton_prepare();
  size_t slow_before = osp_gc_slow_allocs();
  for (int i = 0; i < 20000; i++) {
    CHECK(osp_alloc(64) && osp_alloc_tagged(32, OSP_MEM_STRING) && osp_gc_malloc(24));
    CHECK(osp_gc_alloc_layout(48, OSP_MEM_RAW, 0) && osp_gc_alloc_layout(48, OSP_MEM_PTR_ARRAY, 1));
  }
  CHECK(osp_gc_slow_allocs() - slow_before < 1000);
  // (#565) 2048-byte flat scalar list buffers (cap = 256) use the lockless
  // slab page fast path instead of falling back to malloc/table per block.
  size_t slow_2k = osp_gc_slow_allocs();
  for (int i = 0; i < 60; i++) {
    CHECK(osp_gc_alloc_layout(2048, OSP_MEM_RAW, 1) != NULL);
  }
  CHECK(osp_gc_slow_allocs() - slow_2k < 10);
}
