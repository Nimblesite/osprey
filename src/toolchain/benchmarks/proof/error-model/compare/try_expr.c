// [ERR-MODEL-SEVEN-EXAMPLES] The lowering the plan proposes for
//   fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0
// Each checked operator branches to one fault exit; no Result is built because `?:` consumes it at once.
// `unchecked` is the same expression with wrapping operators and a guarded divide, to price the checks.
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>

#define N 100000000ULL

static inline int64_t price_try(int64_t a, int64_t b, int64_t c, int64_t d) {
    int64_t p, s;
    if (__builtin_mul_overflow(a, b, &p)) goto fault;
    if (d == 0) goto fault;
    if (c == INT64_MIN && d == -1) goto fault;
    if (__builtin_add_overflow(p, c / d, &s)) goto fault;
    return s;
fault:
    return 0;
}

static inline int64_t price_unchecked(int64_t a, int64_t b, int64_t c, int64_t d) {
    uint64_t p = (uint64_t)a * (uint64_t)b;
    int64_t q = (d == 0 || (c == INT64_MIN && d == -1)) ? 0 : c / d;
    return (int64_t)(p + (uint64_t)q);
}

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + (double)t.tv_nsec * 1e-9;
}

#define RUN(name, fn)                                                          \
    do {                                                                       \
        double best = 1e9;                                                     \
        uint64_t sum = 0, zeros = 0;                                           \
        for (int r = 0; r < 5; r++) {                                          \
            uint64_t x = 42;                                                   \
            sum = 0; zeros = 0;                                                \
            double t0 = now();                                                 \
            for (uint64_t i = 0; i < N; i++) {                                 \
                x = x * 6364136223846793005ULL + 1442695040888963407ULL;       \
                int64_t a = (int64_t)x >> 20, b = (int64_t)(x >> 44);          \
                int64_t c = (int64_t)(x >> 3), d = (int64_t)((x >> 8) & 1023); \
                int64_t v = fn(a, b, c, d);                                    \
                sum += (uint64_t)v; zeros += v == 0;                           \
            }                                                                  \
            double dt = now() - t0;                                            \
            if (dt < best) best = dt;                                          \
        }                                                                      \
        printf("%-22s %.2f ns/iter  sum=%llu  zeros=%llu\n", name,             \
               best * 1e9 / (double)N, (unsigned long long)sum,                \
               (unsigned long long)zeros);                                     \
    } while (0)

// The loop of today_handler.osp, for a like-for-like time against osprey 0.39.2.
static void countdown(void) {
    double best = 1e9;
    uint64_t acc = 0;
    for (int r = 0; r < 5; r++) {
        acc = 0;
        double t0 = now();
        for (int64_t n = 100000000; n > 0; n--) acc += (uint64_t)price_try(n, 3, n, n - 50000000);
        double dt = now() - t0;
        if (dt < best) best = dt;
    }
    printf("%-22s %.2f ns/iter  sum=%llu\n", "c-try-countdown", best * 1e9 / 1e8, (unsigned long long)acc);
}

static int check_price_boundaries(void) {
    const struct {
        int64_t a, b, c, d, expected;
    } cases[] = {
        {INT64_MAX, 2, 1, 0, 0},
        {2, 3, 1, 0, 0},
        {-1, 1, INT64_MIN, -1, 0},
        {INT64_MAX, 1, 1, 1, 0},
        {5, 4, -5, 2, 18},
        {0, 0, INT64_MIN, 1, INT64_MIN},
        {0, 0, INT64_MIN, -2, INT64_C(4611686018427387904)},
    };
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        int64_t actual = price_try(cases[i].a, cases[i].b, cases[i].c, cases[i].d);
        if (actual != cases[i].expected) {
            fprintf(stderr, "checked expression case %zu: expected %" PRId64 ", got %" PRId64 "\n",
                    i, cases[i].expected, actual);
            return 1;
        }
    }
    return 0;
}

int main(void) {
    if (check_price_boundaries() != 0) return 1;
    RUN("c-try-lowering", price_try);
    RUN("c-unchecked-wrap", price_unchecked);
    countdown();
    return 0;
}
