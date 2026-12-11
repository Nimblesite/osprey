// [ERR-MODEL-SEVEN-EXAMPLES] ARM64 prototype microbenchmarks for:
//   1. Deep 12-op checked arithmetic (`try monster(a..f) ?: 0`) under:
//      - Rule 2 `try` fused abort exit (zero intermediate Result structs)
//      - #187 inlined & un-inlined per-op Result<int, ArithFault> chaining
//      - Direct-jump (`_setjmp`/`_longjmp`)
//   2. Rule 12 loop polling: algebraic zero-poll loop vs `div` back-edge poll.
// Build & run into $TMPDIR (never inside git):
//   clang -std=c11 -O2 -Wall -Wextra -Werror bench_elegance_perf.c -o "$TMPDIR/bench_elegance_perf"
#include <assert.h>
#include <limits.h>
#include <setjmp.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

typedef struct { uint8_t ok; int64_t val; uint8_t kind; } ResI64;
typedef int64_t (*MonsterFn)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t);
typedef struct { _Atomic uint64_t tick; uint64_t deadline; uint8_t expired; } FiberDeadlineCtx;

static inline ResI64 r_add(int64_t a, int64_t b) { int64_t o; return __builtin_expect(__builtin_add_overflow(a, b, &o), 0) ? (ResI64){0, 0, 1} : (ResI64){1, o, 0}; }
static inline ResI64 r_sub(int64_t a, int64_t b) { int64_t o; return __builtin_expect(__builtin_sub_overflow(a, b, &o), 0) ? (ResI64){0, 0, 1} : (ResI64){1, o, 0}; }
static inline ResI64 r_mul(int64_t a, int64_t b) { int64_t o; return __builtin_expect(__builtin_mul_overflow(a, b, &o), 0) ? (ResI64){0, 0, 1} : (ResI64){1, o, 0}; }
static inline ResI64 r_div(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) return (ResI64){0, 0, 2};
    if (__builtin_expect(a == INT64_MIN && b == -1, 0)) return (ResI64){0, 0, 1};
    return (ResI64){1, a / b, 0};
}
static inline ResI64 r_rem(int64_t a, int64_t b) {
    if (__builtin_expect(b == 0, 0)) return (ResI64){0, 0, 3};
    return (a == INT64_MIN && b == -1) ? (ResI64){1, 0, 0} : (ResI64){1, a % b, 0};
}

__attribute__((noinline)) static ResI64 box_add(int64_t a, int64_t b) { return r_add(a, b); }
__attribute__((noinline)) static ResI64 box_sub(int64_t a, int64_t b) { return r_sub(a, b); }
__attribute__((noinline)) static ResI64 box_mul(int64_t a, int64_t b) { return r_mul(a, b); }
__attribute__((noinline)) static ResI64 box_div(int64_t a, int64_t b) { return r_div(a, b); }
__attribute__((noinline)) static ResI64 box_rem(int64_t a, int64_t b) { return r_rem(a, b); }

#define MONSTER_CHECKED_BODY(ON_FAIL) do { \
    int64_t t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12, denom; \
    if (__builtin_expect(__builtin_mul_overflow(a, b, &t1), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_add_overflow(t1, c, &t2), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_sub_overflow(d, e, &t3), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_mul_overflow(t2, t3, &t4), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_sub_overflow(b, c, &t5), 0)) ON_FAIL; \
    if (__builtin_expect(t5 == 0 || (a == INT64_MIN && t5 == -1), 0)) ON_FAIL; \
    t6 = a / t5; \
    if (__builtin_expect(__builtin_add_overflow(f, t6, &t7), 0)) ON_FAIL; \
    if (__builtin_expect(t7 == 0, 0)) ON_FAIL; \
    t8 = (t4 == INT64_MIN && t7 == -1) ? 0 : (t4 % t7); \
    if (__builtin_expect(__builtin_sub_overflow(c, d, &t9), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_mul_overflow(b, t9, &t10), 0)) ON_FAIL; \
    if (__builtin_expect(__builtin_add_overflow(a, t10, &t11), 0)) ON_FAIL; \
    if (__builtin_expect(f == 0, 0)) ON_FAIL; \
    t12 = (e == INT64_MIN && f == -1) ? 0 : (e % f); \
    if (__builtin_expect(__builtin_add_overflow(t11, t12, &denom), 0)) ON_FAIL; \
    if (__builtin_expect(denom == 0 || (t8 == INT64_MIN && denom == -1), 0)) ON_FAIL; \
    out = t8 / denom; \
} while (0)

#define MONSTER_RESULT_BODY(ADD, SUB, MUL, DIV, REM) do { \
    ResI64 t1 = MUL(a, b); if (!t1.ok) return 0; \
    ResI64 t2 = ADD(t1.val, c); if (!t2.ok) return 0; \
    ResI64 t3 = SUB(d, e); if (!t3.ok) return 0; \
    ResI64 t4 = MUL(t2.val, t3.val); if (!t4.ok) return 0; \
    ResI64 t5 = SUB(b, c); if (!t5.ok) return 0; \
    ResI64 t6 = DIV(a, t5.val); if (!t6.ok) return 0; \
    ResI64 t7 = ADD(f, t6.val); if (!t7.ok) return 0; \
    ResI64 t8 = REM(t4.val, t7.val); if (!t8.ok) return 0; \
    ResI64 t9 = SUB(c, d); if (!t9.ok) return 0; \
    ResI64 t10 = MUL(b, t9.val); if (!t10.ok) return 0; \
    ResI64 t11 = ADD(a, t10.val); if (!t11.ok) return 0; \
    ResI64 t12 = REM(e, f); if (!t12.ok) return 0; \
    ResI64 denom = ADD(t11.val, t12.val); if (!denom.ok) return 0; \
    ResI64 q = DIV(t8.val, denom.val); if (!q.ok) return 0; \
    return q.val; \
} while (0)

__attribute__((noinline))
static int64_t monster_rule2_try(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    int64_t out = 0;
    MONSTER_CHECKED_BODY(return 0);
    return out;
}

__attribute__((noinline))
static int64_t monster_inlined_result(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    MONSTER_RESULT_BODY(r_add, r_sub, r_mul, r_div, r_rem);
}

__attribute__((noinline))
static int64_t monster_per_op_result(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    MONSTER_RESULT_BODY(box_add, box_sub, box_mul, box_div, box_rem);
}

static __thread jmp_buf *g_jb = NULL;
__attribute__((noinline, cold)) static void abort_jmp(void) { _longjmp(*g_jb, 1); }

__attribute__((noinline))
static int64_t monster_setjmp(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    jmp_buf env;
    jmp_buf *prev = g_jb;
    if (_setjmp(env) != 0) { g_jb = prev; return 0; }
    g_jb = &env;
    int64_t out = 0;
    MONSTER_CHECKED_BODY(abort_jmp());
    g_jb = prev;
    return out;
}

static inline uint64_t mix_step(uint64_t acc, uint64_t i) {
    return (acc * 6364136223846793005ULL + 1442695040888963407ULL) ^ i;
}

static inline int poll_expired(FiberDeadlineCtx *ctx) {
    if (atomic_load_explicit(&ctx->tick, memory_order_relaxed) < ctx->deadline) return 0;
    ctx->expired = 1;
    return 1;
}

static inline uint64_t commit_result(FiberDeadlineCtx *ctx, uint64_t value) {
    return poll_expired(ctx) ? 0 : value;
}

__attribute__((noinline))
static uint64_t loop_algebraic_unpolled(uint64_t n) {
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) acc = mix_step(acc, i);
    return acc;
}

__attribute__((noinline))
static uint64_t loop_div_poll_every_iter(uint64_t n, FiberDeadlineCtx *ctx) {
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        if (__builtin_expect(poll_expired(ctx), 0)) return 0;
        acc = mix_step(acc, i);
    }
    return commit_result(ctx, acc);
}

__attribute__((noinline))
static uint64_t loop_div_poll_budget_k64(uint64_t n, FiberDeadlineCtx *ctx) {
    uint64_t acc = 1;
    uint32_t budget = 64;
    for (uint64_t i = 0; i < n; i++) {
        if (__builtin_expect(--budget == 0, 0)) {
            if (__builtin_expect(poll_expired(ctx), 0)) return 0;
            budget = 64;
        }
        acc = mix_step(acc, i);
    }
    return commit_result(ctx, acc);
}

static double now_s(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

static double bench_monster(MonsterFn fn, const int64_t *in, uint32_t n, uint64_t *out_sum, uint64_t *out_z) {
    double best = 1e9;
    for (int r = 0; r < 5; r++) {
        uint64_t s = 0, z = 0;
        double t0 = now_s();
        for (uint32_t i = 0; i < n; i++) {
            int64_t v = fn(in[6*i], in[6*i+1], in[6*i+2], in[6*i+3], in[6*i+4], in[6*i+5]);
            s += (uint64_t)v; if (v == 0) z++;
        }
        double dt = now_s() - t0;
        if (dt < best) { best = dt; *out_sum = s; *out_z = z; }
    }
    return best;
}

int main(void) {
    const uint32_t N = 10000000u;
    int64_t *in = (int64_t *)malloc((size_t)N * 6 * sizeof(int64_t));
    assert(in != NULL);
    uint64_t rng = 0x9e3779b97f4a7c15ULL;
    for (uint32_t i = 0; i < N * 6; i++) {
        rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
        in[i] = (int64_t)(rng % 2001) - 1000;
    }

    uint64_t s0 = 0, z0 = 0, s1 = 0, z1 = 0, s2 = 0, z2 = 0, s3 = 0, z3 = 0;
    double b_try = bench_monster(monster_rule2_try, in, N, &s0, &z0);
    double b_inl = bench_monster(monster_inlined_result, in, N, &s1, &z1);
    double b_res = bench_monster(monster_per_op_result, in, N, &s2, &z2);
    double b_jmp = bench_monster(monster_setjmp, in, N, &s3, &z3);
    assert(s0 == s1 && s0 == s2 && s0 == s3 && z0 == z1 && z0 == z2 && z0 == z3);

    printf("=== Deep 12-op expression `try monster(a..f) ?: 0` (%u inputs, best of 5, sum=%llu) ===\n",
           N, (unsigned long long)s0);
    printf("  rule2-try-fused-exit             : %6.2f ns/call (1.00x — 1 line of arithmetic)\n", b_try * 1e9 / N);
    printf("  inlined-Result-chain (#187 best) : %6.2f ns/call (%.2fx — 14 manual checks)\n", b_inl * 1e9 / N, b_inl / b_try);
    printf("  un-inlined-Result-chain (#187)   : %6.2f ns/call (%.2fx — combinator call boundary)\n", b_res * 1e9 / N, b_res / b_try);
    printf("  direct-jump (_setjmp)            : %6.2f ns/call (%.2fx — C11 UB + no wasm32)\n", b_jmp * 1e9 / N, b_jmp / b_try);

    const uint64_t M = 200000000ULL;
    FiberDeadlineCtx ctx = { 10, 1000000, 0 };
    FiberDeadlineCtx expired = { 10, 10, 0 };
    assert(loop_div_poll_every_iter(0, &ctx) == 1 && !ctx.expired);
    assert(loop_div_poll_budget_k64(0, &ctx) == 1 && !ctx.expired);
    assert(loop_div_poll_every_iter(0, &expired) == 0 && expired.expired);
    expired.expired = 0;
    assert(loop_div_poll_every_iter(1, &expired) == 0 && expired.expired);
    expired.expired = 0;
    assert(loop_div_poll_budget_k64(63, &expired) == 0 && expired.expired);
    expired.expired = 0;
    assert(loop_div_poll_budget_k64(64, &expired) == 0 && expired.expired);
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
    printf("  algebraic loop (0 polls)        : %6.3f ns/iter (1.00x)\n", b_alg * 1e9 / M);
    printf("  div loop (poll every back-edge) : %6.3f ns/iter (%.2fx)\n", b_p1 * 1e9 / M, b_p1 / b_alg);
    printf("  div loop (poll budget K=64)     : %6.3f ns/iter (%.2fx)\n", b_pk * 1e9 / M, b_pk / b_alg);

    free(in);
    return 0;
}
