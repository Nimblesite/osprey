// [GC-ARC-PERCEUS] The consuming list and map inserts under the ARC backend,
// the one whose compiled programs call them: the shared cases of
// collection_take_tests.h, then the cases only a reference count can pose.
#include "arc_tests_shared.h"

#define TAKE_DROP(block) osp_release(block)
#include "collection_take_tests.h"

// A drop() view takes a reference to every chunk, so a list it shares is
// copied, never written: the source reads back unchanged.
static void t_take_copies_what_a_view_shares(void) {
  size_t base = osp_arc_live_objects();
  int reused = 0;
  OspreyList *list = taken_sequence(0, &reused);
  int64_t first = osprey_list_get(list, 0), second = osprey_list_get(list, 1);
  OspreyList *rest = osprey_list_drop(list, 1);
  OspreyList *onto = osprey_list_prepend_take(rest, managed_int(-5), 1);
  CHECK(onto != rest && osprey_list_length(onto) == LAST_INDEX + 1);
  CHECK(*(int *)(uintptr_t)osprey_list_get(onto, 0) == -5);
  CHECK(osprey_list_get(onto, 1) == second);
  CHECK(osprey_list_get(list, 0) == first && osprey_list_get(list, 1) == second);
  CHECK(osprey_list_length(list) == LAST_INDEX + 1);
  OspreyList *more = osprey_list_append_take(osprey_list_drop(list, 0), managed_int(-6), 1);
  CHECK(more != list && osprey_list_length(list) == LAST_INDEX + 1);
  CHECK(*(int *)(uintptr_t)osprey_list_get(more, LAST_INDEX + 1) == -6);
  osp_release(list);
  osp_release(onto);
  osp_release(more);
  CHECK(osp_arc_live_objects() == base);
}

// A trimmed view leaves the elements before it in a chunk it now holds alone.
// Prepending in place overwrites one: it is released exactly once, so the heap
// returns to its baseline.
static void t_take_releases_the_stale_slot_once(void) {
  size_t base = osp_arc_live_objects();
  OspreyList *list = osprey_list_empty();
  for (int i = 0; i < 3; i++) list = osprey_list_append_take(list, managed_int(i), 1);
  int64_t last = osprey_list_get(list, 2);
  OspreyList *trimmed = osprey_list_drop(list, 2);
  osp_release(list);
  CHECK(rc_of(trimmed) == 1 && osprey_list_length(trimmed) == 1);
  OspreyList *grown = osprey_list_prepend_take(trimmed, managed_int(7), 1);
  CHECK(grown == trimmed && osprey_list_length(grown) == 2);
  CHECK(*(int *)(uintptr_t)osprey_list_get(grown, 0) == 7 && osprey_list_get(grown, 1) == last);
  osp_release(grown);
  CHECK(osp_arc_live_objects() == base);
}

// The immortal empty list is never written or counted, and a list with a
// second owner is copied while that owner still reads the original.
static void t_take_leaves_immortal_and_shared_lists(void) {
  size_t base = osp_arc_live_objects();
  OspreyList *empty = osprey_list_empty();
  int32_t immortal = rc_of(empty);
  CHECK(immortal < 0);
  OspreyList *one = osprey_list_prepend_take(empty, 11, 0);
  CHECK(one != empty && rc_of(empty) == immortal && osprey_list_length(empty) == 0);
  osp_retain(one);
  OspreyList *two = osprey_list_append_take(one, 12, 0);
  CHECK(two != one && rc_of(one) == 1 && osprey_list_length(one) == 1);
  CHECK(osprey_list_get(one, 0) == 11 && osprey_list_get(two, 1) == 12);
  OspreyList *three = osprey_list_append_take(two, 13, 0);
  CHECK(three == two && osprey_list_length(three) == 3 && osprey_list_get(three, 2) == 13);
  osp_release(one);
  osp_release(three);
  CHECK(osp_arc_live_objects() == base);
}

// A second version copied key 7's path and shares every other leaf: taking the
// first rewrites only what it alone holds, and the second never changes.
static void t_map_take_copies_what_a_version_shares(void) {
  size_t base = osp_arc_live_objects();
  enum { KEYS = 40 };
  OspreyMap *map = osprey_map_empty(OSPREY_KEY_INT);
  for (int64_t key = 0; key < KEYS; key++) {
    map = osprey_map_set_take(map, key, managed_int((int)key), 1);
  }
  OspreyMap *kept = osprey_map_set_of(map, 7, managed_int(-1), 1);
  OspreyMap *taken = osprey_map_set_take(map, 7, managed_int(-2), 1);
  taken = osprey_map_set_take(taken, 8, managed_int(-3), 1);
  CHECK(*(int *)(uintptr_t)osprey_map_get(kept, 7) == -1);
  CHECK(*(int *)(uintptr_t)osprey_map_get(kept, 8) == 8);
  CHECK(*(int *)(uintptr_t)osprey_map_get(taken, 7) == -2);
  CHECK(*(int *)(uintptr_t)osprey_map_get(taken, 8) == -3);
  CHECK(osprey_map_length(kept) == KEYS && osprey_map_length(taken) == KEYS);
  osp_release(taken);
  osp_release(kept);
  CHECK(osp_arc_live_objects() == base);
}

void t_collection_takes(void) {
  t_take_extends_in_place(0);
  t_take_extends_in_place(1);
  t_map_take_updates_in_place();
  t_map_take_copies_what_a_version_shares();
  t_take_copies_what_a_view_shares();
  t_take_releases_the_stale_slot_once();
  t_take_leaves_immortal_and_shared_lists();
}
