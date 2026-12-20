// [BUILTIN-LIST-APPEND] [BUILTIN-LIST-GET] [GC-ARC-PERCEUS]
// Shared GC + ARC tests for flat scalar lists (OSP_LIST_FLAT) and inline
// write-cursor growth (osprey_list_append_take_owned_cursor) (#619).
#ifndef OSPREY_LIST_FLAT_TESTS_H
#define OSPREY_LIST_FLAT_TESTS_H

static OspreyList *build_flat_cursor(OspreyList *seed, int64_t n, int64_t base, int *grows) {
  OspreyList *l = seed, *made = NULL;
  OspreyListAppendCursor cur = {NULL, NULL, 0, 0};
  int changed = 0;
  for (int64_t i = 0; i < n; i++) {
    int64_t v = base + i;
    if (l == cur.owner && cur.len < cur.cap) {
      cur.slots[cur.len++] = v;
      *(int64_t *)l = cur.len;
    } else {
      OspreyList *prev = l;
      l = osprey_list_append_take_owned_cursor(l, v, &made, &cur);
      changed += (l != prev);
      CHECK(made == l && cur.owner == l && cur.slots != NULL);
      CHECK(cur.len == osprey_list_length(l) && cur.cap >= cur.len);
    }
  }
  *grows = changed;
  return l;
}

static void check_flat_read_single_chunk(OspreyList *l, int64_t base, int64_t n) {
  CHECK(osprey_list_length(l) == n);
  if (n == 0) return;
  OspreyListCursor at = {0, 0, NULL};
  int64_t out = -1;
  CHECK(osprey_list_read_chunk(l, 0, &out, &at) == 1);
  CHECK(out == base && at.from == 0 && at.count == n && at.slots != NULL);
  for (int64_t i = 0; i < n; i++) CHECK(at.slots[i] == base + i);
  CHECK(osprey_list_read_chunk(l, -1, &out, &at) == 0);
  CHECK(osprey_list_read_chunk(l, n, &out, &at) == 0);
}

static void check_flat_growth_sizes(void) {
  static const int64_t sizes[] = {1, 63, 64, 65, 255, 256, 257, 1024, 4096, 4097, 8192};
  for (size_t k = 0; k < sizeof(sizes) / sizeof(sizes[0]); k++) {
    int grows = 0;
    OspreyList *l = build_flat_cursor(osprey_list_empty(), sizes[k], 100, &grows);
    CHECK(grows >= 1 && grows <= 6);
    check_flat_read_single_chunk(l, 100, sizes[k]);
    osp_release(l);
  }
}

static void check_flat_views_and_sharers(void) {
  int grows = 0;
  OspreyList *base = build_flat_cursor(osprey_list_empty(), 500, 10, &grows);
  OspreyList *dropped = osprey_list_drop(base, 50);
  OspreyList *sliced = osprey_list_slice(base, 25, 125);
  OspreyList *viewed = osprey_list_view(base, 400);
  OspreyList *app = osprey_list_append_of(base, 9999, 0);
  OspreyList *prep = osprey_list_prepend_of(base, -7, 0);
  OspreyList *rev = osprey_list_reverse(base);
  OspreyList *joined = osprey_list_concat(sliced, viewed);
  CHECK(osprey_list_int_equal(base, base) == 1 && osprey_list_int_equal(base, rev) == 0);
  check_flat_read_single_chunk(dropped, 60, 450);
  check_flat_read_single_chunk(sliced, 35, 100);
  check_flat_read_single_chunk(viewed, 410, 100);
  CHECK(osprey_list_length(app) == 501 && osprey_list_get(app, 500) == 9999);
  CHECK(osprey_list_length(prep) == 501 && osprey_list_get(prep, 0) == -7);
  CHECK(osprey_list_length(rev) == 500 && osprey_list_get(rev, 0) == 509);
  CHECK(osprey_list_length(joined) == 200 && osprey_list_get(joined, 100) == 410);
  osp_release(joined);
  osp_release(rev);
  osp_release(prep);
  osp_release(app);
  osp_release(viewed);
  osp_release(sliced);
  osp_release(dropped);
  osp_release(base);
}

static void check_flat_rekind_and_fork(void) {
  int grows = 0;
  OspreyList *base = build_flat_cursor(osprey_list_empty(), 120, 0, &grows);
  OspreyList *alias = osprey_list_drop(base, 0);
  OspreyList *made = base;
  OspreyListAppendCursor cur = {NULL, NULL, 0, 0};
  OspreyList *forked = osprey_list_append_take_owned_cursor(base, 888, &made, &cur);
  CHECK(forked != alias && osprey_list_length(alias) == 120);
  CHECK(osprey_list_length(forked) == 121 && osprey_list_get(forked, 120) == 888);
  int *managed = managed_int(42);
  OspreyList *rekind = osprey_list_append_take_owned(forked, word_of(managed), 1, &made);
  CHECK(osprey_list_elem_managed(rekind) == 1 && osprey_list_length(rekind) == 122);
  CHECK(osprey_list_get(rekind, 121) == word_of(managed));
  osp_release(rekind);
  check_flat_read_single_chunk(alias, 0, 120);
  osp_release(alias);
}

static void t_flat_append_cursor_and_sharers(void) {
  check_flat_growth_sizes();
  check_flat_views_and_sharers();
  check_flat_rekind_and_fork();
}

#endif // OSPREY_LIST_FLAT_TESTS_H
