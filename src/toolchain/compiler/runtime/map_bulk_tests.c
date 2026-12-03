// Bulk map operations: merge (with collisions), the builder over every key
// type, scale, the entry-ownership flags and the iterator lifecycle. Part of
// the map_tests suite; see map_tests_shared.h.
#include "map_tests_shared.h"

/* The suite's units allocate through the GC shim; the injector replaces the
   real allocator underneath it, so a large block's refusal reaches the map. */
#undef malloc
#undef calloc
#undef realloc
#undef free
#include "test_alloc.h"

/* [BUILTIN-MAP-MERGE] [TYPE-MAP-OPS] right bias for one key pair: right's
   value wins on b and left's survives on a (one entry when a == b); the
   union has one entry per distinct key; swapping the operands swaps the
   winner; both sources stay byte-for-byte as they were [GC-ARC-PERCEUS]. */
static void merge_pair(int64_t a, int64_t b) {
  OspreyMap *left = osprey_map_set_of(osprey_map_empty(KI), a, 11, 0);
  OspreyMap *right = osprey_map_set_of(osprey_map_empty(KI), b, 22, 0);
  MapSnap l = snap_map(left), r = snap_map(right);
  int64_t both = (a == b) ? 1 : 2;
  OspreyMap *m = osprey_map_merge(left, right);
  chk_map(m, both); chk_entry(m, b, 22); chk_absent(m, ABSENT_KEY);
  if (a != b) chk_entry(m, a, 11);
  chk_unchanged(left, &l); chk_unchanged(right, &r);
  OspreyMap *flipped = osprey_map_merge(right, left);
  chk_map(flipped, both); chk_entry(flipped, a, 11);
  if (a != b) chk_entry(flipped, b, 22);
  chk_unchanged(left, &l); chk_unchanged(right, &r);
}
/* The same rule over empty-adjacent, boundary and extreme key pairs. */
void test_merge_matrix(void) {
  static const int64_t keys[][2] = {
    {0, 0}, {0, 1}, {1, 0}, {1, 1}, {-1, -1}, {-1, 1}, {1, -1}, {2, 3}, {3, 2}, {31, 32},
    {32, 31}, {32, 32}, {33, 33}, {63, 64}, {64, 63}, {64, 64}, {127, 128}, {128, 127},
    {255, 256}, {256, 255}, {1023, 1024}, {1024, 1023}, {INT64_MAX, INT64_MAX},
    {INT64_MIN, INT64_MIN}, {INT64_MIN, INT64_MAX}, {INT64_MAX, INT64_MIN},
    {INT64_MAX - 1, INT64_MAX}, {INT64_MIN + 1, INT64_MIN}, {42, 42}, {42, -42}, {-42, 42},
    {99, 100}, {100, 99}, {1000, -1000}, {-1000, 1000}, {INT32_MAX, INT32_MIN},
    {INT32_MIN, INT32_MAX}, {123456789, 123456789}, {123456789, -123456789},
    {-123456789, 123456789}, {COLL_A, COLL_B}, {COLL_B, COLL_A}, {COLL_C, COLL_D}};
  for (size_t i = 0; i < sizeof keys / sizeof *keys; i++)
    merge_pair(keys[i][0], keys[i][1]);
}
/* [BUILTIN-MAP-MERGE] [GC-ARC-PERCEUS] a NULL or empty operand contributes
   nothing, so the other operand comes back verbatim (the alias return carries
   the caller's reference), under every key type; a self-merge keeps the
   content [TYPE-MAP-OPS]. */
void test_merge_alias_matrix(void) {
  static const OspreyKeyType kts[] = {KI, KS, KB, KBAD};
  CHECK(osprey_map_merge(NULL, NULL) == NULL);
  for (size_t i = 0; i < sizeof kts / sizeof *kts; i++) {
    int64_t key = kts[i] == KS ? skey("alice") : 7;
    OspreyMap *e = osprey_map_empty(kts[i]);
    OspreyMap *m = osprey_map_set_of(e, key, 70, 0);
    MapSnap s = snap_map(m);
    CHECK(osprey_map_merge(NULL, e) == e); /* an empty left side yields right verbatim */
    CHECK(osprey_map_length(osprey_map_merge(e, NULL)) == 0); /* empty U empty is empty */
    CHECK(osprey_map_merge(NULL, m) == m); CHECK(osprey_map_merge(m, NULL) == m);
    CHECK(osprey_map_merge(e, e) == e); CHECK(osprey_map_merge(e, m) == m);
    CHECK(osprey_map_merge(m, e) == m);
    OspreyMap *self = osprey_map_merge(m, m);
    chk_map(self, 1); chk_entry(self, key, 70); CHECK(osprey_map_key_managed(self) == (kts[i] == KS));
    chk_unchanged(m, &s); chk_map(e, 0);
  }
}

void test_merge(void) {
  OspreyMap *e = osprey_map_empty(KI);
  OspreyMap *a = osprey_map_empty(KI);
  OspreyMap *b = osprey_map_empty(KI);
  for (int64_t i = 0; i < OVER_N; i++) {
    a = osprey_map_set_of(a, i, 100 + i, 0);
    b = osprey_map_set_of(b, i + HALF_OVER, 200 + i + HALF_OVER, 0);
  }
  OspreyMap *m = osprey_map_merge(a, b);
  CHECK(osprey_map_length(m) == OVER_N + HALF_OVER);
  for (int64_t i = 0; i < HALF_OVER; i++) chk_entry(m, i, 100 + i);
  for (int64_t i = HALF_OVER; i < OVER_N + HALF_OVER; i++)
    chk_entry(m, i, 200 + i); /* b wins the overlap and owns the tail */
  CHECK(osprey_map_length(a) == OVER_N); CHECK(osprey_map_length(b) == OVER_N);
  for (int64_t i = 0; i < OVER_N; i++) {
    chk_entry(a, i, 100 + i); /* both sources unchanged */
    CHECK(osprey_map_contains(b, i) == (i < HALF_OVER ? 0 : 1));
  }
  /* empty / NULL operands alias-return the other side verbatim */
  CHECK(osprey_map_merge(e, a) == a); CHECK(osprey_map_merge(a, e) == a);
  CHECK(osprey_map_merge(e, e) == e); CHECK(osprey_map_merge(NULL, a) == a);
  CHECK(osprey_map_merge(a, NULL) == a);
  CHECK(osprey_map_merge(NULL, NULL) == NULL);
  OspreyMap *self = osprey_map_merge(a, a); /* self-merge preserves content */
  CHECK(osprey_map_length(self) == OVER_N);
  for (int64_t i = 0; i < OVER_N; i++) chk_entry(self, i, 100 + i);
}
void test_merge_collision(void) {
  OspreyMap *cm = make_coll_map();
  OspreyMap *cb =
      osprey_map_set_of(osprey_map_empty(KB), ABSENT_COLL,
                         ABSENT_COLL * VAL_MUL, 0);
  OspreyMap *merged = osprey_map_merge(cm, cb);
  CHECK(osprey_map_length(merged) == COLL_N + 2);
  chk_entry(merged, ABSENT_COLL, ABSENT_COLL * VAL_MUL);
  chk_entry(merged, 0, 0);
  for (int32_t i = 0; i < COLL_N; i++)
    chk_entry(merged, COLL_KEYS[i], COLL_KEYS[i] * VAL_MUL);
  CHECK(drain(merged, 0, ABSENT_COLL + 1) == COLL_N + 2);
  chk_coll_map(cm); CHECK(osprey_map_length(cb) == 1); chk_absent(cb, 0);
}
void test_builder(void) {
  OspreyMapBuilder *eb = osprey_map_builder_new(KI);
  CHECK(eb != NULL);
  OspreyMap *zero = osprey_map_builder_seal(eb); /* sealing an empty builder */
  CHECK(zero->root == NULL); CHECK(osprey_map_length(zero) == 0);
  CHECK(zero->key_type == KI); chk_absent(zero, 0);
  OspreyMapBuilder *b = osprey_map_builder_new(KI);
  for (int64_t i = 0; i < SMALL_N; i++) osprey_map_builder_put_of(b, i, i * VAL_MUL, 0);
  for (int64_t i = 0; i < SMALL_N; i += 10)
    osprey_map_builder_put_of(b, i, i * VAL_MUL, 0); /* duplicates must not grow */
  osprey_map_builder_put_of(b, 0, 0, 0);
  OspreyMap *built = osprey_map_builder_seal(b);
  chk_int_range(built, 0, SMALL_N); CHECK(drain(built, 0, SMALL_N) == SMALL_N);
}
void test_builder_key_types(void) {
  OspreyMapBuilder *sb = osprey_map_builder_new(KS);
  for (int64_t i = 0; i < STR_KEYS; i++)
    osprey_map_builder_put_of(sb, skey(STRS[i]), i * VAL_MUL, 0);
  char alias[STR_BUF];
  (void)snprintf(alias, sizeof(alias), "%s", STRS[2]);
  osprey_map_builder_put_of(sb, skey(alias), -3, 0); /* duplicate via an alias */
  OspreyMap *sm = osprey_map_builder_seal(sb);
  CHECK(sm->key_type == KS); CHECK(osprey_map_length(sm) == STR_KEYS);
  chk_entry(sm, skey(STRS[2]), -3);
  for (int64_t i = 0; i < STR_KEYS; i++)
    CHECK(osprey_map_contains(sm, skey(STRS[i])) == 1);
  /* A BOOL-keyed builder drives assoc through the collision path. */
  OspreyMapBuilder *bb = osprey_map_builder_new(KB);
  osprey_map_builder_put_of(bb, 0, 0, 0);
  for (int32_t i = 0; i < COLL_N; i++)
    osprey_map_builder_put_of(bb, COLL_KEYS[i], COLL_KEYS[i] * VAL_MUL, 0);
  osprey_map_builder_put_of(bb, COLL_KEYS[0], COLL_KEYS[0] * VAL_MUL, 0);
  OspreyMap *bm = osprey_map_builder_seal(bb);
  chk_coll_map(bm); (void)chk_coll(bm, (uint32_t)COLL_N);
  CHECK(drain(bm, 0, COLL_KEYS[COLL_N - 1] + 1) == COLL_N + 1);
}
void test_scale(void) {
  OspreyMap *m = make_int_map(0, SCALE_N);
  chk_int_range(m, 0, SCALE_N); CHECK(drain(m, 0, SCALE_N) == SCALE_N);
  /* Remove every odd key; the evens stay intact and the source survives. */
  OspreyMap *half = m;
  for (int64_t i = 1; i < SCALE_N; i += 2) half = osprey_map_remove(half, i);
  CHECK(osprey_map_length(half) == SCALE_N / 2);
  for (int64_t i = 0; i < SCALE_N; i++)
    CHECK(osprey_map_contains(half, i) == ((i % 2 == 0) ? 1 : 0));
  for (int64_t i = 0; i < SCALE_N; i += 2)
    CHECK(osprey_map_get(half, i) == i * VAL_MUL);
  chk_int_range(m, 0, SCALE_N);
  OspreyMap *hi = make_int_map(MERGE_LO, MERGE_HI); /* two large maps merged */
  OspreyMap *big = osprey_map_merge(m, hi);
  chk_int_range(big, 0, MERGE_HI); chk_int_range(m, 0, SCALE_N);
  chk_int_range(hi, MERGE_LO, MERGE_HI);
  CHECK(drain(big, 0, MERGE_HI) == MERGE_HI);
}
/* The entry-ownership flag surface [MEM-BACKENDS-ELEMENTS]: the KEY side is
   discriminated by the key type (STRING managed, INT/BOOL scalar), and an
   inserted value's kind comes from the caller. Remove and merge preserve it. */
void test_entry_kind_flags(void) {
  CHECK(osprey_map_key_managed(osprey_map_empty(KI)) == 0);
  CHECK(osprey_map_key_managed(osprey_map_empty(KB)) == 0);
  CHECK(osprey_map_key_managed(osprey_map_empty(KS)) == 1);
  OspreyMap *e = osprey_map_empty(KI);
  CHECK(osprey_map_value_managed(e) == 0);
  OspreyMap *mv = osprey_map_set_of(e, 1, 10, 1);
  CHECK(osprey_map_value_managed(mv) == 1);
  CHECK(osprey_map_get(mv, 1) == 10);
  CHECK(osprey_map_value_managed(e) == 0); /* the source is never stamped */
  OspreyMap *extended = osprey_map_set_of(mv, 2, 20, 1);
  CHECK(osprey_map_value_managed(extended) == 1);
  CHECK(osprey_map_length(extended) == 2 && osprey_map_get(extended, 2) == 20);
  CHECK(osprey_map_value_managed(osprey_map_remove(extended, 1)) == 1);
  CHECK(osprey_map_value_managed(osprey_map_merge(mv, extended)) == 1);
  OspreyMapBuilder *b = osprey_map_builder_new(KI);
  CHECK(b != NULL);
  osprey_map_builder_put_of(b, 1, 100, 1); /* latches on first put */
  osprey_map_builder_put_of(b, 2, 200, 1);
  OspreyMap *sealed = osprey_map_builder_seal(b);
  CHECK(osprey_map_value_managed(sealed) == 1);
  CHECK(osprey_map_get(sealed, 1) == 100 && osprey_map_get(sealed, 2) == 200);
}
/* [MEM-BACKENDS-ELEMENTS] the flags for one key type x value kind: the KEY
   side comes from the key type alone, the VALUE side from the insertion, and
   set, remove, merge and the builder all carry it to every later version. */
static void flags_case(OspreyKeyType kt, int vm) {
  int km = kt == KS;
  int64_t k1 = km ? skey("alice") : 5, k2 = km ? skey("bob") : 9;
  int64_t absent = km ? skey("zz") : ABSENT_KEY;
  OspreyMap *e = osprey_map_empty(kt);
  CHECK(osprey_map_key_managed(e) == km); CHECK(osprey_map_value_managed(e) == 0);
  OspreyMap *m = osprey_map_set_of(e, k1, 50, vm), *n = osprey_map_set_of(e, k2, 90, vm);
  CHECK(osprey_map_key_managed(m) == km); CHECK(osprey_map_value_managed(m) == vm);
  OspreyMap *gone = osprey_map_remove(m, k1);
  CHECK(osprey_map_value_managed(gone) == vm); CHECK(osprey_map_key_managed(gone) == km);
  CHECK(osprey_map_value_managed(osprey_map_remove(m, absent)) == vm);
  OspreyMap *both = osprey_map_merge(m, n);
  CHECK(osprey_map_value_managed(both) == vm); CHECK(osprey_map_key_managed(both) == km);
  chk_map(both, 2); chk_entry(both, k1, 50); chk_entry(both, k2, 90);
  CHECK(osprey_map_value_managed(e) == 0); /* the source is never stamped */
  OspreyMapBuilder *b = osprey_map_builder_new(kt);
  osprey_map_builder_put_of(b, k1, 500, vm); /* every put stamps its kind */
  osprey_map_builder_put_of(b, k2, 600, vm);
  OspreyMap *sealed = osprey_map_builder_seal(b);
  CHECK(osprey_map_value_managed(sealed) == vm); CHECK(osprey_map_key_managed(sealed) == km);
  chk_map(sealed, 2); chk_entry(sealed, k1, 500); chk_entry(sealed, k2, 600);
}
void test_flags_matrix(void) {
  static const OspreyKeyType kts[] = {KI, KS, KB, KBAD};
  for (size_t i = 0; i < sizeof kts / sizeof *kts; i++)
    for (int vm = 0; vm < 2; vm++) flags_case(kts[i], vm);
}

/* [BUILTIN-MAP-KEYS]/[BUILTIN-MAP-VALUES] cursors: a full walk yields every
   entry exactly once, exhaustion is stable, and the dedicated free entry
   point releases the cursor (codegen must call it once per finished walk). */
void test_iter_lifecycle(void) {
  OspreyMap *m = osprey_map_empty(KI);
  for (int64_t k = 0; k < PREFIX_N; k++) {
    m = osprey_map_set_of(m, k, k * VAL_MUL, 0);
  }
  OspreyMapIter *it = osprey_map_iter_new(m);
  CHECK(it != NULL);
  int64_t key = 0;
  int64_t value = 0;
  int64_t seen_mask = 0;
  int64_t seen = 0;
  while (osprey_map_iter_next(it, &key, &value) == 1) {
    CHECK(key >= 0 && key < PREFIX_N);
    CHECK(value == key * VAL_MUL);
    CHECK((seen_mask & ((int64_t)1 << key)) == 0); /* no duplicates */
    seen_mask |= (int64_t)1 << key;
    seen++;
  }
  CHECK(seen == PREFIX_N);
  CHECK(osprey_map_iter_next(it, &key, &value) == 0); /* stays exhausted */
  osprey_map_iter_free(it);
  osprey_map_iter_free(NULL); /* tolerated, like free(NULL) */
}

/* [GC-ARC-PERCEUS] a version chain nobody holds is reclaimed whole: a few
   thousand derived versions, built in a frame that keeps no pointer once it
   returns, leave the live set no higher than it was once the collector ran
   [MEM-BACKENDS-ELEMENTS]. */
#define CHAIN_VERSIONS 3000
size_t osp_gc_live_objects(void);
__attribute__((noinline)) static void build_hidden_chain(void) {
  OspreyMap *m = make_int_map(0, 32);
  for (int64_t i = 0; i < CHAIN_VERSIONS; i++) m = osprey_map_set_of(m, 32 + i, i, 0);
  for (int64_t i = 0; i < CHAIN_VERSIONS; i++) m = osprey_map_remove(m, 32 + i);
  for (int64_t i = 0; i < 24; i++) m = osprey_map_remove(m, i);
  CHECK(osprey_map_length(m) == 8); chk_int_range(m, 24, 32);
}
__attribute__((noinline)) static void scrub_stack(void) {
  volatile unsigned char pad[1 << 16];
  for (size_t i = 0; i < sizeof pad; i++) pad[i] = 0;
}
void test_versions_reclaimed(void) {
  scrub_stack(); osp_collect(); osp_collect();
  size_t baseline = osp_gc_live_objects();
  build_hidden_chain();
  scrub_stack(); osp_collect(); osp_collect();
  CHECK(osp_gc_live_objects() <= baseline);
}

/* A BOOL-key collision node this wide keeps its keys in a block larger than a
   GC page serves, so each copy is one real allocation of exactly REFUSED_BYTES. */
#define REFUSED_WORDS 1024
#define REFUSED_BYTES ((size_t)REFUSED_WORDS * sizeof(int64_t))
static OspreyMap *g_refused_map;
static int64_t g_refused_key;

static void refused_set(void) {
  (void)osprey_map_set_of(g_refused_map, g_refused_key, g_refused_key, 0);
}
static void refused_remove(void) {
  (void)osprey_map_remove(g_refused_map, g_refused_key);
}

static void refuse_collision_block(void) { osp_alloc_fail_size(REFUSED_BYTES); }

/* [FAILURE-EXPLICIT] A refused map block ends the run naming the request,
   never a memcpy through NULL (#409). */
static void map_refused(void (*op)(void)) {
  CHECK(osp_child_refusal_names(refuse_collision_block, op,
                                "osprey: allocation refused: map request_bytes=8192"));
}

static OspreyMap *bool_collision(int64_t count) {
  OspreyMap *m = osprey_map_empty(KB);
  for (int64_t k = 1; k <= count; k++) m = osprey_map_set_of(m, k, k, 0);
  CHECK(osprey_map_length(m) == count);
  return m;
}

/* Growing a collision to REFUSED_WORDS keys, and shrinking one to it, each
   need a refused block: both stop by name. The parent, never armed, then does
   both and keeps every entry. */
void test_refused_collision_blocks_end_the_run_by_name(void) {
  g_refused_map = bool_collision(REFUSED_WORDS - 1);
  g_refused_key = REFUSED_WORDS;
  map_refused(refused_set);
  OspreyMap *grown = osprey_map_set_of(g_refused_map, REFUSED_WORDS, REFUSED_WORDS, 0);
  g_refused_map = osprey_map_set_of(grown, REFUSED_WORDS + 1, REFUSED_WORDS + 1, 0);
  g_refused_key = 1;
  map_refused(refused_remove);
  OspreyMap *shrunk = osprey_map_remove(g_refused_map, 1);
  CHECK(osprey_map_length(grown) == REFUSED_WORDS);
  CHECK(osprey_map_length(shrunk) == REFUSED_WORDS);
  chk_absent(shrunk, 1);
  for (int64_t k = 2; k <= REFUSED_WORDS + 1; k++) chk_entry(shrunk, k, k);
}
