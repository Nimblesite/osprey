// [GC-ARC-PERCEUS] Scenarios for the consuming list inserts —
// osprey_list_append_take and osprey_list_prepend_take — that every backend
// must hold (docs/specs/compiler/0018-MemoryManagement.md): the extended list
// comes back with every element readable, a source another owner keeps (a
// drop() view, a retained original) is copied and never written, a list of
// another element kind is re-stamped by a copy, and NULL and the immortal
// empty singleton are accepted and left alone
// [BUILTIN-LIST-APPEND] [BUILTIN-LIST-PREPEND] [MEM-BACKENDS-ELEMENTS]. Each
// scenario releases what it creates. The including suite defines g_checks and
// runs the scenarios through g_take_scenarios, holding its own live count to
// baseline around them.
#ifndef OSPREY_LIST_TAKE_TESTS_H
#define OSPREY_LIST_TAKE_TESTS_H

#include "collection_runtime.h"
#include "memory_hooks.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern long g_checks;
// The backend's untagged allocation (defined by memory_arc.c / memory_gc.c).
void *osp_alloc(int64_t size);
#define CHECK(c)                                                                \
  do {                                                                         \
    g_checks++;                                                                \
    assert(c);                                                                 \
  } while (0)

// Empty and one, then either side of every structural boundary of the 32-way
// trie: the tail (31/32/33), the first tree level (63/64/65) and the second
// (1024/1025, and 1056/1057, where the full tail chunk finds no room).
static const int64_t TAKE_SIZES[] = {0, 1, 31, 32, 33, 63, 64, 65, 1024, 1025, 1056, 1057};
#define TAKE_SIZE_COUNT ((int)(sizeof(TAKE_SIZES) / sizeof(TAKE_SIZES[0])))
#define TAKE_APPEND_MARK (-1000000LL)
#define TAKE_PREPEND_MARK (-2000000LL)
// Long enough that a drop() view can start inside the first tree level, at the
// tail boundary, inside the tail, on the last element and past the end.
#define TAKE_VIEW_LENGTH 40

// One managed int block holding `number`, its only reference the caller's.
static inline int *managed_int(int number) {
  int *value = osp_alloc(sizeof(*value));
  CHECK(value != NULL);
  *value = number;
  return value;
}

static inline int64_t word_of(const void *block) {
  return (int64_t)(uintptr_t)block;
}

// The int a managed element word points to.
static inline int as_int(int64_t word) {
  int value;
  memcpy(&value, (const void *)(uintptr_t)word, sizeof value);
  return value;
}

// A managed element holding `number`, or the scalar `number` itself.
static inline int64_t element_word(int managed, int number) {
  return managed ? word_of(managed_int(number)) : number;
}

// `n` scalars through the consuming inserts: element `i` is `i` when appended
// and `n - 1 - i` when prepended.
static inline OspreyList *taken_scalars(int prepend, int64_t n) {
  OspreyList *list = osprey_list_empty();
  for (int64_t i = 0; i < n; i++) {
    list = prepend ? osprey_list_prepend_take(list, i, 0)
                   : osprey_list_append_take(list, i, 0);
  }
  return list;
}

static inline int64_t scalar_at(int prepend, int64_t n, int64_t i) {
  return prepend ? n - 1 - i : i;
}

// The whole list reads back as its builder's model, as a scalar list, with
// every index outside it refused.
static inline void check_scalars(OspreyList *list, int prepend, int64_t n) {
  CHECK(osprey_list_length(list) == n && osprey_list_elem_managed(list) == 0);
  for (int64_t i = 0; i < n; i++) {
    CHECK(osprey_list_get(list, i) == scalar_at(prepend, n, i));
  }
  CHECK(osprey_list_get(list, -1) == 0 && osprey_list_get(list, n) == 0);
  CHECK(osprey_list_in_bounds(list, -1) == 0 && osprey_list_in_bounds(list, n) == 0);
  CHECK(osprey_list_in_bounds(list, 0) == (n > 0));
}

// `side` 0 appends the append mark to `list`, 1 prepends the prepend mark.
static inline OspreyList *marked(OspreyList *list, int side) {
  return side ? osprey_list_prepend_take(list, TAKE_PREPEND_MARK, 0)
              : osprey_list_append_take(list, TAKE_APPEND_MARK, 0);
}

// `taken` holds the source's elements from `k` on and the mark on its side.
static inline void check_marked(OspreyList *taken, int prepend, int side, int64_t n, int64_t k) {
  int64_t visible = n - k;
  CHECK(osprey_list_length(taken) == visible + 1);
  CHECK(osprey_list_get(taken, side ? 0 : visible) ==
        (side ? TAKE_PREPEND_MARK : TAKE_APPEND_MARK));
  for (int64_t i = 0; i < visible; i++) {
    CHECK(osprey_list_get(taken, side ? i + 1 : i) == scalar_at(prepend, n, k + i));
  }
}

// [GC-ARC-PERCEUS] [BUILTIN-LIST-APPEND] [BUILTIN-LIST-PREPEND] A source
// another owner keeps is never written: with a second reference held, each
// insert hands back a copy carrying every element plus its own, at every size
// and on both sides, and the source reads back unchanged after both.
static void t_take_copies_a_kept_source(void) {
  for (int s = 0; s < TAKE_SIZE_COUNT; s++) {
    int64_t n = TAKE_SIZES[s];
    for (int prepend = 0; prepend < 2; prepend++) {
      OspreyList *source = taken_scalars(prepend, n);
      for (int side = 0; side < 2; side++) {
        osp_retain(source);
        OspreyList *taken = marked(source, side);
        CHECK(taken != source);
        check_marked(taken, prepend, side, n, 0);
        check_scalars(source, prepend, n);
        osp_release(taken);
      }
      osp_release(source);
    }
  }
}

// Both inserts into the view of `source` from `k` copy it; `source` is unchanged.
static void check_view_copies(OspreyList *source, OspreyList *empty, int prepend, int64_t k) {
  OspreyList *view = osprey_list_drop(source, k);
  CHECK(view != source && osprey_list_length(view) == TAKE_VIEW_LENGTH - k);
  CHECK((view == empty) == (k == TAKE_VIEW_LENGTH));
  for (int side = 0; side < 2; side++) {
    OspreyList *taken = marked(osprey_list_drop(source, k), side);
    CHECK(taken != source && taken != empty);
    check_marked(taken, prepend, side, TAKE_VIEW_LENGTH, k);
    osp_release(taken);
  }
  osp_release(view);
  check_scalars(source, prepend, TAKE_VIEW_LENGTH);
}

// [GC-ARC-PERCEUS] drop() is an O(1) view sharing the source's chunks, so an
// insert into it may only copy: the copy shows the source's elements from `k`
// plus the mark, and the source is unchanged — for views starting in the
// tree, at the tail boundary, inside the tail, on the last element and past
// the end (the empty singleton).
static void t_take_copies_a_drop_view(void) {
  static const int64_t DROPS[] = {1, 8, 32, 39, TAKE_VIEW_LENGTH};
  OspreyList *empty = osprey_list_empty();
  for (int prepend = 0; prepend < 2; prepend++) {
    OspreyList *source = taken_scalars(prepend, TAKE_VIEW_LENGTH);
    for (size_t d = 0; d < sizeof(DROPS) / sizeof(DROPS[0]); d++) {
      check_view_copies(source, empty, prepend, DROPS[d]);
    }
    osp_release(source);
  }
}

// The copy `longer` holds `managed` behind `second` and every scalar in order.
static void check_rekinded(OspreyList *longer, int *second, int *managed) {
  CHECK(osprey_list_elem_managed(longer) == 1 && osprey_list_length(longer) == 35);
  CHECK(osprey_list_get(longer, 0) == word_of(second) && as_int(osprey_list_get(longer, 0)) == 8);
  CHECK(osprey_list_get(longer, 34) == word_of(managed));
  CHECK(as_int(osprey_list_get(longer, 34)) == 7);
  for (int64_t i = 0; i < 33; i++) {
    CHECK(osprey_list_get(longer, i + 1) == i);
  }
}

// [MEM-BACKENDS-ELEMENTS] [GC-ARC-PERCEUS] An insert of the other element kind
// re-stamps the list by copying it: the source keeps its kind and elements,
// the copy owns the managed elements it was given, and an insert of that kind
// extends the copy's line.
static void t_take_rekinds_by_copy(void) {
  OspreyList *scalars = taken_scalars(0, 33);
  osp_retain(scalars);
  int *managed = managed_int(7), *second = managed_int(8);
  OspreyList *mixed = osprey_list_append_take(scalars, word_of(managed), 1);
  CHECK(mixed != scalars && osprey_list_elem_managed(mixed) == 1);
  CHECK(osprey_list_elem_managed(scalars) == 0 && osprey_list_get(mixed, 33) == word_of(managed));
  OspreyList *longer = osprey_list_prepend_take(mixed, word_of(second), 1);
  check_rekinded(longer, second, managed);
  check_scalars(scalars, 0, 33);
  osp_release(longer);
  check_scalars(scalars, 0, 33);
  osp_release(scalars);
}

// `grown` is `list` with `late` in front; `wider` extends a view of it by `last`.
static void check_managed_line(OspreyList *grown, int *late, int *last, int n, int view_from) {
  CHECK(osprey_list_get(grown, 0) == word_of(late) && as_int(osprey_list_get(grown, 0)) == -1);
  CHECK(osprey_list_length(grown) == n + 1);
  for (int i = 0; i < n; i++) {
    CHECK(as_int(osprey_list_get(grown, i + 1)) == i);
  }
  OspreyList *wider = osprey_list_append_take(osprey_list_drop(grown, view_from), word_of(last), 1);
  CHECK(osprey_list_length(wider) == n - view_from + 2);
  CHECK(as_int(osprey_list_get(wider, n - view_from + 1)) == -2 && *last == -2);
  for (int i = 0; i <= n - view_from; i++) {
    CHECK(osprey_list_get(wider, i) == osprey_list_get(grown, view_from + i));
  }
  CHECK(as_int(osprey_list_get(grown, 0)) == -1 && osprey_list_length(grown) == n + 1);
  osp_release(wider);
}

// [MEM-BACKENDS-ELEMENTS] [GC-ARC-PERCEUS] A list of managed elements keeps
// every pointer it is given readable at its index, through an insert on the
// other side and through a copy of a shared view.
static void t_take_managed_elements(void) {
  enum { N = 70, VIEW_FROM = 65 };
  int *elements[N];
  OspreyList *list = osprey_list_empty();
  for (int i = 0; i < N; i++) {
    elements[i] = managed_int(i);
    list = osprey_list_append_take(list, word_of(elements[i]), 1);
  }
  CHECK(osprey_list_elem_managed(list) == 1 && osprey_list_length(list) == N);
  for (int i = 0; i < N; i++) {
    CHECK(as_int(osprey_list_get(list, i)) == i && *elements[i] == i);
  }
  int *late = managed_int(-1), *last = managed_int(-2);
  OspreyList *grown = osprey_list_prepend_take(list, word_of(late), 1);
  check_managed_line(grown, late, last, N, VIEW_FROM);
  osp_release(grown);
}

// Four one-element lists, one per source (NULL, the singleton) and side, of
// the given element kind, each holding its own element and nothing else.
static void check_bare_sources(OspreyList *empty, int managed) {
  const int64_t words[4] = {element_word(managed, 11), element_word(managed, 12),
                            element_word(managed, 13), element_word(managed, 14)};
  OspreyList *lists[4] = {osprey_list_append_take(NULL, words[0], managed),
                          osprey_list_prepend_take(NULL, words[1], managed),
                          osprey_list_append_take(empty, words[2], managed),
                          osprey_list_prepend_take(empty, words[3], managed)};
  CHECK(lists[0] != lists[1] && lists[2] != lists[3] && lists[0] != lists[2]);
  for (int i = 0; i < 4; i++) {
    CHECK(lists[i] != NULL && lists[i] != empty);
    CHECK(osprey_list_length(lists[i]) == 1 && osprey_list_get(lists[i], 0) == words[i]);
    CHECK(osprey_list_elem_managed(lists[i]) == managed && osprey_list_get(lists[i], 1) == 0);
  }
  CHECK(osprey_list_drop(lists[0], 1) == empty && osprey_list_drop(lists[0], 9) == empty);
  CHECK(osprey_list_drop(lists[1], 0) == lists[1]); // an alias: one more reference
  for (int i = 0; i < 4; i++) {
    osp_release(lists[i]);
  }
  osp_release(lists[1]);
}

// [GC-ARC-PERCEUS] NULL and the immortal empty singleton are the two sources
// without a header of their own: each insert builds a one-element list of the
// given kind from either, the singleton keeps its identity, length and
// refusal of every index, and dropping past either end answers the singleton.
static void t_take_null_and_the_singleton(void) {
  OspreyList *empty = osprey_list_empty();
  for (int managed = 0; managed < 2; managed++) {
    check_bare_sources(empty, managed);
    CHECK(osprey_list_empty() == empty && osprey_list_length(empty) == 0);
    CHECK(osprey_list_in_bounds(empty, 0) == 0 && osprey_list_get(empty, 0) == 0);
    CHECK(osprey_list_elem_managed(empty) == 0);
    CHECK(osprey_list_drop(empty, 0) == empty && osprey_list_drop(empty, 7) == empty);
    CHECK(osprey_list_drop(NULL, 0) == NULL && osprey_list_drop(NULL, 7) == NULL);
    CHECK(osprey_list_length(NULL) == 0 && osprey_list_elem_managed(NULL) == 0);
    CHECK(osprey_list_in_bounds(NULL, 0) == 0 && osprey_list_get(NULL, 0) == 0);
  }
}

// [PORT-STRING-NUL-OWNERSHIP] Non-string addresses (NULL, literals, data/stack,
// out-of-span pointers, non-STRING heap allocations) and unrepresentable sizes
// answer -1 / NULL under both ARC and GC.
static inline void check_non_string_refusals(int release_allocs) {
  static char data_segment[] = "data";
  int on_stack = 0;
  CHECK(osp_mem_string_length(NULL) == -1 && osp_mem_string_length("") == -1);
  CHECK(osp_mem_string_length("borrowed") == -1 && osp_mem_string_length(data_segment) == -1);
  CHECK(osp_mem_string_length(&on_stack) == -1 && on_stack == 0);
  CHECK(osp_mem_string_length((const void *)(uintptr_t)1) == -1);
  CHECK(osp_mem_string_length((const void *)(uintptr_t)UINTPTR_MAX) == -1);
  void *raw = osp_alloc(24), *masked = osp_alloc_tagged(24, OSP_MEM_LAYOUT(OSP_MEM_WORD(0)));
  CHECK(raw != NULL && masked != NULL);
  CHECK(osp_mem_string_length(raw) == -1 && osp_mem_string_length(masked) == -1);
  CHECK(osp_try_alloc_tagged(0, OSP_MEM_STRING) == NULL);
  CHECK(osp_try_alloc_tagged(-1, OSP_MEM_STRING) == NULL);
  CHECK(osp_try_alloc_tagged((int64_t)UINT32_MAX + 1, OSP_MEM_STRING) == NULL);
  if (release_allocs) {
    osp_release(raw);
    osp_release(masked);
  }
}

// [GC-ARC-PERCEUS] A list grown past several chunks from a kept source shares
// that source's tree at first, so no chunk may be moved into a shared node:
// the source reads back unchanged while the grown list holds both runs.
static void t_take_growth_spares_a_shared_tree(void) {
  enum { MORE = 100 };
  for (int s = 1; s < TAKE_SIZE_COUNT; s++) {
    int64_t n = TAKE_SIZES[s];
    OspreyList *source = taken_scalars(0, n);
    osp_retain(source);
    OspreyList *grown = source;
    for (int64_t i = n; i < n + MORE; i++) grown = osprey_list_append_take(grown, i, 0);
    CHECK(grown != source);
    check_scalars(source, 0, n);
    check_scalars(grown, 0, n + MORE);
    osp_release(grown);
    check_scalars(source, 0, n);
    osp_release(source);
  }
}

static inline OspreyList *loop_insert(int prepend, OspreyList *list, int64_t v, int managed,
                                      OspreyList **made) {
  return prepend ? osprey_list_prepend_take_owned(list, v, managed, made)
                 : osprey_list_append_take_owned(list, v, managed, made);
}

// [BUILTIN-LIST-APPEND] [BUILTIN-LIST-PREPEND] What a loop that alone holds its
// accumulator runs: the first insert copies a source another owner keeps, each
// later one extends the list the last one made, and a new element kind copies.
static void check_loop_inserts(int prepend, int64_t n) {
  enum { MORE = 100 };
  OspreyList *source = taken_scalars(prepend, n), *made = NULL;
  osp_retain(source);
  OspreyList *grown = source;
  int copies = 0;
  for (int64_t i = n; i < n + MORE; i++) {
    OspreyList *next = loop_insert(prepend, grown, i, 0, &made);
    copies += next != grown;
    CHECK(made == next && next != source);
    grown = next;
  }
  CHECK(copies <= MORE / OSPREY_LIST_BRANCH + 2); // the source, and one for each new chunk
  check_scalars(source, prepend, n);
  check_scalars(grown, prepend, n + MORE);
  int *managed = managed_int(5);
  grown = loop_insert(prepend, grown, word_of(managed), 1, &made);
  CHECK(made == grown && osprey_list_elem_managed(grown) == 1);
  CHECK(osprey_list_length(grown) == n + MORE + 1);
  CHECK(osprey_list_get(grown, prepend ? 0 : n + MORE) == word_of(managed));
  CHECK(osprey_list_get(grown, prepend ? 1 : n + MORE - 1) == n + MORE - 1);
  osp_release(grown);
  check_scalars(source, prepend, n);
  osp_release(source);
}

static void t_loop_inserts_spare_the_source(void) {
  for (int s = 0; s < TAKE_SIZE_COUNT; s++) {
    check_loop_inserts(0, TAKE_SIZES[s]);
    check_loop_inserts(1, TAKE_SIZES[s]);
  }
  OspreyList *made = NULL, *from_null = osprey_list_append_take_owned(NULL, 9, 0, &made);
  CHECK(made == from_null && osprey_list_length(from_null) == 1 && osprey_list_get(from_null, 0) == 9);
  osp_release(from_null);
}

#include "list_flat_tests.h"

// Every scenario above, in order.
static void (*const g_take_scenarios[])(void) = {
    t_take_copies_a_kept_source, t_take_copies_a_drop_view,     t_take_rekinds_by_copy,
    t_take_managed_elements,    t_take_null_and_the_singleton,
    t_take_growth_spares_a_shared_tree, t_loop_inserts_spare_the_source,
    t_flat_append_cursor_and_sharers,
};
#define TAKE_SCENARIO_COUNT ((int)(sizeof(g_take_scenarios) / sizeof(g_take_scenarios[0])))

#endif // OSPREY_LIST_TAKE_TESTS_H
