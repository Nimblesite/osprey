// Spec-driven lookup matrices for map_runtime.c + map_runtime_hamt.c: key
// hashing and equality [TYPE-MAP], the Result-shaped get [BUILTIN-MAP-GET]
// [TYPE-MAP-LOOKUP], the NULL/empty contract [BUILTIN-COLLECTION-ISEMPTY],
// set-replace [BUILTIN-MAP-SET], remove-absent [BUILTIN-MAP-REMOVE], the
// extreme-key boundary and the keys/values walks [BUILTIN-MAP-KEYS]. Part of
// the map_tests suite; see map_tests_shared.h.
#include "map_tests_shared.h"

/* [TYPE-MAP] key hashing. BOOL collapses every non-zero key onto hash 1 while
   equality stays ==; string hashing is FNV-1a over UNSIGNED bytes, so invalid
   UTF-8 and bytes >= 0x80 hash by value (a signed char would answer
   differently for every high byte). */
void test_hash_matrix(void) {
  static const int64_t bools[] = {1, -1, 2, INT64_MAX, INT64_MIN, 0x100000000,
      0x5555555555555555, -0x5555555555555555, 100, -100, 0x7fffffff, INT64_C(1) << 62};
  static const struct { const char *s; uint32_t want; } fnv[] = {
      {"", FNV_BASIS}, {"a", 0xe40c292cu}, {"foobar", 0xbf9cf968u}, {"hello", 0x4f9f2cabu},
      {"\xff", 0x7a0b824eu}, {"\x80", 0x850b939fu}, {"\xff\xff\xff\xff\xff\xff\xff\xff\xff", 0xb7fabd06u},
      {"\xc3\xa9", 0x1e9de8c1u}, {"\x01", 0x040c5b8cu}, {"Alice", 0x2cdd8587u},
      {"abcd", 0xce3479bdu}, {"abc", 0x1a47e90bu}};
  for (size_t i = 0; i < sizeof bools / sizeof *bools; i++)
    CHECK(osprey_map_hash_key(KB, bools[i]) == COLL_HASH);
  CHECK(osprey_map_hash_key(KS, 0) == 0u);
  for (size_t i = 0; i < sizeof fnv / sizeof *fnv; i++)
    CHECK(osprey_map_hash_key(KS, skey(fnv[i].s)) == fnv[i].want);
}
/* [TYPE-MAP] INT hashing is deterministic and separates every pair of these
   keys except the two full-hash pairs COLL_A/COLL_B and COLL_C/COLL_D the
   collision tests below pin; a key's hash equals only its own. */
void test_hash_int_matrix(void) {
  static const int64_t ints[] = {0, 1, -1, 2, -2, 31, 32, 33, INT64_MAX, INT64_MIN,
      INT64_MAX - 1, INT64_MIN + 1, COLL_A, COLL_B, COLL_C, COLL_D};
  const size_t n = sizeof ints / sizeof *ints;
  for (size_t i = 0; i < n; i++)
    for (size_t j = i; j < n; j++) {
      int same = osprey_map_hash_key(KI, ints[i]) == osprey_map_hash_key(KI, ints[j]);
      int pair = (ints[i] == COLL_A && ints[j] == COLL_B) || (ints[i] == COLL_C && ints[j] == COLL_D);
      CHECK(same == (i == j || pair));
      CHECK(same == (osprey_map_hash_key(KI, ints[j]) == osprey_map_hash_key(KI, ints[i])));
    }
}
/* [TYPE-MAP] string key equality through independent buffers, so the answer
   is strcmp's, never the pointer fast path's; symmetric; equal keys MUST
   hash equal (a lookup relies on it); NULL is a key of its own, not "". */
void test_keys_equal_strings(void) {
  static const struct { const char *a; const char *b; int want; } eq[] = {
      {"alice", "alice", 1}, {"alice", "ALICE", 0}, {"abc", "abcd", 0}, {"abcd", "abc", 0},
      {"", "", 1}, {"", "a", 0}, {"\xff", "\xff", 1}, {"\xff", "\xfe", 0}, {"\xff", "\x01", 0},
      {"\xc3\xa9", "\xc3\xa9", 1}, {"\xc3", "\xc3\xa9", 0}, {"a b", "ab", 0}, {"heidi", "heidi", 1}};
  char ca[16], cb[16];
  for (size_t i = 0; i < sizeof eq / sizeof *eq; i++) {
    (void)snprintf(ca, sizeof ca, "%s", eq[i].a);
    (void)snprintf(cb, sizeof cb, "%s", eq[i].b);
    CHECK(skey(ca) != skey(cb));
    CHECK(osprey_map_keys_equal(KS, skey(ca), skey(cb)) == eq[i].want);
    CHECK(osprey_map_keys_equal(KS, skey(cb), skey(ca)) == eq[i].want);
    CHECK(osprey_map_keys_equal(KS, skey(ca), skey(ca)) == 1);
    CHECK(!eq[i].want || osprey_map_hash_key(KS, skey(ca)) == osprey_map_hash_key(KS, skey(cb)));
  }
  CHECK(osprey_map_keys_equal(KS, 0, skey("")) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(""), 0) == 0);
  CHECK(osprey_map_keys_equal(KS, 0, skey("\xff")) == 0);
  CHECK(osprey_map_keys_equal(KS, 0, 0) == 1);

  /* Plain heap-allocated OSP_MEM_STRING keys via osp_alloc_string stay on the
     fast C-string HAMT path without tripping g_osp_has_nul_string. */
  char *plain_a = osp_alloc_string(5);
  char *plain_b = osp_alloc_string(5);
  memcpy(plain_a, "heap", 5);
  memcpy(plain_b, "heap", 5);
  CHECK(!osp_has_nul_string());
  CHECK(osp_mem_string_length(plain_a) == 4);
  CHECK(osprey_map_keys_equal(KS, skey(plain_a), skey(plain_b)) == 1);
  CHECK(osprey_map_keys_equal(KS, skey(plain_a), skey("heap")) == 1);
  CHECK(osprey_map_hash_key(KS, skey(plain_a)) == osprey_map_hash_key(KS, skey("heap")));
  OspreyMap *mp = osprey_map_set_of(osprey_map_empty(KS), skey(plain_a), 99, 0);
  int64_t plain_out = 0;
  CHECK(osprey_map_try_get(mp, skey(plain_b), &plain_out) == 1 && plain_out == 99);
  CHECK(osprey_map_try_get(mp, skey("heap"), &plain_out) == 1 && plain_out == 99);
  osp_release(plain_a);
  osp_release(plain_b);

  /* [PORT-STRING-NUL-KEYS] Embedded NUL bytes in OSP_MEM_STRING keys must not
     truncate hashing, equality, or HAMT storage (OF-15, #552), including a
     block allocated RAW and re-stamped OSP_MEM_STRING before any direct
     OSP_MEM_STRING allocation trips g_osp_has_nul_string. */
  char *retag_a = osp_alloc_tagged(4, OSP_MEM_RAW);
  char *retag_b = osp_alloc_tagged(4, OSP_MEM_RAW);
  memcpy(retag_a, "x\0y", 4);
  memcpy(retag_b, "x\0z", 4);
  osp_mem_set_layout(retag_a, OSP_MEM_STRING);
  osp_mem_set_layout(retag_b, OSP_MEM_STRING);
  CHECK(osp_has_nul_string());
  CHECK(osprey_map_keys_equal(KS, skey(retag_a), skey(retag_b)) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(retag_a), skey("x")) == 0);
  CHECK(osprey_map_hash_key(KS, skey(retag_a)) != osprey_map_hash_key(KS, skey("x")));
  char stack_x[4] = "x";
  CHECK(osprey_map_keys_equal(KS, skey(retag_a), skey(stack_x)) == 0);
  CHECK(osprey_map_keys_equal(KS, skey("x"), skey(stack_x)) == 1);
  CHECK(osprey_map_hash_key(KS, skey("x")) == osprey_map_hash_key(KS, skey(stack_x)));
  osp_release(retag_a);
  osp_release(retag_b);

  char *k1 = osp_alloc_tagged(4, OSP_MEM_STRING);
  char *k1_dup = osp_alloc_tagged(4, OSP_MEM_STRING);
  char *k2 = osp_alloc_tagged(4, OSP_MEM_STRING);
  char *k_short = osp_alloc_tagged(2, OSP_MEM_STRING);
  char *k_nul1 = osp_alloc_tagged(2, OSP_MEM_STRING);
  char *k_nul2 = osp_alloc_tagged(3, OSP_MEM_STRING);
  memcpy(k1, "a\0b", 4);
  memcpy(k1_dup, "a\0b", 4);
  memcpy(k2, "a\0c", 4);
  memcpy(k_short, "a", 2);
  memcpy(k_nul1, "\0", 2);
  memcpy(k_nul2, "\0\0", 3);
  CHECK(osprey_map_keys_equal(KS, skey(k1), skey(k1_dup)) == 1);
  CHECK(osprey_map_hash_key(KS, skey(k1)) == osprey_map_hash_key(KS, skey(k1_dup)));
  CHECK(osprey_map_keys_equal(KS, skey(k1), skey(k2)) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(k1), skey(k_short)) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(k1), skey("a")) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(k_nul1), skey(k_nul2)) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(k_nul1), skey("")) == 0);
  OspreyMap *m0 = osprey_map_empty(KS);
  OspreyMap *m1 = osprey_map_set_of(m0, skey(k1), 11, 0);
  OspreyMap *m2 = osprey_map_set_of(m1, skey(k2), 22, 0);
  OspreyMap *m3 = osprey_map_set_of(m2, skey(k_short), 33, 0);
  OspreyMap *m4 = osprey_map_set_of(m3, skey(k_nul1), 44, 0);
  OspreyMap *m5 = osprey_map_set_of(m4, skey(k_nul2), 55, 0);
  CHECK(osprey_map_length(m5) == 5);
  int64_t out = 0;
  CHECK(osprey_map_try_get(m5, skey(k1_dup), &out) == 1 && out == 11);
  CHECK(osprey_map_try_get(m5, skey(k2), &out) == 1 && out == 22);
  CHECK(osprey_map_try_get(m5, skey("a"), &out) == 1 && out == 33);
  CHECK(osprey_map_try_get(m5, skey(k_nul1), &out) == 1 && out == 44);
  CHECK(osprey_map_try_get(m5, skey(k_nul2), &out) == 1 && out == 55);
  CHECK(osprey_map_try_get(m5, skey(""), &out) == 0);
  OspreyMap *m6 = osprey_map_remove(m5, skey(k1_dup));
  CHECK(osprey_map_length(m6) == 4);
  CHECK(osprey_map_try_get(m6, skey(k1), &out) == 0);
  CHECK(osprey_map_try_get(m6, skey(k2), &out) == 1 && out == 22);
  osp_release(m6);
  osp_release(m5);
  osp_release(m4);
  osp_release(m3);
  osp_release(m2);
  osp_release(m1);
  osp_release(m0);
  osp_release(k1);
  osp_release(k1_dup);
  osp_release(k2);
  osp_release(k_short);
  osp_release(k_nul1);
  osp_release(k_nul2);
}
/* [TYPE-MAP] INT and BOOL equality is ==, over the limits; the unknown key
   type compares with == too, so its total hash collision still tells keys
   apart. */
void test_keys_equal_scalars(void) {
  static const struct { OspreyKeyType kt; int64_t a; int64_t b; int want; } scal[] = {
      {KI, INT64_MAX, INT64_MIN, 0}, {KI, INT64_MAX, INT64_MAX, 1}, {KI, INT64_MIN, INT64_MIN, 1},
      {KI, 0, 0, 1}, {KI, 31, 32, 0}, {KI, -1, 1, 0}, {KI, COLL_A, COLL_B, 0},
      {KB, 1, 2, 0}, {KB, 0, -1, 0}, {KB, INT64_MIN, INT64_MIN, 1}, {KB, 1, INT64_MAX, 0},
      {KBAD, 4, 4, 1}, {KBAD, 4, 5, 0}, {KBAD, 0, 0, 1}, {KBAD, INT64_MAX, INT64_MIN, 0}};
  for (size_t i = 0; i < sizeof scal / sizeof *scal; i++) {
    CHECK(osprey_map_keys_equal(scal[i].kt, scal[i].a, scal[i].b) == scal[i].want);
    CHECK(osprey_map_keys_equal(scal[i].kt, scal[i].b, scal[i].a) == scal[i].want);
    CHECK(osprey_map_keys_equal(scal[i].kt, scal[i].a, scal[i].a) == 1);
  }
}
/* [BUILTIN-MAP-GET] [TYPE-MAP-LOOKUP] the Result-shaped lookup: a present key
   answers 1 and writes its value, even when that value is 0; a missing key
   answers 0 (codegen's Error) and writes nothing. get and contains agree. */
void test_try_get_matrix(void) {
  static const struct { int64_t key; int present; int64_t value; } rows[] = {
      {5, 1, 0}, {INT64_MIN, 1, INT64_MAX}, {INT64_MAX, 1, INT64_MIN}, {-1, 1, 1}, {1, 1, -1},
      {0, 0, 0}, {4, 0, 0}, {6, 0, 0}, {-2, 0, 0}, {2, 0, 0}, {INT64_MIN + 1, 0, 0},
      {INT64_MAX - 1, 0, 0}, {ABSENT_KEY, 0, 0}, {0x5555555555555555, 0, 0},
      {-0x5555555555555555, 0, 0}, {1 << 20, 0, 0}};
  OspreyMap *m = osprey_map_set_of(osprey_map_empty(KI), 5, 0, 0);
  m = osprey_map_set_of(m, INT64_MIN, INT64_MAX, 0);
  m = osprey_map_set_of(m, INT64_MAX, INT64_MIN, 0);
  m = osprey_map_set_of(m, -1, 1, 0);
  m = osprey_map_set_of(m, 1, -1, 0);
  MapSnap s = snap_map(m);
  for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
    int64_t out = SENTINEL;
    CHECK(osprey_map_try_get(m, rows[i].key, &out) == rows[i].present);
    CHECK(out == (rows[i].present ? rows[i].value : SENTINEL));
    CHECK(osprey_map_contains(m, rows[i].key) == rows[i].present);
    CHECK(osprey_map_get(m, rows[i].key) == rows[i].value);
  }
  chk_unchanged(m, &s); chk_map(m, 5);
}
/* [BUILTIN-COLLECTION-ISEMPTY] [BUILTIN-COLLECTION-LENGTH] [BUILTIN-MAP]
   [MEM-BACKENDS-ELEMENTS] a NULL map is the empty map, Map() of every key type
   is a fresh header with no root, no entries and no value kind, and a lookup
   on an empty map writes nothing. */
void test_null_map_contract(void) {
  static const OspreyKeyType kts[] = {KI, KS, KB, KBAD};
  int64_t out = SENTINEL, k = 0, v = 0;
  CHECK(osprey_map_length(NULL) == 0); CHECK(osprey_map_contains(NULL, 0) == 0);
  CHECK(osprey_map_contains(NULL, 5) == 0); CHECK(osprey_map_remove(NULL, 5) == NULL);
  CHECK(osprey_map_try_get(NULL, 5, &out) == 0); CHECK(out == SENTINEL);
  CHECK(osprey_map_key_managed(NULL) == 0); CHECK(osprey_map_value_managed(NULL) == 0);
  OspreyMapIter *it = osprey_map_iter_new(NULL);
  CHECK(it != NULL); CHECK(osprey_map_iter_next(it, &k, &v) == 0); osprey_map_iter_free(it);
  for (size_t i = 0; i < sizeof kts / sizeof *kts; i++) {
    OspreyMap *e = osprey_map_empty(kts[i]);
    chk_map(e, 0); CHECK(e->key_type == kts[i]); CHECK(e->value_managed == 0);
    CHECK(e != osprey_map_empty(kts[i]));
    chk_absent(e, 0); CHECK(osprey_map_remove(e, 1) == e);
    CHECK(osprey_map_try_get(e, 1, &out) == 0); CHECK(out == SENTINEL);
  }
}
/* [BUILTIN-MAP-SET] "replacing any prior binding": over every key and value
   permutation, re-setting the key keeps the length, shows the new value and
   leaves the first version intact; re-setting the identical value still mints
   a distinct header of equal content [TYPE-MAP-OPS]. */
void test_set_replace_matrix(void) {
  static const int64_t values[] = {0, 1, -1, INT64_MAX, INT64_MIN, INT64_MAX - 1, INT64_MIN + 1,
      0x5555555555555555, -0x5555555555555555, 42, -42, INT32_MAX, INT32_MIN};
  static const int64_t keys[] = {0, 1, -1, INT64_MIN, INT64_MAX, ABSENT_KEY, COLL_A, COLL_B};
  const size_t nv = sizeof values / sizeof *values, nk = sizeof keys / sizeof *keys;
  for (size_t k = 0; k < nk; k++)
    for (size_t v = 0; v < nv; v++) {
      int64_t next = values[(v + 1) % nv];
      OspreyMap *first = osprey_map_set_of(osprey_map_empty(KI), keys[k], values[v], 0);
      MapSnap a = snap_map(first);
      OspreyMap *second = osprey_map_set_of(first, keys[k], next, 0);
      CHECK(second != first && second->root != first->root);
      chk_map(second, 1); CHECK(osprey_map_get(second, keys[k]) == next);
      chk_unchanged(first, &a); CHECK(osprey_map_get(first, keys[k]) == values[v]);
      OspreyMap *same = osprey_map_set_of(second, keys[k], next, 0);
      CHECK(same != second && same->root != second->root); chk_map(same, 1);
      CHECK(map_fp(same) == map_fp(second));
    }
}
/* [BUILTIN-MAP-REMOVE] "a missing key leaves the map unchanged": the very
   same map comes back [GC-ARC-PERCEUS], header and content untouched, over
   every base shape and keys in the gaps and at the limits. */
void test_remove_absent_matrix(void) {
  static const int64_t absent[] = {-1, ABSENT_KEY, -ABSENT_KEY, SMALL_N, SMALL_N + 1, SMALL_N * 2,
      INT64_MAX, INT64_MIN, INT64_MAX - 1, INT64_MIN + 1, 0x55555555, 1 << 20, (1 << 20) + 1,
      INT32_MAX, INT32_MIN};
  OspreyMap *bases[] = {osprey_map_empty(KI), osprey_map_set_of(osprey_map_empty(KI), 1, 1, 0),
                        make_int_map(0, SMALL_N), make_coll_map()};
  for (size_t b = 0; b < sizeof bases / sizeof *bases; b++) {
    MapSnap s = snap_map(bases[b]);
    int64_t len = osprey_map_length(bases[b]);
    for (size_t i = 0; i < sizeof absent / sizeof *absent; i++)
      CHECK(osprey_map_remove(bases[b], absent[i]) == bases[b]);
    chk_unchanged(bases[b], &s); chk_map(bases[b], len);
  }
  OspreyMap *sm = make_str_map();
  MapSnap s = snap_map(sm);
  CHECK(osprey_map_remove(sm, skey("nope")) == sm); CHECK(osprey_map_remove(sm, skey("")) == sm);
  CHECK(osprey_map_remove(sm, 0) == sm); CHECK(osprey_map_remove(sm, skey("Alice")) == sm);
  CHECK(osprey_map_remove(sm, skey("heidi ")) == sm);
  chk_unchanged(sm, &s); chk_map(sm, STR_KEYS);
}
/* [BUILTIN-MAP-GET] [BUILTIN-MAP-SET] [BUILTIN-MAP-CONTAINS] [BUILTIN-MAP-REMOVE]
   [TYPE-MAP-LOOKUP] extreme keys on an empty source: each becomes a
   well-formed one-entry map with its value, its neighbour stays absent and
   alias-returns on remove, and the empty source stays empty. */
void test_key_boundary_matrix(void) {
  static const int64_t keys[] = {0, 1, -1, 2, -2, 7, -7, 31, 32, 33, 63, 64, 65, 127, 128, 129,
      255, 256, 257, 1023, 1024, 1025, INT64_MAX, INT64_MIN, INT64_MAX - 1, INT64_MIN + 1, 42, -42,
      99, -99, 1000, -1000, 0x55555555, 0x2AAAAAAA, -0x55555555, INT32_MAX, INT32_MIN,
      INT64_MAX / 2, INT64_MIN / 2, 123456789, -123456789, COLL_A, COLL_B, 1 << 20, -(1 << 20)};
  OspreyMap *empty = osprey_map_empty(KI);
  MapSnap s = snap_map(empty);
  for (size_t i = 0; i < sizeof keys / sizeof *keys; i++) {
    int64_t key = keys[i], other = key == INT64_MAX ? INT64_MIN : key + 1;
    OspreyMap *m = osprey_map_set_of(empty, key, key ^ INT64_MIN, 0);
    chk_map(m, 1); CHECK(osprey_map_get(m, key) == (key ^ INT64_MIN));
    CHECK(osprey_map_contains(m, other) == 0); chk_absent(m, other);
    CHECK(osprey_map_remove(m, other) == m);
  }
  chk_unchanged(empty, &s); chk_map(empty, 0);
}
/* One keys/values walk [BUILTIN-MAP-KEYS] [BUILTIN-MAP-VALUES]: every pair
   the cursor yields is the container's own (try_get agrees with the value,
   a BORROW [MEM-BACKENDS-ELEMENTS]), and exhaustion writes nothing. Returns
   the number of pairs copied into keys[]/vals[]. */
static int64_t walk_pairs(OspreyMap *m, int64_t *keys, int64_t *vals) {
  OspreyMapIter *it = osprey_map_iter_new(m);
  int64_t n = 0, got = SENTINEL;
  while (osprey_map_iter_next(it, &keys[n], &vals[n]) == 1) {
    CHECK(osprey_map_try_get(m, keys[n], &got) == 1); CHECK(got == vals[n]);
    n++;
  }
  CHECK(osprey_map_iter_next(it, &keys[n], &vals[n]) == 0); /* stays exhausted */
  CHECK(keys[n] == SENTINEL && vals[n] == SENTINEL);        /* and writes nothing */
  osprey_map_iter_free(it);
  return n;
}
/* [BUILTIN-MAP-KEYS] [BUILTIN-MAP-VALUES] [BUILTIN-COLLECTION-LENGTH] over
   every base shape including NULL: a walk yields exactly length distinct
   keys, a second walk yields the same sequence (values follow keys), and the
   map is byte-for-byte as it was afterwards [TYPE-MAP-OPS]. */
void test_iter_matrix(void) {
  OspreyMap *bad = osprey_map_set_of(osprey_map_empty(KBAD), 4, 40, 0);
  OspreyMap *maps[] = {NULL, osprey_map_empty(KI), osprey_map_set_of(osprey_map_empty(KI), 1, 1, 0),
                       make_int_map(0, SMALL_N), make_coll_map(), make_str_map(), bad,
                       osprey_map_set_of(osprey_map_empty(KB), 0, 7, 0)};
  int64_t keys[SMALL_N + 2], vals[SMALL_N + 2], again[SMALL_N + 2], again_v[SMALL_N + 2];
  for (size_t i = 0; i < sizeof maps / sizeof *maps; i++) {
    OspreyMap *m = maps[i];
    MapSnap s = {0};
    if (m != NULL) s = snap_map(m);
    for (size_t j = 0; j < SMALL_N + 2; j++) keys[j] = vals[j] = again[j] = again_v[j] = SENTINEL;
    int64_t n = walk_pairs(m, keys, vals);
    CHECK(n == osprey_map_length(m));
    for (int64_t a = 0; a < n; a++)
      for (int64_t b = a + 1; b < n; b++) CHECK(keys[a] != keys[b]); /* no duplicates */
    if (m != NULL) CHECK(n == walk_pairs(m, again, again_v));
    for (int64_t a = 0; a < n; a++) CHECK(again[a] == keys[a] && again_v[a] == vals[a]);
    if (m != NULL) chk_unchanged(m, &s);
  }
  osprey_map_iter_free(NULL); /* tolerated, like free(NULL) */
}
