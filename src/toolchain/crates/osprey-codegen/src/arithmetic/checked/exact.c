// Compares the generated checked operations with exact arithmetic in 128 bits ([ARITH-CHECKED-MATH]).
// tests.rs writes `operations.h`: one line for each operation and width. Every pair of 8-bit operands is tried, and at the other
// widths every pair of the numbers near a bound, a power of two or zero.
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

typedef __int128 exact;
typedef struct {
  char operation;
  bool is_signed;
  unsigned width;
  uint32_t (*run)(uint64_t a, uint64_t b, uint64_t *answer);
} operation;

#define OPERATION(kind, is_signed, width, symbol) uint32_t symbol(uint64_t, uint64_t, uint64_t *);
#include "operations.h"
#undef OPERATION
#define OPERATION(kind, is_signed, width, symbol) {kind, is_signed, width, symbol},
static const operation OPERATIONS[] = {
#include "operations.h"
};

static uint64_t word(exact value, unsigned width) { return (uint64_t)value & (UINT64_MAX >> (64 - width)); }

static exact number(uint64_t bits, const operation *op) {
  bool negative = op->is_signed && (bits >> (op->width - 1)) == 1;
  return (exact)bits - (negative ? (exact)1 << op->width : 0);
}

// The exact answer of `a op b`, or false where the divisor is zero.
static bool exactly(char kind, exact a, exact b, exact *answer) {
  if ((kind == '/' || kind == '%') && b == 0) return false;
  *answer = kind == '+' ? a + b : kind == '-' ? a - b : kind == '*' ? a * b : kind == '/' ? a / b : a % b;
  return true;
}

static bool agrees(const operation *op, uint64_t left, uint64_t right) {
  uint64_t got = 0;
  uint32_t faults = op->run(left, right, &got);
  exact answer = 0;
  if (!exactly(op->operation, number(left, op), number(right, op), &answer)) return faults == 1;
  uint64_t wrapped = word(answer, op->width);
  bool past = number(wrapped, op) != answer;
  if (op->operation == '/') return past ? faults == 2 : faults == 0 && got == wrapped;
  return faults == (past ? 1u : 0u) && got == wrapped;
}

static unsigned operands(unsigned width, uint64_t *values) {
  unsigned count = 0;
  if (width == 8) {
    while (count < 256) values[count] = count, count++;
    return count;
  }
  for (unsigned bit = 0; bit <= width; bit++)
    for (int near = -2; near <= 2; near++) {
      values[count++] = word(((exact)1 << bit) + near, width);
      values[count++] = word(-((exact)1 << bit) + near, width);
    }
  return count;
}

int main(void) {
  static uint64_t values[1024];
  unsigned wrong = 0;
  for (unsigned i = 0; i < sizeof OPERATIONS / sizeof *OPERATIONS; i++) {
    const operation *op = &OPERATIONS[i];
    unsigned count = operands(op->width, values);
    for (unsigned a = 0; a < count; a++)
      for (unsigned b = 0; b < count; b++)
        if (!agrees(op, values[a], values[b]) && wrong++ < 10)
          printf("wrong: %" PRIx64 " %c %" PRIx64 " at %u bits, signed %d\n", values[a], op->operation, values[b], op->width, op->is_signed);
  }
  printf("%zu operations, %u wrong\n", sizeof OPERATIONS / sizeof *OPERATIONS, wrong);
  return wrong != 0;
}
