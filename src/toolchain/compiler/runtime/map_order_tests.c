/* The order a map is walked in ([BUILTIN-MAP-KEYS] / [BUILTIN-MAP-VALUES],
 * #784): the order its keys were first added, whatever their hashes. Part of
 * the map_tests suite. */
#include "map_tests_shared.h"

#define MODEL_KEYS 200
#define MODEL_RUNS 40
#define MODEL_STEPS 400
#define MODEL_CHECK_EVERY 41

/* The same map as a plain list of entries, oldest first. */
typedef struct {
  int64_t keys[MODEL_KEYS];
  int64_t values[MODEL_KEYS];
  int count;
} Model;

static int model_find(const Model *model, int64_t key) {
  for (int i = 0; i < model->count; i++) {
    if (model->keys[i] == key) return i;
  }
  return -1;
}

static void model_set(Model *model, int64_t key, int64_t value) {
  int at = model_find(model, key);
  if (at < 0) {
    at = model->count++;
    model->keys[at] = key;
  }
  model->values[at] = value;
}

static void model_remove(Model *model, int64_t key) {
  int at = model_find(model, key);
  if (at < 0) return;
  model->count--;
  for (int i = at; i < model->count; i++) {
    model->keys[i] = model->keys[i + 1];
    model->values[i] = model->values[i + 1];
  }
}

static void chk_walk(OspreyMap *m, const Model *model) {
  OspreyMapIter *it = osprey_map_iter_new(m);
  int64_t key = SENTINEL, value = SENTINEL;
  for (int i = 0; i < model->count; i++) {
    CHECK(osprey_map_iter_next(it, &key, &value));
    CHECK(key == model->keys[i]);
    CHECK(value == model->values[i]);
  }
  CHECK(!osprey_map_iter_next(it, &key, &value));
  osprey_map_iter_free(it);
  CHECK(osprey_map_length(m) == model->count);
}

static uint32_t next_random(uint32_t *state) {
  *state = *state * 1664525u + 1013904223u;
  return *state >> 8;
}

/* Two maps change step by step beside their models, then merge. */
static void chk_against_model(OspreyKeyType type, uint32_t seed) {
  Model left = {.count = 0}, right = {.count = 0};
  OspreyMap *a = osprey_map_empty(type), *b = osprey_map_empty(type);
  const uint32_t range = 1u + next_random(&seed) % MODEL_KEYS;
  for (int step = 0; step < MODEL_STEPS; step++) {
    const int64_t key = next_random(&seed) % range;
    const int64_t value = next_random(&seed);
    switch (next_random(&seed) % 4u) {
    case 0: a = osprey_map_remove(a, key); model_remove(&left, key); break;
    case 1: b = osprey_map_set_take(b, key, value, 0); model_set(&right, key, value); break;
    default: a = osprey_map_set_of(a, key, value, 0); model_set(&left, key, value); break;
    }
    if (step % MODEL_CHECK_EVERY == 0) {
      chk_walk(a, &left);
      chk_walk(b, &right);
    }
  }
  OspreyMap *merged = osprey_map_merge(a, b);
  chk_walk(a, &left);
  chk_walk(b, &right);
  for (int i = 0; i < right.count; i++) model_set(&left, right.keys[i], right.values[i]);
  chk_walk(merged, &left);
}

void test_order_matches_a_plain_list(void) {
  for (uint32_t run = 0; run < MODEL_RUNS; run++) {
    chk_against_model(KI, run);
    chk_against_model(KB, run); /* every non-zero key is one collision */
  }
}

void test_order_of_text_keys(void) {
  OspreyMap *m = osprey_map_empty(KS);
  Model model = {.count = 0};
  for (int i = STR_KEYS - 1; i >= 0; i--) {
    m = osprey_map_set_of(m, skey(STRS[i]), i, 0);
    model_set(&model, skey(STRS[i]), i);
  }
  chk_walk(m, &model);
  /* A new value leaves a key where it is; removing and adding it moves it. */
  m = osprey_map_set_of(m, skey(STRS[2]), SMALL_N, 0);
  model_set(&model, skey(STRS[2]), SMALL_N);
  chk_walk(m, &model);
  m = osprey_map_set_of(osprey_map_remove(m, skey(STRS[4])), skey(STRS[4]), TINY_N, 0);
  model_remove(&model, skey(STRS[4]));
  model_set(&model, skey(STRS[4]), TINY_N);
  chk_walk(m, &model);
}
