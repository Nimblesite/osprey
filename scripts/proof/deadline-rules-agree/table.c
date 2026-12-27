// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_DEADLINE_RULE static inline
#include "deadline_rules_gen.h"

#define BOTH(b) for (int b = 0; b < 2; b++)
#define N PRId64

static const int64_t nums[] = {INT64_MIN, -1, 0, 1, 2, INT64_C(2147483647), INT64_C(4294967296), INT64_MAX};

static void counted(int64_t n) {
  printf("enter %" N " = %" N "\n", n, osp_deadline_shields_after_enter(n));
  printf("leave %" N " = %" N "\n", n, osp_deadline_shields_after_leave(n));
  BOTH(a) BOTH(b) printf("can %d %d %" N " = %d\n", a, b, n, osp_deadline_can_expire(a, b, n));
}

int main(void) {
  for (size_t i = 0; i < sizeof nums / sizeof *nums; i++) counted(nums[i]);
  BOTH(a) BOTH(b) {
    printf("asks %d %d = %d\n", a, b, osp_deadline_asks_clock(a, b));
    printf("accepts %d %d = %d\n", a, b, osp_deadline_accepts_result(a, b));
    BOTH(c) printf("over %d %d %d = %d\n", a, b, c, osp_deadline_is_over(a, b, c));
  }
  return 0;
}
