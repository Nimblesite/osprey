// Random programs over the persistent containers under ARC, compared after every
// step with a plain model [TYPE-LIST] [TYPE-MAP] [GC-ARC-PERCEUS]. Two things are
// checked that no example can cover by hand:
//
// - every version still holds what the model says, whatever was derived from it;
// - every count is exact: for each block a live version can reach, `rc` is the
//   number of places that hold it. One owner too few is a value freed while it
//   is read, one too many is a value that is never freed.
//
// The model is an array of numbers, and a value or key is a string that spells
// its number, so no expected value comes from the runtime under test.
#include "container_ownership_tests.h"

#include "list_trie.h"
#include "map_runtime_internal.h"

long g_checks = 0;

// --- counting owners ---------------------------------------------------------
// Every block the live versions reach, with the number of places that hold it.
typedef struct {
  void *body;
  int32_t held;
} Holding;

#define HOLDINGS ((size_t)1 << 17)
static Holding g_held[HOLDINGS];
static size_t g_held_count;

static void forget_holdings(void) {
  memset(g_held, 0, sizeof g_held);
  g_held_count = 0;
}

// Notes one more holder of `body`; true the first time it is met.
static int hold(void *body) {
  size_t at = ((uintptr_t)body >> 4) * 2654435761u & (HOLDINGS - 1);
  while (g_held[at].body != NULL && g_held[at].body != body) at = (at + 1) & (HOLDINGS - 1);
  if (g_held[at].body == NULL) {
    CHECK(++g_held_count < HOLDINGS / 2);
    g_held[at].body = body;
  }
  return ++g_held[at].held == 1;
}

static void *word(int64_t slot) { return (void *)(uintptr_t)slot; }

static void check_counts(size_t baseline) {
  for (size_t i = 0; i < HOLDINGS; i++) {
    if (g_held[i].body != NULL) CHECK(rc_of(g_held[i].body) == g_held[i].held);
  }
  // Nothing is alive that no version reaches, and nothing reached is gone.
  CHECK(osp_arc_live_objects() == baseline + g_held_count);
}

static void hold_list_node(OspreyListNode *node, int32_t shift, int managed) {
  if (node == NULL || !hold(node) || (shift == 0 && !managed)) return;
  // A node of a tree has all its slots; the tail of a short list only some.
  int slots = (int)(size_of(node) / sizeof(int64_t));
  CHECK(slots == OSPREY_LIST_BRANCH || (shift == 0 && slots < OSPREY_LIST_BRANCH));
  for (int i = 0; i < slots; i++) {
    if (node->slots[i] == 0) continue;
    if (shift > 0) hold_list_node(word(node->slots[i]), shift - OSPREY_LIST_BITS, managed);
    else (void)hold(word(node->slots[i]));
  }
}

static void hold_list(OspreyList *list) {
  if (rc_of(list) < 0 || !hold(list)) return;
  hold_list_node(list->root, list->shift < 0 ? 0 : list->shift, list->elem_managed);
  hold_list_node(list->tail, 0, list->elem_managed);
  hold_list_node(list->front, 0, list->elem_managed);
}

static void hold_words(int64_t *words, uint32_t count, int managed) {
  if (!hold(words) || !managed) return;
  for (uint32_t i = 0; i < count; i++) (void)hold(word(words[i]));
}

static void hold_map_node(OspreyMapNode *node, int keys, int values) {
  if (node == NULL || !hold(node)) return;
  if (node->kind == NODE_INTERNAL) {
    for (uint32_t i = 0; i < node->count; i++) hold_map_node(node->children[i], keys, values);
  } else if (node->kind == NODE_LEAF) {
    if (keys) (void)hold(word(node->leaf_key));
    if (values) (void)hold(word(node->leaf_value));
  } else {
    hold_words(node->coll_keys, node->count, keys);
    hold_words(node->coll_values, node->count, values);
    hold_words(node->coll_orders, node->count, 0);
  }
}

static void hold_map(OspreyMap *map) {
  if (!hold(map)) return;
  hold_map_node(map->root, osprey_map_key_managed(map), osprey_map_value_managed(map));
}

// --- lists -------------------------------------------------------------------
#define VERSIONS 6
#define LIST_ROOM 2600 // past 32 * 32 + 32: the tree is three levels deep
#define LIST_STEPS 1500

typedef struct {
  OspreyList *list;
  int64_t length;
  int64_t model[LIST_ROOM];
} ListVersion;

static ListVersion g_lists[VERSIONS];

static int64_t element(int64_t number, int managed) {
  if (!managed) return number;
  char *text = spelled(number);
  return (int64_t)(uintptr_t)text;
}

static void check_list(const ListVersion *v, int managed) {
  CHECK(osprey_list_length(v->list) == v->length);
  for (int64_t i = 0; i < v->length; i++) {
    int64_t got = osprey_list_get(v->list, i);
    CHECK(managed ? spells(word(got), v->model[i]) : got == v->model[i]);
  }
}

static void check_lists(size_t baseline, int managed) {
  forget_holdings();
  for (int i = 0; i < VERSIONS; i++) {
    check_list(&g_lists[i], managed);
    hold_list(g_lists[i].list);
  }
  check_counts(baseline);
}

static void replace_list(ListVersion *v, OspreyList *next) {
  OspreyList *old = v->list;
  v->list = next;
  osp_release(old);
}

static void copy_model(ListVersion *to, const ListVersion *from, int64_t skip, int64_t length) {
  memmove(to->model, from->model + skip, (size_t)length * sizeof(int64_t));
  to->length = length;
}

// `to` becomes `from` with `number` at one end. The source is only read, and the
// answer is a list of its own: never `from`, whatever its length or sharing.
static void derive_insert(ListVersion *to, const ListVersion *from, int64_t number, int front, int managed) {
  int32_t owners = rc_of(from->list);
  int64_t v = element(number, managed);
  OspreyList *next = front ? osprey_list_prepend_of(from->list, v, managed)
                           : osprey_list_append_of(from->list, v, managed);
  CHECK(next != from->list && rc_of(next) == 1 && rc_of(from->list) == owners);
  int64_t length = from->length;
  memmove(to->model + (front ? 1 : 0), from->model, (size_t)length * sizeof(int64_t));
  to->model[front ? 0 : length] = number;
  to->length = length + 1;
  replace_list(to, next);
}

// `count` inserts into a list its holder gives up each time.
static void take_inserts(ListVersion *v, int64_t count, int front, int managed, int64_t *numbers) {
  for (; count > 0 && v->length < LIST_ROOM; count--) {
    int64_t number = ++*numbers;
    int64_t e = element(number, managed);
    v->list = front ? osprey_list_prepend_take(v->list, e, managed)
                    : osprey_list_append_take(v->list, e, managed);
    if (front) memmove(v->model + 1, v->model, (size_t)v->length * sizeof(int64_t));
    v->model[front ? 0 : v->length] = number;
    v->length++;
  }
}

static void derive_view(ListVersion *to, const ListVersion *from, int64_t start, int64_t stop) {
  OspreyList *next = stop == from->length ? osprey_list_drop(from->list, start)
                                          : osprey_list_slice(from->list, start, stop);
  copy_model(to, from, start, stop - start);
  replace_list(to, next);
}

static void derive_concat(ListVersion *to, const ListVersion *a, const ListVersion *b) {
  static int64_t joined[2 * LIST_ROOM];
  int64_t length = a->length + b->length;
  OspreyList *next = osprey_list_concat(a->list, b->list);
  memcpy(joined, a->model, (size_t)a->length * sizeof(int64_t));
  memcpy(joined + a->length, b->model, (size_t)b->length * sizeof(int64_t));
  memcpy(to->model, joined, (size_t)length * sizeof(int64_t));
  to->length = length;
  replace_list(to, next);
}

static void list_step(uint64_t *seed, int managed, int64_t *numbers) {
  ListVersion *to = &g_lists[rnd(seed) % VERSIONS];
  const ListVersion *from = &g_lists[rnd(seed) % VERSIONS];
  const ListVersion *other = &g_lists[rnd(seed) % VERSIONS];
  uint64_t choice = rnd(seed) % 12;
  if (choice < 4 && from->length < LIST_ROOM) {
    derive_insert(to, from, ++*numbers, choice & 1, managed);
  } else if (choice < 8) {
    take_inserts(to, (int64_t)(rnd(seed) % (choice < 6 ? 6 : 90)), choice & 1, managed, numbers);
  } else if (choice < 10) {
    int64_t start = (int64_t)(rnd(seed) % (uint64_t)(from->length + 1));
    int64_t stop = choice == 8 ? from->length : start + (int64_t)(rnd(seed) % (uint64_t)(from->length - start + 1));
    derive_view(to, from, start, stop);
  } else if (from->length + other->length <= LIST_ROOM) {
    derive_concat(to, from, other);
  }
}

static void random_list_programs(uint64_t seed, int managed) {
  int64_t numbers = 0;
  (void)osprey_list_empty();
  size_t baseline = osp_arc_live_objects();
  for (int i = 0; i < VERSIONS; i++) g_lists[i] = (ListVersion){.list = osprey_list_empty()};
  for (int step = 0; step < LIST_STEPS; step++) {
    list_step(&seed, managed, &numbers);
    check_lists(baseline, managed);
  }
  for (int i = 0; i < VERSIONS; i++) osp_release(g_lists[i].list);
  CHECK(osp_arc_live_objects() == baseline);
}

// --- maps --------------------------------------------------------------------
#define KEYS 180
#define MAP_STEPS 6000

typedef struct {
  OspreyMap *map;
  int64_t length;
  int64_t model[KEYS]; // the value's number, 0 where the key is absent
} MapVersion;

static MapVersion g_maps[VERSIONS];

static int64_t key_word(OspreyKeyType kt, int key) {
  if (kt == OSPREY_KEY_STRING) {
    const char *text = colliding_string(key);
    return (int64_t)(uintptr_t)text;
  }
  return kt == OSPREY_KEY_INT ? colliding_int(key) : key + 1; // every non-zero BOOL word collides
}

static void drop_key(OspreyKeyType kt, int64_t key) {
  if (kt == OSPREY_KEY_STRING) osp_release(word(key));
}

static void check_maps(size_t baseline, OspreyKeyType kt, int managed) {
  forget_holdings();
  for (int i = 0; i < VERSIONS; i++) {
    const MapVersion *v = &g_maps[i];
    CHECK(osprey_map_length(v->map) == v->length);
    for (int k = 0; k < KEYS; k++) {
      int64_t key = key_word(kt, k), got = 0;
      int found = osprey_map_try_get(v->map, key, &got);
      drop_key(kt, key);
      CHECK(found == (v->model[k] != 0));
      if (found) CHECK(managed ? spells(word(got), v->model[k]) : got == v->model[k]);
    }
    hold_map(v->map);
  }
  check_counts(baseline);
}

static void replace_map(MapVersion *to, const MapVersion *from, OspreyMap *next) {
  OspreyMap *old = to->map;
  if (to != from) memcpy(to->model, from->model, sizeof to->model);
  to->length = from->length;
  to->map = next;
  osp_release(old);
}

static void note_set(MapVersion *v, int key, int64_t number) {
  v->length += v->model[key] == 0;
  v->model[key] = number;
}

// A set answers a map of its own, never the one it was given.
static void derive_set(MapVersion *to, const MapVersion *from, OspreyKeyType kt, int key, int64_t number, int managed) {
  int32_t owners = rc_of(from->map);
  OspreyMap *next = osprey_map_set_of(from->map, key_word(kt, key), element(number, managed), managed);
  CHECK(next != from->map && rc_of(next) == 1 && rc_of(from->map) == owners);
  replace_map(to, from, next);
  note_set(to, key, number);
}

// Removing a key that is not there answers the same map with one more owner,
// and allocates and frees nothing.
static void derive_remove(MapVersion *to, const MapVersion *from, OspreyKeyType kt, int key) {
  int64_t k = key_word(kt, key);
  size_t live = osp_arc_live_objects();
  int32_t owners = rc_of(from->map);
  OspreyMap *next = osprey_map_remove(from->map, k);
  int present = from->model[key] != 0;
  CHECK((next == from->map) == !present);
  if (!present) CHECK(osp_arc_live_objects() == live && rc_of(from->map) == owners + 1);
  drop_key(kt, k);
  replace_map(to, from, next);
  to->length -= present;
  to->model[key] = 0;
}

static void map_step(uint64_t *seed, OspreyKeyType kt, int managed, int64_t *numbers) {
  MapVersion *to = &g_maps[rnd(seed) % VERSIONS];
  const MapVersion *from = &g_maps[rnd(seed) % VERSIONS];
  int key = (int)(rnd(seed) % KEYS);
  uint64_t choice = rnd(seed) % 8;
  if (choice < 3) {
    derive_set(to, from, kt, key, ++*numbers, managed);
  } else if (choice < 5) {
    int64_t number = ++*numbers;
    to->map = osprey_map_set_take(to->map, key_word(kt, key), element(number, managed), managed);
    note_set(to, key, number);
  } else {
    derive_remove(to, from, kt, key);
  }
}

static void random_map_programs(uint64_t seed, OspreyKeyType kt, int managed) {
  int64_t numbers = 0;
  size_t baseline = osp_arc_live_objects();
  for (int i = 0; i < VERSIONS; i++) g_maps[i] = (MapVersion){.map = osprey_map_empty(kt)};
  for (int step = 0; step < MAP_STEPS; step++) {
    map_step(&seed, kt, managed, &numbers);
    if (step % 8 == 0 || step < 400) check_maps(baseline, kt, managed);
  }
  for (int i = 0; i < VERSIONS; i++) osp_release(g_maps[i].map);
  CHECK(osp_arc_live_objects() == baseline);
}

// The keys do collide, so the maps above really hold collision nodes.
static void check_keys_collide(void) {
  for (int k = 0; k < KEYS; k++) {
    int64_t text = key_word(OSPREY_KEY_STRING, k), first = key_word(OSPREY_KEY_STRING, k & ~3);
    CHECK(osprey_map_hash_key(OSPREY_KEY_STRING, text) == osprey_map_hash_key(OSPREY_KEY_STRING, first));
    CHECK((k & 3) == 0 || !osprey_map_keys_equal(OSPREY_KEY_STRING, text, first));
    drop_key(OSPREY_KEY_STRING, text);
    drop_key(OSPREY_KEY_STRING, first);
    CHECK(osprey_map_hash_key(OSPREY_KEY_INT, colliding_int(k)) ==
          osprey_map_hash_key(OSPREY_KEY_INT, colliding_int(k & ~3)));
  }
}

int main(void) {
  arm_exact_counts();
  check_keys_collide();
  for (uint64_t seed = 1; seed <= 3; seed++) {
    for (int managed = 0; managed < 2; managed++) {
      random_list_programs(seed, managed);
      random_map_programs(seed, OSPREY_KEY_INT, managed);
      random_map_programs(seed, OSPREY_KEY_STRING, managed);
      random_map_programs(seed, OSPREY_KEY_BOOL, managed);
    }
  }
  t_text_is_never_an_argument();
  printf("container ownership: %ld checks passed\n", g_checks);
  return 0;
}
