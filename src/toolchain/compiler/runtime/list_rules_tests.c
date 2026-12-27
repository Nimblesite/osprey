// The pure list rules of list_rules.h, called directly with every kind of
// word: the suite builds with -ftrapv, so a rule that multiplies before it
// checks its input ends the run here. Part of the list_tests suite; see
// list_tests_shared.h.
#include "list_tests_shared.h"

#include "list_rules.h"

static int64_t g_rule_checks = 0;
#define RULE_CHECK(cond)                                                       \
  do {                                                                         \
    g_rule_checks++;                                                           \
    assert(cond);                                                              \
  } while (0)

/* [BUILTIN-LIST-APPEND] (#619) Next flat capacity: 64 for nothing or less,
   four times a capacity under 4096, twice one up to 1073741823, 0 past that.
   Each expected word is written out by hand from that sentence. */
static void test_flat_next_cap_for_every_kind_of_word(void) {
  static const struct { int64_t cap, next; } rows[] = {
    {0, 64}, {-1, 64}, {-5, 64}, {INT64_MIN, 64},
    {-2305843009213693952, 64}, {-2305843009213693953, 64},
    {-4611686018427387904, 64}, {-4611686018427387905, 64},
    {1, 4}, {64, 256}, {256, 1024}, {4095, 16380},
    {4096, 8192}, {4097, 8194}, {1073741823, 2147483646},
    {1073741824, 0}, {2147483647, 0}, {4611686018427387904, 0}, {INT64_MAX, 0},
  };
  for (size_t i = 0; i < NELEMS(rows); i++) {
    volatile int64_t cap = rows[i].cap; /* read at run time: nothing folded */
    RULE_CHECK(osp_list_flat_next_cap(cap) == rows[i].next);
  }
}

int64_t run_list_rules_tests(void) {
  test_flat_next_cap_for_every_kind_of_word();
  return g_rule_checks;
}
