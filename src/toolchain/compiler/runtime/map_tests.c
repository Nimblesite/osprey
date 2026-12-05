#include "map_runtime_internal.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
/*
 * Vanilla-C src/osprey/tests for map_runtime.c + map_runtime_hamt.c. assert()-driven,
 * non-zero exit on failure. Build (all warnings are errors):
 *   cc -O2 -D_FORTIFY_SOURCE=2 -fstack-protector-strong -Werror -Wall -Wextra \
 *      -ftrapv -std=c11 -D_GNU_SOURCE -o map_tests \
 *      map_tests.c map_runtime.c map_runtime_hamt.c memory_gc.c
 * Covers the runtime half of the map builtins [BUILTIN-MAP], [BUILTIN-MAP-GET],
 * [BUILTIN-MAP-SET], [BUILTIN-MAP-REMOVE], [BUILTIN-MAP-MERGE],
 * [BUILTIN-MAP-CONTAINS], [BUILTIN-COLLECTION-LENGTH] and the iteration behind
 * [BUILTIN-MAP-KEYS] / [BUILTIN-MAP-VALUES]
 * (docs/specs/runtime/0012-Built-InFunctions.md), plus
 * [TYPE-MAP] / [TYPE-MAP-LOOKUP] / [TYPE-MAP-OPS] and container ownership
 * [MEM-BACKENDS-ELEMENTS] / [GC-ARC-PERCEUS] for INT / STRING / BOOL keys:
 * persistence of every source map, pointer-identical alias returns, all three
 * node kinds asserted structurally, every collision / internal-node branch,
 * iteration, the builder, and a 20k-key scale pass.
 * BOOL keys hash to two buckets (0, 1) while equality stays `==`, so distinct
 * non-zero BOOL keys are a full 32-bit hash collision: that is how
 * NODE_COLLISION is forced, under CHAIN_LEVELS single-child internals — the
 * deepest spine a 32-bit / 5-bit HAMT builds, and exactly the iterator stack.
 */
#include "map_tests_shared.h"

uint64_t g_asserts;

/* Tests ------------------------------------------------------------ */
static void test_hash_and_equality(void) {
  char copy[STR_BUF];
  (void)snprintf(copy, sizeof(copy), "%s", STRS[0]);
  CHECK(skey(STRS[0]) != skey(copy));
  /* the splitmix64 finalizer maps 0 to 0; elsewhere only determinism holds */
  CHECK(osprey_map_hash_key(KI, 0) == 0u);
  CHECK(osprey_map_hash_key(KI, 7) == osprey_map_hash_key(KI, 7));
  CHECK(osprey_map_hash_key(KI, 7) != osprey_map_hash_key(KI, 8));
  CHECK(osprey_map_hash_key(KB, 0) == 0u);
  CHECK(osprey_map_hash_key(KB, 1) == COLL_HASH);
  CHECK(osprey_map_hash_key(KB, -5) == COLL_HASH);
  CHECK(osprey_map_hash_key(KB, ABSENT_COLL) == COLL_HASH);
  CHECK(osprey_map_hash_key(KS, 0) == 0u); /* NULL string */
  CHECK(osprey_map_hash_key(KS, skey("")) == FNV_BASIS);
  CHECK(osprey_map_hash_key(KS, skey(STRS[0])) ==
        osprey_map_hash_key(KS, skey(copy)));
  CHECK(osprey_map_hash_key(KS, skey(STRS[0])) !=
        osprey_map_hash_key(KS, skey(STRS[1])));
  CHECK(osprey_map_hash_key(KBAD, 1) == 0u);
  CHECK(osprey_map_keys_equal(KI, 5, 5) == 1);
  CHECK(osprey_map_keys_equal(KI, 5, 6) == 0);
  CHECK(osprey_map_keys_equal(KI, -1, -1) == 1);
  CHECK(osprey_map_keys_equal(KB, 0, 0) == 1);
  CHECK(osprey_map_keys_equal(KB, 1, 3) == 0);
  CHECK(osprey_map_keys_equal(KBAD, 4, 4) == 1);
  /* strings: pointer fast path, strcmp path, mismatch, every NULL spelling */
  CHECK(osprey_map_keys_equal(KS, skey(STRS[0]), skey(STRS[0])) == 1);
  CHECK(osprey_map_keys_equal(KS, skey(STRS[0]), skey(copy)) == 1);
  CHECK(osprey_map_keys_equal(KS, skey(STRS[0]), skey(STRS[1])) == 0);
  CHECK(osprey_map_keys_equal(KS, 0, skey(STRS[0])) == 0);
  CHECK(osprey_map_keys_equal(KS, skey(STRS[0]), 0) == 0);
  CHECK(osprey_map_keys_equal(KS, 0, 0) == 1);
}
static void test_node_algebra(void) {
  int grew = -1, shrunk = -1;
  int64_t out = 123;
  CHECK(osprey_map_node_lookup(NULL, 0, 0u, 0, KI, &out) == 0); CHECK(out == 123);
  CHECK(osprey_map_node_remove(NULL, 0, 0u, 0, KI, &shrunk) == NULL);
  CHECK(shrunk == 0);
  OspreyMapNode *leaf = osprey_map_node_assoc(NULL, 0, 7u, 5, 50, KI, &grew);
  CHECK(grew == 1); chk_leaf(leaf, 5, 50); CHECK(leaf->hash == 7u);
  CHECK(osprey_map_node_lookup(leaf, 0, 7u, 5, KI, &out) == 1); CHECK(out == 50);
  /* right hash + wrong key, and right key under the wrong hash, both miss */
  CHECK(osprey_map_node_lookup(leaf, 0, 7u, 6, KI, &out) == 0);
  CHECK(osprey_map_node_lookup(leaf, 0, 8u, 5, KI, &out) == 0); CHECK(out == 50);
  /* value replacement: fresh node, unchanged cardinality, source intact */
  OspreyMapNode *same = osprey_map_node_assoc(leaf, 0, 7u, 5, 51, KI, &grew);
  CHECK(grew == 0); CHECK(same != leaf); CHECK(same->leaf_value == 51);
  CHECK(leaf->leaf_value == 50);
  /* A miss yields no replacement and leaves the original leaf readable. */
  CHECK(osprey_map_node_remove(leaf, 0, 7u, 6, KI, &shrunk) == NULL);
  chk_leaf(leaf, 5, 50);
  CHECK(shrunk == 0);
  CHECK(osprey_map_node_remove(leaf, 0, 7u, 5, KI, &shrunk) == NULL);
  CHECK(shrunk == 1);
}
static void test_empty_and_single(void) {
  OspreyMap *m = osprey_map_empty(KI);
  CHECK(m != NULL); CHECK(m->root == NULL); CHECK(m->key_type == KI);
  CHECK(osprey_map_length(m) == 0);
  chk_absent(m, 0); chk_absent(m, ABSENT_KEY);
  CHECK(osprey_map_length(NULL) == 0); CHECK(osprey_map_contains(NULL, 1) == 0);
  CHECK(osprey_map_remove(NULL, 1) == NULL);
  CHECK(osprey_map_remove(m, 5) == m); /* NULL root alias-returns the map */
  CHECK(drain(m, 0, 1) == 0); CHECK(osprey_map_iter_new(NULL) != NULL);
  OspreyMap *one = osprey_map_set_of(m, 1, VAL_MUL, 0);
  CHECK(one != m); chk_leaf(one->root, 1, VAL_MUL);
  CHECK(osprey_map_length(one) == 1);
  chk_entry(one, 1, VAL_MUL); chk_absent(one, 2);
  CHECK(drain(one, 1, 1) == 1);
  CHECK(osprey_map_length(m) == 0); chk_absent(m, 1); /* source untouched */
  OspreyMap *over = osprey_map_set_of(one, 1, 2 * VAL_MUL, 0);
  CHECK(osprey_map_length(over) == 1); chk_entry(over, 1, 2 * VAL_MUL);
  chk_entry(one, 1, VAL_MUL);              /* source untouched */
  CHECK(osprey_map_remove(one, 2) == one); /* absent: same map back */
  OspreyMap *gone = osprey_map_remove(one, 1);
  CHECK(gone != one); CHECK(gone->root == NULL);
  CHECK(osprey_map_length(gone) == 0); chk_absent(gone, 1);
  chk_entry(one, 1, VAL_MUL); CHECK(osprey_map_length(one) == 1);
}
static void test_int_keys_persistent(void) {
  OspreyMap *m = make_int_map(0, SMALL_N);
  chk_int_range(m, 0, SMALL_N);
  CHECK(m->root->kind == NODE_INTERNAL); CHECK(m->root->count > 1u);
  CHECK(__builtin_popcount(m->root->bitmap) == (int)m->root->count);
  CHECK(drain(m, 0, SMALL_N) == SMALL_N);
  /* Overwrite deep inside the trie: the source keeps its value everywhere. */
  OspreyMap *m2 = osprey_map_set_of(m, TINY_N, -99, 0);
  CHECK(osprey_map_length(m2) == SMALL_N); chk_entry(m2, TINY_N, -99);
  chk_int_range(m, 0, SMALL_N);
  for (int64_t i = 0; i < SMALL_N; i++)
    CHECK(osprey_map_get(m2, i) == ((i == TINY_N) ? -99 : i * VAL_MUL));
  /* Re-setting the identical value still yields a distinct header. */
  OspreyMap *m3 = osprey_map_set_of(m, TINY_N, TINY_N * VAL_MUL, 0);
  CHECK(m3 != m); chk_int_range(m3, 0, SMALL_N);
}
static void test_remove_paths(void) {
  OspreyMap *m = make_int_map(0, TINY_N);
  OspreyMap *m2 = osprey_map_remove(m, TINY_N / 2);
  CHECK(m2 != m); CHECK(osprey_map_length(m2) == TINY_N - 1);
  chk_absent(m2, TINY_N / 2);
  for (int64_t i = 0; i < TINY_N; i++)
    CHECK(osprey_map_contains(m2, i) == (i == TINY_N / 2 ? 0 : 1));
  chk_int_range(m, 0, TINY_N); /* source untouched */
  CHECK(osprey_map_remove(m, ABSENT_KEY) == m);
  CHECK(osprey_map_remove(m2, TINY_N / 2) == m2);
  /* Remove every entry: the root must shrink all the way back to NULL. */
  OspreyMap *cleared = m;
  for (int64_t i = 0; i < TINY_N; i++) {
    cleared = osprey_map_remove(cleared, i);
    CHECK(osprey_map_length(cleared) == TINY_N - 1 - i);
  }
  CHECK(cleared->root == NULL); CHECK(drain(cleared, 0, TINY_N) == 0);
  chk_int_range(m, 0, TINY_N);
  /* remove -> set round trip restores the cardinality with the new value. */
  OspreyMap *re = osprey_map_set_of(m2, TINY_N / 2, 7, 0);
  CHECK(osprey_map_length(re) == TINY_N);
  for (int64_t i = 0; i < TINY_N; i++)
    CHECK(osprey_map_get(re, i) == (i == TINY_N / 2 ? 7 : i * VAL_MUL));
}
static void test_string_keys(void) {
  OspreyMap *m = make_str_map();
  CHECK(osprey_map_length(m) == STR_KEYS);
  /* Independent buffers: value equality, never pointer equality. */
  for (int64_t i = 0; i < STR_KEYS; i++) {
    char buf[STR_BUF];
    (void)snprintf(buf, sizeof(buf), "%s", STRS[i]);
    CHECK(skey(buf) != skey(STRS[i])); chk_entry(m, skey(buf), i * VAL_MUL);
  }
  chk_absent(m, skey("missing")); chk_absent(m, skey(""));
  /* Shared prefixes must not alias each other. */
  OspreyMap *p = osprey_map_empty(KS);
  for (int64_t i = 0; i < PREFIX_N; i++)
    p = osprey_map_set_of(p, skey(PREFIXES[i]), i + 1, 0);
  CHECK(osprey_map_length(p) == PREFIX_N);
  for (int64_t i = 0; i < PREFIX_N; i++) chk_entry(p, skey(PREFIXES[i]), i + 1);
}
static void test_string_aliases(void) {
  OspreyMap *m = make_str_map();
  char alias[STR_BUF];
  (void)snprintf(alias, sizeof(alias), "%s", STRS[3]);
  /* Overwrite through a different pointer holding the same bytes. */
  OspreyMap *ov = osprey_map_set_of(m, skey(alias), -1, 0);
  CHECK(osprey_map_length(ov) == STR_KEYS); chk_entry(ov, skey(STRS[3]), -1);
  chk_entry(m, skey(STRS[3]), 3 * VAL_MUL);
  /* Remove through that same alias pointer. */
  OspreyMap *rm = osprey_map_remove(m, skey(alias));
  CHECK(osprey_map_length(rm) == STR_KEYS - 1); chk_absent(rm, skey(STRS[3]));
  chk_entry(m, skey(STRS[3]), 3 * VAL_MUL);
  CHECK(osprey_map_remove(m, skey("nope")) == m);
  OspreyMap *withnull = osprey_map_set_of(m, 0, 42, 0); /* NULL is a legal key */
  CHECK(osprey_map_length(withnull) == STR_KEYS + 1);
  chk_entry(withnull, 0, 42); chk_absent(m, 0);
  CHECK(osprey_map_length(m) == STR_KEYS);
}
static void test_bool_keys(void) {
  OspreyMap *m = osprey_map_set_of(osprey_map_empty(KB), 0, 100, 0);
  chk_leaf(m->root, 0, 100);
  m = osprey_map_set_of(m, 1, 200, 0);
  CHECK(osprey_map_length(m) == 2);
  /* false/true differ in bit 0 only: one internal node holding two leaves. */
  chk_node(m->root, NODE_INTERNAL, BM_BOTH, 2u);
  chk_leaf(m->root->children[0], 0, 100);
  chk_leaf(m->root->children[1], 1, 200);
  chk_entry(m, 0, 100); chk_entry(m, 1, 200);
  OspreyMap *m2 = osprey_map_set_of(m, 1, 999, 0);
  CHECK(osprey_map_length(m2) == 2);
  chk_entry(m2, 1, 999); chk_entry(m2, 0, 100);
  chk_entry(m, 1, 200); /* source untouched */
}
static void test_collision_structure(void) {
  OspreyMap *m = make_coll_map();
  chk_coll_map(m); (void)chk_coll(m, (uint32_t)COLL_N);
  /* Iterating this spine uses exactly the 8-slot iterator stack. */
  CHECK(drain(m, 0, COLL_KEYS[COLL_N - 1] + 1) == COLL_N + 1);
  int shrunk = 1;
  CHECK(osprey_map_node_remove(m->root, 0, COLL_HASH, ABSENT_COLL, KB, &shrunk) == NULL);
  CHECK(shrunk == 0);
  CHECK(osprey_map_remove(m, ABSENT_COLL) == m); /* same hash, absent key */
  chk_coll_map(m);
  /* Two colliding keys are the minimum collision node. */
  OspreyMap *pair = osprey_map_set_of(osprey_map_empty(KB), 0, 0, 0);
  pair = osprey_map_set_of(pair, COLL_KEYS[0], COLL_KEYS[0] * VAL_MUL, 0);
  chk_node(pair->root, NODE_INTERNAL, BM_BOTH, 2u);
  pair = osprey_map_set_of(pair, COLL_KEYS[1], COLL_KEYS[1] * VAL_MUL, 0);
  (void)chk_coll(pair, 2u); CHECK(osprey_map_length(pair) == 3);
  CHECK(drain(pair, 0, COLL_KEYS[1] + 1) == 3);
}
static void test_collision_update_and_insert(void) {
  OspreyMap *m = make_coll_map();
  /* Update an existing entry: same arity, new value, source intact. */
  OspreyMap *up = osprey_map_set_of(m, COLL_KEYS[2], -7, 0);
  CHECK(osprey_map_length(up) == COLL_N + 1);
  chk_node(coll_tail(up), NODE_COLLISION, 0u, (uint32_t)COLL_N);
  for (int32_t i = 0; i < COLL_N; i++)
    CHECK(osprey_map_get(up, COLL_KEYS[i]) ==
          (i == 2 ? -7 : COLL_KEYS[i] * VAL_MUL));
  chk_coll_map(m);
  /* Insert a NEW colliding key: arity grows by one, source intact. */
  OspreyMap *ins = osprey_map_set_of(m, ABSENT_COLL, ABSENT_COLL * VAL_MUL, 0);
  CHECK(osprey_map_length(ins) == COLL_N + 2);
  (void)chk_coll(ins, (uint32_t)COLL_N + 1u);
  chk_entry(ins, ABSENT_COLL, ABSENT_COLL * VAL_MUL); chk_entry(ins, 0, 0);
  CHECK(drain(ins, 0, ABSENT_COLL + 1) == COLL_N + 2);
  chk_coll_map(m);
}
static void test_collision_removal(void) {
  OspreyMap *m = make_coll_map();
  /* Remove from a >2 collision: arity drops, everything else survives. */
  OspreyMap *c = osprey_map_remove(m, COLL_KEYS[0]);
  CHECK(osprey_map_length(c) == COLL_N); chk_absent(c, COLL_KEYS[0]);
  (void)chk_coll(c, (uint32_t)COLL_N - 1u);
  for (int32_t i = 1; i < COLL_N; i++)
    chk_entry(c, COLL_KEYS[i], COLL_KEYS[i] * VAL_MUL);
  /* Removing the LAST slot exercises the zero-length tail memcpy. */
  OspreyMap *cl = osprey_map_remove(c, COLL_KEYS[COLL_N - 1]);
  (void)chk_coll(cl, (uint32_t)COLL_N - 2u);
  chk_absent(cl, COLL_KEYS[COLL_N - 1]);
  CHECK(osprey_map_length(cl) == COLL_N - 1);
  /* Drain down to two, then one more: the collision degenerates to a leaf. */
  OspreyMap *d = c;
  for (int32_t i = 1; i < COLL_N - 2; i++) d = osprey_map_remove(d, COLL_KEYS[i]);
  (void)chk_coll(d, 2u); CHECK(osprey_map_length(d) == 3);
  d = osprey_map_remove(d, COLL_KEYS[COLL_N - 2]);
  chk_leaf(coll_tail(d), COLL_KEYS[COLL_N - 1], COLL_KEYS[COLL_N - 1] * VAL_MUL);
  CHECK(osprey_map_length(d) == 2);
  CHECK(drain(d, 0, COLL_KEYS[COLL_N - 1] + 1) == 2);
  /* Removing that leaf collapses the whole chain and clears a root bit. */
  d = osprey_map_remove(d, COLL_KEYS[COLL_N - 1]);
  chk_node(d->root, NODE_INTERNAL, BM_ZERO, 1u);
  chk_leaf(d->root->children[0], 0, 0); CHECK(osprey_map_length(d) == 1);
  /* Removing the survivor shrinks the last internal node to NULL. */
  d = osprey_map_remove(d, 0);
  CHECK(d->root == NULL); CHECK(osprey_map_length(d) == 0); chk_absent(d, 0);
  chk_coll_map(m); /* the original survived every one of those versions */
}

/* [TYPE-MAP] INT keys COLL_A and COLL_B share their whole 32-bit hash, so the
   trie spends all FULL_LEVELS levels (shifts 0..30) on single children and
   must fall back to a collision node at shift 35, under INT equality. */
static void test_int_hash_collision(void) {
  uint32_t h = osprey_map_hash_key(KI, COLL_A);
  CHECK(COLL_A != COLL_B); CHECK(h == osprey_map_hash_key(KI, COLL_B));
  OspreyMap *m = osprey_map_set_of(osprey_map_empty(KI), COLL_A, 1, 0);
  chk_leaf(m->root, COLL_A, 1); CHECK(m->root->hash == h);
  m = osprey_map_set_of(m, COLL_B, 2, 0);
  chk_node(chain_tail(m, h, FULL_LEVELS), NODE_COLLISION, 0u, 2u); chk_map(m, 2);
  chk_entry(m, COLL_A, 1); chk_entry(m, COLL_B, 2); chk_absent(m, COLL_A + 1);
  MapSnap s = snap_map(m);
  OspreyMap *up = osprey_map_set_of(m, COLL_B, 22, 0);
  chk_map(up, 2); chk_entry(up, COLL_B, 22); chk_entry(up, COLL_A, 1); chk_unchanged(m, &s);
  OspreyMap *one = osprey_map_remove(up, COLL_A); /* 2 -> 1: the collision is a leaf */
  chk_leaf(chain_tail(one, h, FULL_LEVELS), COLL_B, 22); chk_map(one, 1); chk_unchanged(m, &s);
  chk_map(osprey_map_remove(one, COLL_B), 0); chk_unchanged(m, &s);
  CHECK(osprey_map_remove(m, COLL_A + 1) == m); chk_unchanged(m, &s);
}
/* [TYPE-MAP] the unknown key type hashes everything to 0 and compares with
   ==: a total collision that still finds, replaces and removes by key. */
static void test_unknown_key_type_collision(void) {
  OspreyMap *bad = osprey_map_set_of(osprey_map_empty(KBAD), 4, 40, 0);
  bad = osprey_map_set_of(bad, -4, -40, 0);
  bad = osprey_map_set_of(bad, 0, 1, 0);
  chk_node(chain_tail(bad, 0u, FULL_LEVELS), NODE_COLLISION, 0u, 3u); chk_map(bad, 3);
  chk_entry(bad, 4, 40); chk_entry(bad, -4, -40); chk_entry(bad, 0, 1); chk_absent(bad, 5);
  MapSnap s = snap_map(bad);
  chk_map(osprey_map_set_of(bad, -4, 41, 0), 3); chk_map(osprey_map_remove(bad, 0), 2);
  CHECK(osprey_map_remove(bad, 7) == bad); chk_unchanged(bad, &s);
}
/* [TYPE-MAP] the 31/32/33 boundary of a 32-way node. keys[r] is the first INT
   key whose hash ends in residue r; keys[32] shares residue 0 under another
   hash. 32 keys fill the root bitmap, and the 33rd splits that slot one level
   deeper while the other 31 subtrees are shared by address [GC-ARC-PERCEUS]. */
static void fill_residues(int64_t keys[33]) {
  for (uint32_t r = 0; r < 32; r++)
    for (int64_t k = 0;; k++)
      if ((osprey_map_hash_key(KI, k) & 31u) == r) { keys[r] = k; break; }
  for (int64_t k = 1;; k++) { /* residue 0 again, under a different hash */
    uint32_t x = osprey_map_hash_key(KI, k);
    if ((x & 31u) == 0u && x != osprey_map_hash_key(KI, keys[0])) { keys[32] = k; break; }
  }
}
/* The level-1 bitmap bit `key` occupies under the root. */
static uint32_t level1_bit(int64_t key) {
  return 1u << ((osprey_map_hash_key(KI, key) >> 5) & 31u);
}
/* `a` shares root slots 1..31 with `b` by address [GC-ARC-PERCEUS]. */
static void chk_shares_upper_slots(const OspreyMap *a, const OspreyMap *b) {
  for (int32_t i = 1; i < 32; i++) CHECK(a->root->children[i] == b->root->children[i]);
}
static OspreyMap *full_bitmap_map(const int64_t keys[33], int64_t n) {
  OspreyMap *m = osprey_map_empty(KI);
  for (int64_t i = 0; i < n; i++) m = osprey_map_set_of(m, keys[i], i + 1, 0);
  return m;
}
static void test_hamt_full_bitmap(void) {
  int64_t keys[33];
  fill_residues(keys);
  CHECK(keys[32] != keys[0]);
  OspreyMap *m = full_bitmap_map(keys, 32);
  chk_node(m->root, NODE_INTERNAL, 0xffffffffu, 32u); chk_map(m, 32);
  for (int32_t i = 0; i < 32; i++) {
    chk_leaf(m->root->children[i], keys[i], i + 1);
    CHECK((m->root->children[i]->hash & 31u) == (uint32_t)i);
  }
  MapSnap s = snap_map(m);
  OspreyMap *wide = osprey_map_set_of(m, keys[32], 33, 0);
  chk_node(wide->root, NODE_INTERNAL, 0xffffffffu, 32u); chk_map(wide, 33);
  uint32_t lo = level1_bit(keys[0]);
  uint32_t hi = level1_bit(keys[32]);
  CHECK(lo != hi);
  chk_node(wide->root->children[0], NODE_INTERNAL, lo | hi, 2u);
  CHECK(wide->root != m->root);
  chk_shares_upper_slots(wide, m);
  chk_entry(wide, keys[32], 33); chk_entry(wide, keys[0], 1); chk_unchanged(m, &s);
}
/* [BUILTIN-MAP-REMOVE] removing the 33rd key leaves a one-child internal in
   slot 0 (the trie never compresses paths on removal): content equal to the
   32-key map, the other 31 subtrees still shared with both earlier versions
   [GC-ARC-PERCEUS], both of them untouched [TYPE-MAP-OPS]. */
static void test_hamt_full_bitmap_shrink(void) {
  int64_t keys[33];
  fill_residues(keys);
  OspreyMap *m = full_bitmap_map(keys, 32), *wide = osprey_map_set_of(m, keys[32], 33, 0);
  uint32_t lo = level1_bit(keys[0]);
  MapSnap s = snap_map(m), w = snap_map(wide);
  OspreyMap *back = osprey_map_remove(wide, keys[32]);
  chk_node(back->root, NODE_INTERNAL, 0xffffffffu, 32u);
  chk_node(back->root->children[0], NODE_INTERNAL, lo, 1u);
  chk_leaf(back->root->children[0]->children[0], keys[0], 1); chk_map(back, 32);
  chk_absent(back, keys[32]);
  CHECK(back->root != wide->root && back->root != m->root);
  CHECK(content_fp(back) == content_fp(m));
  chk_shares_upper_slots(back, m);
  chk_unchanged(m, &s); chk_unchanged(wide, &w);
}
/* [BUILTIN-MAP-REMOVE] [BUILTIN-MAP-SET] removing keys[0] from that shape
   clears exactly root bit 0 and shifts the 31 slots above it; setting it
   again mints the leaf straight under a full root again: m's very shape and
   fingerprint, sharing m's other 31 subtrees [TYPE-MAP-OPS]. */
static void test_hamt_root_bit_cleared(void) {
  int64_t keys[33];
  fill_residues(keys);
  OspreyMap *m = full_bitmap_map(keys, 32);
  OspreyMap *wide = osprey_map_set_of(m, keys[32], 33, 0);
  OspreyMap *back = osprey_map_remove(wide, keys[32]);
  OspreyMap *gone = osprey_map_remove(back, keys[0]);
  chk_node(gone->root, NODE_INTERNAL, 0xfffffffeu, 31u); chk_map(gone, 31);
  chk_absent(gone, keys[0]);
  for (int32_t i = 0; i < 31; i++) CHECK(gone->root->children[i] == back->root->children[i + 1]);
  OspreyMap *again = osprey_map_set_of(gone, keys[0], 1, 0);
  chk_node(again->root, NODE_INTERNAL, 0xffffffffu, 32u); chk_map(again, 32);
  CHECK(map_fp(again) == map_fp(m)); /* a leaf again: exactly m's shape */
  chk_shares_upper_slots(again, m);
  CHECK(again->root->children[0] != m->root->children[0]);
  chk_leaf(again->root->children[0], keys[0], 1);
}
/* [TYPE-MAP] [BUILTIN-MAP-REMOVE] removing one residue key clears exactly its
   bit and shifts the slots above it; re-setting it shares all 31 other
   subtrees by address and restores the content fingerprint. */
static void test_hamt_bitmap_shrink(void) {
  int64_t keys[33];
  fill_residues(keys);
  OspreyMap *m = osprey_map_empty(KI);
  for (int32_t i = 0; i < 32; i++) m = osprey_map_set_of(m, keys[i], i + 1, 0);
  MapSnap s = snap_map(m);
  OspreyMap *minus = osprey_map_remove(m, keys[7]);
  chk_node(minus->root, NODE_INTERNAL, 0xffffffffu & ~(1u << 7), 31u); chk_map(minus, 31);
  chk_absent(minus, keys[7]);
  for (int32_t i = 0; i < 7; i++) CHECK(minus->root->children[i] == m->root->children[i]);
  for (int32_t i = 7; i < 31; i++) CHECK(minus->root->children[i] == m->root->children[i + 1]);
  OspreyMap *again = osprey_map_set_of(minus, keys[7], 8, 0);
  chk_node(again->root, NODE_INTERNAL, 0xffffffffu, 32u); chk_map(again, 32);
  for (int32_t i = 0; i < 32; i++)
    if (i != 7) CHECK(again->root->children[i] == m->root->children[i]);
  chk_leaf(again->root->children[7], keys[7], 8);
  CHECK(again->root->children[7] != m->root->children[7]);
  CHECK(again->root != m->root && minus->root != m->root);
  CHECK(map_fp(again) == map_fp(m)); chk_unchanged(m, &s);
}
/* [TYPE-MAP-OPS] "all operations return a new map and never mutate the
   receiver": every operation on every base shape, with a present and an
   absent key, leaves the receiver (and merge's right operand) byte-for-byte
   as it was, and each result is a well-formed map of the expected size. */
static void ops_keep_receiver(OspreyMap *m, int64_t key, int present) {
  CHECK(osprey_map_contains(m, key) == present);
  MapSnap s = snap_map(m);
  OspreyMap *one = osprey_map_set_of(osprey_map_empty(m->key_type), key, 1, 0);
  MapSnap o = snap_map(one);
  int64_t len = osprey_map_length(m);
  chk_map(osprey_map_set_of(m, key, 7, 0), len + !present);
  osp_retain(m); // Set-take consumes this reference. The original remains shared.
  OspreyMap *taken = osprey_map_set_take(m, key, 7, 0);
  CHECK(taken != m);
  chk_map(taken, len + !present);
  chk_entry(taken, key, 7);
  osp_release(taken);
  chk_map(osprey_map_remove(m, key), len - present);
  chk_map(osprey_map_merge(m, one), len + !present);
  chk_map(osprey_map_merge(one, m), 1 + len - present);
  chk_unchanged(m, &s); chk_unchanged(one, &o);
}
static void test_ops_never_mutate(void) {
  struct { OspreyMap *m; int64_t key; int present; } rows[] = {
      {osprey_map_empty(KI), 0, 0},
      {osprey_map_set_of(osprey_map_empty(KI), 1, 1, 0), 1, 1},
      {osprey_map_set_of(osprey_map_empty(KI), 1, 1, 0), ABSENT_KEY, 0},
      {make_int_map(0, SMALL_N), TINY_N, 1}, {make_int_map(0, SMALL_N), ABSENT_KEY, 0},
      {make_coll_map(), COLL_KEYS[3], 1}, {make_coll_map(), ABSENT_COLL, 0},
      {make_str_map(), skey(STRS[2]), 1}, {make_str_map(), skey("zz"), 0},
      {osprey_map_set_of(osprey_map_empty(KB), 0, 9, 0), 0, 1}};
  for (size_t i = 0; i < sizeof rows / sizeof *rows; i++)
    ops_keep_receiver(rows[i].m, rows[i].key, rows[i].present);
}

void run_map_tests(void) {
  test_hash_and_equality();
  test_node_algebra();
  test_empty_and_single();
  test_int_keys_persistent();
  test_remove_paths();
  test_string_keys();
  test_string_aliases();
  test_bool_keys();
  test_collision_structure();
  test_collision_update_and_insert();
  test_collision_removal();
  test_hash_matrix();
  test_hash_int_matrix();
  test_keys_equal_strings();
  test_keys_equal_scalars();
  test_try_get_matrix();
  test_null_map_contract();
  test_set_replace_matrix();
  test_remove_absent_matrix();
  test_key_boundary_matrix();
  test_iter_matrix();
  test_int_hash_collision();
  test_unknown_key_type_collision();
  test_hamt_full_bitmap();
  test_hamt_full_bitmap_shrink();
  test_hamt_root_bit_cleared();
  test_hamt_bitmap_shrink();
  test_ops_never_mutate();
  test_merge();
  test_merge_matrix();
  test_merge_alias_matrix();
  test_merge_collision();
  test_builder();
  test_builder_key_types();
  test_flags_matrix();
  test_scale();
  test_entry_kind_flags();
  test_iter_lifecycle();
  test_versions_reclaimed();
  test_refused_collision_blocks_end_the_run_by_name();
  printf("[ok] map: %llu assertions\n", (unsigned long long)g_asserts);
}
#ifndef OSPREY_NO_TEST_MAIN
int main(void) {
  run_map_tests();
  return 0;
}
#endif
