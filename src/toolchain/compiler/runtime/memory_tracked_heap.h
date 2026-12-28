// The tracked heap the ARC and ownership backends share: a 16-byte header per
// block, an exact live-allocation registry, the size-classed recycling pool,
// the layout-word drop walk, leak accounting and the allocation shim the
// value-container units link through. Implements the shared half of
// [GC-ARC-PERCEUS] and [MEM-OWNERSHIP-STATIC] under the [MEM-BACKENDS] ABI
// (docs/specs/compiler/0018-MemoryManagement.md).
//
// A backend includes this once after defining:
//   OSP_HEAP_TAG            the tag its exit report prints, e.g. "arc"
//   OSP_HEAP_DEBUG_ENV      the environment variable that arms that report
//   OSP_HEAP_DROP_LAST(h)   nonzero when the drop walk's reference to the
//                           block with header `h` was its last one
// and optionally OSP_HEAP_EXIT_NOTE(), a statement the exit report runs after
// its totals line,
// and then defines osp_retain for its own transfer rules.
#ifndef OSPREY_MEMORY_TRACKED_HEAP_H
#define OSPREY_MEMORY_TRACKED_HEAP_H

#include "memory_hooks.h"
#include "memory_baton_passthrough.h"
#include "memory_calloc.h"
#include "memory_pool.h"

#ifndef __wasi__
#include <pthread.h>
#endif
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// --- header ------------------------------------------------------------------

typedef struct {
  int64_t meta;  // low 8 bits kind, upper 56 word-pointer bitmask
  int32_t rc;    // >=1 live owners; <0 immortal/persistent (skip dup/drop)
  uint32_t size; // body bytes (leak stats + realloc)
} OspArcHdr;

#define OSP_ARC_HDR ((size_t)sizeof(OspArcHdr))

// Layout-word kinds live in memory_hooks.h — the one place codegen
// (src/toolchain/crates/osprey-codegen/src/meta.rs) and every C runtime unit agree.

#define OSP_ARC_KIND(meta) ((int)((meta) & 0xFF))
#define OSP_ARC_MASK_BITS(meta) (((uint64_t)(meta)) >> 8)

static OspArcHdr *arc_hdr(void *body) {
  return (OspArcHdr *)(void *)((char *)body - OSP_ARC_HDR);
}

#include "heap_lock.h"
#include "memory_heap_limit.h"
#include "run_parent_watch.h"
#include "stack_guard.h"

#include "memory_arc_registry.h"

static size_t g_live = 0; // live objects (leak stats)
static size_t g_live_bytes = 0;
static size_t g_peak_bytes =
    0; // high-water mark of g_live_bytes (spike goldens)
static int g_debug_armed = 0;
static int g_scribble_frees = 0;
// Bytes held from the system allocator, live and parked alike [MEM-HEAP-CEILING].
// It moves only where malloc and free are called, never on the recycling path.
static size_t g_arc_resident = 0;

// Live-object accounting for the leak report [GC-ARC-PERCEUS], armed only by
// OSPREY_ARC_DEBUG (arc_arm_debug). The two counters feed arc_report_leaks
// alone, which runs only when that env registered the atexit hook — so an
// unaudited run skips two hot global RMWs on every alloc and every free
// (binarytrees churns ~16M objects: ~64M skipped). g_present is NOT gated: it
// is load-bearing for table sizing (arc_target_cap) on every run.
static int g_arc_track = 0;
// Collapses `!heap_is_mt() && !g_arc_track && !g_scribble_frees && g_debug_armed`
// into one hot-path check for arc_fast_pop.
static atomic_int g_arc_fast_alloc = 0;

// [MEM-REUSE-CHECK] Blocks the program asked for (arc_init_body), and blocks
// that in-place reuse kept for a new value (memory_arc_reuse.h). Counted under
// the same switch as the live count, and outside the functions the IR-to-Lean
// gates prove, so their emitted IR is what it was.
static size_t g_requested = 0;
static size_t g_reused = 0;

static inline void arc_live_inc(size_t bytes) {
  if (g_arc_track) {
    g_live++;
    g_live_bytes += bytes;
    if (g_live_bytes > g_peak_bytes) {
      g_peak_bytes = g_live_bytes;
    }
  }
}

static inline void arc_live_dec(size_t bytes) {
  if (g_arc_track) {
    g_live--;
    g_live_bytes -= bytes;
  }
}

// --- size-classed recycling pool ---------------------------------------------
// The free-list mechanics live in memory_pool.h (shared with the tracing GC).
// ARC's specialisation: a parked body KEEPS its registry slot (never
// tombstoned) with an rc==0 sentinel the leak report skips, so a same-size
// reuse pops the SAME address with no registry insert/remove/grow churn — the
// surrounding logic in arc_alloc_locked / arc_free_or_recycle owns that; the
// pool itself only threads the free-lists. Pooled slots count toward g_present,
// never g_live. Oversized bodies, or pushes past the retention ceiling, fall
// back to the malloc/free + registry-remove path (rare, large objects).
static OspPool g_arc_pool; // cap_bytes 0 → OSP_POOL_DEFAULT_CAP_BYTES

// --- leak accounting (OSPREY_ARC_DEBUG=1)
// --------------------------------------

// One histogram bucket per layout kind, including owned text.
#define OSP_ARC_NKINDS (OSP_MEM_STRING + 1)

// OSPREY_ARC_DEBUG=2 additionally dumps every survivor — kind, size, rc, and a
// printable preview of its first bytes. That triple is what actually identifies
// a leak: a 40-byte MASK is a list header, a 24-byte MASK a map header, a RAW
// whose preview reads as text is a runtime-minted string. Triage tool, not a
// log.
#define OSP_ARC_PREVIEW 24

static void arc_dump_object(const void *body, const OspArcHdr *h) {
  char preview[OSP_ARC_PREVIEW + 1];
  size_t n = h->size < (uint32_t)OSP_ARC_PREVIEW ? h->size : OSP_ARC_PREVIEW;
  const unsigned char *b = (const unsigned char *)body;
  for (size_t i = 0; i < n; i++) {
    preview[i] = (b[i] >= 0x20 && b[i] < 0x7f) ? (char)b[i] : '.';
  }
  preview[n] = '\0';
  fprintf(stderr, "[osp-" OSP_HEAP_TAG "]     kind %d size %u rc %d |%s|\n",
          OSP_ARC_KIND(h->meta), h->size, h->rc, preview);
}

typedef struct {
  int dump;
  size_t count[OSP_ARC_NKINDS];
  size_t bytes[OSP_ARC_NKINDS];
  // Immortals (rc<0 — the empty-list singleton and friends) are excluded from
  // the leak count on purpose: they are unreclaimable BY DESIGN, so counting
  // them would put a permanent floor under the [GC-ARC-PERCEUS] "zero leaked
  // language values" gate the differential harness reads off this line.
  size_t immortal;
} LeakCount;

static void arc_count_leak(void *body, void *env) {
  LeakCount *leaks = env;
  OspArcHdr *h = arc_hdr(body);
  int kind = OSP_ARC_KIND(h->meta);
  int k = (kind >= 0 && kind < OSP_ARC_NKINDS) ? kind : 0;
  if (h->rc == 0) {
    return; // parked on the recycling pool — resident, not leaked
  }
  if (h->rc < 0) {
    leaks->immortal++;
    return;
  }
  leaks->count[k]++;
  leaks->bytes[k] += h->size;
  if (leaks->dump) {
    arc_dump_object(body, h);
  }
}

static void arc_report_leaks(void) {
  const char *level = getenv(OSP_HEAP_DEBUG_ENV);
  LeakCount leaks = {.dump = level != NULL && level[0] >= '2'};
  heap_lock();
  arc_each_body(arc_count_leak, &leaks);
  // stderr only: stdout must stay byte-identical under [MEM-BACKENDS].
  fprintf(stderr, "[osp-" OSP_HEAP_TAG "] exit: %zu live objects, %zu KiB (+%zu immortal)\n",
          g_live - leaks.immortal, g_live_bytes / 1024, leaks.immortal);
  fprintf(stderr, "[osp-" OSP_HEAP_TAG "] peak_live_bytes=%zu\n", g_peak_bytes);
  fprintf(stderr, "[osp-" OSP_HEAP_TAG "] blocks: requested=%zu reused=%zu\n", g_requested, g_reused);
#ifdef OSP_HEAP_EXIT_NOTE
  OSP_HEAP_EXIT_NOTE();
#endif
  for (int k = 0; k < OSP_ARC_NKINDS; k++) {
    if (leaks.count[k]) {
      fprintf(stderr, "[osp-" OSP_HEAP_TAG "]   kind %d: %zu objects, %zu bytes\n", k,
              leaks.count[k], leaks.bytes[k]);
    }
  }
  heap_unlock();
}

static void arc_arm_debug(void) {
  if (!g_debug_armed) {
    g_debug_armed = 1;
    heap_limit_arm();
    const char *scribble = getenv("OSPREY_SCRIBBLE_FREES");
    g_scribble_frees = scribble && strcmp(scribble, "1") == 0;
    if (getenv(OSP_HEAP_DEBUG_ENV)) {
      g_arc_track = 1; // gate the hot-path live counters on (arc_live_inc/dec)
      (void)atexit(arc_report_leaks);
    }
    atomic_store_explicit(&g_arc_fast_alloc,
                          !g_arc_track && !g_scribble_frees && !heap_is_mt(),
                          memory_order_relaxed);
  }
}

#include "memory_arc_alloc.h"

#include "memory_arc_drop.h"

// A root drop and the recursive child walk use the backend's last-owner
// rule. Parked blocks, immortals and foreign addresses have no owner to drop.
static void tracked_drop(void *body) {
  if (!body) {
    return;
  }
  heap_lock();
  OspArcHdr *h = arc_lookup_body((uintptr_t)body);
  if (h && h->rc > 0 && OSP_HEAP_DROP_LAST(h)) {
    arc_release_zero_locked((uintptr_t)body);
  }
  heap_unlock();
}

// ARC and the persistent-container helpers use the tracked root walk.
void osp_release(void *body) { tracked_drop(body); }

// --- public ABI
// ------------------------------------------------------------------ Implements
// the [MEM-BACKENDS] C interface (docs/specs/compiler/0018-MemoryManagement.md §Custom Managers).

// Link anchor AND unconditional arming (memory_hooks.h): the leak sentinel
// must print under OSPREY_ARC_DEBUG even when the program never allocates —
// lazy arming on first alloc left an allocation-free program with no report,
// which the corpus harness cannot tell apart from a crashed exit path.
void osp_mem_boot(void) {
  osp_stack_guard_arm();
  run_parent_watch();
  heap_lock();
  arc_arm_debug();
  heap_unlock();
}

// [FAILURE-EXPLICIT] Validate the ABI's i64 size before a 32-bit size_t cast.
static void *arc_request(int64_t size, int64_t meta, int zero) {
  if (OSP_ARC_KIND(meta) == OSP_MEM_STRING && size < 1) return NULL;
  heap_lock();
  void *p = size > 0 && (uint64_t)size > OSP_ARC_MAX_BODY
      ? NULL : arc_alloc_locked(size > 0 ? (size_t)size : 0, meta, zero);
  heap_unlock();
  return p;
}

// Single-threaded recycling-pool fast path: skips lock/acquire barriers and
// arc_alloc_locked when a same-size block is already parked on g_arc_pool.
static inline void *arc_fast_pop(int64_t size, int64_t meta, int zero) {
  if (__builtin_expect(
          atomic_load_explicit(&g_arc_fast_alloc, memory_order_relaxed) &&
              (uint64_t)size - 1u < OSP_POOL_MAX_CAP,
          1)) {
    size_t cap = osp_pool_cap((size_t)size);
    void *body = osp_pool_pop(&g_arc_pool, cap);
    if (__builtin_expect(body != NULL, 1)) {
      OspArcHdr *h = arc_hdr(body);
      h->meta = meta;
      h->rc = 1;
      h->size = (uint32_t)size;
      if (zero && OSP_ARC_KIND(meta) != OSP_MEM_RAW) {
        memset(body, 0, (size_t)size);
      }
      return body;
    }
  }
  return NULL;
}

_Atomic uint8_t g_osp_has_nul_string = 0;

__attribute__((noinline))
static void *arc_alloc_string_tagged(int64_t size, int zero) {
  if (size < 1 || (uint64_t)size > UINT32_MAX) return NULL;
  osp_mark_nul_string();
  void *fast = arc_fast_pop(size, OSP_MEM_STRING, zero);
  return __builtin_expect(fast != NULL, 1) ? fast : arc_request(size, OSP_MEM_STRING, zero);
}

void *osp_try_alloc_tagged(int64_t size, int64_t meta) {
  if (__builtin_expect(OSP_ARC_KIND(meta) == OSP_MEM_STRING, 0))
    return arc_alloc_string_tagged(size, 1);
  void *fast = arc_fast_pop(size, meta, 1);
  return __builtin_expect(fast != NULL, 1) ? fast : arc_request(size, meta, 1);
}
void *osp_alloc_string(size_t size) {
  if (size < 1 || size > UINT32_MAX) return NULL;
  void *fast = arc_fast_pop((int64_t)size, OSP_MEM_STRING, 0);
  return __builtin_expect(fast != NULL, 1) ? fast : arc_request((int64_t)size, OSP_MEM_STRING, 0);
}
// [PORT-STRING-NUL-OWNERSHIP] The live allocation header owns the exact length.
int64_t osp_mem_string_length(const void *p) {
  uintptr_t addr = (uintptr_t)p;
  if (__builtin_expect(!heap_is_mt(), 1)) {
    OspArcHdr *h = arc_lookup_body(addr);
    return h && h->rc != 0 && OSP_ARC_KIND(h->meta) == OSP_MEM_STRING && h->size ? (int64_t)h->size - 1 : -1;
  }
  int held = g_lock_owned;
  if (!held) heap_lock();
  OspArcHdr *h = arc_lookup_body(addr);
  int64_t length = h && h->rc != 0 && OSP_ARC_KIND(h->meta) == OSP_MEM_STRING && h->size ? (int64_t)h->size - 1 : -1;
  if (!held) heap_unlock();
  return length;
}

// Fully-initialized-by-caller twin: skip drop-safety pre-zero (see arc_init_body).
void *osp_try_alloc_tagged_noinit(int64_t size, int64_t meta) {
  if (__builtin_expect(OSP_ARC_KIND(meta) == OSP_MEM_STRING, 0))
    return arc_alloc_string_tagged(size, 0);
  void *fast = arc_fast_pop(size, meta, 0);
  return __builtin_expect(fast != NULL, 1) ? fast : arc_request(size, meta, 0);
}

// [MEM-REFUSED-STOP] What compiled code calls: the block, or the run ends.
void *osp_alloc_tagged(int64_t size, int64_t meta) {
  return osp_alloc_for_compiled(osp_try_alloc_tagged(size, meta), size);
}
void *osp_alloc_tagged_noinit(int64_t size, int64_t meta) {
  return osp_alloc_for_compiled(osp_try_alloc_tagged_noinit(size, meta), size);
}

void *osp_try_alloc(int64_t size) { return osp_try_alloc_tagged(size, OSP_MEM_RAW); }
void *osp_alloc(int64_t size) { return osp_alloc_tagged(size, OSP_MEM_RAW); }

// Full-collection hook: nothing to do — acyclic naive RC is already complete
// (Bacon/Cheng/Rajan; TR §2.2).
void osp_collect(void) {}

// Trip the adaptive lock (memory_hooks.h): the fiber runtime calls this before
// the pthread_create that first lets a second thread reach the heap. Monotonic
// and idempotent — once shared, the heap stays locked for the process.
void osp_mem_notify_multithreaded(void) {
#ifdef __wasi__
  // No WASI threads are implemented; accepting this notification would lie.
  fputs("FATAL: WASI ARC cannot activate multiple threads\n", stderr);
  osp_invariant_stop();
#else
  atomic_store_explicit(&g_arc_fast_alloc, 0, memory_order_relaxed);
  atomic_store_explicit(&g_heap_mt, 1, memory_order_release);
#endif
}

// Immortalize a shared C-runtime singleton (memory_hooks.h): rc < 0 skips dup/drop.
void osp_mem_immortal(void *p) {
  if (!p) return;
  heap_lock();
  OspArcHdr *h = arc_lookup_body((uintptr_t)p);
  if (h) h->rc = -1;
  heap_unlock();
}

int osp_mem_sole_owner(const void *body, int64_t meta) {
  heap_lock();
  const OspArcHdr *h = arc_hdr((void *)(uintptr_t)body);
  int sole = h->rc == 1 && h->meta == meta;
  heap_unlock();
  return sole;
}

// Stamp a shim-allocated object with its layout word (memory_hooks.h).
void osp_mem_set_layout(void *p, int64_t meta) {
  if (!p) return;
  heap_lock();
  OspArcHdr *h = arc_lookup_body((uintptr_t)p);
  if (h) {
    if (OSP_ARC_KIND(meta) == OSP_MEM_STRING) osp_mark_nul_string();
    h->meta = meta;
  }
  heap_unlock();
}

// --- diagnostics (read-only snapshots; not on any hot path) ------------------
// Mirrors the tracing GC's osp_gc_live_objects/osp_gc_collections surface so
// the memory GOLDEN tests can pin exact numbers: live counts must return to a
// known baseline and the peak must never exceed a workload's stated ceiling.
// The counters are armed by OSPREY_ARC_DEBUG (osp_mem_boot / first alloc);
// unarmed they read 0 — callers must arm before allocating. [GC-ARC-PERCEUS]

size_t osp_arc_live_objects(void) {
  heap_lock();
  size_t n = g_live;
  heap_unlock();
  return n;
}

size_t osp_arc_live_bytes(void) {
  heap_lock();
  size_t n = g_live_bytes;
  heap_unlock();
  return n;
}

#ifdef OSP_TEST_MEMORY_SEAMS
#include "tests/memory_arc_test_seams.h"
#endif

// --- allocation shim for the C runtime units (osp_arc_shim.h)
// --------------------- Value-producing units (list/map/string/json) are
// recompiled with their libc allocation calls redirected here, so
// runtime-minted strings and container nodes carry headers and live in the
// registry (kind RAW until milestone M4 teaches the container ops their own
// dup/drop).

void *osp_arc_malloc(size_t size) {
  if (__builtin_expect(size <= OSP_POOL_MAX_CAP, 1)) {
    void *fast = arc_fast_pop((int64_t)size, OSP_MEM_RAW, 0);
    if (__builtin_expect(fast != NULL, 1)) {
      return fast;
    }
  }
  heap_lock();
  void *p = arc_alloc_locked(size, OSP_MEM_RAW, 1);
  heap_unlock();
  return p;
}

void *osp_arc_calloc(size_t n, size_t size) {
  return managed_calloc(n, size, osp_arc_malloc);
}

// Manual free from C runtime code is authoritative: it drops the object
// regardless of rc (the C units own their transients) and releases whatever its
// layout word says it owns, so freeing a tagged transient can never strand its
// children. Foreign pointers fall through to libc free.
void osp_arc_free(void *p) {
  if (!p) {
    return;
  }
  heap_lock();
  if (arc_holds((uintptr_t)p)) {
    // Immortals (rc < 0 — the empty-list singleton and friends) are returned
    // from many call sites by construction: "authoritative" does not extend to
    // them, or the next caller reads freed memory.
    if (arc_hdr(p)->rc > 0) {
      arc_release_zero_locked((uintptr_t)p);
    }
    heap_unlock();
    return;
  }
  heap_unlock();
  free(p);
}

void *osp_arc_realloc(void *old, size_t size) {
  if (!old) {
    return osp_arc_malloc(size);
  }
  heap_lock();
  const OspArcHdr *was = arc_lookup_body((uintptr_t)old);
  size_t oldsize = was ? was->size : 0;
  int64_t oldmeta = was ? was->meta : (int64_t)OSP_MEM_RAW;
  heap_unlock();
  if (!was) {
    return realloc(old, size); // foreign block: libc owns it
  }
  void *p = osp_arc_malloc(size);
  if (!p) {
    return NULL;
  }
  if (oldsize) {
    memcpy(p, old, oldsize < size ? oldsize : size);
  }
  // The copy ALIASES old's children, so ownership moves wholesale: the new
  // block takes the layout word, and old's is stripped to RAW before it dies —
  // otherwise its drop walk would decrement children the copy never dup'd.
  osp_mem_set_layout(p, oldmeta);
  heap_lock();
  OspArcHdr *dead = arc_lookup_body((uintptr_t)old);
  if (dead) {
    dead->meta = (int64_t)OSP_MEM_RAW;
  }
  heap_unlock();
  osp_arc_free(old);
  return p;
}

char *osp_arc_strdup(const char *s) {
  size_t len = strlen(s) + 1;
  char *p = (char *)osp_arc_malloc(len);
  if (p) {
    memcpy(p, s, len);
  }
  return p;
}

#endif
