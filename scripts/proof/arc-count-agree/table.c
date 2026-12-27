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

int main(void) {
  for (size_t i = 0; i < sizeof nums / sizeof *nums; i++) {
    int64_t x = nums[i];
    printf("counted %" N " = %d\n", x, osp_count_counted(x));
    printf("dup %" N " = %" N "\n", x, osp_count_dup(x));
    printf("drop %" N " = %" N "\n", x, osp_count_drop(x));
    printf("frees %" N " = %d\n", x, osp_count_frees(x));
  }
  return 0;
}
