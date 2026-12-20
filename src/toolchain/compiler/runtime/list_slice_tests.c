// [BUILTIN-LIST-SLICE] [BUILTIN-LIST-TAKE] (#511) osprey_list_slice against the
// flat model: every cut of builder-built, append-built, prepend-built and
// front-trimmed lists, each slice then grown at both ends, by fresh headers and
// in place, with its source read back unchanged. Part of the list_tests suite.
#include "list_tests_shared.h"

static const int64_t SLICE_CUTS[] = {-3, 0, 1, 2, 31, 32, 33, 63, 64, 65, 96,
                                     991, 992, 1023, 1024, 1025, 1056, 1057, 1060};
#define SLICE_TRIM 37

static int64_t slice_bound(int64_t i, int64_t n) { return i < 0 ? 0 : (i > n ? n : i); }

/* Appends through the loop-owned path, which writes the list it made in place:
   the path that would corrupt a source whose nodes a slice still shared. */
static void check_owned_growth(OspreyList *cut, const int64_t *m, int64_t n) {
  int64_t *e = join_model(m, n, NULL, 0);
  OspreyList *made = NULL, *cur = cut;
  for (int64_t i = 0; i < VIEW_APPEND_COUNT; i++) {
    e[n + i] = APPEND_SENTINEL - i;
    cur = osprey_list_append_take_owned(cur, e[n + i], 0, &made);
  }
  check_elems(cur, e, n + VIEW_APPEND_COUNT);
  free(e);
}

static void check_front_growth(OspreyList *cut, const int64_t *m, int64_t n) {
  int64_t *e = new_model(n + VIEW_APPEND_COUNT);
  OspreyList *cur = cut;
  for (int64_t i = 0; i < VIEW_APPEND_COUNT; i++) {
    cur = osprey_list_prepend_of(cur, PREPEND_SENTINEL - i, 0);
    e[VIEW_APPEND_COUNT - 1 - i] = PREPEND_SENTINEL - i;
  }
  if (n > 0) memcpy(e + VIEW_APPEND_COUNT, m, (size_t)n * sizeof(int64_t));
  check_elems(cur, e, n + VIEW_APPEND_COUNT);
  free(e);
}

static void check_slice(OspreyList *l, const int64_t *m, int64_t n, int64_t a, int64_t b) {
  int64_t lo = slice_bound(a, n), hi = slice_bound(b, n);
  int64_t len = hi > lo ? hi - lo : 0;
  OspreyList *cut = osprey_list_slice(l, a, b);
  check_elems(cut, m + lo, len);
  if (len == 0) CHECK(cut == osprey_list_empty());
  if (len == n) CHECK(cut == l);
  check_appends(cut, m + lo, len);
  check_front_growth(cut, m + lo, len);
  check_elems(osprey_list_slice(cut, 1, len - 1), m + lo + (len > 0), len > 2 ? len - 2 : 0);
  check_elems(osprey_list_drop(cut, len / 2), m + lo + len / 2, len - len / 2);
  check_owned_growth(cut, m + lo, len);
  check_elems(l, m, n); /* a slice, and growing it, never disturbs the source */
}

static void check_every_slice(OspreyList *l, const int64_t *m, int64_t n) {
  for (size_t i = 0; i < NELEMS(SLICE_CUTS); i++) {
    for (size_t j = 0; j < NELEMS(SLICE_CUTS); j++) {
      check_slice(l, m, n, SLICE_CUTS[i], SLICE_CUTS[j]);
    }
  }
}

static void check_slice_shapes(int64_t n) {
  int64_t *m = model_range(0, n + SLICE_TRIM);
  check_every_slice(make_range_list(0, n), m, n);
  check_every_slice(append_range_list(n), m, n);
  check_every_slice(osprey_list_drop(make_range_list(0, n + SLICE_TRIM), SLICE_TRIM),
                    m + SLICE_TRIM, n);
  OspreyList *pre = osprey_list_empty();
  for (int64_t i = n - 1; i >= 0; i--) pre = osprey_list_prepend_of(pre, i, 0);
  check_every_slice(pre, m, n);
  free(m);
}

void test_slices(void) {
  for (size_t k = 0; k < NELEMS(VIEW_SIZES); k++) check_slice_shapes(VIEW_SIZES[k]);
  check_slice_shapes(0);
  CHECK(osprey_list_slice(NULL, 0, 5) == osprey_list_empty());
  CHECK(osprey_list_slice(NULL, INT64_MIN, INT64_MAX) == osprey_list_empty());
  OspreyList *five = make_range_list(0, 5);
  CHECK(osprey_list_slice(five, INT64_MIN, INT64_MAX) == five);
  CHECK(osprey_list_slice(five, INT64_MAX, INT64_MIN) == osprey_list_empty());
  check_range(osprey_list_slice(five, 1, INT64_MAX), 1, 4);
  check_range(osprey_list_slice(five, INT64_MIN, 2), 0, 2);
}

/* Packed bytes: a slice is a shorter length over the same buffer, and an
   insert widens it without touching the buffer. */
void test_slice_of_bytes(void) {
  unsigned char *data = NULL;
  OspreyList *bytes = osprey_list_byte_buffer(200, &data);
  int64_t *m = new_model(200);
  for (int64_t i = 0; i < 200; i++) m[i] = data[i] = (unsigned char)(i * 7);
  for (int64_t a = 0; a <= 200; a += 33) {
    for (int64_t b = a; b <= 200; b += 41) {
      OspreyList *cut = osprey_list_slice(bytes, a, b);
      check_elems(cut, m + a, b - a);
      CHECK(b == a || osprey_list_byte_data(cut) == data + a);
      check_appends(cut, m + a, b - a);
      check_front_growth(cut, m + a, b - a);
    }
  }
  check_elems(bytes, m, 200);
  free(m);
}
