// The managed heap's open-addressing table and the mark stack, included once by
// memory_gc.c after its globals, whose static state it shares [GC-TRACE-CONSERVATIVE].
// A word is a pointer iff it is the base of a tracked block; marking pushes
// bases and scanning a range pushes every word that names one.
#ifndef OSPREY_GC_TABLE_H
#define OSPREY_GC_TABLE_H

static inline uint32_t gc_mark_load(const OspGcMeta *m) {
  return atomic_load_explicit(&m->mark, memory_order_relaxed);
}
static inline void gc_mark_store(OspGcMeta *m, uint32_t v) {
  atomic_store_explicit(&m->mark, v, memory_order_relaxed);
}
static inline void gc_mark_release(OspGcMeta *m, uint32_t v) {
  atomic_store_explicit(&m->mark, v, memory_order_release);
}

// --- heap table --------------------------------------------------------------

static size_t gc_hash(uintptr_t base, size_t cap) {
  // base is at least 8-byte aligned; drop the dead low bits, then the full murmur3
  // finalizer. glibc hands out long runs at a few strides, and a single multiply
  // turns some of those, depending on where ASLR put the heap, into runs of adjacent
  // slots: a miss walked ~290 slots at the table's load rather than ~7.
  uint64_t h = (uint64_t)(base >> 3);
  h = (h ^ (h >> 33)) * 0xFF51AFD7ED558CCDull;
  h = (h ^ (h >> 33)) * 0xC4CEB9FE1A85EC53ull;
  return (size_t)(h ^ (h >> 33)) & (cap - 1);
}

static inline OspGcPage *gc_page_of(uintptr_t w);
static inline __attribute__((no_sanitize("address"))) OspGcMeta *gc_page_cell(
    OspGcPage *page, uintptr_t w);
static inline void gc_page_note_marked(OspGcPage *page);

// Probe the open-addressing large-block table, guarded by its own bounds (#516).
static inline OspGcMeta *gc_table_lookup(uintptr_t w) {
  if (g_tab_count == 0 || w < g_tab_lowest || w > g_tab_highest) {
    return NULL;
  }
  for (size_t i = gc_hash(w, g_cap); g_tab[i].base != 0; i = (i + 1) & (g_cap - 1)) {
    if (g_tab[i].base == w) {
      return &g_tab[i].meta;
    }
  }
  return NULL;
}

// The state of the block whose first byte is `w`: a cell of a page, or a block of
// its own in the table. NULL for every other word.
static inline OspGcMeta *gc_lookup(uintptr_t w) {
  // Most scanned words are zeros, small integers and floats. The bounds and
  // word-alignment checks turn them away before any hash or table probe (#516).
  if (w < g_lowest || w > g_highest || (w & (OSP_GC_WORD - 1)) != 0) {
    return NULL;
  }
  OspGcPage *page = gc_page_of(w);
  if (page) {
    return gc_page_cell(page, w);
  }
  return gc_table_lookup(w);
}

// Lookup for mutator queries (string length, immortal, layout, realloc) that may
// race a sibling thread's lockless TLAB publication (#516).
static inline OspGcMeta *gc_lookup_mt(uintptr_t w) {
  OspGcMeta *e = gc_lookup(w);
  if (e && heap_is_mt()) {
    atomic_thread_fence(memory_order_acquire);
  }
  return e;
}

// The smallest table that holds `count` objects under the 3/4 load ceiling.
static size_t gc_fit(size_t count) {
  size_t cap = OSP_GC_INIT_TABLE_CAP;
  while (cap * 3 <= (count + 1) * 4) {
    cap *= 2;
  }
  return cap;
}

// Place (base,size) into `tab` (no growth, no duplicates) — used by both the
// live insert path and a resize.
static void gc_place(OspGcEnt *tab, size_t cap, uintptr_t base, size_t size, uint32_t flags) {
  size_t i = gc_hash(base, cap);
  while (tab[i].base != 0) {
    i = (i + 1) & (cap - 1);
  }
  tab[i].base = base;
  tab[i].meta.size = (uint32_t)size;
  gc_mark_store(&tab[i].meta, flags);
}

// Move every tracked block into a fresh table of `cap` slots, dropping the
// collection marks. Returns 0, leaving the table as it was, when out of memory.
static int gc_resize(size_t cap) {
  OspGcEnt *tab = (OspGcEnt *)calloc(cap, sizeof(OspGcEnt));
  if (!tab) {
    return 0;
  }
  for (size_t i = 0; i < g_cap; i++) {
    if (g_tab[i].base != 0) {
      gc_place(tab, cap, g_tab[i].base, g_tab[i].meta.size, gc_mark_load(&g_tab[i].meta) & GC_PERSISTENT);
    }
  }
  free(g_tab);
  g_tab = tab;
  g_cap = cap;
  return 1;
}

// Track a fresh block under its lifetime `flags`. Returns 0 when the table
// cannot grow: the block is then untracked, and never freed.
static int gc_insert(uintptr_t base, size_t size, uint32_t flags) {
  if ((g_cap == 0 || (g_tab_count + 1) * 4 >= g_cap * 3) &&
      !gc_resize(g_cap ? g_cap * 2 : OSP_GC_INIT_TABLE_CAP)) {
    return 0;
  }
  gc_place(g_tab, g_cap, base, size, flags);
  g_tab_count++;
  g_count++;
  g_lowest = base < g_lowest ? base : g_lowest;
  g_highest = base > g_highest ? base : g_highest;
  g_tab_lowest = base < g_tab_lowest ? base : g_tab_lowest;
  g_tab_highest = base > g_tab_highest ? base : g_tab_highest;
  return 1;
}

// --- mark --------------------------------------------------------------------

static void gc_ms_push(uintptr_t w, uint32_t size) {
  if (g_ms_top == g_ms_cap) {
    size_t cap = g_ms_cap ? g_ms_cap * 2 : OSP_GC_INIT_MARK_STACK;
    OspGcMark *ms = (OspGcMark *)realloc(g_ms, cap * sizeof(OspGcMark));
    if (!ms) {
      g_ms_dropped = 1; // `w` is marked but untraced: gc_trace re-scans the marked blocks
      return;
    }
    g_ms = ms;
    g_ms_cap = cap;
  }
  g_ms[g_ms_top++] = (OspGcMark){.base = w, .size = size};
}

// Mark an entry, count it on its page (for O(1) dead-page sweep), and push it
// for tracing only when its body may hold pointers (#516).
static inline __attribute__((no_sanitize("address"))) void gc_mark_entry(
    uintptr_t w, OspGcMeta *e, OspGcPage *page) {
  uint32_t mark = gc_mark_load(e);
  if (!(mark & GC_MARKED)) {
    gc_mark_store(e, mark | GC_MARKED);
    if (page) {
      gc_page_note_marked(page);
    }
    if (!(mark & GC_LEAF)) {
      gc_ms_push(w, e->size);
    }
  }
}

// A word that may alias any object, so the scan reads it without aliasing UB.
typedef uintptr_t __attribute__((may_alias)) OspGcWord;

// Under ASan, conservative stack scanning reads redzones between locals, so
// exempt it there; off ASan, leave the attribute off so Clang inlines the
// page/mark helpers into the scan loop (#516).
#if defined(__SANITIZE_ADDRESS__)
#define OSP_GC_NO_ASAN __attribute__((no_sanitize("address")))
#elif defined(__has_feature)
#if __has_feature(address_sanitizer)
#define OSP_GC_NO_ASAN __attribute__((no_sanitize("address")))
#else
#define OSP_GC_NO_ASAN
#endif
#else
#define OSP_GC_NO_ASAN
#endif

// Treat every aligned word in [lo,hi) as a candidate pointer; mark & enqueue any
// that names a managed object, caching the last hit page so sequential pointer
// arrays skip the page hash table (#516).
OSP_GC_NO_ASAN
static void gc_scan_range_cached(uintptr_t lo, uintptr_t hi, OspGcPage **last_page_io) {
  if (g_lowest > g_highest) {
    return;
  }
  uintptr_t lo_bound = g_lowest, span = g_highest - lo_bound;
  OspGcPage *last_page = *last_page_io;
  uintptr_t last_key = (uintptr_t)last_page;
  uintptr_t p = (lo + (OSP_GC_WORD - 1)) & ~(OSP_GC_WORD - 1);
  for (; p + OSP_GC_WORD <= hi; p += OSP_GC_WORD) {
    uintptr_t w = *(const OspGcWord *)p;
    if (__builtin_expect((w - lo_bound) > span || (w & (OSP_GC_WORD - 1)) != 0, 1)) {
      continue;
    }
    uintptr_t key = w & ~(uintptr_t)0xFFFF;
    OspGcPage *page = (key == last_key) ? last_page : gc_page_of(w);
    if (page) {
      last_page = page;
      last_key = key;
      OspGcMeta *e = gc_page_cell(page, w);
      if (e) {
        gc_mark_entry(w, e, page);
      }
    } else if (g_tab_count != 0) {
      OspGcMeta *e = gc_table_lookup(w);
      if (e) {
        gc_mark_entry(w, e, NULL);
      }
    }
  }
  *last_page_io = last_page;
}

static void gc_scan_range(uintptr_t lo, uintptr_t hi) {
  OspGcPage *last_page = NULL;
  gc_scan_range_cached(lo, hi, &last_page);
}

#endif
