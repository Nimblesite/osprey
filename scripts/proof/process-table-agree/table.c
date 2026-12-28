// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_PROCESS_RULE static inline
#include "process_table_gen.h"

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -1001, -1000, -999, -1, 0, 1, 2,
                               999, 1000, 1001, 1999, 2000, 2001, 123456789,
                               INT64_C(9223372036854775000), INT64_MAX - 1, INT64_MAX};

static int64_t handles[1000];

// A table whose slots are empty but for `slot`, which holds `held`.
static osp_table table(int64_t next, int64_t pending, int64_t slot, int64_t held) {
  for (int n = 0; n < 1000; n++) handles[n] = 0;
  handles[slot] = held;
  return (osp_table){.next = next, .pending = pending, .holds = handles};
}

// A table's two numbers and what five of its slots hold.
static void show(osp_table t) {
  printf("%" N " %" N " [%" N ", %" N ", %" N ", %" N ", %" N "]", t.next, t.pending, t.holds[0], t.holds[1],
         t.holds[5], t.holds[234], t.holds[999]);
}

int main(void) {
  for (int x = 0; x < COUNT(nums); x++) {
    printf("slot %" N " = %" N "\n", nums[x], osp_process_slot(nums[x]));
    printf("spent %" N " = %d\n", nums[x], osp_handles_spent(nums[x]));
    printf("after %" N " = %" N "\n", nums[x], osp_handle_after(nums[x]));
    printf("free %" N " = %d\n", nums[x], osp_slot_free(nums[x]));
    printf("slot-of %" N " = %" N "\n", nums[x], osp_table_slot_of(nums[x]));
    printf("claim-slot %" N " = %" N "\n", nums[x], osp_claim_slot(nums[x]));
    printf("claim-next %" N " = %" N "\n", nums[x], osp_claim_next(nums[x]));
    for (int y = 0; y < COUNT(nums); y++) {
      int64_t a = nums[x], b = nums[y];
      printf("live %" N " %" N " = %d\n", a, b, osp_process_handle_live(a, b));
      printf("claim-answer %" N " %" N " = %" N "\n", a, b, osp_claim_answer(a, b));
      printf("claim-pending %" N " %" N " = %" N "\n", a, b, osp_claim_pending(a, b));
      printf("placed %" N " %" N " = %d\n", a, b, osp_placed(a, b));
      printf("place-occupant %" N " %" N " = %" N "\n", a, b, osp_place_occupant(a, b));
      printf("release-occupant %" N " %" N " = %" N "\n", a, b, osp_release_occupant(a, b));
      printf("release-pending %" N " %" N " = %" N "\n", a, b, osp_release_pending(a, b));
    }
  }
  printf("place-pending = %" N "\n", OSP_PLACE_PENDING);
  static const int64_t nexts[] = {1, 2, 1000, 1001, 123456789, INT64_MAX - 1, INT64_MAX, 0, -5};
  static const int64_t pendings[] = {0, 1, 5, 1001, 234, -3};
  static const int64_t slots[] = {1, 1, 5, 0, 999};
  static const int64_t helds[] = {1, 1001, 5, 1000, 999};
  static const int64_t wants[] = {0, 1, 5, 1001, 1005, 234, 999, 1000, -1, INT64_MAX};
  for (int n = 0; n < COUNT(nexts); n++) {
    for (int p = 0; p < COUNT(pendings); p++) {
      for (int s = 0; s < COUNT(slots); s++) {
// A fresh table for each row: a step writes the slots in place.
#define TABLE table(nexts[n], pendings[p], slots[s], helds[s])
        printf("claimed "), show(TABLE), printf(" = %" N "\n", osp_claimed(TABLE));
        printf("after-claim "), show(TABLE), printf(" = "), show(osp_after_claim(TABLE)), printf("\n");
        printf("places "), show(TABLE), printf(" = %d\n", osp_places(TABLE));
        printf("after-place "), show(TABLE), printf(" = "), show(osp_after_place(TABLE)), printf("\n");
        for (int w = 0; w < COUNT(wants); w++) {
          printf("handle-live "), show(TABLE), printf(" %" N " = %d\n", wants[w], osp_handle_live(TABLE, wants[w]));
          printf("after-release "), show(TABLE), printf(" %" N " = ", wants[w]);
          show(osp_after_release(TABLE, wants[w])), printf("\n");
        }
      }
    }
  }
  return 0;
}
