#include "map_runtime_internal.h"
#include "memory_hooks.h"
#include "memory_refused.h"

#include <stdint.h>
#include <stdlib.h>

/*
 * Persistent Map<K, V> public API + iterator + builder. HAMT node
 * algebra (hashing, assoc, lookup, remove) lives in map_runtime_hamt.c.
 *
 * Implements [TYPE-MAP], [TYPE-MAP-LOOKUP], [TYPE-MAP-OPS] from
 * docs/specs/language/0004-TypeSystem.md.
 *
 * Backs the map builtins of docs/specs/runtime/0012-Built-InFunctions.md — [BUILTIN-MAP],
 * [BUILTIN-MAP-GET], [BUILTIN-MAP-SET], [BUILTIN-MAP-REMOVE],
 * [BUILTIN-MAP-MERGE], [BUILTIN-MAP-CONTAINS] and [BUILTIN-COLLECTION-LENGTH].
 * The iterator below backs [BUILTIN-MAP-KEYS] and [BUILTIN-MAP-VALUES].
 */

/* ============ Public API ============ */

/* A zeroed block of `bytes`, or the named refusal stop [FAILURE-EXPLICIT]:
 * no map builtin returns a Result, so there is no branch to hand NULL to. */
void *osprey_map_calloc(size_t bytes) {
  return osp_alloc_checked(calloc(1, bytes), "map", bytes);
}

/* Every returned header owns its root spine: MAP_HDR_LAYOUT makes releasing a
 * dead persistent version release the nodes it stopped sharing, and node RC in
 * map_runtime_hamt.c keeps the versions that still share them alive.
 * [GC-ARC-PERCEUS] [MEM-BACKENDS-ELEMENTS]. */
static OspreyMap *alloc_map(OspreyKeyType key_type, int64_t length,
                            OspreyMapNode *root, int value_managed,
                            int64_t next_order) {
  OspreyMap *m = (OspreyMap *)osp_alloc_checked(
      osp_try_alloc_tagged_noinit((int64_t)sizeof(OspreyMap), MAP_HDR_LAYOUT),
      "map", sizeof(OspreyMap));
  m->key_type = key_type;
  m->length = length;
  m->root = root;
  m->value_managed = value_managed;
  m->next_order = next_order;
  return m;
}

OspreyMap *osprey_map_empty(OspreyKeyType key_type) {
  return alloc_map(key_type, 0, NULL, 0, 0);
}

/* The key side is discriminated by the key type alone; the value side carries
 * the flag codegen supplied at the insertion that created this version. */
int osprey_map_key_managed(OspreyMap *m) {
  return (m != NULL && m->key_type == OSPREY_KEY_STRING) ? 1 : 0;
}

int osprey_map_value_managed(OspreyMap *m) {
  return (m == NULL) ? 0 : m->value_managed;
}

static OspreyMapPolicy policy_of(OspreyMap *m, int value_managed) {
  return map_policy(m->key_type, value_managed, m->next_order);
}

int64_t osprey_map_length(OspreyMap *m) {
  if (m == NULL) {
    return 0;
  }
  return m->length;
}

int osprey_map_contains(OspreyMap *m, int64_t key) {
  if (m == NULL || m->root == NULL) {
    return 0;
  }
  uint32_t h = osprey_map_hash_key(m->key_type, key);
  int64_t dummy;
  return osprey_map_node_lookup(m->root, 0, h, key, m->key_type, &dummy);
}

int64_t osprey_map_get(OspreyMap *m, int64_t key) {
  uint32_t h = osprey_map_hash_key(m->key_type, key);
  int64_t out = 0;
  (void)osprey_map_node_lookup(m->root, 0, h, key, m->key_type, &out);
  return out;
}

int osprey_map_try_get(OspreyMap *m, int64_t key, int64_t *out) {
  if (m == NULL || m->root == NULL) {
    return 0;
  }
  uint32_t h = osprey_map_hash_key(m->key_type, key);
  return osprey_map_node_lookup(m->root, 0, h, key, m->key_type, out);
}

static OspreyMap *map_set_of_hashed(OspreyMap *m, uint32_t h, int64_t key,
                                    int64_t value, int value_managed) {
  int grew = 0;
  OspreyMapNode *new_root = osprey_map_node_assoc(
      m->root, 0, h, key, value, policy_of(m, value_managed), &grew);
  return alloc_map(m->key_type, m->length + (grew ? 1 : 0), new_root,
                   value_managed, m->next_order + (grew ? 1 : 0));
}

/* Insertion TRANSFERS both key and value (codegen dups each before erasing it
 * into the i64 element ABI). [GC-ARC-PERCEUS] */
OspreyMap *osprey_map_set_of(OspreyMap *m, int64_t key, int64_t value,
                             int value_managed) {
  return map_set_of_hashed(m, osprey_map_hash_key(m->key_type, key), key, value,
                           value_managed);
}

/* osprey_map_set_of on a map the caller gives up [GC-ARC-PERCEUS]: an entry
 * whose whole path nothing else holds takes the new value in place and the
 * map is returned; any other map is copied and released. The entry keeps its
 * own key, so the equal one passed in is released. */
OspreyMap *osprey_map_set_take(OspreyMap *m, int64_t key, int64_t value,
                               int value_managed) {
  OspreyMapPolicy pol = policy_of(m, value_managed);
  uint32_t h = osprey_map_hash_key(m->key_type, key);
  OspreyMapNode *leaf = NULL;
  if (value_managed == m->value_managed && osp_mem_sole_owner(m, MAP_HDR_LAYOUT)) {
    leaf = osprey_map_node_sole_leaf(m->root, h, key, pol);
  }
  if (leaf == NULL) {
    OspreyMap *next = map_set_of_hashed(m, h, key, value, value_managed);
    osp_release(m);
    return next;
  }
  int64_t stale = leaf->leaf_value;
  leaf->leaf_value = value;
  if (map_value_is_managed(pol)) osp_release((void *)(uintptr_t)stale);
  if (map_key_is_managed(pol)) osp_release((void *)(uintptr_t)key);
  return m;
}

OspreyMap *osprey_map_remove(OspreyMap *m, int64_t key) {
  /* Alias returns carry a fresh +1 (retain-on-return) so every returned
   * handle is caller-owned [GC-ARC-PERCEUS]. */
  if (m == NULL || m->root == NULL) {
    osp_retain(m);
    return m;
  }
  uint32_t h = osprey_map_hash_key(m->key_type, key);
  int shrunk = 0;
  OspreyMapNode *new_root = osprey_map_node_remove(
      m->root, 0, h, key, policy_of(m, m->value_managed), &shrunk);
  if (!shrunk) {
    osp_retain(m);
    return m;
  }
  return alloc_map(m->key_type, m->length - 1, new_root, m->value_managed,
                   m->next_order);
}

/* ============ Iteration ============ */

/* Entries are walked in the order they were added [TYPE-MAP]. Where few were
 * removed since, each goes straight to the slot of its order. */
#define ITER_SLOTS_PER_ENTRY 2

static void iter_put(OspreyMapIter *it, int by_order, int64_t order,
                     int64_t key, int64_t value) {
  OspreyMapEntry *slot = &it->entries[by_order ? order : it->at++];
  *slot = (OspreyMapEntry){.place = order + 1, .key = key, .value = value};
}

/* Recursion is as deep as the trie, at most MAP_HASH_BITS / OSPREY_MAP_BITS. */
static void iter_collect(OspreyMapIter *it, int by_order,
                         const OspreyMapNode *node) {
  if (node->kind == NODE_LEAF) {
    iter_put(it, by_order, node->leaf_order, node->leaf_key, node->leaf_value);
    return;
  }
  for (uint32_t i = 0; i < node->count; i++) {
    if (node->kind == NODE_INTERNAL) {
      iter_collect(it, by_order, node->children[i]);
    } else {
      iter_put(it, by_order, node->coll_orders[i], node->coll_keys[i],
               node->coll_values[i]);
    }
  }
}

static int entries_by_place(const void *a, const void *b) {
  int64_t x = ((const OspreyMapEntry *)a)->place;
  int64_t y = ((const OspreyMapEntry *)b)->place;
  return (x > y) - (x < y);
}

OspreyMapIter *osprey_map_iter_new(OspreyMap *m) {
  int64_t length = m == NULL || m->root == NULL ? 0 : m->length;
  int by_order = length > 0 && m->next_order / ITER_SLOTS_PER_ENTRY <= length;
  int64_t count = by_order ? m->next_order : length;
  OspreyMapIter *it = (OspreyMapIter *)osprey_map_calloc(
      sizeof(OspreyMapIter) + (size_t)count * sizeof(OspreyMapEntry));
  it->count = count;
  if (length > 0) {
    iter_collect(it, by_order, m->root);
  }
  if (!by_order) {
    qsort(it->entries, (size_t)count, sizeof(OspreyMapEntry), entries_by_place);
  }
  it->at = 0;
  return it;
}

int osprey_map_iter_next(OspreyMapIter *it, int64_t *out_key,
                         int64_t *out_value) {
  while (it->at < it->count) {
    const OspreyMapEntry *entry = &it->entries[it->at++];
    if (entry->place != 0) {
      *out_key = entry->key;
      *out_value = entry->value;
      return 1;
    }
  }
  return 0;
}

void osprey_map_iter_free(OspreyMapIter *it) { free(it); }

/* Puts every entry of `m` into `bld`. Each entry is BORROWED from `m` and put
 * TRANSFERS, so both are dup'd first. */
static void builder_put_all(OspreyMapBuilder *bld, OspreyMap *m, int km, int vm) {
  OspreyMapIter *it = osprey_map_iter_new(m);
  int64_t k;
  int64_t v;
  while (osprey_map_iter_next(it, &k, &v)) {
    if (km) {
      osp_retain((void *)(uintptr_t)k);
    }
    if (vm) {
      osp_retain((void *)(uintptr_t)v);
    }
    osprey_map_builder_put_of(bld, k, v, vm);
  }
  osprey_map_iter_free(it);
}

/* A fresh map holding `a`'s entries, then `b`'s over them. Deriving version
 * after version from `a` while it is still alive would make each untouched
 * node of `a` taken twice, a second owner under --memory=ownership (#476);
 * the builder takes each entry once and owns every node it mints. */
OspreyMap *osprey_map_merge(OspreyMap *a, OspreyMap *b) {
  if (a == NULL || a->length == 0) {
    osp_retain(b); /* alias return: +1 to the caller (see remove) */
    return b;
  }
  if (b == NULL || b->length == 0) {
    osp_retain(a);
    return a;
  }
  int km = osprey_map_key_managed(a);
  int vm = osprey_map_value_managed(a);
  OspreyMapBuilder *bld = osprey_map_builder_new(a->key_type);
  builder_put_all(bld, a, km, vm);
  builder_put_all(bld, b, km, vm);
  return osprey_map_builder_seal(bld);
}

/* ============ Builder ============ */

OspreyMapBuilder *osprey_map_builder_new(OspreyKeyType key_type) {
  OspreyMapBuilder *b =
      (OspreyMapBuilder *)osprey_map_calloc(sizeof(OspreyMapBuilder));
  b->key_type = key_type;
  return b;
}

/* TRANSFERS key and value, and latches the builder's value kind — every node
 * it mints from here on is stamped alike. */
void osprey_map_builder_put_of(OspreyMapBuilder *b, int64_t key, int64_t value,
                               int value_managed) {
  b->value_managed = value_managed;
  uint32_t h = osprey_map_hash_key(b->key_type, key);
  int grew = 0;
  OspreyMapNode *old = b->root;
  b->root = osprey_map_node_assoc(old, 0, h, key, value,
                                  map_policy(b->key_type, value_managed, b->length),
                                  &grew);
  /* The new spine dup'd whatever it kept sharing, so the superseded version
   * dies here instead of accumulating one path per put. */
  osp_release(old);
  if (grew) {
    b->length++;
  }
}

OspreyMap *osprey_map_builder_seal(OspreyMapBuilder *b) {
  /* The builder itself stays RAW (untagged): seal TRANSFERS the root to the
   * sealed header, so freeing the builder must not walk it. */
  /* Nothing is ever removed from a builder, so its length is the next order. */
  OspreyMap *m = alloc_map(b->key_type, b->length, b->root, b->value_managed,
                           b->length);
  free(b);
  return m;
}
