// Shared by the translation units of the map_tests suite: the assertion
// counter, the sizes and keys every case walks, and the node, entry and
// iteration checks.
#ifndef OSPREY_MAP_TESTS_SHARED_H
#define OSPREY_MAP_TESTS_SHARED_H

#include "map_runtime_internal.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern uint64_t g_asserts;
#define CHECK(c)                                                               \
  do {                                                                         \
    g_asserts++;                                                               \
    assert(c);                                                                 \
  } while (0)
#define KI OSPREY_KEY_INT
#define KS OSPREY_KEY_STRING
#define KB OSPREY_KEY_BOOL
#define KBAD ((OspreyKeyType)99) /* exercises the hash/equality default arm */
#define SMALL_N 200
#define TINY_N 50
#define SCALE_N 20000
#define MERGE_LO 15000
#define MERGE_HI 25000
#define OVER_N 10
#define HALF_OVER 5
#define PREFIX_N 4
#define VAL_MUL 11
#define STR_KEYS 8
#define STR_BUF 16
#define CHAIN_LEVELS 6
#define COLL_N 6
#define BM_BOTH 3u   /* root bit of hash 0 plus the bit of hash 1 */
#define BM_ZERO 1u   /* root bit of hash 0 alone */
#define BM_CHAIN 1u  /* chunk 0 of hash 1, at every shift >= 5 */
#define COLL_HASH 1u /* hash_bool of any non-zero key */
#define FNV_BASIS 0x811c9dc5u
#define ABSENT_KEY 999999
#define ABSENT_COLL 13 /* non-zero => collides, but never inserted */
#define SENTINEL INT64_C(0x7bad7bad7bad7bad) /* an absent key must not write */
/* INT keys sharing their whole 32-bit hash (birthday search over the runtime's
   own hash); FULL_LEVELS is the deepest single-child spine a 32-bit / 5-bit
   HAMT builds: ceil(32 / 5) internals at shifts 0,5,..,30. */
#define COLL_A 10830
#define COLL_B 25537
#define COLL_C INT64_C(1099511647771)
#define COLL_D INT64_C(1099511652548)
#define FULL_LEVELS 7
static const int64_t COLL_KEYS[COLL_N] = {1, 3, 5, 7, 9, 11};
static const char *const STRS[STR_KEYS] = {"alice", "bob",   "charlie", "dave",
                                           "eve",   "frank", "grace",   "heidi"};
static const char *const PREFIXES[PREFIX_N] = {"a", "ab", "abc", "abcd"};
/* Helpers ---------------------------------------------------------- */
static inline int64_t skey(const char *s) { return (int64_t)(uintptr_t)s; }
static inline void chk_node(OspreyMapNode *n, OspreyMapNodeKind kind, uint32_t bitmap,
                     uint32_t count) {
  CHECK(n != NULL); CHECK(n->kind == kind);
  CHECK(n->bitmap == bitmap); CHECK(n->count == count);
}
static inline void chk_leaf(OspreyMapNode *n, int64_t key, int64_t value) {
  chk_node(n, NODE_LEAF, 0u, 0u);
  CHECK(n->leaf_key == key); CHECK(n->leaf_value == value);
  CHECK(n->children == NULL); CHECK(n->coll_keys == NULL);
  CHECK(n->coll_values == NULL);
}
static inline void chk_entry(OspreyMap *m, int64_t k, int64_t v) {
  CHECK(osprey_map_contains(m, k) == 1); CHECK(osprey_map_get(m, k) == v);
}
static inline void chk_absent(OspreyMap *m, int64_t k) {
  CHECK(osprey_map_contains(m, k) == 0); CHECK(osprey_map_get(m, k) == 0);
}
static inline OspreyMap *make_int_map(int64_t start, int64_t end) {
  OspreyMap *m = osprey_map_empty(KI);
  for (int64_t i = start; i < end; i++) m = osprey_map_set_of(m, i, i * VAL_MUL, 0);
  return m;
}
/* Every key in [start, end) resolves to key*VAL_MUL; the fringes must miss. */
static inline void chk_int_range(OspreyMap *m, int64_t start, int64_t end) {
  CHECK(osprey_map_length(m) == end - start);
  for (int64_t i = start; i < end; i++) chk_entry(m, i, i * VAL_MUL);
  chk_absent(m, start - 1); chk_absent(m, end);
}
/* Assert the shape any BOOL-keyed map holding key 0 plus colliding non-zero
   keys must have, and hand back the node its single-child chain ends in. */
static inline OspreyMapNode *coll_tail(OspreyMap *m) {
  chk_node(m->root, NODE_INTERNAL, BM_BOTH, 2u);
  chk_leaf(m->root->children[0], 0, 0);
  OspreyMapNode *n = m->root->children[1];
  int32_t levels = 0;
  while (n->kind == NODE_INTERNAL) {
    chk_node(n, NODE_INTERNAL, BM_CHAIN, 1u); CHECK(n->children != NULL);
    n = n->children[0];
    levels++;
  }
  CHECK(levels == CHAIN_LEVELS); CHECK(n != NULL);
  return n;
}
static inline OspreyMapNode *chk_coll(OspreyMap *m, uint32_t count) {
  OspreyMapNode *t = coll_tail(m);
  chk_node(t, NODE_COLLISION, 0u, count);
  CHECK(t->hash == COLL_HASH); CHECK(t->children == NULL);
  CHECK(t->coll_keys != NULL); CHECK(t->coll_values != NULL);
  for (uint32_t i = 0; i < count; i++)
    CHECK(t->coll_values[i] == t->coll_keys[i] * VAL_MUL);
  return t;
}
/* Drain an iterator: assert v == k*VAL_MUL, every key inside [base, base+n),
   and that no key is visited twice. Returns the number of pairs seen. */
static inline int64_t drain(OspreyMap *m, int64_t base, int64_t n) {
  unsigned char *seen = (unsigned char *)calloc((size_t)(n / 8 + 1), 1);
  OspreyMapIter *it = osprey_map_iter_new(m);
  int64_t k = 0, v = 0, count = 0;
  CHECK(seen != NULL); CHECK(it != NULL);
  while (osprey_map_iter_next(it, &k, &v)) {
    int64_t idx = k - base;
    CHECK(idx >= 0); CHECK(idx < n); CHECK(v == k * VAL_MUL);
    CHECK((seen[idx >> 3] & (unsigned char)(1u << (idx & 7))) == 0);
    seen[idx >> 3] |= (unsigned char)(1u << (idx & 7));
    count++;
  }
  CHECK(osprey_map_iter_next(it, &k, &v) == 0); /* stays exhausted */
  free(it); free(seen);
  return count;
}
static inline OspreyMap *make_coll_map(void) {
  OspreyMap *m = osprey_map_set_of(osprey_map_empty(KB), 0, 0, 0);
  for (int32_t i = 0; i < COLL_N; i++)
    m = osprey_map_set_of(m, COLL_KEYS[i], COLL_KEYS[i] * VAL_MUL, 0);
  return m;
}
static inline void chk_coll_map(OspreyMap *m) {
  CHECK(osprey_map_length(m) == COLL_N + 1);
  chk_entry(m, 0, 0);
  for (int32_t i = 0; i < COLL_N; i++)
    chk_entry(m, COLL_KEYS[i], COLL_KEYS[i] * VAL_MUL);
  chk_absent(m, ABSENT_COLL);
}
static inline OspreyMap *make_str_map(void) {
  OspreyMap *m = osprey_map_empty(KS);
  for (int64_t i = 0; i < STR_KEYS; i++)
    m = osprey_map_set_of(m, skey(STRS[i]), i * VAL_MUL, 0);
  return m;
}

/* State fingerprints ----------------------------------------------- */
static inline uint64_t fp_mix(uint64_t h, uint64_t v) {
  return (h ^ v) * 0x9e3779b97f4a7c15ULL;
}
/* Every field of every node in slot order (never the node addresses, which
   path copying changes by design) [TYPE-MAP-OPS]. */
static inline uint64_t node_fp(const OspreyMapNode *n, uint64_t h) {
  if (n == NULL) return fp_mix(h, 0x1234567ULL);
  h = fp_mix(fp_mix(h, (uint64_t)n->kind), ((uint64_t)n->bitmap << 32) | n->count);
  h = fp_mix(h, n->hash);
  if (n->kind == NODE_INTERNAL) {
    for (uint32_t i = 0; i < n->count; i++) h = node_fp(n->children[i], h);
  } else if (n->kind == NODE_LEAF) {
    h = fp_mix(fp_mix(h, (uint64_t)n->leaf_key), (uint64_t)n->leaf_value);
  } else {
    for (uint32_t i = 0; i < n->count; i++)
      h = fp_mix(fp_mix(h, (uint64_t)n->coll_keys[i]), (uint64_t)n->coll_values[i]);
  }
  return h;
}
/* A map's whole observable state: key type, length, value kind and content. */
static inline uint64_t map_fp(const OspreyMap *m) {
  if (m == NULL) return 0;
  uint64_t h = fp_mix(0xfeedfaceULL, (uint64_t)(int64_t)m->key_type);
  h = fp_mix(h, (uint64_t)m->length);
  return node_fp(m->root, fp_mix(h, (uint64_t)(int64_t)m->value_managed));
}
typedef struct {
  unsigned char header[sizeof(OspreyMap)];
  uint64_t fp;
} MapSnap;
/* The receiver's header bytes and content before an operation. The header is
   held as bytes: a compiler may drop a struct's padding when it returns one by
   value, and the comparison below is over the whole header. */
static inline MapSnap snap_map(OspreyMap *m) {
  MapSnap s;
  memcpy(s.header, m, sizeof s.header);
  s.fp = map_fp(m);
  return s;
}
/* [TYPE-MAP-OPS] "never mutate the receiver": the header is byte-for-byte the
   same and the node tree holds exactly what it held, after any operation. */
static inline void chk_unchanged(OspreyMap *m, const MapSnap *s) {
  const unsigned char *now = (const unsigned char *)m;
  for (size_t i = 0; i < sizeof s->header; i++) {
    if (s->header[i] != now[i]) {
      fprintf(stderr, "map header byte %zu: %02x before, %02x after\n", i, s->header[i], now[i]);
    }
  }
  CHECK(memcmp(s->header, m, sizeof s->header) == 0);
  CHECK(map_fp(m) == s->fp);
}
/* Order-independent content fingerprint over the iterator's (key, value)
   pairs: two maps of equal content compare equal even when their node trees
   differ, as after a remove leaves a single-child internal behind
   [BUILTIN-MAP-KEYS] [BUILTIN-MAP-VALUES] [TYPE-MAP-OPS]. */
static inline uint64_t content_fp(OspreyMap *m) {
  uint64_t h = 0;
  OspreyMapIter *it = osprey_map_iter_new(m);
  int64_t k = 0, v = 0;
  while (osprey_map_iter_next(it, &k, &v))
    h ^= fp_mix((uint64_t)k, (uint64_t)v) * 0x100000001b3ULL;
  osprey_map_iter_free(it);
  return h;
}

/* Structural invariants -------------------------------------------- */
/* [TYPE-MAP] node-level invariants over one tree: an internal node's bitmap
   has exactly `count` bits and as many children; every leaf and every
   collision entry hashes to its node's hash; a collision holds at least two
   entries; and a lookup that starts at `root` finds every entry at its stored
   value. Returns the number of entries. */
static inline int64_t chk_tree(OspreyMapNode *root, OspreyMapNode *n,
                              OspreyKeyType kt, int64_t *out) {
  CHECK(n != NULL);
  if (n->kind == NODE_INTERNAL) {
    CHECK(n->count >= 1u); CHECK(n->children != NULL);
    CHECK(__builtin_popcount(n->bitmap) == (int)n->count);
    int64_t entries = 0;
    for (uint32_t i = 0; i < n->count; i++)
      entries += chk_tree(root, n->children[i], kt, out);
    return entries;
  }
  int64_t total = n->kind == NODE_LEAF ? 1 : (int64_t)n->count;
  if (n->kind == NODE_COLLISION) CHECK(n->count >= 2u);
  for (int64_t i = 0; i < total; i++) {
    int64_t key = n->kind == NODE_LEAF ? n->leaf_key : n->coll_keys[i];
    int64_t value = n->kind == NODE_LEAF ? n->leaf_value : n->coll_values[i];
    CHECK(osprey_map_hash_key(kt, key) == n->hash);
    CHECK(osprey_map_node_lookup(root, 0, n->hash, key, kt, out) == 1);
    CHECK(*out == value);
  }
  return total;
}
/* The whole-map contract after any operation [BUILTIN-COLLECTION-LENGTH]
   [BUILTIN-COLLECTION-ISEMPTY]: the header count equals the entries reachable
   from the root, and a map is empty exactly when it has no root. */
static inline void chk_map(OspreyMap *m, int64_t length) {
  CHECK(m != NULL);
  int64_t len = osprey_map_length(m);
  CHECK(len == length); CHECK((m->root == NULL) == (length == 0));
  int64_t out = 0;
  if (m->root != NULL) CHECK(chk_tree(m->root, m->root, m->key_type, &out) == length);
  CHECK(osprey_map_key_managed(m) == (m->key_type == KS ? 1 : 0));
}
/* Walk a root of single-child internal nodes, asserting each level's bitmap
   is the next 5-bit chunk of `hash`, and return the node the chain ends in. */
static inline OspreyMapNode *chain_tail(OspreyMap *m, uint32_t hash, int32_t levels) {
  CHECK(m->root != NULL);
  OspreyMapNode *n = m->root;
  int32_t seen = 0;
  while (n->kind == NODE_INTERNAL) {
    chk_node(n, NODE_INTERNAL, 1u << ((hash >> (OSPREY_MAP_BITS * seen)) & 31u), 1u);
    n = n->children[0];
    seen++;
  }
  CHECK(seen == levels); CHECK(n != NULL);
  return n;
}

// map_lookup_tests.c
void test_hash_matrix(void);
void test_hash_int_matrix(void);
void test_keys_equal_strings(void);
void test_keys_equal_scalars(void);
void test_try_get_matrix(void);
void test_null_map_contract(void);
void test_set_replace_matrix(void);
void test_remove_absent_matrix(void);
void test_key_boundary_matrix(void);
void test_iter_matrix(void);

// map_order_tests.c
void test_order_matches_a_plain_list(void);
void test_order_of_text_keys(void);
// map_bulk_tests.c
void test_merge(void);
void test_merge_matrix(void);
void test_merge_alias_matrix(void);
void test_merge_collision(void);
void test_builder(void);
void test_builder_key_types(void);
void test_flags_matrix(void);
void test_scale(void);
void test_entry_kind_flags(void);
void test_iter_lifecycle(void);
void test_versions_reclaimed(void);
void test_refused_collision_blocks_end_the_run_by_name(void);

#endif
