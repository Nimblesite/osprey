// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_CHANNEL_RULE static inline
#include "channel_rules_gen.h"

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, INT32_MIN, -2, -1, 0, 1, 2, 3,
                               7, 8, INT32_MAX - 1, INT32_MAX, INT64_C(2147483648),
                               INT64_C(1152921504606846975), INT64_C(1152921504606846976),
                               INT64_MAX - 1, INT64_MAX};

int main(void) {
  printf("capacity-max = %" N "\n", OSP_CHANNEL_CAPACITY_MAX);
  for (int x = 0; x < COUNT(nums); x++) {
    int64_t a = nums[x];
    printf("capacity-ok %" N " = %d\n", a, osp_channel_capacity_ok(a));
    printf("bytes %" N " = %" N "\n", a, osp_channel_buffer_bytes(a));
    printf("has-value %" N " = %d\n", a, osp_channel_has_value(a));
    printf("count-after-take %" N " = %" N "\n", a, osp_channel_count_after_take(a));
    for (int y = 0; y < COUNT(nums); y++) {
      int64_t b = nums[y];
      printf("has-room %" N " %" N " = %d\n", a, b, osp_channel_has_room(a, b));
      printf("slot-after %" N " %" N " = %" N "\n", a, b, osp_channel_slot_after(a, b));
      printf("count-after-put %" N " %" N " = %" N "\n", a, b, osp_channel_count_after_put(a, b));
      for (int z = 0; z < COUNT(nums); z++) {
        int64_t c = nums[z];
        printf("tail-after-put %" N " %" N " %" N " = %" N "\n", a, b, c,
               osp_channel_tail_after_put(a, b, c));
        printf("head-after-take %" N " %" N " %" N " = %" N "\n", a, b, c,
               osp_channel_head_after_take(a, b, c));
      }
    }
  }
  return 0;
}
