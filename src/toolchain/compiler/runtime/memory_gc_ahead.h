// The look at a word that may name a managed block, in two steps, included once
// by memory_gc_table.h [GC-TRACE-CONSERVATIVE].
//
// Tracing a big heap waits for memory far more than it computes: the head of a
// page, the state of a cell and the cell itself are each somewhere else. So a word
// asks for the head of its page and waits in one queue while others do the same,
// then asks for the state of its cell and waits in the next. What it asked for has
// come by the time it is looked at. The order in which blocks are marked changes,
// the set of marked blocks does not.
#ifndef OSPREY_GC_AHEAD_H
#define OSPREY_GC_AHEAD_H

#define OSP_GC_AHEAD ((size_t)16) // how many wait at each step; a power of two
#define OSP_GC_FETCH(address) __builtin_prefetch((const void *)(address))

typedef struct {
  uintptr_t word;
  OspGcMeta *state;
  OspGcPage *page;
} OspGcFound;

// Caller holds g_lock. A zero word is an empty place.
static uintptr_t g_ahead_words[OSP_GC_AHEAD];
static OspGcFound g_ahead_cells[OSP_GC_AHEAD];
static size_t g_ahead_word = 0;
static size_t g_ahead_cell = 0;

static inline __attribute__((no_sanitize("address"))) void gc_queue_cell(OspGcFound next) {
  OspGcFound due = g_ahead_cells[g_ahead_cell];
  g_ahead_cells[g_ahead_cell] = next;
  g_ahead_cell = (g_ahead_cell + 1) % OSP_GC_AHEAD;
  if (due.state != NULL && (gc_mark_load(due.state) & GC_USED)) {
    gc_mark_entry(due.word, due.state, due.page);
  }
}

// Find the state of the block that `w` names, if it names one.
static inline void gc_find_word(uintptr_t w) {
  OspGcPage *page = gc_page_of(w);
  if (page != NULL) {
    OspGcMeta *state = gc_page_state(page, w);
    if (state != NULL) {
      OSP_GC_FETCH(state);
      gc_queue_cell((OspGcFound){.word = w, .state = state, .page = page});
    }
    return;
  }
  OspGcMeta *state = g_tab_count != 0 ? gc_table_lookup(w) : NULL;
  if (state != NULL) {
    gc_mark_entry(w, state, NULL);
  }
}

static inline void gc_queue_word(uintptr_t w) {
  OSP_GC_FETCH(w & OSP_GC_PAGE_MASK);
  uintptr_t due = g_ahead_words[g_ahead_word];
  g_ahead_words[g_ahead_word] = w;
  g_ahead_word = (g_ahead_word + 1) % OSP_GC_AHEAD;
  if (due != 0) {
    gc_find_word(due);
  }
}

// Look at every word that still waits, so that nothing is left in the queues.
static void gc_settle_words(void) {
  for (size_t i = 0; i < OSP_GC_AHEAD; i++) {
    uintptr_t due = g_ahead_words[i];
    g_ahead_words[i] = 0;
    if (due != 0) {
      gc_find_word(due);
    }
  }
  for (size_t i = 0; i < OSP_GC_AHEAD; i++) {
    gc_queue_cell((OspGcFound){0});
  }
}

#endif
