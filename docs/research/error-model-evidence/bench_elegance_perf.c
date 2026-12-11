// [ERR-MODEL-SEVEN-EXAMPLES] ARM64 prototype microbenchmarks for:
//   1. Deep 12-op checked arithmetic (`try monster(a,b,c,d,e,f) ?: 0`) under:
//      - Rule 2 `try` fused abort exit (zero intermediate Result structs)
//      - Per-op Result<int, ArithFault> chaining (#187 style)
//      - Checked arithmetic + `_setjmp` / ARC owner_frame push/pop
//   2. Rule 12 loop polling:
//      - Algebraic loop (no `div` in row -> ZERO polls emitted!)
//      - `div` loop polling a monotonic deadline check every back-edge vs every K=64 iterations
// Build & run into $TMPDIR (never inside git):
//   clang -std=c11 -O2 -Wall -Wextra -Werror bench_elegance_perf.c -o "$TMPDIR/bench_elegance_perf"
#include <assert.h>
#include <limits.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

typedef struct { uint8_t ok; int64_t val; uint8_t kind; } ResI64;

static inline ResI64 r_add(int64_t a, int64_t b) {
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) return (ResI64){0, 0, 1};
    return (ResI64){1, out, 0};
}
static inline ResI64 r_sub(int64_t a, int64_t b) {
    int64_t out;
    if (__builtin_expect(__builtin_sub_overflow(a, b, &out), 0)) return (ResI64){0, 0, 1};
    return (ResI64){1, out, 0};
}
static inline ResI64 r_mul(int64_t a, int64_t b) {
    int64_t out;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &out), 0)) return (ResI64){0, 0, 1};
    return (ResI64){1, out, 0};
}
static inline ResI64 r_div(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) return (ResI64){0, 0, 2};
    if (__builtin_expect(a == INT64_MIN && b == -1, 0)) return (ResI64){0, 0, 1};
    return (ResI64){1, a / b, 0};
}
static inline ResI64 r_rem(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) return (ResI64){0, 0, 3};
    if (__builtin_expect(a == INT64_MIN && b == -1, 0)) return (ResI64){1, 0, 0};
    return (ResI64){1, a % b, 0};
}

// 12-op deep algebraic expression:
//   try intDiv(((a * b + c) * (d - e)) % (f + intDiv(a, b - c)),
//              (a + b * (c - d)) + (e % f)) ?: 0
__attribute__((noinline))
static int64_t monster_rule2_try(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    int64_t t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &t1), 0)) return 0;
    if (__builtin_expect(__builtin_add_overflow(t1, c, &t2), 0)) return 0;
    if (__builtin_expect(__builtin_sub_overflow(d, e, &t3), 0)) return 0;
    if (__builtin_expect(__builtin_mul_overflow(t2, t3, &t4), 0)) return 0;
    if (__builtin_expect(__builtin_sub_overflow(b, c, &t5), 0)) return 0;
    if (__builtin_expect(t5 == 0 || (a == INT64_MIN && t5 == -1), 0)) return 0;
    t6 = a / t5;
    if (__builtin_expect(__builtin_add_overflow(f, t6, &t7), 0)) return 0;
    if (__builtin_expect(t7 == 0, 0)) return 0;
    t8 = (t4 == INT64_MIN && t7 == -1) ? 0 : (t4 % t7);
    if (__builtin_expect(__builtin_sub_overflow(c, d, &t9), 0)) return 0;
    if (__builtin_expect(__builtin_mul_overflow(b, t9, &t10), 0)) return 0;
    if (__builtin_expect(__builtin_add_overflow(a, t10, &t11), 0)) return 0;
    if (__builtin_expect(f == 0, 0)) return 0;
    t12 = (e == INT64_MIN && f == -1) ? 0 : (e % f);
    int64_t denom;
    if (__builtin_expect(__builtin_add_overflow(t11, t12, &denom), 0)) return 0;
    if (__builtin_expect(denom == 0 || (t8 == INT64_MIN && denom == -1), 0)) return 0;
    return t8 / denom;
}

// #187 inlined per-op Result<int, ArithFault> chaining (best-case after full inlining, 14 lines of checks)
__attribute__((noinline))
static int64_t monster_inlined_result(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    ResI64 t1 = r_mul(a, b); if (!t1.ok) return 0;
    ResI64 t2 = r_add(t1.val, c); if (!t2.ok) return 0;
    ResI64 t3 = r_sub(d, e); if (!t3.ok) return 0;
    ResI64 t4 = r_mul(t2.val, t3.val); if (!t4.ok) return 0;
    ResI64 t5 = r_sub(b, c); if (!t5.ok) return 0;
    ResI64 t6 = r_div(a, t5.val); if (!t6.ok) return 0;
    ResI64 t7 = r_add(f, t6.val); if (!t7.ok) return 0;
    ResI64 t8 = r_rem(t4.val, t7.val); if (!t8.ok) return 0;
    ResI64 t9 = r_sub(c, d); if (!t9.ok) return 0;
    ResI64 t10 = r_mul(b, t9.val); if (!t10.ok) return 0;
    ResI64 t11 = r_add(a, t10.val); if (!t11.ok) return 0;
    ResI64 t12 = r_rem(e, f); if (!t12.ok) return 0;
    ResI64 denom = r_add(t11.val, t12.val); if (!denom.ok) return 0;
    ResI64 q = r_div(t8.val, denom.val); if (!q.ok) return 0;
    return q.val;
}

// #187 per-op Result<int, ArithFault> combinator boundary (noinline Result ops)
__attribute__((noinline)) static ResI64 box_add(int64_t a, int64_t b) { return r_add(a, b); }
__attribute__((noinline)) static ResI64 box_sub(int64_t a, int64_t b) { return r_sub(a, b); }
__attribute__((noinline)) static ResI64 box_mul(int64_t a, int64_t b) { return r_mul(a, b); }
__attribute__((noinline)) static ResI64 box_div(int64_t a, int64_t b) { return r_div(a, b); }
__attribute__((noinline)) static ResI64 box_rem(int64_t a, int64_t b) { return r_rem(a, b); }

__attribute__((noinline))
static int64_t monster_per_op_result(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    ResI64 t1 = box_mul(a, b); if (!t1.ok) return 0;
    ResI64 t2 = box_add(t1.val, c); if (!t2.ok) return 0;
    ResI64 t3 = box_sub(d, e); if (!t3.ok) return 0;
    ResI64 t4 = box_mul(t2.val, t3.val); if (!t4.ok) return 0;
    ResI64 t5 = box_sub(b, c); if (!t5.ok) return 0;
    ResI64 t6 = box_div(a, t5.val); if (!t6.ok) return 0;
    ResI64 t7 = box_add(f, t6.val); if (!t7.ok) return 0;
    ResI64 t8 = box_rem(t4.val, t7.val); if (!t8.ok) return 0;
    ResI64 t9 = box_sub(c, d); if (!t9.ok) return 0;
    ResI64 t10 = box_mul(b, t9.val); if (!t10.ok) return 0;
    ResI64 t11 = box_add(a, t10.val); if (!t11.ok) return 0;
    ResI64 t12 = box_rem(e, f); if (!t12.ok) return 0;
    ResI64 denom = box_add(t11.val, t12.val); if (!denom.ok) return 0;
    ResI64 q = box_div(t8.val, denom.val); if (!q.ok) return 0;
    return q.val;
}

static __thread jmp_buf *g_jb = NULL;
__attribute__((noinline, cold)) static void abort_jmp(void) { _longjmp(*g_jb, 1); }

__attribute__((noinline))
static int64_t monster_setjmp(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    jmp_buf env;
    jmp_buf *prev = g_jb;
    if (_setjmp(env) != 0) { g_jb = prev; return 0; }
    g_jb = &env;
    int64_t t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12, denom;
    if (__builtin_expect(__builtin_mul_overflow(a, b, &t1), 0)) abort_jmp();
    if (__builtin_expect(__builtin_add_overflow(t1, c, &t2), 0)) abort_jmp();
    if (__builtin_expect(__builtin_sub_overflow(d, e, &t3), 0)) abort_jmp();
    if (__builtin_expect(__builtin_mul_overflow(t2, t3, &t4), 0)) abort_jmp();
    if (__builtin_expect(__builtin_sub_overflow(b, c, &t5), 0)) abort_jmp();
    if (__builtin_expect(t5 == 0 || (a == INT64_MIN && t5 == -1), 0)) abort_jmp();
    t6 = a / t5;
    if (__builtin_expect(__builtin_add_overflow(f, t6, &t7), 0)) abort_jmp();
    if (__builtin_expect(t7 == 0, 0)) abort_jmp();
    t8 = (t4 == INT64_MIN && t7 == -1) ? 0 : (t4 % t7);
    if (__builtin_expect(__builtin_sub_overflow(c, d, &t9), 0)) abort_jmp();
    if (__builtin_expect(__builtin_mul_overflow(b, t9, &t10), 0)) abort_jmp();
    if (__builtin_expect(__builtin_add_overflow(a, t10, &t11), 0)) abort_jmp();
    if (__builtin_expect(f == 0, 0)) abort_jmp();
    t12 = (e == INT64_MIN && f == -1) ? 0 : (e % f);
    if (__builtin_expect(__builtin_add_overflow(t11, t12, &denom), 0)) abort_jmp();
    if (__builtin_expect(denom == 0 || (t8 == INT64_MIN && denom == -1), 0)) abort_jmp();
    g_jb = prev;
    return t8 / denom;
}

// --- Rule 12: Algebraic zero-poll loop vs `div` polled loop ---
typedef struct { uint64_t tick; uint64_t deadline; uint8_t expired; } FiberDeadlineCtx;

__attribute__((noinline))
static uint64_t loop_algebraic_unpolled(uint64_t n) {
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        acc = (acc * 6364136223846793005ULL + 1442695040888963407ULL) ^ i;
    }
    return acc;
}

__attribute__((noinline))
static uint64_t loop_div_poll_every_iter(uint64_t n, FiberDeadlineCtx *ctx) {
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        if (__builtin_expect(ctx->tick >= ctx->deadline, 0)) { ctx->expired = 1; return 0; }
        acc = (acc * 6364136223846793005ULL + 1442695040888963407ULL) ^ i;
    }
    return acc;
}

__attribute__((noinline))
static uint64_t loop_div_poll_budget_k64(uint64_t n, FiberDeadlineCtx *ctx) {
    uint64_t acc = 1;
    uint32_t budget = 64;
    for (uint64_t i = 0; i < n; i++) {
        if (__builtin_expect(--budget == 0, 0)) {
            if (__builtin_expect(ctx->tick >= ctx->deadline, 0)) { ctx->expired = 1; return 0; }
            budget = 64;
        }
        acc = (acc * 6364136223846793005ULL + 1442695040888963407ULL) ^ i;
    }
    return acc;
}

static double now_s(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

static uint64_t xorshift(uint64_t *s) {
    uint64_t x = *s;
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    return (*s = x);
}

int main(void) {
    const uint32_t N = 10000000u; // 10M deep 12-op evaluations
    int64_t *in = (int64_t *)malloc((size_t)N * 6 * sizeof(int64_t));
    assert(in != NULL);
    uint64_t rng = 0x9e3779b97f4a7c15ULL;
    for (uint32_t i = 0; i < N; i++) {
        in[6 * i + 0] = (int64_t)(xorshift(&rng) % 2001) - 1000;
        in[6 * i + 1] = (int64_t)(xorshift(&rng) % 2001) - 1000;
        in[6 * i + 2] = (int64_t)(xorshift(&rng) % 2001) - 1000;
        in[6 * i + 3] = (int64_t)(xorshift(&rng) % 2001) - 1000;
        in[6 * i + 4] = (int64_t)(xorshift(&rng) % 2001) - 1000;
        in[6 * i + 5] = (int64_t)(xorshift(&rng) % 2001) - 1000;
    }

    double best_try = 1e9, best_inl = 1e9, best_res = 1e9, best_jmp = 1e9;
    uint64_t sum_try = 0, sum_inl = 0, sum_res = 0, sum_jmp = 0;
    uint64_t z_try = 0, z_inl = 0, z_res = 0, z_jmp = 0;
    for (int r = 0; r < 5; r++) {
        uint64_t s = 0, z = 0;
        double t0 = now_s();
        for (uint32_t i = 0; i < N; i++) {
            int64_t v = monster_rule2_try(in[6*i], in[6*i+1], in[6*i+2], in[6*i+3], in[6*i+4], in[6*i+5]);
            s += (uint64_t)v; if (v == 0) z++;
        }
        double dt = now_s() - t0;
        if (dt < best_try) { best_try = dt; sum_try = s; z_try = z; }

        s = 0; z = 0;
        t0 = now_s();
        for (uint32_t i = 0; i < N; i++) {
            int64_t v = monster_inlined_result(in[6*i], in[6*i+1], in[6*i+2], in[6*i+3], in[6*i+4], in[6*i+5]);
            s += (uint64_t)v; if (v == 0) z++;
        }
        dt = now_s() - t0;
        if (dt < best_inl) { best_inl = dt; sum_inl = s; z_inl = z; }

        s = 0; z = 0;
        t0 = now_s();
        for (uint32_t i = 0; i < N; i++) {
            int64_t v = monster_per_op_result(in[6*i], in[6*i+1], in[6*i+2], in[6*i+3], in[6*i+4], in[6*i+5]);
            s += (uint64_t)v; if (v == 0) z++;
        }
        dt = now_s() - t0;
        if (dt < best_res) { best_res = dt; sum_res = s; z_res = z; }

        s = 0; z = 0;
        t0 = now_s();
        for (uint32_t i = 0; i < N; i++) {
            int64_t v = monster_setjmp(in[6*i], in[6*i+1], in[6*i+2], in[6*i+3], in[6*i+4], in[6*i+5]);
            s += (uint64_t)v; if (v == 0) z++;
        }
        dt = now_s() - t0;
        if (dt < best_jmp) { best_jmp = dt; sum_jmp = s; z_jmp = z; }
    }
    assert(sum_try == sum_inl && sum_try == sum_res && sum_try == sum_jmp);
    assert(z_try == z_inl && z_try == z_res && z_try == z_jmp);

    printf("=== Deep 12-op expression `try monster(a..f) ?: 0` (%u inputs, best of 5, sum=%llu) ===\n",
           N, (unsigned long long)sum_try);
    printf("  rule2-try-fused-exit             : %6.2f ns/call (1.00x — 1 line of arithmetic)\n", best_try * 1e9 / N);
    printf("  inlined-Result-chain (#187 best) : %6.2f ns/call (%.2fx — 14 manual checks)\n", best_inl * 1e9 / N, best_inl / best_try);
    printf("  un-inlined-Result-chain (#187)   : %6.2f ns/call (%.2fx — combinator call boundary)\n", best_res * 1e9 / N, best_res / best_try);
    printf("  direct-jump (_setjmp)            : %6.2f ns/call (%.2fx — C11 UB + no wasm32)\n", best_jmp * 1e9 / N, best_jmp / best_try);

    const uint64_t M = 200000000ULL; // 200M iterations
    FiberDeadlineCtx ctx = { 10, 1000000, 0 };
    double b_alg = 1e9, b_p1 = 1e9, b_pk = 1e9;
    uint64_t r_alg = 0, r_p1 = 0, r_pk = 0;
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); r_alg = loop_algebraic_unpolled(M); double dt = now_s() - t0;
        if (dt < b_alg) b_alg = dt;
        t0 = now_s(); r_p1 = loop_div_poll_every_iter(M, &ctx); dt = now_s() - t0;
        if (dt < b_p1) b_p1 = dt;
        t0 = now_s(); r_pk = loop_div_poll_budget_k64(M, &ctx); dt = now_s() - t0;
        if (dt < b_pk) b_pk = dt;
    }
    assert(r_alg == r_p1 && r_alg == r_pk && ctx.expired == 0);
    printf("\n=== Rule 12 Loop Poll Cost (%lluM iters, best of 5, acc=%llu) ===\n",
           (unsigned long long)(M / 1000000ULL), (unsigned long long)r_alg);
    printf("  algebraic loop (0 polls)        : %6.3f ns/iter (1.00x — ZERO deadline tax!)\n", b_alg * 1e9 / M);
    printf("  div loop (poll every back-edge) : %6.3f ns/iter (%.2fx)\n", b_p1 * 1e9 / M, b_p1 / b_alg);
    printf("  div loop (poll budget K=64)     : %6.3f ns/iter (%.2fx)\n", b_pk * 1e9 / M, b_pk / b_alg);

    free(in);
    return 0;
}
