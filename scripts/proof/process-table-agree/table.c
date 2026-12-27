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
    for (int y = 0; y < COUNT(nums); y++)
      printf("live %" N " %" N " = %d\n", nums[x], nums[y], osp_process_handle_live(nums[x], nums[y]));
  }
  return 0;
}
