// [GC-ARC-PERCEUS] The consuming list and map inserts (osprey_list_*_take,
// osprey_map_set_take), tested once for every backend that counts owners. The
// including suite defines CHECK, TAKE_DROP(block) (its release of one
// reference) and declares osp_alloc and osp_arc_live_objects.
#ifndef OSPREY_COLLECTION_TAKE_TESTS_H
#define OSPREY_COLLECTION_TAKE_TESTS_H

#include "collection_runtime.h"
#include "memory_hooks.h"

#include <stdint.h>
#include <string.h>

// One past the second trie level exercises the front, inner paths and tail.
enum { LAST_INDEX = 1056 };
static int64_t managed_int(int number) {
  int *value = osp_alloc(sizeof(*value));
  CHECK(value != NULL);
  *value = number;
  return (int64_t)(uintptr_t)value;
}

static int64_t owned_key(const char *text) {
  size_t bytes = strlen(text) + 1;
  char *key = osp_alloc_tagged((int64_t)bytes, OSP_MEM_STRING);
  CHECK(key != NULL);
  memcpy(key, text, bytes);
  return (int64_t)(uintptr_t)key;
}

// [GC-ARC-PERCEUS] A list nothing else holds is extended in place by the
// consuming insert; a taken, lent or re-kinded one is copied, and either way
// every element is read back and every block is freed exactly once.
static OspreyList *taken_sequence(int prepend, int *reused) {
  OspreyList *list = osprey_list_empty();
  for (int i = 0; i <= LAST_INDEX; i++) {
    int64_t word = managed_int(i);
    OspreyList *next = prepend ? osprey_list_prepend_take(list, word, 1)
                               : osprey_list_append_take(list, word, 1);
    *reused += next == list;
    CHECK(osprey_list_length(next) == i + 1);
    CHECK(osprey_list_get(next, prepend ? 0 : i) == word);
    list = next;
  }
  return list;
}

static void t_take_extends_in_place(int prepend) {
  (void)osprey_list_empty();
  size_t base = osp_arc_live_objects();
  int reused = 0;
  OspreyList *list = taken_sequence(prepend, &reused);
  // 31 of every 32 inserts land in a chunk the list alone owns.
  CHECK(reused >= LAST_INDEX - LAST_INDEX / 16);
  for (int i = 0; i <= LAST_INDEX; i++) {
    int *element = (int *)(uintptr_t)osprey_list_get(list, i);
    CHECK(*element == (prepend ? LAST_INDEX - i : i));
  }
  // A lent view shares the lender's chunks: taking it must copy, never write them.
  int64_t first = osprey_list_get(list, 0);
  OspreyList *view = osprey_list_view(list, 1);
  OspreyList *onto_view = osprey_list_prepend_take(view, managed_int(-7), 1);
  CHECK(onto_view != view && osprey_list_get(list, 0) == first);
  CHECK(*(int *)(uintptr_t)osprey_list_get(onto_view, 0) == -7);
  CHECK(osprey_list_get(onto_view, 1) == osprey_list_get(list, 1));
  CHECK(osprey_list_length(list) == LAST_INDEX + 1);
  // A list of another element kind is re-stamped by a copy, not rewritten.
  OspreyList *scalars = osprey_list_append_take(osprey_list_empty(), 5, 0);
  OspreyList *grown = osprey_list_append_take(scalars, 6, 0);
  CHECK(grown == scalars && osprey_list_get(grown, 1) == 6 && osprey_list_length(grown) == 2);
  OspreyList *stamped = osprey_list_prepend_take(grown, managed_int(9), 1);
  CHECK(stamped != grown && osprey_list_length(stamped) == 3);
  CHECK(*(int *)(uintptr_t)osprey_list_get(stamped, 0) == 9);
  TAKE_DROP(list);
  TAKE_DROP(onto_view);
  TAKE_DROP(stamped);
  CHECK(osp_arc_live_objects() == base);
}

// [GC-ARC-PERCEUS] A map nothing else holds takes a new value for a present
// key in place; a new key is copied.
static void t_map_take_updates_in_place(void) {
  size_t base = osp_arc_live_objects();
  enum { KEYS = 40, ROUNDS = 5 };
  OspreyMap *map = osprey_map_empty(OSPREY_KEY_INT);
  int reused = 0;
  for (int round = 0; round < ROUNDS; round++) {
    for (int64_t key = 0; key < KEYS; key++) {
      OspreyMap *next = osprey_map_set_take(map, key, managed_int((int)key * 10 + round), 1);
      reused += next == map;
      CHECK(osprey_map_length(next) == (round == 0 ? key + 1 : KEYS));
      CHECK(*(int *)(uintptr_t)osprey_map_get(next, key) == (int)key * 10 + round);
      map = next;
    }
  }
  // Every insert of a new key copies; every later round rewrites its leaf.
  CHECK(reused == KEYS * (ROUNDS - 1));
  for (int64_t key = 0; key < KEYS; key++) {
    CHECK(*(int *)(uintptr_t)osprey_map_get(map, key) == (int)key * 10 + ROUNDS - 1);
  }
  TAKE_DROP(map);
  // Managed string keys: the entry keeps its key and the equal one given is freed.
  OspreyMap *words = osprey_map_empty(OSPREY_KEY_STRING);
  for (int round = 0; round < 3; round++) {
    OspreyMap *next = osprey_map_set_take(words, owned_key("word"), owned_key("v"), 1);
    CHECK((next == words) == (round > 0) && osprey_map_length(next) == 1);
    words = next;
  }
  TAKE_DROP(words);
  CHECK(osp_arc_live_objects() == base);
}

#endif
