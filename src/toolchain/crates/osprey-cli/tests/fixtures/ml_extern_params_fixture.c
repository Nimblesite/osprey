// [FLAVOR-ML-EXTERN] [FFI-NUMERIC-WIDTH] (#796)
// C fixture verifying 0..6 parameters across every FFI scalar width, bool,
// Ptr, string, record-by-value, omitted return (void), and `![]` total extern.
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

typedef struct {
  int32_t left;
  int64_t right;
} ExtPair;

int64_t ext_zero_bare(void) { return 101; }
int64_t ext_zero_unit(void) { return 202; }

int64_t ext_p2_comma(int8_t a, uint8_t b) {
  return (int64_t)a * 1000 + (int64_t)b;
}

int64_t ext_p2_curried(int8_t a, uint8_t b) {
  return (int64_t)a * 1000 + (int64_t)b;
}

int64_t ext_p2_trail(int16_t a, uint16_t b) {
  return (int64_t)a * 100000 + (int64_t)b;
}

int64_t ext_p3(const void *p, int32_t a, uint32_t b) {
  int64_t non_null = (p != NULL) ? 1 : 0;
  return non_null * 10000000000LL + (int64_t)a * 10 + (int64_t)b;
}

int64_t ext_p4(uint16_t a, float b, double c, bool d) {
  int64_t s = (int64_t)a * 1000000LL
            + (int64_t)(b * 4.0f) * 1000LL
            + (int64_t)(c * 4.0);
  return d ? s : -s;
}

int64_t ext_p5(const char *label, ExtPair pair, int64_t n, bool flag, const void *p) {
  int64_t len = label ? (int64_t)strlen(label) : -1;
  int64_t first = (label && label[0]) ? (unsigned char)label[0] : 0;
  int64_t ptr_ok = (p != NULL) ? 1 : 0;
  return len * 1000000000LL + first * 1000000LL
       + (int64_t)pair.left * 10000LL + pair.right * 100LL
       + n * 10LL + (flag ? 1 : 0) + ptr_ok * 2;
}

int64_t ext_p6(int8_t a, int16_t b, int32_t c, int64_t d, float e, double f) {
  return (int64_t)a * 1 + (int64_t)b * 10 + (int64_t)c * 100
       + d * 1000 + (int64_t)(e * 4.0f) * 10000 + (int64_t)(f * 4.0) * 100000;
}

int64_t ext_p6_curried(int8_t a, int16_t b, int32_t c, int64_t d, float e, double f) {
  return ext_p6(a, b, c, d, e, f);
}

static int64_t g_void_state = 0;

void ext_void_set(const void *slot, int32_t tag, int64_t val) {
  g_void_state = (slot != NULL ? 100000 : 0) + (int64_t)tag * 1000 + val;
}

int64_t ext_void_read(void) { return g_void_state; }

int64_t ext_total_p4(int8_t a, int16_t b, int32_t c, int64_t d) {
  return (int64_t)a + (int64_t)b * 2 + (int64_t)c * 3 + d * 4;
}

int64_t ext_check_mins6(int8_t a, uint8_t b, int16_t c, uint16_t d, int32_t e, uint32_t f) {
  int64_t bad = 0;
  if (a != INT8_MIN) bad |= 1 << 0;
  if (b != 0u) bad |= 1 << 1;
  if (c != INT16_MIN) bad |= 1 << 2;
  if (d != 0u) bad |= 1 << 3;
  if (e != INT32_MIN) bad |= 1 << 4;
  if (f != 0u) bad |= 1 << 5;
  return bad;
}

int64_t ext_check_maxs6(int8_t a, uint8_t b, int16_t c, uint16_t d, int32_t e, uint32_t f) {
  int64_t bad = 0;
  if (a != INT8_MAX) bad |= 1 << 0;
  if (b != UINT8_MAX) bad |= 1 << 1;
  if (c != INT16_MAX) bad |= 1 << 2;
  if (d != UINT16_MAX) bad |= 1 << 3;
  if (e != INT32_MAX) bad |= 1 << 4;
  if (f != UINT32_MAX) bad |= 1 << 5;
  return bad;
}

int64_t ext_check_maxs6_curried(int8_t a, uint8_t b, int16_t c, uint16_t d, int32_t e, uint32_t f) {
  return ext_check_maxs6(a, b, c, d, e, f);
}

int64_t ext_check_i64_bounds(int64_t lo, int64_t hi) {
  int64_t bad = 0;
  if (lo != INT64_MIN) bad |= 1 << 0;
  if (hi != INT64_MAX) bad |= 1 << 1;
  return bad;
}
