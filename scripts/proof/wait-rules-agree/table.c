// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_WAIT_RULE static inline
#include "wait_rules_gen.h"

#define EACH(i) for (size_t i = 0; i < sizeof nums / sizeof *nums; i++)
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -1000, -1, 0, 1, 2, 999, 1000, INT64_C(4294967296),
                               INT64_C(4611686018427387904), INT64_MAX - 1, INT64_MAX};

static void pair(int64_t x, int64_t y) {
  printf("cutoff %" N " %" N " = %" N "\n", x, y, osp_wait_cutoff_ms(x, y));
  printf("left %" N " %" N " = %" N "\n", x, y, osp_wait_ms_left(x, y));
  printf("sleep %" N " %" N " = %" N "\n", x, y, osp_wait_sleep_ms(x, y));
  EACH(z) printf("window %" N " %" N " %" N " = %" N "\n", x, y, nums[z], osp_wait_window_left(x, y, nums[z]));
}

int main(void) {
  EACH(x) EACH(y) pair(nums[x], nums[y]);
  return 0;
}
