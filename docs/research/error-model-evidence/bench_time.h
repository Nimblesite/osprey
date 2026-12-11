/* Shared monotonic clock and best-of-5 timing helpers for evidence benchmarks. */
#ifndef OSPREY_BENCH_TIME_H
#define OSPREY_BENCH_TIME_H

#include <time.h>

static inline double now_s(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

#define TIME_BEST_OF_5(best_var, res_var, expr) do { \
    (best_var) = 1e9; \
    for (int _r = 0; _r < 5; _r++) { \
        double _t0 = now_s(); \
        (res_var) = (expr); \
        double _dt = now_s() - _t0; \
        if (_dt < (best_var)) (best_var) = _dt; \
    } \
} while (0)

#endif
