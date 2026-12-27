// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the C made from osprey-lean/tests/c_cases.lean and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#include "c_cases_gen.h"

#define N "%" PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -INT64_C(4294967296), -65, -64, -63, -7, -2, -1, 0, 1, 2, 62, 63,
                               64, 65, 99, 127, 128, INT64_C(4294967296), INT64_MAX};
#define EACH(i) for (size_t i = 0; i < sizeof nums / sizeof *nums; i++)

int main(void) {
  EACH(i) EACH(j) {
    int64_t a = nums[i], b = nums[j];
    printf(N " " N " = " N " " N " " N " " N " " N " %d\n", a, b, t_mix(a, b), t_choose(a > b, a, b), t_same(a, b),
           t_shifted_left(a, b), t_shifted_right(a, b), t_between(a, b));
    if (a != T_LEAST || b != -1) printf("quotient " N " " N " = " N " " N "\n", a, b, t_quotient(a, b), t_pick(a, b));
  }
  return 0;
}
