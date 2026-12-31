// Size-class pages of the tracing collector [MEM-BACKENDS-GC-HEAP]
// (docs/specs/compiler/0018-MemoryManagement.md), included once by memory_gc.c
// after the heap table, whose static state it shares.
//
// A block of at most OSP_GC_SMALL_MAX bytes is a cell of a page: an aligned
// 16 KiB region holding cells of one size, with each cell's size and flags in an
// array at the head of the page, outside the cells. An address finds its page
// by masking, so the trace reaches a cell's state without the heap table, and
// an allocation is a cell taken from a page rather than a libc block entered
// into that table. Larger blocks keep the table.
#ifndef OSPREY_GC_PAGES_H
#define OSPREY_GC_PAGES_H

#define OSP_GC_GRAIN ((size_t)16)        // cell sizes step by this; also the cell alignment
#define OSP_GC_SMALL_MAX ((size_t)2048)  // the largest block a page serves (#565: covers cap=256 flat lists)
#define OSP_GC_CLASSES (OSP_GC_SMALL_MAX / OSP_GC_GRAIN)
#define OSP_GC_PAGE_SET_INIT ((size_t)64)

typedef struct OspGcPage {
  uint32_t cell;   // bytes per cell
  uint32_t recip;  // ceil(2^32 / cell) for exact division-free index lookup (#516)
  uint32_t ncells; // cells the page holds
  uint32_t bump;   // cells handed out at least once; the rest were never used
  uint32_t free;   // first dead cell, as its index + 1 (0: none); a dead cell's size is the next
  uint32_t live;   // cells in use
  uint32_t finals; // cells in use that carry a finalizer
  uint32_t pinned; // a cell here is pinned
  uint32_t marked; // cells marked in the current collection (#516)
  struct OspGcPage *next; // the next page of this class with room
  uintptr_t cells;        // address of cell 0
  OspGcMeta meta[];
} OspGcPage;

static inline void gc_page_note_marked(OspGcPage *page) { page->marked++; }

static OspGcPage **g_pages = NULL; // open-addressing set of every page, keyed by address
static size_t g_pages_cap = 0;
static unsigned g_pages_shift = 0; // 64 - log2(g_pages_cap) for Fibonacci page hash (#516)
static size_t g_npages = 0;
static OspGcPage *g_room[OSP_GC_CLASSES + 1]; // per class: pages with a cell to give
static int g_pages_off = 0; // OSPREY_GC_PAGES=0: every block is a table block

// --- the page set --------------------------------------------------------------

static inline size_t gc_page_hash(uintptr_t key, unsigned shift) {
  return (size_t)(((uint64_t)(key / OSP_GC_PAGE_BYTES) * 0x9E3779B97F4A7C15ull) >> shift);
}

static unsigned gc_pages_shift_for(size_t cap) {
  unsigned shift = 64;
  for (size_t c = cap; c > 1; c >>= 1) {
    shift--;
  }
  return shift;
}

static void gc_pages_put(OspGcPage **set, size_t cap, unsigned shift, OspGcPage *page) {
  size_t i = gc_page_hash((uintptr_t)page, shift);
  while (set[i] != NULL) {
    i = (i + 1) & (cap - 1);
  }
  set[i] = page;
}

// Keep the set under half full so a miss ends after a slot or two. Returns 0,
// leaving the set as it was, when out of memory.
static int gc_pages_reserve(void) {
  if ((g_npages + 1) * 2 <= g_pages_cap) {
    return 1;
  }
  size_t cap = g_pages_cap ? g_pages_cap * 2 : OSP_GC_PAGE_SET_INIT;
  OspGcPage **set = (OspGcPage **)calloc(cap, sizeof(OspGcPage *));
  if (!set) {
    return 0;
  }
  unsigned shift = gc_pages_shift_for(cap);
  for (size_t i = 0; i < g_pages_cap; i++) {
    if (g_pages[i] != NULL) {
      gc_pages_put(set, cap, shift, g_pages[i]);
    }
  }
  free(g_pages);
  g_pages = set;
  g_pages_cap = cap;
  g_pages_shift = shift;
  return 1;
}

// Take `page` out of the set, closing the gap so every probe run stays unbroken.
static void gc_pages_remove(const OspGcPage *page) {
  size_t mask = g_pages_cap - 1;
  size_t gap = gc_page_hash((uintptr_t)page, g_pages_shift);
  while (g_pages[gap] != page) {
    gap = (gap + 1) & mask;
  }
  for (size_t j = (gap + 1) & mask; g_pages[j] != NULL; j = (j + 1) & mask) {
    size_t home = gc_page_hash((uintptr_t)g_pages[j], g_pages_shift);
    if (((j - home) & mask) >= ((j - gap) & mask)) {
      g_pages[gap] = g_pages[j];
      gap = j;
    }
  }
  g_pages[gap] = NULL;
  g_npages--;
}

// The page `w` points into, or NULL.
static inline OspGcPage *gc_page_of(uintptr_t w) {
  if (g_npages == 0) {
    return NULL;
  }
  uintptr_t key = w & OSP_GC_PAGE_MASK;
  size_t mask = g_pages_cap - 1;
  for (size_t i = gc_page_hash(key, g_pages_shift); g_pages[i] != NULL; i = (i + 1) & mask) {
    if ((uintptr_t)g_pages[i] == key) {
      return g_pages[i];
    }
  }
  return NULL;
}

// Where the state of the cell whose first byte is `w` is kept, or NULL when `w` is
// inside a cell or in the page's header. The cell may be dead or never used.
// Reads only what never changes, so sibling threads can probe safely while the
// page's owner allocates from it lock-free (#516).
static inline OspGcMeta *gc_page_state(OspGcPage *page, uintptr_t w) {
  if (w < page->cells) {
    return NULL;
  }
  uint32_t offset = (uint32_t)(w - page->cells);
  uint32_t index = (uint32_t)(((uint64_t)offset * page->recip) >> 32);
  return index >= page->ncells || index * page->cell != offset ? NULL : &page->meta[index];
}

// The same for a cell in use, and NULL for any other.
static inline OspGcMeta *gc_page_cell(OspGcPage *page, uintptr_t w) {
  OspGcMeta *meta = gc_page_state(page, w);
  return meta != NULL && (gc_mark_load(meta) & GC_USED) ? meta : NULL;
}

static inline uintptr_t gc_cell_at(const OspGcPage *page, uint32_t index) {
  return page->cells + (uintptr_t)index * page->cell;
}

// --- allocation ----------------------------------------------------------------

// Aligned storage for one page. A symbolic run keeps every block in the table,
// where the engine tracks each one as an object of its own.
//
// Pages are cut from maps of OSP_GC_PAGE_BATCH of them: one map a page cost every
// short program a dozen calls before its first line. A page nobody has written to
// takes no memory. An address sanitizer looks for pointers only in what libc
// handed out, so under it, and off POSIX, each page is a libc block.
//
// A page given back leaves its memory, not its address. To unmap it cut the map in
// two, and Linux ends a process at 65530 maps. The addresses wait in g_idle, a list
// kept in pages that were themselves given back, and are the first to be used again.
//
// The system drops memory in pages of its own. Where those are larger than ours
// (arm64 and POWER kernels with 64 KiB pages) the neighbours of a page would go with
// it, so there a page given back keeps its memory for the next use.
#define OSP_GC_PAGE_BATCH ((size_t)64)
#if !defined(_WIN32) && !defined(OSP_SYMBOLIC) && !defined(OSP_GC_ASAN) && !defined(__wasm__)
#include <sys/mman.h>
#include <unistd.h>

#define OSP_GC_IDLE_ROOM (OSP_GC_PAGE_BYTES / sizeof(void *) - 2)
typedef struct OspGcIdle {
  struct OspGcIdle *next;
  size_t count;
  OspGcPage *pages[OSP_GC_IDLE_ROOM];
} OspGcIdle;

static OspGcIdle *g_idle = NULL;
static size_t g_os_page = 0;  // bytes in a page of the system's
static uintptr_t g_uncut = 0; // the next page of the last map
static uintptr_t g_uncut_end = 0;

// A page that was given back; there has to be one.
static OspGcPage *gc_page_idle(void) {
  OspGcIdle *idle = g_idle;
  if (idle->count > 0) {
    return idle->pages[--idle->count];
  }
  g_idle = idle->next;
  return (OspGcPage *)idle;
}

static OspGcPage *gc_page_map(void) {
  if (g_idle != NULL) {
    return gc_page_idle();
  }
  if (g_uncut == g_uncut_end) {
    size_t bytes = (OSP_GC_PAGE_BATCH + 1) * OSP_GC_PAGE_BYTES;
    void *map = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (map == MAP_FAILED) {
      return NULL;
    }
    g_os_page = (size_t)sysconf(_SC_PAGESIZE);
    // The ends that alignment leaves over are address space only.
    g_uncut = ((uintptr_t)map + OSP_GC_PAGE_BYTES - 1) & OSP_GC_PAGE_MASK;
    g_uncut_end = g_uncut + OSP_GC_PAGE_BATCH * OSP_GC_PAGE_BYTES;
  }
  OspGcPage *page = (OspGcPage *)g_uncut;
  g_uncut += OSP_GC_PAGE_BYTES;
  return page;
}

static void gc_page_unmap(OspGcPage *page) {
  if (g_idle == NULL || g_idle->count == OSP_GC_IDLE_ROOM) {
    OspGcIdle *idle = (OspGcIdle *)page;
    idle->next = g_idle;
    idle->count = 0;
    g_idle = idle;
    return;
  }
  // Refused, the page keeps its memory and is still safe to use again.
  if (g_os_page <= OSP_GC_PAGE_BYTES) {
#if defined(__linux__)
    (void)madvise(page, OSP_GC_PAGE_BYTES, MADV_DONTNEED);
#else // elsewhere that is only a hint, and a fresh map in the same place is not
    (void)mmap(page, OSP_GC_PAGE_BYTES, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
#endif
  }
  g_idle->pages[g_idle->count++] = page;
}

#elif defined(OSP_SYMBOLIC)
static OspGcPage *gc_page_map(void) { return NULL; }
static void gc_page_unmap(OspGcPage *page) { (void)page; }
#elif defined(_WIN32)
static OspGcPage *gc_page_map(void) {
  return (OspGcPage *)_aligned_malloc(OSP_GC_PAGE_BYTES, OSP_GC_PAGE_BYTES);
}
static void gc_page_unmap(OspGcPage *page) { _aligned_free(page); }
#else
static OspGcPage *gc_page_map(void) {
  void *page = NULL;
  return posix_memalign(&page, OSP_GC_PAGE_BYTES, OSP_GC_PAGE_BYTES) == 0 ? (OspGcPage *)page : NULL;
}
static void gc_page_unmap(OspGcPage *page) { free(page); }
#endif

// Pages that a collection emptied. The heap grows back by the same amount before
// the next collection, so they wait here for it: to give them back meant a map, an
// unmap and sixteen page faults for each of them at every collection.
static OspGcPage *g_spare = NULL;
static size_t g_nspare = 0;

static OspGcPage *gc_page_get(void) {
  OspGcPage *page = g_spare;
  if (page == NULL) {
    return gc_page_map();
  }
  g_spare = page->next;
  g_nspare--;
  return page;
}

// Keep an emptied page while the heap may still need it, else give it back.
static void gc_page_drop(OspGcPage *page, size_t wanted) {
  if (g_nspare >= wanted) {
    gc_page_unmap(page);
    return;
  }
  page->next = g_spare;
  g_spare = page;
  g_nspare++;
}

// A fresh page of `cell`-byte cells, entered in the set. The header and the
// state array come first, then the cells from the next aligned address.
static OspGcPage *gc_page_new(size_t cell) {
  OspGcPage *page = gc_pages_reserve() ? gc_page_get() : NULL;
  if (!page) {
    return NULL;
  }
  uintptr_t start = (uintptr_t)page;
  size_t count = (OSP_GC_PAGE_BYTES - sizeof(OspGcPage)) / (cell + sizeof(OspGcMeta));
  uintptr_t cells = (start + sizeof(OspGcPage) + count * sizeof(OspGcMeta) + OSP_GC_GRAIN - 1) & ~(OSP_GC_GRAIN - 1);
  count -= cells + count * cell > start + OSP_GC_PAGE_BYTES; // the alignment took at most one cell
  *page = (OspGcPage){
      .cell = (uint32_t)cell,
      .recip = (uint32_t)(((1ULL << 32) + cell - 1) / cell),
      .ncells = (uint32_t)count,
      .cells = cells,
  };
  memset(page->meta, 0, count * sizeof(OspGcMeta));
  gc_pages_put(g_pages, g_pages_cap, g_pages_shift, page);
  g_npages++;
  g_lowest = start < g_lowest ? start : g_lowest;
  g_highest = start + OSP_GC_PAGE_BYTES > g_highest ? start + OSP_GC_PAGE_BYTES : g_highest;
  return page;
}

// Pop one cell from `page` (bump first for virgin pages, then dead free list),
// detaching it from `*slot` once full. Uses relaxed stores on a single-threaded
// heap and release stores once multithreaded (#516).
static inline __attribute__((always_inline)) void *gc_page_take_in(
    OspGcPage *page, size_t size, uint32_t flags, OspGcPage **slot,
    OspGcPage *next_if_full, bool mt) {
  uint32_t index;
  if (__builtin_expect(page->bump < page->ncells, 1)) {
    index = page->bump++;
    if (__builtin_expect(index + 1 == page->ncells && !page->free, 0)) {
      *slot = next_if_full;
    }
  } else {
    uint32_t f = page->free;
    index = f - 1;
    f = page->meta[index].size;
    page->free = f;
    if (__builtin_expect(!f, 0)) {
      *slot = next_if_full;
    }
  }
  OspGcMeta *meta = &page->meta[index];
  meta->size = (uint32_t)size;
  if (mt) {
    gc_mark_release(meta, flags | GC_USED);
  } else {
    gc_mark_store(meta, flags | GC_USED);
  }
  page->live++;
  if (__builtin_expect((flags & GC_FINAL) != 0, 0)) {
    page->finals++;
  }
  uintptr_t cell = gc_cell_at(page, index);
  return (void *)cell;
}

static inline void *gc_page_take(OspGcPage *page, size_t size, uint32_t flags,
                                 OspGcPage **slot, OspGcPage *next_if_full) {
  return gc_page_take_in(page, size, flags, slot, next_if_full, heap_is_mt() != 0);
}

// A cell for `size` bytes under `flags`, preferring the caller's TLAB page if it
// still has cells, or NULL when no page can be had.
static void *gc_page_alloc(OspGcPage **local_slot, size_t size, uint32_t flags) {
  if (local_slot && *local_slot) {
    return gc_page_take(*local_slot, size, flags, local_slot, NULL);
  }
  size_t bucket = size ? (size + OSP_GC_GRAIN - 1) / OSP_GC_GRAIN : 1;
  OspGcPage *page = g_room[bucket];
  if (!page) {
    page = gc_page_new(bucket * OSP_GC_GRAIN);
    if (!page) {
      return NULL;
    }
    g_room[bucket] = page;
  }
  return gc_page_take(page, size, flags, &g_room[bucket], page->next);
}

// --- collection ----------------------------------------------------------------

// Pinned cells are roots of every collection, like pinned table blocks.
static void gc_pages_scan_pinned(void) {
  for (size_t i = 0; i < g_pages_cap; i++) {
    OspGcPage *page = g_pages[i];
    for (uint32_t c = 0; page && page->pinned && c < page->bump; c++) {
      if ((gc_mark_load(&page->meta[c]) & (GC_USED | GC_PINNED)) == (GC_USED | GC_PINNED)) {
        gc_mark_entry(gc_cell_at(page, c), &page->meta[c], page);
      }
    }
  }
}

// Scan every marked cell again [GC-TRACE-CONSERVATIVE]: see gc_rescan_marked.
static void gc_pages_rescan_marked(void) {
  for (size_t i = 0; i < g_pages_cap; i++) {
    const OspGcPage *page = g_pages[i];
    for (uint32_t c = 0; page && c < page->bump; c++) {
      if ((gc_mark_load(&page->meta[c]) & (GC_USED | GC_MARKED | GC_LEAF)) == (GC_USED | GC_MARKED)) {
        gc_scan_range(gc_cell_at(page, c), gc_cell_at(page, c) + page->meta[c].size);
      }
    }
  }
}

// Run the finalizer of every dying cell that carries one, before any cell is
// reused: a finalizer may ask the collector about a block that outlives it.
static void gc_pages_finalize_dead(void) {
  for (size_t i = 0; i < g_pages_cap; i++) {
    OspGcPage *page = g_pages[i];
    for (uint32_t c = 0; page && page->finals && c < page->bump; c++) {
      uint32_t mark = gc_mark_load(&page->meta[c]);
      if ((mark & (GC_USED | GC_FINAL | GC_MARKED)) == (GC_USED | GC_FINAL)) {
        uintptr_t cell = gc_cell_at(page, c);
        gc_finalize_block(mark, (void *)cell);
      }
    }
  }
}

// Unmark the survivors and thread every other cell onto the page's dead list,
// lowest address first. Accumulates counters in locals (#516).
static void gc_page_sweep(OspGcPage *page) {
  uint32_t dead = 0, live = 0, finals = 0;
  size_t bytes = 0;
  for (uint32_t c = page->bump; c-- > 0;) {
    OspGcMeta *meta = &page->meta[c];
    uint32_t mark = gc_mark_load(meta);
    if (mark & GC_MARKED) {
      gc_mark_store(meta, mark & ~GC_MARKED);
      live++;
      finals += (mark & GC_FINAL) != 0;
      bytes += meta->size;
      continue;
    }
    meta->size = dead;
    gc_mark_store(meta, 0);
    dead = c + 1;
  }
  page->free = dead;
  page->live = live;
  page->finals = finals;
  g_count += live;
  g_bytes += bytes;
}

// Sweep every page: pages with zero marked cells drop in O(1) without walking
// their cells (#516); surviving pages with room go back under their class. Then
// re-arm the budget, now that `held` bytes are down to g_bytes, and keep the
// emptied pages it will use. The pages kept are the first ones met, so the walk
// strides over the set: pages met slot by slot are neighbours in it, go back into
// neighbouring slots, and a probe then passes a hundred of them [MEM-BACKENDS-GC-HEAP].
#define OSP_GC_SET_STRIDE ((size_t)0x9E3779B1u) // odd, so it meets every slot once
static void gc_pages_sweep(size_t leaves, size_t held) {
  OspGcPage *empty = NULL;
  memset(g_room, 0, sizeof g_room);
  for (size_t i = 0; i < g_pages_cap; i++) {
    OspGcPage *page = g_pages[(i * OSP_GC_SET_STRIDE) & (g_pages_cap - 1)];
    if (!page) {
      continue;
    }
    if (page->marked == 0) {
      page->next = empty;
      empty = page;
      continue;
    }
    page->marked = 0;
    gc_page_sweep(page);
    if (page->free || page->bump < page->ncells) {
      OspGcPage **list = &g_room[page->cell / OSP_GC_GRAIN];
      page->next = *list;
      *list = page;
    }
  }
  gc_budget_rearm(leaves, held);
  size_t wanted = (g_thresh - g_bytes) / OSP_GC_PAGE_BYTES;
  while (g_nspare > wanted) {
    gc_page_unmap(gc_page_get());
  }
  while (empty) {
    OspGcPage *next = empty->next;
    gc_pages_remove(empty);
    gc_page_drop(empty, wanted);
    empty = next;
  }
}

#endif
