// [GC-ARC-PERCEUS] The consuming list inserts under the ARC backend, the one
// whose compiled programs call them (docs/specs/compiler/0018-MemoryManagement.md):
// the backend-neutral scenarios of list_take_tests.h, the live count held to
// its baseline around each, then the cases only a reference count can pose —
// a list nothing else holds is extended in place (Perceus TR §2.4 reuse) at
// every trie boundary, a stale slot a trimmed view leaves is released exactly
// once, osp_mem_sole_owner gates every in-place write, the immortal empty
// list is never written or counted, and the live set returns to its baseline
// after every scenario. list_runtime.c is built behind osp_arc_shim.h here,
// as the arc archive builds it, so every header and chunk carries the header
// these assertions read. The registry-span, parked and refused reads of
// osp_mem_string_length are covered here too [PORT-STRING-NUL-OWNERSHIP].
#include "list_take_tests.h"

size_t osp_arc_live_objects(void);

long g_checks = 0;

#ifdef OSP_TEST_POISONED_FREES
#include <sanitizer/asan_interface.h>
// OSPREY_SCRIBBLE_FREES (set in main) hands every released block back to
// libc, so AddressSanitizer poisons it: a block read after its release fails.
#define FREED(block) CHECK(__asan_address_is_poisoned(block))
#define HELD(block) CHECK(!__asan_address_is_poisoned(block))
#else
#define FREED(block) ((void)(block))
#define HELD(block) ((void)(block))
#endif

// The header memory_arc.c puts at body-16: { int64 meta; int32 rc; uint32 size }.
static inline int32_t rc_of(const void *body) {
  int32_t v;
  memcpy(&v, (const char *)body - 8, sizeof v);
  return v;
}
static inline int64_t meta_of(const void *body) {
  int64_t v;
  memcpy(&v, (const char *)body - 16, sizeof v);
  return v;
}

// `n` sole-owner inserts of scalars: every header comes back with one owner,
// and the count of those that copied is returned.
static int count_copies(int prepend, int64_t n) {
  OspreyList *list = osprey_list_empty();
  int copies = 0;
  for (int64_t i = 0; i < n; i++) {
    OspreyList *next = prepend ? osprey_list_prepend_take(list, i, 0)
                               : osprey_list_append_take(list, i, 0);
    copies += next != list;
    CHECK(rc_of(next) == 1 && osp_mem_sole_owner(next, meta_of(next)));
    list = next;
  }
  check_scalars(list, prepend, n);
  CHECK(list != osprey_list_empty() && rc_of(osprey_list_empty()) < 0);
  osp_release(list);
  FREED(list);
  return copies;
}

// [GC-ARC-PERCEUS] Reuse (Perceus TR §2.4): a list nothing else holds is
// extended in place and the same header comes back, its count still one. A
// prepend copies once for each 32-element chunk; an append only to start the
// list, to start its tree (33 and 65 elements) and to grow it a level (1,057).
static void t_take_extends_a_sole_owner_in_place(void) {
  for (int s = 1; s < TAKE_SIZE_COUNT; s++) {
    int64_t n = TAKE_SIZES[s];
    for (int prepend = 0; prepend < 2; prepend++) {
      size_t base = osp_arc_live_objects();
      int settled = prepend ? 1 + (int)((n - 1) / OSPREY_LIST_BRANCH)
                            : 1 + (n > 32) + (n > 64) + (n > 1056);
      CHECK(count_copies(prepend, n) == settled);
      CHECK(osp_arc_live_objects() == base);
    }
  }
}

// A released block is parked on the pool with no owner (or, under ASan, handed
// back to libc): either way it is nobody's to rewrite.
static void check_parked_block_is_nobody_s(int64_t meta) {
  void *block = osp_alloc_tagged(32, OSP_MEM_RAW);
  CHECK(osp_mem_sole_owner(block, OSP_MEM_RAW) == 1 && osp_mem_sole_owner(block, meta) == 0);
  osp_release(block);
#ifdef OSP_TEST_POISONED_FREES
  FREED(block);
#else
  CHECK(rc_of(block) == 0 && osp_mem_sole_owner(block, OSP_MEM_RAW) == 0);
#endif
}

// The header alone is not enough: a chunk a view shares forces a copy too.
static void check_shared_chunk_copies(OspreyList *list, int64_t meta) {
  OspreyList *view = osprey_list_drop(list, 1);
  CHECK(rc_of(view) == 1 && osp_mem_sole_owner(view, meta) == 1);
  OspreyList *from_view = osprey_list_prepend_take(view, -1, 0);
  CHECK(from_view != view && osprey_list_length(from_view) == 6);
  CHECK(osprey_list_get(from_view, 0) == -1 && osprey_list_get(from_view, 1) == 1);
  check_scalars(list, 0, 6);
  osp_release(from_view);
}

// A second owner closes the gate and the insert copies; the release that
// follows hands the list back its single owner, and the gate reopens.
static void check_second_owner_copies(OspreyList *list, int64_t meta) {
  osp_retain(list);
  CHECK(osp_mem_sole_owner(list, meta) == 0 && rc_of(list) == 2);
  OspreyList *shared = osprey_list_append_take(list, 6, 0);
  CHECK(shared != list && rc_of(list) == 1 && osp_mem_sole_owner(list, meta) == 1);
  CHECK(osprey_list_length(list) == 6 && osprey_list_get(list, 5) == 5);
  check_scalars(shared, 0, 7);
  osp_release(shared);
}

// [GC-ARC-PERCEUS] osp_mem_sole_owner is the gate on every in-place write:
// true only for a live block of that very layout with exactly one owner —
// false for another layout word, a second owner, an immortal or a parked
// block — and the insert follows it, on the header and on a chunk alike.
static void t_sole_owner_gates_the_in_place_write(void) {
  size_t base = osp_arc_live_objects();
  OspreyList *list = taken_scalars(0, 5), *empty = osprey_list_empty();
  int64_t meta = meta_of(list);
  CHECK(osp_mem_sole_owner(list, meta) == 1 && osp_mem_sole_owner(empty, meta_of(empty)) == 0);
  CHECK(osp_mem_sole_owner(list, OSP_MEM_RAW) == 0);
  CHECK(osp_mem_sole_owner(list, OSP_MEM_STRING) == 0);
  OspreyList *grown = osprey_list_append_take(list, 5, 0);
  CHECK(grown == list && osp_mem_sole_owner(list, meta) == 1 && osprey_list_length(list) == 6);
  check_second_owner_copies(list, meta);
  check_shared_chunk_copies(list, meta);
  check_parked_block_is_nobody_s(meta);
  osp_release(list);
  CHECK(osp_arc_live_objects() == base);
}

// A managed list of `n` elements, each holding one extra reference of ours.
static OspreyList *probed_list(int prepend, int n, int **elements) {
  OspreyList *list = osprey_list_empty();
  for (int i = 0; i < n; i++) {
    elements[i] = managed_int(i);
    osp_retain(elements[i]); // the probe: one reference of ours beside the list's
    list = prepend ? osprey_list_prepend_take(list, word_of(elements[i]), 1)
                   : osprey_list_append_take(list, word_of(elements[i]), 1);
  }
  return list;
}

// The view holds the chunks alone: the insert lands in place over `stale`,
// which loses exactly the list's reference, and nothing else moves.
static void check_stale_slot(OspreyList *grown, int prepend, int n, int k, int stale,
                             int *const *elements, int *late) {
  CHECK(osprey_list_length(grown) == n - k + 1 && osprey_list_get(grown, 0) == word_of(late));
  CHECK(rc_of(late) == 1 && rc_of(elements[stale]) == 1);
  HELD(elements[stale]);
  for (int i = 0; i < n; i++) {
    CHECK(i == stale || rc_of(elements[i]) == 2);
  }
  for (int64_t i = 1; i <= n - k; i++) {
    int64_t source = k - 1 + i;
    CHECK(osprey_list_get(grown, i) == word_of(elements[prepend ? n - 1 - source : source]));
  }
}

// The source is gone and the view keeps every chunk: each element still counts
// the list's reference beside ours, and the view's header is its own alone.
static void check_view_alone(OspreyList *view, int *const *elements, size_t base, int n) {
  CHECK(rc_of(view) == 1 && osp_arc_live_objects() > base + n);
  for (int i = 0; i < n; i++) {
    CHECK(rc_of(elements[i]) == 2);
  }
}

// The view's death released each element exactly once: ours is the one left.
static void release_probes(int **elements, int n, int *late) {
  for (int i = 0; i < n; i++) {
    CHECK(rc_of(elements[i]) == 1);
    HELD(elements[i]);
    osp_release(elements[i]);
  }
  FREED(late);
}

// [GC-ARC-PERCEUS] A trimmed view holds its chunks alone once its source is
// gone, so the insert lands in place over a stale element — one the source
// showed and the view dropped. That element is released exactly once: the
// extra reference kept here survives it, every other element keeps its count,
// the view grows by one on the insert's side, and the view's death leaves the
// elements alone. The tail a drop() view starts in and the front chunk a
// prepend-built view keeps both qualify.
static void t_take_releases_a_stale_slot_once(void) {
  for (int prepend = 0; prepend < 2; prepend++) {
    size_t base = osp_arc_live_objects();
    enum { N = 40, TAIL_VIEW = 35, FRONT_VIEW = 3 };
    int64_t k = prepend ? FRONT_VIEW : TAIL_VIEW, stale = prepend ? N - k : k - 1;
    int *elements[N], *late = managed_int(-1);
    OspreyList *list = probed_list(prepend, N, elements);
    OspreyList *view = osprey_list_drop(list, k);
    CHECK(view != list && rc_of(view) == 1 && osprey_list_length(view) == N - k);
    osp_release(list);
    check_view_alone(view, elements, base, N);
    OspreyList *grown = osprey_list_prepend_take(view, word_of(late), 1);
    CHECK(grown == view);
    check_stale_slot(grown, prepend, N, k, (int)stale, elements, late);
    osp_release(grown);
    release_probes(elements, N, late);
    CHECK(osp_arc_live_objects() == base);
  }
}

// One list built from the singleton: the singleton keeps its count, identity,
// length and element kind through the insert, a drop back onto it and a
// retain/release pair, and the list built is a sole owner of the given kind.
static void check_built_from_singleton(OspreyList *empty, int32_t immortal, int managed) {
  int64_t word = element_word(managed, 11);
  OspreyList *appended = osprey_list_append_take(empty, word, managed);
  CHECK(appended != empty && rc_of(empty) == immortal && rc_of(appended) == 1);
  CHECK(osprey_list_length(empty) == 0 && osprey_list_length(appended) == 1);
  CHECK(osprey_list_get(appended, 0) == word && osprey_list_elem_managed(appended) == managed);
  CHECK(osprey_list_drop(appended, 1) == empty && rc_of(empty) == immortal);
  osp_retain(empty);
  osp_release(empty);
  osp_release(empty);
  CHECK(rc_of(empty) == immortal && osprey_list_empty() == empty);
  CHECK(osprey_list_get(empty, 0) == 0 && osprey_list_in_bounds(empty, 0) == 0);
  CHECK(osprey_list_length(empty) == 0 && osprey_list_elem_managed(empty) == 0);
  osp_release(appended);
}

// [GC-ARC-PERCEUS] The empty list singleton is immortal (rc < 0): no insert,
// drop, retain or release through it changes its count, its contents or its
// identity, and the lists built from it are ordinary sole owners.
static void t_take_leaves_the_immortal_singleton_alone(void) {
  size_t base = osp_arc_live_objects();
  OspreyList *empty = osprey_list_empty();
  int32_t immortal = rc_of(empty);
  CHECK(immortal < 0 && osprey_list_length(empty) == 0);
  CHECK(osp_mem_sole_owner(empty, meta_of(empty)) == 0);
  for (int managed = 0; managed < 2; managed++) {
    check_built_from_singleton(empty, immortal, managed);
  }
  CHECK(rc_of(empty) == immortal && osp_arc_live_objects() == base);
}

// [PORT-STRING-NUL-OWNERSHIP] No live STRING allocation owns NULL, a literal,
// an address below the lowest or above the highest body ever registered, a
// block of another kind or an interior pointer: each answers -1.
static void t_string_length_refuses_what_is_no_string(void) {
  check_non_string_refusals(1);
  char *text = osp_alloc_tagged(10, OSP_MEM_STRING);
  CHECK(text != NULL);
  memcpy(text, "head\0tail", 10);
  CHECK(osp_mem_string_length(text) == 9); // the owned length, not strlen
  CHECK(osp_mem_string_length(text + 1) == -1 && osp_mem_string_length(text + 9) == -1);
  osp_release(text);
}

// [PORT-STRING-NUL-OWNERSHIP] A live STRING answers its exact byte length —
// the empty string, a long one — and a size no header could hold is refused
// outright rather than returned untracked.
static void t_string_length_is_the_owned_length(void) {
  size_t base = osp_arc_live_objects();
  char *empty = osp_alloc_tagged(1, OSP_MEM_STRING);
  CHECK(empty != NULL);
  *empty = 0;
  CHECK(osp_mem_string_length(empty) == 0);
  CHECK(osp_try_alloc_tagged(0, OSP_MEM_STRING) == NULL);
  CHECK(osp_try_alloc_tagged(-1, OSP_MEM_STRING) == NULL);
  CHECK(osp_try_alloc_tagged((int64_t)UINT32_MAX + 1, OSP_MEM_STRING) == NULL);
  enum { LONG = (1 << 20) + 1 };
  char *long_text = osp_alloc_tagged(LONG, OSP_MEM_STRING);
  CHECK(long_text != NULL);
  memset(long_text, 'x', LONG);
  long_text[LONG - 1] = 0;
  CHECK(osp_mem_string_length(long_text) == LONG - 1 && osp_arc_live_objects() == base + 2);
  osp_release(empty);
  osp_release(long_text);
  CHECK(osp_arc_live_objects() == base);
}

// A retained string keeps its length until its last release; a re-stamped one
// follows its layout word and its bytes are untouched by either.
static void check_count_follows_references(char *text) {
  memcpy(text, "head\0tail", 10);
  osp_retain(text);
  CHECK(rc_of(text) == 2 && osp_mem_string_length(text) == 9);
  osp_release(text);
  CHECK(rc_of(text) == 1 && osp_mem_string_length(text) == 9);
  osp_mem_set_layout(text, OSP_MEM_RAW);
  CHECK(osp_mem_string_length(text) == -1);
  osp_mem_set_layout(text, OSP_MEM_STRING);
  CHECK(osp_mem_string_length(text) == 9 && memcmp(text, "head\0tail", 10) == 0);
}

extern void *volatile g_forever;
void *volatile g_forever;

// An immortal string is never retired; a retired one is no String whether
// parked on the pool or handed back to libc, and the next string of its size
// class answers for itself.
static void check_immortal_and_retired(void) {
  char *forever = osp_alloc_tagged(6, OSP_MEM_STRING);
  char *retired = osp_alloc_tagged(6, OSP_MEM_STRING), *again = osp_alloc_tagged(6, OSP_MEM_STRING);
  CHECK(forever != NULL && retired != NULL && again != NULL);
  memcpy(forever, "never", 6);
  osp_mem_immortal(forever);
  g_forever = forever; // so that a leak checker sees who still has it
  CHECK(rc_of(forever) == -1 && osp_mem_string_length(forever) == 5);
  osp_release(forever);
  memcpy(retired, "gone!", 6);
  CHECK(osp_mem_string_length(retired) == 5);
  osp_release(retired);
  CHECK(osp_mem_string_length(retired) == -1 && osp_mem_string_length(forever) == 5);
  FREED(retired);
  memcpy(again, "back!", 6);
  CHECK(osp_mem_string_length(again) == 5);
  osp_release(again);
}

// [PORT-STRING-NUL-OWNERSHIP] The count follows the block: a retained string
// keeps its length until its last release, a re-stamped one follows its layout
// word, an immortal is never retired, and a retired string is no String
// whether parked on the pool or handed back.
static void t_string_length_follows_the_block(void) {
  size_t base = osp_arc_live_objects();
  char *text = osp_alloc_tagged(10, OSP_MEM_STRING);
  CHECK(text != NULL);
  check_count_follows_references(text);
  check_immortal_and_retired();
  osp_release(text);
  CHECK(osp_arc_live_objects() == base + 1); // the immortal stays, by design
}

// [MEM-OWNERSHIP-STATIC-SHARING] Lent views and stack-backed `view_into` keep
// zero extra references, refuse in-place `_take` reuse, and pair cleanly with
// single-call `osprey_list_try_get`.
static void t_views_and_try_get_under_arc(void) {
  size_t base = osp_arc_live_objects();
  OspreyList *list = osprey_list_empty();
  for (int64_t i = 39; i >= 0; i--) list = osprey_list_prepend_take(list, i, 0);
  CHECK(osprey_list_view(NULL, 0) == osprey_list_empty());
  CHECK(osprey_list_view(list, 100) == osprey_list_empty());
  OspreyList *lent = osprey_list_view(list, 3);
  int64_t out = -1;
  CHECK(osprey_list_length(lent) == 37 && osprey_list_try_get(lent, 0, &out) == 1 && out == 3);
  CHECK(osprey_list_try_get(lent, -1, &out) == 0 && osprey_list_try_get(lent, 37, &out) == 0);
  OspreyList *grown = osprey_list_append_take(lent, 99, 0);
  CHECK(grown != lent && osprey_list_length(grown) == 38);
  osp_release(grown);
  int64_t storage[7];
  OspreyList *dst = (OspreyList *)(void *)storage;
  CHECK(osprey_list_length(osprey_list_view_into(dst, NULL, 0)) == 0);
  CHECK(osprey_list_length(osprey_list_view_into(dst, list, 100)) == 0);
  OspreyList *cur = osprey_list_view_into(dst, list, -1);
  for (int64_t i = 0; i < 40; i++) {
    CHECK(osprey_list_try_get(cur, 0, &out) == 1 && out == i);
    cur = osprey_list_view_into(dst, cur, 1);
  }
  CHECK(osprey_list_length(cur) == 0);
  osp_release(list);
  CHECK(osp_arc_live_objects() == base);
}

// The cases only a reference count can pose; each holds its own baseline.
// A packed view owns its bytes even after the file result is released.
// A consuming insert must never treat those bytes as a writable trie.
static void t_take_packed_bytes(void) {
  size_t base = osp_arc_live_objects();
  unsigned char *data;
  OspreyList *list = osprey_list_byte_buffer(65, &data);
  for (int i = 0; i < 65; i++) data[i] = (unsigned char)i;
  OspreyList *tail = osprey_list_drop(list, 32);
  OspreyList *front = osprey_list_drop(list, 1);
  osp_release(list);
  CHECK(osprey_list_get(tail, 32) == 64);
  OspreyList *a = osprey_list_append_take(tail, 256, 0);
  OspreyList *b = osprey_list_prepend_take(front, -1, 0);
  CHECK(osprey_list_get(a, 33) == 256);
  CHECK(osprey_list_get(b, 0) == -1);
  for (int i = 0; i < 33; i++) CHECK(osprey_list_get(a, i) == 32 + i);
  for (int i = 1; i <= 64; i++) CHECK(osprey_list_get(b, i) == i);
  osp_release(a);
  osp_release(b);
  CHECK(osp_arc_live_objects() == base);
}

// [BUILTIN-LIST-SLICE] (#511) `n` managed ints in order, built at one end.
static OspreyList *managed_line(int prepend, int n) {
  OspreyList *list = osprey_list_empty();
  for (int i = 0; i < n; i++) {
    list = prepend ? osprey_list_prepend_take(list, element_word(1, n - 1 - i), 1)
                   : osprey_list_append_take(list, element_word(1, i), 1);
  }
  return list;
}

// The slice [a, b) reads its source's own blocks, then grows at both ends past
// a chunk boundary as its only owner; the source still reads 0..n-1.
static void check_managed_slice(OspreyList *list, int n, int a, int b) {
  OspreyList *cut = osprey_list_slice(list, a, b);
  int length = b > a ? b - a : 0;
  CHECK(osprey_list_length(cut) == length && (length == 0 || osprey_list_elem_managed(cut) == 1));
  for (int i = 0; i < length; i++) CHECK(osprey_list_get(cut, i) == osprey_list_get(list, a + i));
  for (int i = 0; i < TAKE_VIEW_LENGTH; i++) {
    cut = osprey_list_append_take(cut, element_word(1, -1 - i), 1);
    cut = osprey_list_prepend_take(cut, element_word(1, -1 - i), 1);
  }
  CHECK(osprey_list_length(cut) == length + 2 * TAKE_VIEW_LENGTH);
  for (int i = 0; i < TAKE_VIEW_LENGTH; i++) {
    CHECK(as_int(osprey_list_get(cut, i)) == i - TAKE_VIEW_LENGTH);
    CHECK(as_int(osprey_list_get(cut, TAKE_VIEW_LENGTH + length + i)) == -1 - i);
  }
  for (int i = 0; i < length; i++) CHECK(as_int(osprey_list_get(cut, TAKE_VIEW_LENGTH + i)) == a + i);
  osp_release(cut);
  for (int i = 0; i < n; i++) CHECK(as_int(osprey_list_get(list, i)) == i);
}

// A slice keeps its elements alive after its source is released, and releasing
// it returns every block: nothing leaks and nothing is released twice.
static void check_slice_outlives_source(int prepend, int n, int a, int b) {
  size_t base = osp_arc_live_objects();
  OspreyList *list = managed_line(prepend, n);
  OspreyList *cut = osprey_list_slice(list, a, b);
  osp_release(list);
  for (int i = a; i < b; i++) CHECK(as_int(osprey_list_get(cut, i - a)) == i);
  osp_release(cut);
  CHECK(osp_arc_live_objects() == base);
}

static void t_slices_of_managed_elements(void) {
  static const int sizes[] = {5, 33, 70, 1057};
  for (int prepend = 0; prepend < 2; prepend++) {
    for (size_t k = 0; k < sizeof(sizes) / sizeof(sizes[0]); k++) {
      int n = sizes[k];
      const int cuts[] = {0, 1, 2, 31, 32, 33, 64, n - 33, n - 2, n - 1, n};
      size_t base = osp_arc_live_objects();
      OspreyList *list = managed_line(prepend, n);
      for (size_t i = 0; i < sizeof(cuts) / sizeof(cuts[0]); i++) {
        for (size_t j = 0; j < sizeof(cuts) / sizeof(cuts[0]); j++) {
          int a = cuts[i] < 0 ? 0 : (cuts[i] > n ? n : cuts[i]);
          int b = cuts[j] < 0 ? 0 : (cuts[j] > n ? n : cuts[j]);
          check_managed_slice(list, n, a, b);
          check_slice_outlives_source(prepend, n < 70 ? n : 70, a < 70 ? a : 70, b < 70 ? b : 70);
        }
      }
      osp_release(list);
      CHECK(osp_arc_live_objects() == base);
    }
  }
}

static void run_arc_only_scenarios(void) {
  t_take_packed_bytes();
  t_slices_of_managed_elements();
  t_take_extends_a_sole_owner_in_place();
  t_sole_owner_gates_the_in_place_write();
  t_take_releases_a_stale_slot_once();
  t_take_leaves_the_immortal_singleton_alone();
  t_views_and_try_get_under_arc();
  t_string_length_refuses_what_is_no_string();
  t_string_length_is_the_owned_length();
  t_string_length_follows_the_block();
}

enum { HEAP_EXHAUSTED_STATUS = 71, RESERVE_CEILING_BYTES = 1 << 20 };
#include "memory_ceiling_test.h"

// [MEM-HEAP-CEILING] An optional flat buffer that cannot fit leaves a usable empty list.
static void check_declined_flat_reserve(void) {
  OspreyList *empty = osprey_list_empty();
  size_t live = osp_arc_live_objects();
  OspreyListAppendCursor cursor = {0};
  OspreyList *list = osprey_list_flat_reserve(RESERVE_CEILING_BYTES / sizeof(int64_t), &cursor);
  CHECK(list == empty && cursor.owner == NULL && cursor.slots == NULL);
  CHECK(cursor.len == 0 && cursor.cap == 0 && osp_arc_live_objects() == live);
  OspreyList *made = NULL;
  list = osprey_list_append_take_owned_cursor(list, 17, &made, &cursor);
  CHECK(osprey_list_length(list) == 1 && osprey_list_get(list, 0) == 17);
  osp_release(list);
  CHECK(osp_arc_live_objects() == live);
}

int main(int argc, char **argv) {
  // Before the first allocation: arc_arm_debug latches the counters once, forever.
  (void)setenv("OSPREY_ARC_DEBUG", "1", 1);
#ifdef OSP_TEST_POISONED_FREES
  (void)setenv("OSPREY_SCRIBBLE_FREES", "1", 1);
#endif
  osp_mem_boot();
  if (argc == 3 && strcmp(argv[1], "--ceiling") == 0 && strcmp(argv[2], "reserve") == 0) {
    puts("filling");
    check_declined_flat_reserve();
    puts("survived");
    return 0;
  }
  const CeilingCase reserve = {"1", "reserve", 0};
  check_ceiling_case_for(argv[0], "", "arc", RESERVE_CEILING_BYTES, 0, 0, &reserve);
  (void)osprey_list_empty(); // the singleton enters the baseline once
  size_t base = osp_arc_live_objects();
  for (int i = 0; i < TAKE_SCENARIO_COUNT; i++) {
    g_take_scenarios[i]();
    CHECK(osp_arc_live_objects() == base);
  }
  run_arc_only_scenarios();
  printf("[ok] list_take_arc: %ld assertions\n", g_checks);
  return 0;
}
