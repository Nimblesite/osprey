// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_GPU_FAULT_RULE static inline
#include "gpu_fault_rules_gen.h"

#define EACH(i) for (size_t i = 0; i < sizeof nums / sizeof *nums; i++)
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7,
                               INT64_C(1073741822), INT64_C(1073741823), INT64_C(1073741824),
                               INT64_C(4294967294), INT64_C(4294967295), INT64_C(4294967296),
                               INT64_MAX - 1, INT64_MAX};

static void pair(int64_t x, int64_t y) {
  printf("word %" N " %" N " = %" N "\n", x, y, osp_gpu_fault_fault_word(x, y));
  for (int fails = 0; fails < 2; fails++)
    printf("lanes %" N " %" N " %d = %" N "\n", x, y, fails, osp_gpu_fault_chunk_lanes(x, y, fails));
}

int main(void) {
  printf("most %" N "\n", OSP_GPU_FAULT_CHUNK_MAX);
  printf("none %" N "\n", OSP_GPU_FAULT_NO_FAULT);
  EACH(x) {
    printf("kind %" N " = %" N "\n", nums[x], osp_gpu_fault_kind_of(nums[x]));
    printf("faulted %" N " = %d\n", nums[x], osp_gpu_fault_faulted(nums[x]));
    printf("refusal %" N " = %" N "\n", nums[x], osp_gpu_fault_refusal(nums[x]));
    EACH(y) pair(nums[x], nums[y]);
  }
  return 0;
}
