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

// A buffer over `cells`, which hold `10 * n + 7` in cell `n`.
static osp_channel_buffer buffer(int64_t *cells, int64_t capacity, int64_t head, int64_t tail, int64_t count) {
  for (int64_t n = 0; n < capacity; n++) cells[n] = 10 * n + 7;
  return (osp_channel_buffer){.capacity = capacity, .head = head, .tail = tail, .count = count, .cells = cells};
}

static void show(osp_channel_buffer b) {
  printf("%" N " %" N " %" N " %" N " [", b.capacity, b.head, b.tail, b.count);
  for (int64_t n = 0; n < b.capacity; n++) printf("%s%" N, n ? ", " : "", b.cells[n]);
  printf("]");
}

int main(void) {
  static const int64_t sizes[] = {1, 2, 3, 5};
  int64_t cells[5];
  printf("capacity-max = %" N "\n", OSP_CHANNEL_CAPACITY_MAX);
  for (int x = 0; x < COUNT(nums); x++) {
    int64_t a = nums[x];
    printf("capacity-ok %" N " = %d\n", a, osp_channel_capacity_ok(a));
    printf("bytes %" N " = %" N "\n", a, osp_channel_buffer_bytes(a));
    printf("has-value %" N " = %d\n", a, osp_channel_has_value(a));
    for (int y = 0; y < COUNT(nums); y++) {
      int64_t b = nums[y];
      printf("has-room %" N " %" N " = %d\n", a, b, osp_channel_has_room(a, b));
      printf("slot-after %" N " %" N " = %" N "\n", a, b, osp_channel_slot_after(a, b));
    }
  }
  for (int64_t slot = 0; slot < 5; slot++) {
    for (int64_t other = 0; other < 5; other++) {
      for (int x = 0; x < COUNT(nums); x++) {
        for (int64_t n = 0; n < 5; n++) cells[n] = 10 * n + 7;
        printf("stored %" N " %" N " %" N " = %" N "\n", slot, nums[x], other,
               osp_channel_stored(cells, slot, nums[x], other));
      }
    }
  }
  for (int s = 0; s < COUNT(sizes); s++) {
    int64_t capacity = sizes[s];
    for (int64_t n = 0; n < capacity; n++) cells[n] = 10 * n + 7;
    printf("fresh %" N " = ", capacity);
    show(osp_channel_fresh(capacity, cells));
    printf("\n");
    for (int64_t head = 0; head < capacity; head++) {
      for (int64_t tail = 0; tail < capacity; tail++) {
        for (int64_t count = 0; count <= capacity; count++) {
#define ROW(name, format, value)                                 \
  do {                                                           \
    osp_channel_buffer b = buffer(cells, capacity, head, tail, count); \
    printf(name " ");                                            \
    show(b);                                                     \
    printf(" = " format "\n", value);                            \
  } while (0)
          ROW("accepts", "%d", osp_channel_accepts(b));
          ROW("non-empty", "%d", osp_channel_non_empty(b));
          ROW("front", "%" N, osp_channel_front(b));
          printf("put ");
          show(buffer(cells, capacity, head, tail, count));
          printf(" = ");
          show(osp_channel_put(buffer(cells, capacity, head, tail, count), 99));
          printf("\ntake ");
          show(buffer(cells, capacity, head, tail, count));
          printf(" = ");
          show(osp_channel_take(buffer(cells, capacity, head, tail, count)));
          printf("\n");
        }
      }
    }
  }
  return 0;
}
