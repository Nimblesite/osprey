// [ERR-MODEL-SEVEN] The proposed lowering of `try a * b + intDiv(c, d)` over the same
// 20,736 boundary cases as TryDifferential.lean and try_today.osp: one failure exit,
// which carries the kind of the first fault.
#include <stdint.h>
#include <stdio.h>

static const int64_t edge[12] = {INT64_MIN, -INT64_MAX, -4294967296LL, -2, -1, 0, 1, 2,
                                 2147483648LL, 4294967296LL, INT64_MAX - 1, INT64_MAX};

// Returns 0 with the value in *out, or the code of the fault.
static int64_t try_price(int64_t a, int64_t b, int64_t c, int64_t d, int64_t *out) {
    int64_t p;
    if (__builtin_mul_overflow(a, b, &p)) return 1000003;
    if (d == 0) return 2000003;
    if (c == INT64_MIN && d == -1) return 1000003;
    if (__builtin_add_overflow(p, c / d, out)) return 1000003;
    return 0;
}

int main(void) {
    uint64_t acc = 0;
    unsigned overflow = 0, divide = 0;
    for (unsigned i = 0; i < 20736; i++) {
        int64_t v, fault = try_price(edge[i % 12], edge[i / 12 % 12], edge[i / 144 % 12], edge[i / 1728 % 12], &v);
        overflow += fault == 1000003;
        divide += fault == 2000003;
        acc = acc * 31 + (uint64_t)(fault ? fault : v);
    }
    printf("proto checksum=%lld overflow=%u divideByZero=%u\n", (long long)acc, overflow, divide);
    return 0;
}
