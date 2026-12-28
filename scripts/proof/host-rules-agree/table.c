// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_HOST_RULE static inline
#include "host_rules_gen.h"

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))
#define EACH(i) for (int i = 0; i < COUNT(nums); i++)
#define BOTH(b) for (int b = 0; b < 2; b++)
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -65536, -20, -2, -1, 0, 1, 2, 3,
                               7, 20, 21, 44, 54, 65535, 65536, 65537, INT64_C(4294967298),
                               INT64_C(4611686018427387904), INT64_MAX - 1, INT64_MAX};

static void triples(int64_t x, int64_t y) {
  EACH(z) {
    printf("absent %" N " %" N " %" N " = %d\n", x, y, nums[z], osp_path_absent_of(x, y, nums[z]));
    printf("failure %" N " %" N " %" N " = %" N "\n", x, y, nums[z], osp_path_failure_of(x, y, nums[z]));
    printf("span %" N " %" N " %" N " = %d\n", x, y, nums[z], osp_ffi_valid_span(x, y, nums[z]));
  }
}

int main(void) {
  BOTH(a) BOTH(b) printf("mode %d %d = %" N "\n", a, b, osp_win_mode_bits(a, b));
  EACH(x) {
    printf("random %" N " = %d\n", nums[x], osp_random_count_ok(nums[x]));
    printf("buffer %" N " = %" N "\n", nums[x], osp_random_buffer_bytes(nums[x]));
    EACH(y) {
      printf("index %" N " %" N " = %d\n", nums[x], nums[y], osp_ffi_index_ok(nums[x], nums[y]));
      triples(nums[x], nums[y]);
    }
  }
  return 0;
}
