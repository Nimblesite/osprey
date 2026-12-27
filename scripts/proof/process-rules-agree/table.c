// [MATH-CODE-C] The table of Table.lean, printed from the generated C. rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_PROCESS_RULE static inline
#include "process_rules_gen.h"

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))
#define EACH(i) for (int i = 0; i < COUNT(nums); i++)
#define BOTH(b) for (int b = 0; b < 2; b++)
#define N PRId64

static const int64_t nums[] = {INT64_MIN, INT64_MIN + 1, -9, -2, -1, 0, 1, 2, 3, 4, 9, 15,
                               127, 128, 255, 256, INT64_MAX - 1, INT64_MAX};

static void flags(void) {
  BOTH(a) BOTH(b) {
    printf("replace %d %d = %d\n", a, b, osp_guard_replace(a, b));
    BOTH(c) {
      printf("kill %d %d %d = %" N "\n", a, b, c, osp_process_kill_outcome(a, b, c));
      BOTH(d) {
        printf("add %d %d %d %d = %d\n", a, b, c, d, osp_tree_should_add(a, b, c, d));
        BOTH(e) EACH(x)
          printf("stdio %" N " %d %d %d %d %d = %" N "\n", nums[x], a, b, c, d, e,
                 osp_stdio_mode_kind(nums[x], a, b, c, d, e));
      }
    }
  }
}

static void pairs(int64_t x, int64_t y) {
  printf("live %" N " %" N " = %d\n", x, y, osp_process_handle_live(x, y));
  printf("room %" N " %" N " = %d\n", x, y, osp_guard_has_room(x, y));
  BOTH(a) {
    printf("status %d %" N " %" N " = %" N "\n", a, x, y, osp_capture_status_outcome(a, x, y));
    printf("tail %" N " %" N " %d = %d\n", x, y, a, osp_capture_tail_more(x, y, a));
    printf("freeze %d %" N " %" N " = %d\n", a, x, y, osp_tree_freeze_more(a, x, y));
    BOTH(b) EACH(z)
      printf("exit %d %" N " %d %" N " %" N " = %" N "\n", a, x, b, y, nums[z],
             osp_process_exit_status(a, x, b, y, nums[z]));
  }
}

static void numbers(void) {
  EACH(x) {
    printf("reap %" N " = %" N "\n", nums[x], osp_process_reap_action(nums[x]));
    BOTH(a) {
      printf("freed %" N " %d = %d\n", nums[x], a, osp_process_record_freed(nums[x], a));
      printf("signal %d %" N " = %" N "\n", a, nums[x], osp_capture_signal_outcome(a, nums[x]));
    }
    EACH(y) pairs(nums[x], nums[y]);
  }
}

int main(void) {
  flags();
  numbers();
  return 0;
}
