#include "collection_runtime.h"
#include "memory_hooks.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

/*
 * Vanilla-C suite for list_runtime.c — the immutable bitmapped vector trie
 * behind List<T>. assert()-driven: any failure aborts with a non-zero exit.
 *
 * Covers the runtime half of the list builtins [BUILTIN-LIST],
 * [BUILTIN-LIST-GET], [BUILTIN-LIST-APPEND], [BUILTIN-LIST-PREPEND],
 * [BUILTIN-LIST-CONCAT], [BUILTIN-LIST-REVERSE], [BUILTIN-COLLECTION-LENGTH]
 * (docs/specs/runtime/0012-Built-InFunctions.md), plus
 * [TYPE-LIST], [TYPE-LIST-OPS] and the container node/element
 * refcounting of [MEM-BACKENDS] / [MEM-BACKENDS-ELEMENTS]
 * (docs/specs/compiler/0018-MemoryManagement.md):
 *   - persistence: every source is re-verified in full after every derived op
 *   - the O(1) drop VIEW (offset + length == physical count): get/set/append/
 *     length/drop on a view, a view of a view, one inside the shared tail
 *   - trie growth across every level boundary, append path and builder path
 *   - singleton identity + aliased (retain-on-return) results
 *   - boundary/error arguments: NULL lists, negative and past-end indices
 *   - a randomised differential run against a flat-array model
 *
 * Every check goes through CHECK() so the suite reports its assertion count.
 */

#include "list_tests_shared.h"

int64_t g_checks = 0;
void test_persistent_boundaries(void);

// [BUILTIN-LIST-CONCAT] Sharing halfway through a tail must also invalidate
// the last insertion's permission to mutate the aliased header (#617).
static void test_alias_during_append(void) {
  static const int64_t sizes[] = {65, 95, 96, 1025, 1056, 2081};
  for (size_t n = 0; n < NELEMS(sizes); ++n) {
    OspreyList *made = NULL, *list = osprey_list_empty();
    int64_t size = sizes[n];
    for (int64_t i = 0; i < size; ++i)
      list = osprey_list_append_take_owned(list, i, 0, &made);
    OspreyList *alias = osprey_list_concat(list, NULL);
    OspreyList *joined = osprey_list_concat(list, osprey_list_drop(list, size - 32));
    for (int64_t i = size; i < size + 96; ++i)
      list = osprey_list_append_take_owned(list, i, 0, &made);
    CHECK(osprey_list_length(alias) == size);
    CHECK(osprey_list_length(joined) == size + 32);
    for (int64_t i = 0; i < size + 96; ++i) CHECK(osprey_list_get(list, i) == i);
    for (int64_t i = 0; i < size + 32; ++i)
      CHECK(osprey_list_get(joined, i) == (i < size ? i : i - 32));
  }
}

// [BUILTIN-LIST-SORT] Aliasing a singleton via listSort(n < 2) must revoke
// owned-tail/spine mutation so subsequent append_take_owned never corrupts it (#617).
static void test_sort_singleton_alias_during_append(void) {
  OspreyList *made = NULL;
  OspreyList *list = osprey_list_append_take_owned(osprey_list_empty(), 42, 0, &made);
  OspreyList *sorted = osprey_list_sort(list);
  for (int64_t i = 1; i <= 40; ++i)
    list = osprey_list_append_take_owned(list, 100 + i, 0, &made);
  CHECK(osprey_list_length(sorted) == 1 && osprey_list_get(sorted, 0) == 42);
  CHECK(osprey_list_length(list) == 41 && osprey_list_get(list, 0) == 42);
  for (int64_t i = 1; i <= 40; ++i) CHECK(osprey_list_get(list, i) == 100 + i);
}

// [BUILTIN-LIST-PREPEND] [BUILTIN-LIST-APPEND] Mixing prepend_take_owned and
// append_take_owned on one `made` slot must never mutate a shared tail or front (#617).
static void test_mixed_prepend_append_sharing(void) {
  OspreyList *base = make_range_list(0, 40), *made = NULL;
  OspreyList *p = osprey_list_prepend_take_owned(base, -1, 0, &made);
  OspreyList *q = osprey_list_append_take_owned(p, 999, 0, &made);
  CHECK(q != p && osprey_list_length(p) == 41 && osprey_list_length(q) == 42);
  CHECK(osprey_list_get(p, 0) == -1 && osprey_list_get(q, 41) == 999);
  check_range(base, 0, 40);
  OspreyList *pre = osprey_list_empty();
  for (int64_t i = 39; i >= 0; --i) pre = osprey_list_prepend_of(pre, i, 0);
  made = NULL;
  OspreyList *a = osprey_list_append_take_owned(pre, 777, 0, &made);
  OspreyList *b = osprey_list_prepend_take_owned(a, -77, 0, &made);
  CHECK(b != a && osprey_list_length(a) == 41 && osprey_list_length(b) == 42);
  CHECK(osprey_list_get(a, 0) == 0 && osprey_list_get(a, 40) == 777);
  CHECK(osprey_list_get(b, 0) == -77 && osprey_list_get(b, 41) == 777);
  check_range(pre, 0, 40);
}

/* Tests ------------------------------------------------------------ */
static void test_empty_singleton(void) {
  OspreyList *e = osprey_list_empty();
  CHECK(e != NULL);
  CHECK(osprey_list_empty() == e); /* one immortal singleton, forever */
  check_range(e, 0, 0);
  CHECK(osprey_list_drop(e, 0) == e);
  CHECK(osprey_list_drop(e, 1) == e);
  CHECK(osprey_list_drop(e, INT64_MAX) == e);
  CHECK(osprey_list_concat(e, e) == e);
  CHECK(osprey_list_concat(NULL, NULL) == e);
  CHECK(osprey_list_reverse(e) == e);
  CHECK(osprey_list_reverse(NULL) == e);
  CHECK(osprey_list_builder_seal(osprey_list_builder_new_of(0)) == e);
  CHECK(osprey_list_drop(make_range_list(0, 40), 40) == e);
  check_range(e, 0, 0); /* still pristine after all of the above */
}

static void test_null_arguments(void) {
  CHECK(osprey_list_length(NULL) == 0);
  CHECK(osprey_list_in_bounds(NULL, 0) == 0);
  CHECK(osprey_list_in_bounds(NULL, -1) == 0);
  CHECK(osprey_list_in_bounds(NULL, INT64_MAX) == 0);
  CHECK(osprey_list_get(NULL, 0) == 0);
  CHECK(osprey_list_get(NULL, -5) == 0);
  CHECK(osprey_list_get(NULL, INT64_MAX) == 0);
  CHECK(osprey_list_drop(NULL, 0) == NULL); /* alias return of NULL */
  CHECK(osprey_list_drop(NULL, 7) == NULL);
  int64_t one = 5;
  check_elems(osprey_list_append_of(NULL, one, 0), &one, 1);
  check_elems(osprey_list_prepend_of(NULL, one, 0), &one, 1);
  OspreyList *a = make_range_list(0, 5);
  CHECK(osprey_list_concat(NULL, a) == a);
  CHECK(osprey_list_concat(a, NULL) == a);
  check_range(a, 0, 5);
}

/* Every level boundary, built both ways; builder and append must agree
   element for element. */
static void test_growth_sizes(void) {
  for (size_t k = 0; k < NELEMS(GROWTH_SIZES); k++) {
    int64_t n = GROWTH_SIZES[k];
    check_range(make_range_list(0, n), 0, n);
    if (n <= APPEND_BUILD_LIMIT) check_range(append_range_list(n), 0, n);
  }
  /* One deep append-built list: grow_root level-2 stacking + wrap_path. */
  check_range(append_range_list(DEEP_APPEND_N), 0, DEEP_APPEND_N);
}

static void test_views(void) {
  for (size_t si = 0; si < NELEMS(VIEW_SIZES); si++) {
    int64_t n = VIEW_SIZES[si];
    int64_t *m = model_range(0, n);
    OspreyList *l = make_range_list(0, n);
    CHECK(osprey_list_drop(l, 0) == l);
    for (size_t di = 0; di < NELEMS(VIEW_DROPS); di++) {
      int64_t k = VIEW_DROPS[di];
      if (k >= n) continue;
      check_view_at(l, m, n, k, n <= DEEP_VIEW_LIMIT);
    }
    check_view_at(l, m, n, n - 1, n <= DEEP_VIEW_LIMIT); /* last element only */
    free(m);
  }
}

/* concat / reverse / prepend applied to a view whose offset lands inside the
   tail chunk of a 70-element list (tail spans physical 64..69). */
static void test_view_derived_ops(void) {
  const int64_t n = 70, k = 66;
  int64_t vn = n - k;
  OspreyList *v = osprey_list_drop(make_range_list(0, n), k);
  int64_t *m = model_range(k, vn);
  check_elems(v, m, vn);
  int64_t *cm = join_model(m, vn, m, vn);
  check_elems(osprey_list_concat(v, v), cm, vn * 2);
  free(cm);
  int64_t *rm = join_model(m, vn, NULL, 0);
  reverse_model(rm, vn);
  check_elems(osprey_list_reverse(v), rm, vn);
  free(rm);
  int64_t head = PREPEND_SENTINEL;
  int64_t *pm = join_model(&head, 1, m, vn);
  check_elems(osprey_list_prepend_of(v, head, 0), pm, vn + 1);
  free(pm);
  check_elems(v, m, vn); /* the view survived every derivation */
  free(m);
}

static void test_concat_matrix(void) {
  for (size_t i = 0; i < NELEMS(CAT_SIZES); i++) {
    for (size_t j = 0; j < NELEMS(CAT_SIZES); j++) {
      int64_t x = CAT_SIZES[i], y = CAT_SIZES[j];
      int64_t *ma = model_range(0, x), *mb = model_range(CONCAT_B_BASE, y);
      OspreyList *a = make_range_list(0, x);
      OspreyList *b = make_range_list(CONCAT_B_BASE, CONCAT_B_BASE + y);
      OspreyList *c = osprey_list_concat(a, b);
      int64_t *mc = join_model(ma, x, mb, y);
      check_elems(c, mc, x + y);
      check_elems(a, ma, x); /* both inputs untouched */
      check_elems(b, mb, y);
      if (x > 32 && y > 0 && y <= 32) {
        OspreyListCursor first = {0}, joined = {0};
        int64_t word;
        CHECK(osprey_list_read_chunk(a, 0, &word, &first));
        CHECK(osprey_list_read_chunk(c, 0, &word, &joined));
        CHECK(first.slots == joined.slots); /* #511: share the untouched prefix */
      }
      if (x == 0) CHECK(c == b);      /* aliased empty-left return */
      else if (y == 0) CHECK(c == a); /* aliased empty-right return */
      free(ma);
      free(mb);
      free(mc);
    }
  }
}

static void test_reverse(void) {
  for (size_t k = 0; k < NELEMS(GROWTH_SIZES); k++) {
    int64_t n = GROWTH_SIZES[k];
    if (n > APPEND_BUILD_LIMIT) continue;
    OspreyList *l = make_range_list(0, n);
    int64_t *m = model_range(0, n);
    int64_t *rm = join_model(m, n, NULL, 0);
    reverse_model(rm, n);
    OspreyList *r = osprey_list_reverse(l);
    check_elems(r, rm, n);
    check_elems(l, m, n);
    check_elems(osprey_list_reverse(r), m, n); /* involution */
    free(m);
    free(rm);
  }
}

static void test_prepend(void) {
  OspreyList *l = osprey_list_empty();
  int64_t *m = new_model(PREPEND_N);
  for (int64_t i = 0; i < PREPEND_N; i++) {
    l = osprey_list_prepend_of(l, i, 0);
    memmove(m + 1, m, (size_t)i * sizeof(int64_t));
    m[0] = i;
    check_elems(l, m, i + 1);
  }
  /* Prepending never disturbs the version it was derived from. */
  OspreyList *p = osprey_list_prepend_of(l, PREPEND_SENTINEL, 0);
  CHECK(osprey_list_get(p, 0) == PREPEND_SENTINEL);
  check_elems(l, m, PREPEND_N);
  /* A prepend-built list keeps its newest block in the front chunk: every set
     and every view of it (with that view's own appends and sets) still holds. */
  for (int64_t k = 1; k < PREPEND_N; k++) check_view_at(l, m, PREPEND_N, k, 1);
  for (int64_t k = 1; k < PREPEND_N; k++) {
    OspreyList *v =
        osprey_list_prepend_of(osprey_list_drop(l, k), PREPEND_SENTINEL, 0);
    CHECK(osprey_list_get(v, 0) == PREPEND_SENTINEL);
    check_elems(osprey_list_drop(v, 1), m + k, PREPEND_N - k);
  }
  check_elems(l, m, PREPEND_N);
  free(m);
}

/* Prepends interleaved with appends across every front-growth boundary, kept
   as a deque model: `front` grows downward from `mid`, `back` upward. */
static void test_prepend_deep(void) {
  int64_t cap = DEEP_PREPEND_N + MODEL_SLACK;
  int64_t *m = new_model(2 * cap);
  int64_t lo = cap, hi = cap;
  OspreyList *l = osprey_list_empty();
  for (int64_t i = 0; i < DEEP_PREPEND_N; i++) {
    if (i % PREPEND_APPEND_EVERY == 0) {
      l = osprey_list_append_of(l, APPEND_SENTINEL - i, 0);
      m[hi++] = APPEND_SENTINEL - i;
    } else {
      l = osprey_list_prepend_of(l, i, 0);
      m[--lo] = i;
    }
    for (size_t k = 0; k < NELEMS(GROWTH_SIZES); k++) {
      if (hi - lo == GROWTH_SIZES[k]) check_elems(l, m + lo, hi - lo);
    }
  }
  int64_t n = hi - lo;
  check_elems(l, m + lo, n);
  /* Views of the prepended list take appends and prepends of their own;
     the source survives each one. */
  for (int64_t k = 1; k < n; k += PREPEND_VIEW_STEP) {
    OspreyList *v = osprey_list_drop(l, k);
    check_elems(v, m + lo + k, n - k);
    OspreyList *p = osprey_list_prepend_of(v, PREPEND_SENTINEL - k, 0);
    CHECK(osprey_list_length(p) == n - k + 1);
    CHECK(osprey_list_get(p, 0) == PREPEND_SENTINEL - k);
    CHECK(osprey_list_get(p, 1) == m[lo + k]);
    CHECK(osprey_list_get(p, n - k) == m[hi - 1]);
    check_appends(v, m + lo + k, n - k);
    check_elems(v, m + lo + k, n - k);
  }
  check_elems(l, m + lo, n);
  free(m);
}

/* [BUILTIN-LIST-PREPEND] is O(log32 n): cons-building a long list is linear. */
static void test_prepend_scales(void) {
  clock_t start = clock();
  OspreyList *l = osprey_list_empty();
  for (int64_t i = 0; i < PREPEND_SCALE_N; i++) l = osprey_list_prepend_of(l, i, 0);
  CHECK(osprey_list_length(l) == PREPEND_SCALE_N);
  for (int64_t i = 0; i < PREPEND_SCALE_N; i++) {
    CHECK(osprey_list_get(l, i) == PREPEND_SCALE_N - 1 - i);
  }
  CHECK((clock() - start) / CLOCKS_PER_SEC < PREPEND_SCALE_CPU_SECONDS);
}

// [BUILTIN-LIST-GET] [BUILTIN-COLLECTION-LENGTH] [TYPE-LIST] Bounds and
// unchanged-source post-state at empty, node boundaries and extreme indices.
static void test_get_boundaries(void) {
  static const struct { int64_t n, i; int ok; } rows[40] = {
    {0,0,0},{0,-1,0},{0,INT64_MAX,0},{1,0,1},{1,1,0},{1,-1,0},{2,0,1},{2,1,1},{2,2,0},{2,INT64_MIN,0},
    {31,0,1},{31,30,1},{31,31,0},{32,0,1},{32,31,1},{32,32,0},{33,31,1},{33,32,1},{33,33,0},{33,INT64_MAX,0},
    {40,0,1},{40,39,1},{40,40,0},{63,31,1},{63,32,1},{63,62,1},{63,63,0},{64,63,1},{64,64,0},{65,64,1},
    {65,65,0},{70,69,1},{70,-2,0},{96,95,1},{96,96,0},{128,127,1},{128,128,0},{256,255,1},{256,256,0},{5,INT64_MIN,0}
  };
  for (size_t k=0;k<40;k++) { OspreyList *l=make_range_list(0,rows[k].n);
    int64_t out = -999;
    int hit = osprey_list_try_get(l, rows[k].i, &out);
    CHECK(osprey_list_length(l)==rows[k].n && osprey_list_in_bounds(l,rows[k].i)==rows[k].ok &&
          hit==rows[k].ok && (hit ? out==rows[k].i : out==-999) &&
          osprey_list_get(l,rows[k].i)==(rows[k].ok ? rows[k].i : 0)); check_range(l,0,rows[k].n); }
}

// [BUILTIN-LIST-GET] Every element of `l` read through one cursor, as a loop reads
// it: forwards, backwards and in strides, with `base + i` at index i.
static void check_cursor(OspreyList *l, int64_t base, int64_t n) {
  static const int64_t strides[] = {1, -1, 7, 31, 33};
  for (size_t s = 0; s < sizeof strides / sizeof strides[0]; s++) {
    OspreyListCursor at = {0};
    int64_t step = strides[s], misses = 0;
    for (int64_t i = step > 0 ? 0 : n - 1; i >= 0 && i < n; i += step) {
      int64_t out = -999;
      if ((uint64_t)(i - at.from) < (uint64_t)at.count) {
        out = at.slots[i - at.from];
      } else {
        misses++;
        CHECK(osprey_list_read_chunk(l, i, &out, &at) == 1);
      }
      CHECK(out == base + i);
      CHECK(at.from >= 0 && at.count >= 1 && at.count <= 32 && at.from + at.count <= n);
    }
    CHECK(step * step > 1 || misses <= n / 32 + 2);
    OspreyListCursor before = at;
    int64_t out = -999;
    CHECK(osprey_list_read_chunk(l, -1, &out, &at) == 0 && osprey_list_read_chunk(l, n, &out, &at) == 0 &&
          osprey_list_read_chunk(l, INT64_MIN, &out, &at) == 0 &&
          osprey_list_read_chunk(l, INT64_MAX, &out, &at) == 0);
    CHECK(out == -999 && at.from == before.from && at.count == before.count && at.slots == before.slots);
  }
}

static void test_cursor(void) {
  static const int64_t sizes[] = {0, 1, 31, 32, 33, 63, 64, 65, 1023, 1024, 1025, 1056, 1057, 2100};
  for (size_t k = 0; k < sizeof sizes / sizeof sizes[0]; k++) {
    int64_t n = sizes[k];
    OspreyList *l = make_range_list(0, n);
    check_cursor(l, 0, n);
    for (int64_t cut = 1; cut < n; cut += 29) check_cursor(osprey_list_drop(l, cut), cut, n - cut);
    OspreyList *grown = l;
    for (int64_t p = 1; p <= 40; p++) {
      grown = osprey_list_prepend_of(grown, -p, 0);
      check_cursor(grown, -p, n + p);
    }
  }
  OspreyListCursor at = {0};
  int64_t out = -999;
  CHECK(osprey_list_read_chunk(NULL, 0, &out, &at) == 0 && out == -999 && at.count == 0);
}

static void test_view_into(void) {
  int64_t storage[7];
  OspreyList *dst = (OspreyList *)(void *)storage;
  CHECK(osprey_list_length(osprey_list_view_into(dst, NULL, 0)) == 0);
  OspreyList *pre = osprey_list_empty();
  for (int64_t i = 99; i >= 0; i--) pre = osprey_list_prepend_of(pre, i, 0);
  /* Append onto a prepended list across chunk boundaries too. */
  OspreyList *mix = osprey_list_prepend_of(osprey_list_empty(), 10, 0);
  for (int64_t i = 11; i < 80; i++) mix = osprey_list_append_of(mix, i, 0);
  CHECK(osprey_list_length(mix) == 70);
  for (int64_t i = 0; i < 70; i++) CHECK(osprey_list_get(mix, i) == 10 + i);
  /* Walk `pre` via self-aliasing dst == l stack views. */
  OspreyList *cur = osprey_list_view_into(dst, pre, 0);
  for (int64_t i = 0; i < 100; i++) {
    int64_t v = -1;
    CHECK(osprey_list_length(cur) == 100 - i);
    CHECK(osprey_list_try_get(cur, 0, &v) == 1 && v == i);
    cur = osprey_list_view_into(dst, cur, 1);
  }
  CHECK(osprey_list_length(cur) == 0);
  CHECK(osprey_list_length(pre) == 100 && osprey_list_get(pre, 0) == 0);
}

/* [BUILTIN-LIST-CONCAT] Packed views concatenate without widening, and a
   mixed concatenation widens without modifying the packed source. */
enum { PACKED_LENGTH = 65, PACKED_SKIP = 7, PACKED_JOINED = 2 * PACKED_LENGTH - PACKED_SKIP };

static void check_packed_join(OspreyList *packed, OspreyList *view) {
  OspreyList *joined = osprey_list_concat(packed, view);
  CHECK(osprey_list_length(joined) == PACKED_JOINED);
  CHECK(osprey_list_byte_data(joined) != NULL);
  for (int64_t i = 0; i < PACKED_JOINED; ++i) {
    int64_t expected = i < PACKED_LENGTH ? i : i - PACKED_LENGTH + PACKED_SKIP;
    CHECK(osprey_list_get(joined, i) == expected);
  }
  CHECK(osprey_list_int_equal(packed, packed));
  CHECK(!osprey_list_int_equal(packed, joined));
  CHECK(!osprey_list_int_equal(packed,
      osprey_list_drop(joined, PACKED_LENGTH - PACKED_SKIP)));
}

static void check_mixed_join(OspreyList *packed, OspreyList *wide) {
  OspreyList *mixed[] = {osprey_list_concat(wide, packed), osprey_list_concat(packed, wide)};
  for (size_t k = 0; k < sizeof mixed / sizeof mixed[0]; ++k) {
    CHECK(osprey_list_length(mixed[k]) == 2 * PACKED_LENGTH);
    CHECK(osprey_list_byte_data(mixed[k]) == NULL);
    for (int64_t i = 0; i < 2 * PACKED_LENGTH; ++i) {
      CHECK(osprey_list_get(mixed[k], i) == i % PACKED_LENGTH);
    }
  }
}

static void check_packed_cursor(OspreyList *view) {
  const int64_t n = PACKED_LENGTH - PACKED_SKIP;
  for (int64_t i = 0; i < n; ++i) {
    OspreyListCursor at = {0};
    int64_t value = -1;
    CHECK(osprey_list_read_chunk(view, i, &value, &at) == 1);
    CHECK(value == i + PACKED_SKIP && at.from == 0 && at.count == n && at.packed == 1);
    const unsigned char *bytes = (const unsigned char *)(const void *)at.slots;
    for (int64_t k = 0; k < at.count; ++k) CHECK(bytes[k] == k + PACKED_SKIP);
  }
}

static OspreyList *flat_suffix(int64_t n) {
  OspreyListAppendCursor write = {0};
  OspreyList *flat = osprey_list_flat_reserve(n, &write), *made = flat;
  for (int64_t i = 0; i < n; i++)
    flat = osprey_list_append_take_owned_cursor(flat, i, &made, &write);
  OspreyListCursor read = {0};
  int64_t word = -1;
  CHECK(osprey_list_read_chunk(flat, n - 1, &word, &read) == 1);
  CHECK(word == n - 1 && read.from == 0 && read.count == n && read.slots[0] == 0);
  CHECK(osprey_list_int_equal(flat, flat));
  return flat;
}

static void check_small_mixed_join(OspreyList *packed, OspreyList *wide, int64_t n) {
  OspreyList *flat = flat_suffix(n), *made = flat;
  OspreyList *bytes = osprey_list_slice(packed, 0, n);
  OspreyList *from_bytes = osprey_list_concat(wide, bytes);
  OspreyList *from_flat = osprey_list_concat(wide, flat);
  CHECK(osprey_list_length(from_flat) == PACKED_LENGTH + n);
  CHECK(osprey_list_int_equal(from_bytes, from_flat));
  for (int64_t i = 0; i < PACKED_LENGTH + n; i++)
    CHECK(osprey_list_get(from_flat, i) == i % PACKED_LENGTH);
  OspreyList *alias = osprey_list_concat_take_owned(NULL, flat, &made);
  CHECK(osprey_list_int_equal(alias, flat) && made == NULL);
  OspreyList *dropped = osprey_list_drop_take_owned(alias, 1, &made);
  CHECK(osprey_list_length(dropped) == n - 1 && osprey_list_length(flat) == n);
  osp_release(dropped);
  osp_release(from_flat);
  osp_release(from_bytes);
  osp_release(bytes);
  osp_release(flat);
}

static void test_packed_and_wide_concatenation(void) {
  unsigned char *bytes;
  OspreyList *packed = osprey_list_byte_buffer(PACKED_LENGTH, &bytes);
  for (size_t i = 0; i < PACKED_LENGTH; ++i) bytes[i] = (unsigned char)i;
  OspreyList *wide = make_range_list(0, PACKED_LENGTH);
  OspreyList *view = osprey_list_drop(packed, PACKED_SKIP);
  CHECK(osprey_list_int_equal(packed, wide));
  CHECK(!osprey_list_int_equal(wide, make_range_list(1, PACKED_LENGTH)));
  check_packed_join(packed, view);
  check_mixed_join(packed, wide);
  static const int64_t suffix_sizes[] = {1, 7, 31, 32};
  for (size_t i = 0; i < NELEMS(suffix_sizes); i++)
    check_small_mixed_join(packed, wide, suffix_sizes[i]);
  check_packed_cursor(view);
  CHECK(osprey_list_int_equal(packed, wide));
}

void run_list_tests(void) {
  test_empty_singleton();
  test_null_arguments();
  test_growth_sizes();
  test_views();
  test_view_into();
  test_view_derived_ops();
  test_concat_matrix();
  test_packed_and_wide_concatenation();
  test_alias_during_append();
  test_sort_singleton_alias_during_append();
  test_mixed_prepend_append_sharing();
  test_reverse();
  test_prepend();
  test_prepend_deep();
  test_prepend_scales();
  test_get_boundaries();
  test_cursor();
  test_branching_persistence();
  test_persistent_boundaries();
  test_random_ops();
  test_builder_paths();
  test_element_kind_flags();
  test_slices();
  test_slice_of_bytes();
  g_checks += run_list_sort_tests();
  g_checks += run_list_rules_tests();
}

/* collection_tests.c supplies its own main and calls run_list_tests(); define
   OSPREY_TESTS_EXTERNAL_MAIN when linking against it. */
#ifndef OSPREY_TESTS_EXTERNAL_MAIN
int main(void) {
  run_list_tests();
  printf("[ok] list_runtime: %lld assertions\n", (long long)g_checks);
  return 0;
}
#endif
