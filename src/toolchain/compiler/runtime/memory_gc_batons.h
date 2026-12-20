// The public face of baton threads and scanned blocks [MEM-EFFECT-BATON],
// included once by memory_gc.c after its safepoint, whose static state it
// shares. A registered thread parks with the lowest live address of its stack
// so a collection scans exactly what it may still read; a scanned block is a
// malloc'd region traced as roots until it is freed.
#ifndef OSPREY_GC_BATONS_H
#define OSPREY_GC_BATONS_H

// --- per-thread lockless TLAB helpers (#516) ---------------------------------

static void gc_tlab_flush(OspGcBaton *self) {
  if (!self) {
    return;
  }
  g_bytes += self->tlab_limit - self->tlab_rem;
  g_count += atomic_exchange_explicit(&self->tlab_count, 0, memory_order_relaxed);
  g_tlab_reserved -= self->tlab_limit;
  self->tlab_limit = 0;
  self->tlab_rem = 0;
}

static void gc_flush_all_batons(void) {
  gc_tlab_flush(&g_main_baton);
  memset(g_main_baton.room, 0, sizeof g_main_baton.room);
  for (OspGcBaton *b = g_batons; b; b = b->next) {
    gc_tlab_flush(b);
    memset(b->room, 0, sizeof b->room);
  }
}

// Byte slice granted to one baton under g_lock, bounded by both the collection
// trigger and the process heap ceiling so TLABs never bypass either.
static size_t gc_tlab_grant(void) {
  if (g_off || g_pages_off) {
    return 0;
  }
  size_t slice = OSP_GC_TLAB_SLICE;
#ifndef OSP_SYMBOLIC
  size_t used = g_bytes + g_tlab_reserved;
  size_t ceil_room = used < g_heap_limit ? g_heap_limit - used : 0;
  if (ceil_room < slice) {
    slice = ceil_room;
  }
#endif
  size_t pressure = g_bytes + g_scanned_since;
  size_t trigger = g_thresh > g_retry_at ? g_thresh : g_retry_at;
  size_t gc_room = pressure < trigger ? trigger - pressure : 0;
  return gc_room < slice ? gc_room : slice;
}

static void gc_tlab_refill(OspGcBaton *self, size_t size) {
  if (!self) {
    return;
  }
  size_t bucket = size ? (size + OSP_GC_GRAIN - 1) / OSP_GC_GRAIN : 1;
  if (!self->room[bucket] && g_room[bucket]) {
    OspGcPage *page = g_room[bucket];
    g_room[bucket] = page->next;
    page->next = NULL;
    self->room[bucket] = page;
  }
  size_t grant = gc_tlab_grant();
  self->tlab_limit = grant;
  self->tlab_rem = grant;
  g_tlab_reserved += grant;
}

static void gc_tlab_return(OspGcBaton *self) {
  gc_tlab_flush(self);
  for (size_t b = 1; b <= OSP_GC_CLASSES; b++) {
    OspGcPage *page = self->room[b];
    if (page) {
      page->next = g_room[b];
      g_room[b] = page;
      self->room[b] = NULL;
    }
  }
}

_Static_assert(OSP_GC_GRAIN == 16, "TLAB bucket shift assumes 16-byte grain");

__attribute__((noinline)) static void *gc_alloc_slow(size_t size, uint32_t flags) {
  heap_lock();
  OspGcBaton *self = gc_my_baton();
  gc_tlab_flush(self);
  void *p = gc_managed_alloc(size, flags);
  if (p && size <= OSP_GC_SMALL_MAX && !g_pages_off) {
    gc_tlab_refill(gc_my_baton(), size);
  }
  heap_unlock();
  return p;
}

static inline __attribute__((always_inline)) void *gc_tlab_take_or_slow(
    OspGcBaton *self, size_t size, uint32_t flags, bool mt) {
  size_t bucket = ((size - 1) >> 4) + 1;
  OspGcPage *page = self->room[bucket];
  size_t rem = self->tlab_rem;
  if (__builtin_expect(page != NULL && size <= rem, 1)) {
    self->tlab_rem = rem - size;
    size_t count = atomic_load_explicit(&self->tlab_count, memory_order_relaxed);
    atomic_store_explicit(&self->tlab_count, count + 1, memory_order_relaxed);
    return gc_page_take_in(page, size, flags, &self->room[bucket], NULL, mt);
  }
  return gc_alloc_slow(size, flags);
}

// Multithreaded TLAB path: out of line so the single-threaded fast path stays a
// pure leaf function with no TLS call or stack-frame push/pop (#516).
__attribute__((noinline)) static void *gc_alloc_mt(size_t size, uint32_t flags) {
  OspGcBaton *self = g_self_baton;
  if (__builtin_expect(self != NULL && !gc_wanted(), 1)) {
    return gc_tlab_take_or_slow(self, size, flags, true);
  }
  return gc_alloc_slow(size, flags);
}

static inline __attribute__((always_inline)) void *gc_alloc(size_t size, uint32_t flags) {
  if (__builtin_expect((size - 1) < OSP_GC_SMALL_MAX, 1)) {
    if (__builtin_expect(heap_is_mt() != 0, 0)) {
      return gc_alloc_mt(size, flags);
    }
    return gc_tlab_take_or_slow(&g_main_baton, size, flags, false);
  }
  return gc_alloc_slow(size, flags);
}

void *osp_mem_scanned_alloc(size_t size) {
  OspGcScanned *s = (OspGcScanned *)malloc(sizeof(OspGcScanned) + size);
  if (s == NULL) {
    return NULL;
  }
  memset(s, 0, sizeof(OspGcScanned) + size);
  s->size = size;
  heap_lock();
  g_scanned_since += size;
  s->next = g_scanned;
  if (g_scanned) {
    g_scanned->prev = s;
  }
  g_scanned = s;
  heap_unlock();
  return s + 1;
}

void osp_mem_scanned_free(void *block) {
  if (block == NULL) {
    return;
  }
  OspGcScanned *s = (OspGcScanned *)block - 1;
  heap_lock();
  if (s->prev) {
    s->prev->next = s->next;
  } else {
    g_scanned = s->next;
  }
  if (s->next) {
    s->next->prev = s->prev;
  }
  heap_unlock();
  free(s);
}

void *osp_mem_scanned_realloc(void *block, size_t size) {
  void *grown = osp_mem_scanned_alloc(size);
  if (grown != NULL && block != NULL) {
    size_t old = ((OspGcScanned *)block - 1)->size;
    memcpy(grown, block, old < size ? old : size);
    osp_mem_scanned_free(block);
  }
  return grown;
}

// The host fixes the initial thread before any body thread can allocate first.
void osp_mem_baton_prepare(void) {
  heap_lock();
  if (!g_init) {
    gc_init_main();
  }
  heap_unlock();
}

void osp_mem_baton_thread_enter(void) {
#if defined(__APPLE__) || defined(_WIN32) || (defined(__linux__) && defined(__GLIBC__))
  OspGcBaton *self = (OspGcBaton *)calloc(1, sizeof(OspGcBaton));
  if (self == NULL) {
    return; // Unregistered: its first allocation disables collection, which is safe.
  }
#ifndef OSP_SYMBOLIC
  self->base = gc_stack_base();
#endif
  heap_lock();
  self->next = g_batons;
  g_batons = self;
  g_self_baton = self;
  heap_unlock();
#endif
  // Elsewhere its stack bounds can't be read, so it stays unregistered: its first
  // allocation turns collection off, which is safe.
}

void osp_mem_baton_thread_exit(void) {
  OspGcBaton *self = g_self_baton;
  if (self == NULL || self == &g_main_baton) {
    return;
  }
  heap_lock();
  gc_tlab_return(self);
  for (OspGcBaton **link = &g_batons; *link; link = &(*link)->next) {
    if (*link == self) {
      *link = self->next;
      break;
    }
  }
  g_self_baton = NULL;
  gc_wake_safepoint();
  heap_unlock();
  free(self);
}

void osp_mem_baton_park(const void *lowest) {
  heap_lock();
  OspGcBaton *self = gc_my_baton();
  if (self != NULL) {
    gc_tlab_flush(self);
    self->parked_at = (uintptr_t)lowest;
  }
  gc_wake_safepoint();
  heap_unlock();
}

void osp_mem_baton_unpark(void) {
  heap_lock();
  OspGcBaton *self = gc_my_baton();
  if (self != NULL) {
    self->parked_at = 0;
  }
  heap_unlock();
}

#endif
