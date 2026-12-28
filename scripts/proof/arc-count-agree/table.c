// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_ARC_COUNT static inline
#include "arc_count_gen.h"

#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_C(-2147483648), -2, -1, 0, 1, 2, 3,
                               INT64_C(2147483645), INT64_C(2147483646), INT64_C(2147483647),
                               INT64_C(2147483648), INT64_C(4294967295), INT64_C(4294967296),
                               INT64_MAX - 1, INT64_MAX};

// [MEM-REUSE-RULE] A header's word beside the word asked for, as in Table.lean.
static const int64_t shapes[][2] = {{0, 0}, {24, 24}, {24, 25}, {25, 24}, {24, 32}, {261, 261}, {261, 517},
                                    {INT64_MIN, INT64_MIN}, {INT64_MAX, INT64_MIN}, {0, 1}};
#define SHAPES (sizeof shapes / sizeof *shapes)

static void reusable_rows(int64_t rc) {
  for (size_t l = 0; l < SHAPES; l++) {
    for (size_t s = 0; s < SHAPES; s++) {
      printf("reusable %" N " %" N " %" N " %" N " %" N " = %d\n", rc, shapes[l][0], shapes[s][0], shapes[l][1],
             shapes[s][1], osp_count_reusable(rc, shapes[l][0], shapes[s][0], shapes[l][1], shapes[s][1]));
    }
  }
}

int main(void) {
  for (size_t i = 0; i < sizeof nums / sizeof *nums; i++) {
    int64_t x = nums[i];
    printf("counted %" N " = %d\n", x, osp_count_counted(x));
    printf("dup %" N " = %" N "\n", x, osp_count_dup(x));
    printf("drop %" N " = %" N "\n", x, osp_count_drop(x));
    printf("frees %" N " = %d\n", x, osp_count_frees(x));
  }
  for (size_t i = 0; i < sizeof nums / sizeof *nums; i++) {
    reusable_rows(nums[i]);
  }
  return 0;
}
