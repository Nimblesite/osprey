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
  OspreyListCursor at = {0};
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

static void check_flat_owned_drop_concat_window(void) {
  OspreyList *line = build_flat_cursor(osprey_list_empty(), 200, 0, &(int){0});
  OspreyList *made = NULL;
  OspreyList *block = build_flat_cursor(osprey_list_empty(), 16, 200, &(int){0});
  int64_t next_val = 216;
  OspreyList *first_owned = NULL;
  for (int step = 0; step < 80; step++) {
    OspreyList *dropped = osprey_list_drop_take_owned(line, 16, &made);
    line = osprey_list_concat_take_owned(dropped, block, &made);
    CHECK(made == line && osprey_list_length(line) == 200);
    if (step == 0) {
      first_owned = line;
    } else {
      CHECK(line == first_owned);
    }
    int64_t expected_head = (int64_t)(step + 1) * 16;
    CHECK(osprey_list_get(line, 0) == expected_head);
    CHECK(osprey_list_get(line, 199) == expected_head + 199);
    osp_release(block);
    block = build_flat_cursor(osprey_list_empty(), 16, next_val, &(int){0});
    next_val += 16;
  }
  OspreyList *snap = osprey_list_drop(line, 0);
  OspreyList *after_drop = osprey_list_drop_take_owned(line, 10, &made);
  CHECK(after_drop != snap && osprey_list_length(snap) == 200);
  CHECK(osprey_list_length(after_drop) == 190);
  CHECK(osprey_list_get(after_drop, 0) == osprey_list_get(snap, 10));
  OspreyList *doubled = osprey_list_concat_take_owned(after_drop, block, &made);
  CHECK(osprey_list_length(doubled) == 206);
  OspreyList *self_cat = osprey_list_concat_take_owned(doubled, doubled, &made);
  CHECK(osprey_list_length(self_cat) == 412);
  CHECK(osprey_list_get(self_cat, 0) == osprey_list_get(self_cat, 206));
  OspreyList *emptied = osprey_list_drop_take_owned(self_cat, 999, &made);
  CHECK(osprey_list_length(emptied) == 0 && made == NULL);
  osp_release(emptied);
  osp_release(snap);
  osp_release(block);
}

static void check_flat_reserve(void) {
  OspreyListAppendCursor cur = {NULL, NULL, 0, 0};
  OspreyList *l = osprey_list_flat_reserve(160, &cur);
  CHECK(cur.owner == l && cur.slots != NULL && cur.len == 0 && cur.cap == 160);
  for (int64_t i = 0; i < 160; i++) cur.slots[cur.len++] = i * 3;
  *(int64_t *)l = cur.len;
  CHECK(osprey_list_length(l) == 160 && osprey_list_get(l, 159) == 477);
  osp_release(l);
  OspreyList *empty = osprey_list_flat_reserve(0, &cur);
  CHECK(osprey_list_length(empty) == 0 && cur.owner == NULL && cur.cap == 0);
  osp_release(empty);
}

// An empty owned list concatenated with itself is empty: the one owner is
// released once and nothing is read after it. A reserved header with no
// pushes, and a list emptied by an owned drop, each in turn (reviewer C, #565).
static void check_flat_owned_self_concat_of_empty(void) {
  for (int64_t cap = 1; cap <= 256; cap *= 4) {
    OspreyListAppendCursor cur = {NULL, NULL, 0, 0};
    OspreyList *reserved = osprey_list_flat_reserve(cap, &cur);
    OspreyList *made = reserved;
    OspreyList *joined = osprey_list_concat_take_owned(reserved, reserved, &made);
    CHECK(osprey_list_length(joined) == 0 && made == NULL);
    osp_release(joined);
    OspreyList *full = build_flat_cursor(osprey_list_empty(), cap, 0, &(int){0});
    made = full;
    OspreyList *drained = osprey_list_drop_take_owned(full, cap - 1, &made);
    CHECK(osprey_list_length(drained) == 1);
    OspreyList *gone = osprey_list_drop_take_owned(drained, 1, &made);
    CHECK(osprey_list_length(gone) == 0);
    made = gone;
    OspreyList *again = osprey_list_concat_take_owned(gone, gone, &made);
    CHECK(osprey_list_length(again) == 0 && made == NULL);
    osp_release(again);
  }
}

// A reserved list is empty but may be written in place. Once a second holder has
// it, an append through one must not show through the other.
static void check_flat_shared_empty_stays_empty(void) {
  OspreyListAppendCursor cur = {NULL, NULL, 0, 0};
  OspreyList *reserved = osprey_list_flat_reserve(8, &cur);
  OspreyList *other = osprey_list_concat(osprey_list_empty(), reserved);
  OspreyList *made = reserved;
  OspreyList *grown = osprey_list_append_take_owned(reserved, 7, 0, &made);
  CHECK(osprey_list_length(other) == 0);
  CHECK(osprey_list_length(grown) == 1 && osprey_list_get(grown, 0) == 7);
  osp_release(grown);
  osp_release(other);
}

static void t_flat_append_cursor_and_sharers(void) {
  check_flat_shared_empty_stays_empty();
  check_flat_growth_sizes();
  check_flat_views_and_sharers();
  check_flat_rekind_and_fork();
  check_flat_owned_drop_concat_window();
  check_flat_owned_self_concat_of_empty();
  check_flat_reserve();
}

#endif // OSPREY_LIST_FLAT_TESTS_H
