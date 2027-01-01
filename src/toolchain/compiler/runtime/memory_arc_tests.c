// Vanilla-C src/osprey/tests for runtime/memory_arc.c — the Perceus ARC backend
// ([GC-ARC-PERCEUS], [MEM-ACYCLIC], [MEM-OWNERSHIP], [MEM-BACKENDS],
// [MEM-BACKENDS-CUSTOM], docs/specs/compiler/0018-MemoryManagement.md). Built by the Makefile's
// _test_c_runtime; never with osp_arc_shim.h (the foreign-pointer fixtures need
// real libc malloc/free). memory_arc.c exports no live-count symbol, so
// liveness is asserted structurally: the {int64 meta; int32 rc; uint32 size}
// header at body-16 is read back with memcpy, and reclamation is proved by
// *witness* leaves whose refcount can only move if their owner was really
// dropped and its layout word really walked — never by reading freed memory.
#include "arc_tests_shared.h"
#include "memory_hooks.h"
#include "test_gcov.h"

#include <assert.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

// Each allocator can be told to refuse, because the paths that handle a refusal
// are shipped code. Those paths live in memory_arc.c's own translation unit, so
// the suite includes it after redirecting the allocators there.
static int g_refuse_malloc, g_refuse_calloc, g_refuse_realloc;
static void *refusable_malloc(size_t size) { return g_refuse_malloc ? NULL : malloc(size); }
static void *refusable_calloc(size_t n, size_t size) { return g_refuse_calloc ? NULL : calloc(n, size); }
static void *refusable_realloc(void *old, size_t size) { return g_refuse_realloc ? NULL : realloc(old, size); }
#define malloc(size) refusable_malloc(size)
#define calloc(n, size) refusable_calloc((n), (size))
#define realloc(old, size) refusable_realloc((old), (size))
#include "memory_arc.c"
#undef malloc
#undef calloc
#undef realloc

_Atomic long g_checks = 0;

// [MEM-OWNERSHIP-STATIC-VERIFICATION] OSPREY_SCRIBBLE_FREES hands every
// released block back to libc, where AddressSanitizer can poison it, instead of
// parking it on the pool: the registry drops it at once. Off, a release parks
// the slot, so the registry keeps it.
static void t_scribble_bypasses_pool(void) {
  g_scribble_frees = 1;
  void *scribbled = osp_alloc_tagged(48, OSP_MEM_RAW);
  size_t held = g_present;
  CHECK(scribbled != NULL);
  osp_release(scribbled);
  CHECK(g_present == held - 1);
  g_scribble_frees = 0;
  void *parked = osp_alloc_tagged(48, OSP_MEM_RAW);
  held = g_present;
  CHECK(parked != NULL);
  osp_release(parked);
  CHECK(g_present == held);
}

// A parked block (rc == 0, slot still in registry) must never be resurrected by
// osp_retain, underflowed to immortal (-1) by arc_drop_child, or double-freed
// by osp_arc_free; retaining at INT32_MAX saturates to immortal (-1) without UB.
static void t_parked_and_rc_saturation(void) {
  void *parked = mk(48, OSP_MEM_RAW);
  size_t live_before = g_live;
  osp_release(parked);
  CHECK(rc_of(parked) == 0 && g_live == live_before - 1);
  osp_retain(parked);
  CHECK(rc_of(parked) == 0);
  arc_drop_child(parked);
  CHECK(rc_of(parked) == 0);
  osp_arc_free(parked);
  CHECK(rc_of(parked) == 0 && g_live == live_before - 1);

  void *sat = mk(48, OSP_MEM_RAW);
  arc_hdr(sat)->rc = INT32_MAX;
  osp_retain(sat);
  CHECK(rc_of(sat) == -1);
  osp_release(sat);
  CHECK(rc_of(sat) == -1);
  // Restore rc=1 so leak report stays clean.
  arc_hdr(sat)->rc = 1;
  osp_release(sat);
}

static void t_alloc_sizes_oom(void) {
  void *zero = osp_alloc(0); // malloc(HDR+1): still a distinct live address
  void *neg = osp_alloc(-8); // size <= 0 clamps to 0
  void *min = osp_alloc(INT64_MIN), *one = osp_alloc(1);
  CHECK(zero && neg && min && one);
  CHECK(size_of(zero) == 0u && size_of(neg) == 0u && size_of(min) == 0u);
  CHECK(size_of(one) == 1u && rc_of(zero) == 1 && rc_of(min) == 1);
  CHECK(zero != neg && neg != min && min != one);
  osp_release(zero); osp_release(neg); osp_release(min); osp_release(one);
  CHECK(osp_try_alloc((int64_t)1 << 62) == NULL); // no such address space
  CHECK(osp_try_alloc_tagged(INT64_MAX, OSP_MEM_RAW) == NULL);
  CHECK(osp_arc_calloc((size_t)1 << 40, 4096) == NULL);
  // uint32_t header `size` is the hard ceiling: oversize is REJECTED, never
  // truncated (OSP_ARC_HDR + SIZE_MAX wraps to a malloc(15) that SUCCEEDS).
  CHECK(osp_try_alloc_tagged((int64_t)UINT32_MAX + 1, OSP_MEM_RAW) == NULL);
  // [FAILURE-EXPLICIT] Check the i64 request before narrowing to size_t.
  int64_t wide[] = {(int64_t)UINT32_MAX + 9, (int64_t)1 << 40, INT64_MAX - 7};
  for (unsigned i = 0; i < sizeof wide / sizeof wide[0]; i++) {
    CHECK(osp_try_alloc_tagged(wide[i], OSP_MEM_RAW) == NULL);
    CHECK(osp_try_alloc_tagged_noinit(wide[i], OSP_MEM_RAW) == NULL);
  }
#if SIZE_MAX == UINT32_MAX
  // Pool rounding plus the header must not wrap into a tiny allocation.
  for (int64_t tail = 0; tail < 31; tail++) {
    CHECK(osp_try_alloc_tagged((int64_t)UINT32_MAX - tail, OSP_MEM_RAW) == NULL);
    CHECK(osp_try_alloc_tagged_noinit((int64_t)UINT32_MAX - tail, OSP_MEM_RAW) == NULL);
  }
#endif
  CHECK(osp_arc_malloc((size_t)-1) == NULL);
  CHECK(osp_arc_calloc((size_t)-1, 2) == NULL); // n * size overflows first
  osp_release(mk(32, OSP_MEM_RAW)); // allocator state survives OOM
}
// --- probe-miss safety (foreign pointers) ------------------------------------
// --- LIST_HDR_EXTERN: the finalizer sees the intact body, then data drops -----

// --- allocator refusal ---------------------------------------------------------
#define REFUSED_BYTES ((size_t)1u << 20) // larger than any pooled size class
// What the last guarded child wrote to stderr.
static char g_seen[256];
// A fatal guard runs in a forked child, which must end with `expected`, naming what ran out.
static void dies_naming(void (*scenario)(void), const char *message, int expected) {
  int err[2];
  char *seen = g_seen;
  int status;
  CHECK(pipe(err) == 0);
  (void)fflush(NULL);
  pid_t child = fork();
  CHECK(child >= 0);
  if (child == 0) {
    (void)dup2(err[1], STDERR_FILENO);
    scenario();
    _exit(0); // no refusal stop: the status check below fails
  }
  close(err[1]);
  ssize_t n = read(err[0], seen, sizeof g_seen - 1);
  close(err[0]);
  CHECK(n > 0);
  seen[n] = '\0';
  CHECK(strstr(seen, message) != NULL);
  CHECK(waitpid(child, &status, 0) == child);
  CHECK(WIFEXITED(status) && WEXITSTATUS(status) == expected);
}
static void exhaust_worklist(void) {
  g_refuse_realloc = 1;
  g_wl_top = g_wl_cap; // the next push has to grow
  arc_wl_push((uintptr_t)1);
}
#define ARC_FAR_BODY ((uintptr_t)3 << 30)
static void exhaust_registry(void) {
  g_refuse_calloc = 1;
  arc_insert(ARC_FAR_BODY); // no leaf there yet, so it needs a page
}
// [MEM-REFUSED-STOP] Compiled code calls these two and writes its fields with
// no branch for a refusal, so a refused block must end the run, never be NULL.
static void emitted_block_refused(void) {
  g_refuse_malloc = 1;
  (void)osp_alloc_tagged((int64_t)REFUSED_BYTES, OSP_MEM_RAW);
}
static void emitted_noinit_block_refused(void) {
  g_refuse_malloc = 1;
  (void)osp_alloc_tagged_noinit((int64_t)REFUSED_BYTES, OSP_MEM_RAW);
}
static void emitted_raw_block_refused(void) {
  g_refuse_malloc = 1;
  (void)osp_alloc((int64_t)REFUSED_BYTES);
}
static void emitted_oversized_raw_block(void) { (void)osp_alloc((int64_t)UINT32_MAX + 1); }
static void emitted_oversized_block(void) { (void)osp_alloc_tagged_noinit((int64_t)UINT32_MAX + 1, OSP_MEM_RAW); }
static void emitted_empty_string_block(void) { (void)osp_alloc_tagged(0, OSP_MEM_STRING); }
#define EMITTED_REFUSAL "osprey: allocation refused: compiled code request_bytes="
static void t_emitted_allocation_never_null(void) {
  dies_naming(emitted_block_refused, EMITTED_REFUSAL "1048576", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(emitted_noinit_block_refused, EMITTED_REFUSAL "1048576", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(emitted_raw_block_refused, EMITTED_REFUSAL "1048576", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(emitted_oversized_raw_block, EMITTED_REFUSAL "4294967296", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(emitted_oversized_block, EMITTED_REFUSAL "4294967296", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(emitted_empty_string_block, EMITTED_REFUSAL "0", OSP_HEAP_EXHAUSTED_STATUS);
}
static void t_allocator_refusal(void) {
  const size_t stride = 2 * sizeof(uintptr_t), limit = SIZE_MAX / stride;
  CHECK(arc_wl_growth_bytes(0) == 256 * sizeof(uintptr_t));
  CHECK(arc_wl_growth_bytes(limit) == limit * stride);
  CHECK(arc_wl_growth_bytes(limit + 1) == 0);
  CHECK(arc_wl_growth_bytes(limit + 2) == 0);
  CHECK(arc_wl_growth_bytes(SIZE_MAX) == 0);
  size_t live = osp_arc_live_objects();
  g_refuse_malloc = 1;
  CHECK(osp_try_alloc((int64_t)REFUSED_BYTES) == NULL);
  CHECK(osp_try_alloc_tagged((int64_t)REFUSED_BYTES, OSP_MEM_RAW) == NULL);
  CHECK(osp_try_alloc_tagged_noinit((int64_t)REFUSED_BYTES, OSP_MEM_RAW) == NULL);
  CHECK(osp_arc_malloc(REFUSED_BYTES) == NULL);
  g_refuse_malloc = 0;
  CHECK(osp_arc_live_objects() == live); // a refusal registers nothing
  void *after = mk(REFUSED_BYTES, OSP_MEM_RAW); // and the allocator still works
  CHECK(osp_arc_live_objects() == live + 1);
  osp_release(after);
  CHECK(osp_arc_live_objects() == live);
  t_emitted_allocation_never_null();
  dies_naming(exhaust_worklist, "osprey: allocation refused: release worklist request_bytes=", OSP_HEAP_EXHAUSTED_STATUS);
  dies_naming(exhaust_registry, "osprey: allocation refused: block registry request_bytes=", OSP_HEAP_EXHAUSTED_STATUS);
  CHECK(g_wl_top <= g_wl_cap && !arc_holds(ARC_FAR_BODY)); // the children changed only themselves
}
// [MEM-ARC-REGISTRY] Membership is exact: a body is one, its neighbours in the same word of
// bits are not, nor is an address inside it, and removing it leaves the others.
static void holds_only(const uintptr_t *bodies, size_t count) {
  for (size_t i = 0; i < count; ++i) {
    CHECK(arc_holds(bodies[i]) && arc_lookup_body(bodies[i]) == arc_hdr((void *)bodies[i]));
    CHECK(!arc_holds(bodies[i] + 1) && !arc_holds(bodies[i] + 4) && !arc_holds(bodies[i] - 8));
  }
}
static void t_registry_is_exact(void) {
  const uintptr_t leaf = (uintptr_t)1 << ARC_LEAF_SHIFT;
  const uintptr_t first = g_arc_window_page << ARC_LEAF_SHIFT;
  const uintptr_t past = first + ARC_WINDOW_SLOTS * leaf;
  // both ends of a leaf, both ends of the window, the leaf before it and the one after it
  const uintptr_t bodies[] = {first + leaf - 16, first + leaf, first + 16, past - 16, past + 16,
                              first - 16, past + (leaf << ARC_NODE_SHIFT) + 64};
  const size_t count = sizeof(bodies) / sizeof(bodies[0]);
  size_t held = g_present;
  CHECK(!arc_holds(0) && !arc_holds(UINTPTR_MAX) && arc_lookup_body(0) == NULL);
  for (size_t i = 0; i < count; ++i) {
    CHECK(!arc_holds(bodies[i]));
    arc_insert(bodies[i]);
    CHECK(g_present == held + i + 1);
  }
  holds_only(bodies, count);
#if UINTPTR_MAX > UINT32_MAX
  CHECK(arc_holds_far(bodies[4] | ((uintptr_t)0xb4 << 56))); // a tagged address is the same body
#endif
  for (size_t i = 0; i < count; ++i) {
    arc_remove(bodies[i]);
    CHECK(!arc_holds(bodies[i]) && g_present == held + count - i - 1);
    holds_only(bodies + i + 1, count - i - 1);
  }
}

// [MEM-ARC-REGISTRY-WINDOW] The window stays until the bodies it misses outnumber its own, then
// reaches them, and membership is exact before, at and after the move. No heap has these addresses.
#if UINTPTR_MAX > UINT32_MAX
#define ARC_DISTANT ((uintptr_t)0x2345 << 34)
static uintptr_t distant_body(size_t i) { return ARC_DISTANT + (i % 3 << ARC_LEAF_SHIFT) + 64 * i; }
static int window_reaches(uintptr_t body) { return (body >> ARC_LEAF_SHIFT) - g_arc_window_page < ARC_WINDOW_SLOTS; }
static void insert_distant(size_t from, size_t to) {
  for (size_t i = from; i < to; i++) {
    const uintptr_t body = distant_body(i);
    CHECK(!arc_holds(body) && !window_reaches(body));
    arc_insert(body);
    CHECK(arc_holds(body) && !arc_holds(body ^ ((uintptr_t)5 << 48)) && !arc_holds(body + 8));
  }
}
static void t_window_follows_the_bodies(void) {
  char *near = mk(16, OSP_MEM_RAW);
  const size_t moves_at = g_arc_window_moves_at, held = g_present, count = 2 * moves_at;
  arc_window_open((uintptr_t)near >> ARC_LEAF_SHIFT);
  g_arc_window_outside = 0;
  g_arc_window_inside = count - 1; // as many as it is going to miss before the last one
  const uintptr_t page = g_arc_window_page;
  insert_distant(0, count - 1);
  CHECK(g_arc_window_page == page);
  insert_distant(count - 1, count);
  CHECK(window_reaches(distant_body(0)) && !window_reaches((uintptr_t)near) && g_arc_window_moves_at == 2 * moves_at);
  CHECK(arc_holds((uintptr_t)near) && !arc_holds((uintptr_t)near + 8) && g_present == held + count);
  for (size_t i = 0; i < count; i++) {
    CHECK(arc_holds(distant_body(i)) && !arc_holds(distant_body(i) ^ ((uintptr_t)5 << 48)));
    arc_remove(distant_body(i));
    CHECK(!arc_holds(distant_body(i)));
  }
  osp_release(near);
}
// A window over the end of one slot of the root and the start of the next: the next one's body
// has other upper bits, and its address without them is a stranger.
static void t_window_reads_whole_addresses(void) {
  const uintptr_t next = ((uintptr_t)0x2400 << 34) + 64, body = next | ((uintptr_t)5 << 48);
  arc_insert(body);
  arc_window_open((next >> ARC_LEAF_SHIFT) - 1);
  CHECK(window_reaches(next) && !arc_holds(next) && arc_holds(body));
  arc_window_open(body >> ARC_LEAF_SHIFT);
  CHECK(window_reaches(body) && !arc_holds(next) && arc_holds(body));
  arc_remove(body);
  CHECK(!arc_holds(body));
}
#else
static void t_window_reads_whole_addresses(void) {}
static void t_window_follows_the_bodies(void) {}
#endif

// Dup and drop of an address no block has count nothing for `block`.
static void leaves_foreign_alone(uintptr_t other, char *block) {
  const size_t live = osp_arc_live_objects(), present = g_present;
  osp_retain((void *)other);
  CHECK(osp_mem_sole_owner(block, 0)); // the dup counted nothing
  osp_release((void *)other);
  CHECK(osp_mem_sole_owner(block, 0) && arc_holds((uintptr_t)block));
  CHECK(osp_arc_live_objects() == live && g_present == present);
}

// [MEM-ARC-REGISTRY] An address that differs from a live block in any bit above the table's 48
// is foreign, and dup and drop leave it alone. On 64-bit ARM the top byte is the block's tag.
static void t_registry_reads_whole_addresses(void) {
#if UINTPTR_MAX > UINT32_MAX
#if defined(__aarch64__)
  const int first_tag_bit = 56;
#else
  const int first_tag_bit = 64;
#endif
  char *block = mk(16, OSP_MEM_RAW);
  const uintptr_t body = (uintptr_t)block;
  const size_t live = osp_arc_live_objects();
  for (int bit = 48; bit < 64; bit++) {
    const uintptr_t other = body ^ ((uintptr_t)1 << bit);
    const int same = bit >= first_tag_bit;
    CHECK(arc_holds(other) == same && arc_holds_far(other) == same);
    CHECK((arc_lookup_body(other) != NULL) == same);
    if (!same) {
      leaves_foreign_alone(other, block);
    }
  }
  osp_release(block);
  CHECK(osp_arc_live_objects() == live - 1);
#endif
}

// The walk of every body names each by its whole address: the leak report reads the header
// there, and an address without its upper bits is nobody's memory.
#if UINTPTR_MAX > UINT32_MAX
#define ARC_WIDE_BODY (((uintptr_t)5 << 48) | ((uintptr_t)0x1234 << 34) | 64)
static void count_wide_body(void *body, void *seen) {
  *(int *)seen += (uintptr_t)body == ARC_WIDE_BODY;
}
static void t_registry_walk_names_whole_addresses(void) {
  const uintptr_t body = ARC_WIDE_BODY; // five-level paging hands these out
  int seen = 0;
  CHECK(g_arc_root[arc_root_slot(body)] == NULL);
  arc_insert(body);
  CHECK(arc_holds(body) && !arc_holds(body ^ ((uintptr_t)5 << 48)));
  arc_each_body(count_wide_body, &seen);
  arc_remove(body);
  CHECK(seen == 1 && !arc_holds(body));
}
#else
static void t_registry_walk_names_whole_addresses(void) {}
#endif

// [MEM-HEAP-CEILING] A heap that keeps everything ends at its ceiling, naming the limit, a
// peak within one block of it and the request it refused. One block no heap under the
// ceiling could hold is refused instead, garbage never counts against a live program,
// and dead blocks parked for reuse are handed back before the ceiling stops anything.
#define CEILING_ROOM ((size_t)1 << 20)
#define CEILING_BLOCK ((size_t)64 << 10)
#define CEILING_PARKED 12000
static void fill_past_the_ceiling(void) {
  g_heap_peak = g_arc_resident; // the ceiling starts here, so the peak does too
  g_heap_limit = g_arc_resident + CEILING_ROOM;
  for (;;) {
    (void)osp_alloc((int64_t)CEILING_BLOCK);
  }
}
static void t_heap_ceiling(void) {
  static void *parked[CEILING_PARKED];
  size_t unlimited = heap_room(0, SIZE_MAX), limit = 0, peak = 0, request = 0;
  dies_naming(fill_past_the_ceiling, "osprey: heap limit exceeded: backend=arc", OSP_HEAP_EXHAUSTED_STATUS);
  CHECK(sscanf(g_seen, "osprey: heap limit exceeded: backend=arc limit_bytes=%zu peak_bytes=%zu request_bytes=%zu",
               &limit, &peak, &request) == 3);
  CHECK(limit == g_arc_resident + CEILING_ROOM && request == CEILING_BLOCK);
  CHECK(peak <= limit && peak > limit - CEILING_BLOCK - OSP_ARC_HDR - OSP_POOL_GRAIN);
  g_heap_limit = limit;
  g_heap_peak = g_arc_resident;
  CHECK(osp_try_alloc((int64_t)(2 * limit)) == NULL && osp_arc_malloc(2 * limit) == NULL);
  for (int i = 0; i < 128; i++) {
    osp_release(mk(CEILING_BLOCK, OSP_MEM_RAW)); // eight ceilings of garbage
  }
  for (size_t width = 48; width <= 80; width += 32) { // three quarters of the room, twice over
    for (int i = 0; i < CEILING_PARKED * 48 / (int)width; i++) {
      parked[i] = mk(width, OSP_MEM_RAW);
    }
    for (int i = 0; i < CEILING_PARKED * 48 / (int)width; i++) {
      osp_release(parked[i]);
    }
  }
  CHECK(g_arc_resident <= limit && g_heap_peak <= limit);
  g_heap_limit = unlimited;
}

static void t_untracked_reclaim(void) {
  int track = g_arc_track;
  size_t live = g_live;
  g_arc_track = 0;
  void *small = mk(48, OSP_MEM_RAW);
  void *large = mk(REFUSED_BYTES, OSP_MEM_RAW);
  size_t present = g_present;
  osp_release(small);
  CHECK(g_present == present);
  osp_release(large);
  CHECK(g_present == present - 1);
  void *reused = mk(48, OSP_MEM_RAW);
  CHECK(reused == small && g_live == live);
  osp_release(reused);
  g_arc_track = track;
}

// [EFFECTS-SNAPSHOT] A fiber's inherited handler snapshot holds each handler
// environment with osp_mem_snapshot_hold and gives it back with
// osp_mem_snapshot_drop: under ARC the pair is one counted reference, so the
// environment outlives its creator's release while a snapshot holds it, is
// reclaimed on the snapshot's last drop, and an empty slot is a no-op.
static void t_snapshot_hold_drop(void) {
  void *env = mk(48, OSP_MEM_RAW);
  size_t live = g_live;
  osp_mem_snapshot_hold(env);
  CHECK(rc_of(env) == 2);
  osp_mem_snapshot_hold(env);
  CHECK(rc_of(env) == 3);
  osp_release(env);
  osp_mem_snapshot_drop(env);
  CHECK(rc_of(env) == 1 && g_live == live);
  osp_mem_snapshot_hold(NULL);
  osp_mem_snapshot_drop(NULL);
  CHECK(g_live == live);
  osp_mem_snapshot_drop(env);
  CHECK(rc_of(env) == 0 && g_live == live - 1);
}

// The list of dead blocks hands every address back once, the last one first, and
// growing it, from nothing here, loses none [GC-ARC-PERCEUS].
static void t_worklist_keeps_every_address(void) {
  uintptr_t *list = g_wl;
  size_t cap = g_wl_cap;
  g_wl = NULL;
  g_wl_cap = g_wl_top = 0;
  uint64_t seed = 41;
  size_t pushed = 0;
  // Up a little and down a little less, past several doublings, then to empty.
  for (int round = 0; round < 64; round++) {
    for (size_t i = rnd(&seed) % 600; i > 0; i--) arc_wl_push((uintptr_t)(16 * ++pushed));
    for (size_t i = rnd(&seed) % 300; i > 0 && pushed > 0; i--) CHECK(g_wl[--g_wl_top] == 16 * pushed--);
    CHECK(g_wl_top == pushed && g_wl_top <= g_wl_cap);
  }
  CHECK(g_wl_cap >= 4 * 256);
  while (pushed > 0) CHECK(g_wl[--g_wl_top] == 16 * pushed--);
  CHECK(g_wl_top == 0);
  free(g_wl);
  g_wl = list;
  g_wl_cap = cap;
}

int main(void) {
  // Precedes the first allocation: arc_arm_debug() latches once, forever.
  (void)setenv("OSPREY_ARC_DEBUG", "2", 1);
  t_registry_is_exact();
  t_alloc_and_tags(); t_alloc_sizes_oom();
  t_retain_release(); t_release_unique_collect(); t_reclaim_reuse();
  t_scribble_bypasses_pool(); t_untracked_reclaim();
  t_parked_and_rc_saturation(); t_snapshot_hold_drop();
  t_foreign_stack_static(); t_foreign_heap_null();
  t_immortal(); t_immortal_child(); t_set_layout();
  t_worklist_keeps_every_address(); t_random_drops_and_counters();
  t_mask_drop(); t_mask_bounds_and_bits();
  t_ptr_array(); t_ptr_array_ragged();
  t_list_hdr_kinds(); t_list_hdr_edges(); t_list_hdr_extern();
  t_deep_chain(); t_alloc_noinit(); t_mask_direct(); t_wide_fanout();
  t_window_follows_the_bodies(); t_window_reads_whole_addresses(); t_registry_reads_whole_addresses(); t_registry_walk_names_whole_addresses(); t_registry_churn(); t_slot_reuse(); t_diagnostic_counters(); t_reuse();
  t_allocator_refusal(); t_heap_ceiling();
  // Everything below runs LOCKED (notify is monotonic): the shim suite
  // re-exercises the whole ABI down the heap_lock mutex branch.
  t_multithreaded(); t_owned_text_lifetime(); t_shim_malloc_calloc_free();
  t_shim_realloc_grow(); t_shim_realloc_edges();
  t_shim_strdup(); t_collection_takes(); t_leak_report_fixtures();
  printf("[ok] memory_arc: %ld assertions\n", g_checks);
  return 0;
}
