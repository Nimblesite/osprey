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
  return 0;
}
