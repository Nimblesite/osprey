// [MATH-CODE-C] The table of Table.lean, printed from the generated C. list-rules-agree.sh
// compiles this against the header the runtime's build writes and compares the two texts.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#define OSP_LIST_RULE static inline
#include "list_rules_gen.h"

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))
#define EACH(i, a) for (int i = 0; i < COUNT(a); i++)
#define BOTH(b) for (int b = 0; b < 2; b++)
#define N PRId64

static const int64_t wide[] = {INT64_MIN, -2, -1, 0, 1, 2, 3, 4, 31, 32, 33, 63, 64, 65, 1023,
                               1024, 1025, 4095, 4096, 4097, 1073741822, 1073741823, 1073741824,
                               2147483647, INT64_C(4294967296), INT64_MAX};
static const int64_t few[] = {INT64_MIN, -1, 0, 1, 31, 32, 33, INT64_MAX};

static void headers_and_leaves(void) {
  EACH(i, wide) printf("share %" N " = %" N "\n", wide[i], osp_list_own_after_share(wide[i]));
  BOTH(a) BOTH(b) {
    printf("append %d %d = %" N "\n", a, b, osp_list_own_after_append(a, b));
    printf("prepend %d %d = %" N "\n", a, b, osp_list_own_after_prepend(a, b));
  }
  BOTH(a) BOTH(b) BOTH(c) EACH(o, few) EACH(n, wide) {
    int64_t own = few[o], count = wide[n];
    printf("tail %d %d %d %" N " %" N " = %d\n", a, b, c, own, count, osp_list_can_fill_tail(a, b, c, own, count));
    printf("chunk %d %d %d %" N " %" N " = %d\n", a, b, c, own, count, osp_list_can_append_chunk(a, b, c, own, count));
    printf("flat %d %d %d %" N " %" N " %" N " = %d\n", a, b, c, own, count, own, osp_list_can_fill_flat(a, b, c, count, count, own));
  }
  BOTH(a) BOTH(b) BOTH(c) BOTH(d) BOTH(e) EACH(o, wide)
    printf("front %d %d %d %" N " %d %d = %d\n", a, b, c, wide[o], d, e, osp_list_can_fill_front(a, b, c, wide[o], d, e));
}

static void bounds_and_joins(void) {
  EACH(x, wide) EACH(y, wide) {
    printf("slice %" N " %" N " = %" N "\n", wide[x], wide[y], osp_list_slice_bound(wide[x], wide[y]));
    EACH(z, few) BOTH(a)
      printf("concat %" N " %" N " %" N " %d = %d\n", wide[x], wide[y], few[z], a,
             osp_list_concat_uses_append(wide[x], wide[y], few[z], a));
  }
  EACH(c, wide) printf("next %" N " = %" N "\n", wide[c], osp_list_flat_next_cap(wide[c]));
}

static void flat_lists(void) {
  BOTH(a) BOTH(b) BOTH(c) EACH(o, few) EACH(x, few) EACH(y, few) {
    int64_t own = few[o], p = few[x], q = few[y];
    printf("fill %d %d %d %" N " %" N " %" N " = %d\n", a, b, c, own, p, q, osp_list_can_fill_flat(a, b, c, own, p, q));
    printf("drop %d %d %d %" N " %" N " %" N " = %d\n", a, b, c, own, p, q, osp_list_can_drop_flat_in_place(a, b, c, own, p, q));
    EACH(z, few) EACH(w, few)
      printf("join %d %d %d %" N " %" N " %" N " %" N " %" N " = %" N "\n", a, b, c, own, p, q, few[z], few[w],
             osp_list_can_concat_flat_in_place(a, b, c, own, p, q, few[z], few[w]));
  }
}

static void chunk_runs(void) {
  EACH(x, wide) EACH(y, wide) {
    printf("window %" N " %" N " = %" N " %" N "\n", wide[x], wide[y], osp_list_chunk_from(wide[x], wide[y]),
           osp_list_chunk_to(wide[x], wide[y]));
    printf("start %" N " %" N " = %" N "\n", wide[x], wide[y], osp_list_chunk_start(wide[x], wide[y]));
  }
  EACH(x, wide) EACH(y, wide) EACH(z, wide)
    printf("readable %" N " %" N " %" N " = %d\n", wide[x], wide[y], wide[z],
           osp_list_chunk_readable(wide[x], wide[y], wide[z]));
}

int main(void) {
  headers_and_leaves();
  bounds_and_joins();
  flat_lists();
  chunk_runs();
  return 0;
}
