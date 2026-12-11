// Reproducible empirical kill-proofs for [ERR-MODEL-OPEN]:
//  1. sticky-polled: mutual recursion (no loop back-edge / no self-recursion) & straight-line OOM
//  2. pair-return: 16-byte struct return spilled to 24-byte sret when adding tag
//  3. total-arith: tagged small-int + BigInt heap/RC overhead vs native i64
//  4. direct-jump: clang -O2 non-volatile local clobber across _setjmp/_longjmp (ISO C11 7.13.2.1p3)
#include <limits.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#define NO_OPT(x) __asm__ volatile("" : "+r"(x))

static double now_s(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

// === KILL 1: sticky-polled ===
// Mutual recursion has NO loop back-edge and NO self-recursion; checking sticky flag
// only at loop back-edges / self-recursion never fires before stack overflow / runaway!
static int g_sticky_fault = 0;
static int64_t g_mutual_steps = 0;
static const int64_t STEP_CAP = 100000; // cap so test terminates instead of segfaulting stack

static int64_t odd_sticky(int64_t n);

__attribute__((noinline))
static int64_t even_sticky(int64_t n) {
    NO_OPT(n);
    g_mutual_steps++;
    if (g_mutual_steps >= STEP_CAP) return -999; // safety guard for reproducer
    if (n == 0) return 1;
    int64_t next;
    if (__builtin_sub_overflow(n, 1, &next)) { g_sticky_fault = 1; } // wraps I64_MIN -> I64_MAX!
    return odd_sticky(next); // mutual call (NOT self-recursion, NOT loop back-edge!)
}

__attribute__((noinline))
static int64_t odd_sticky(int64_t n) {
    NO_OPT(n);
    g_mutual_steps++;
    if (g_mutual_steps >= STEP_CAP) return -999;
    if (n == 0) return 0;
    int64_t next;
    if (__builtin_sub_overflow(n, 1, &next)) { g_sticky_fault = 1; }
    return even_sticky(next); // mutual call
}

static void run_kill_sticky_polled(void) {
    g_sticky_fault = 0;
    g_mutual_steps = 0;
    int64_t start = INT64_MIN;
    NO_OPT(start);
    (void)even_sticky(start);

    // Also straight-line OOM size calculation before any back-edge:
    int64_t a = -2, b = INT64_MAX, wrapped_len = 0;
    NO_OPT(a); NO_OPT(b);
    int ovf = __builtin_sub_overflow(a, b, &wrapped_len);
    printf("[KILL sticky-polled] mutual even(INT64_MIN): fault_set=%d, unchecked_steps_past_fault=%lld (capped at %lld; true bound=INT64_MAX=9.22e18)\n",
           g_sticky_fault, (long long)g_mutual_steps, (long long)STEP_CAP);
    printf("[KILL sticky-polled] straight-line (-2) - INT64_MAX: overflow=%d, wrapped_alloc_len=%lld bytes (+9.22 EiB positive OOM before any loop back-edge!)\n",
           ovf, (long long)wrapped_len);
}

// === KILL 2: pair-return on 16-byte struct returns (2 regs -> 24B sret stack spill) ===
typedef struct { int64_t x, y; } Vec2;
typedef struct { Vec2 v; uint8_t tag; } Vec2Pair;
typedef struct { uint64_t target; int32_t op; void *payload; } AbortSlot;

__attribute__((noinline))
static Vec2 step_vec2_ctx(AbortSlot *ctx, Vec2 v) {
    NO_OPT(v.x);
    int64_t nx, ny;
    if (__builtin_expect(__builtin_add_overflow(v.x, 1, &nx) | __builtin_add_overflow(v.y, 2, &ny), 0)) {
        ctx->target = 1;
        return (Vec2){0, 0};
    }
    return (Vec2){nx, ny};
}

__attribute__((noinline))
static Vec2Pair step_vec2_pair(Vec2 v) {
    NO_OPT(v.x);
    int64_t nx, ny;
    if (__builtin_expect(__builtin_add_overflow(v.x, 1, &nx) | __builtin_add_overflow(v.y, 2, &ny), 0)) {
        return (Vec2Pair){{0, 0}, 1};
    }
    return (Vec2Pair){{nx, ny}, 0};
}

static void run_kill_pair_sret(void) {
    const int64_t N = 100000000LL;
    AbortSlot ctx = {0, 0, NULL};
    double best_ctx = 1e9, best_pair = 1e9;
    volatile int64_t sink = 0;

    for (int r = 0; r < 5; r++) {
        Vec2 v = {0, 0};
        double t0 = now_s();
        for (int64_t i = 0; i < N; i++) {
            v = step_vec2_ctx(&ctx, v);
            if (__builtin_expect(ctx.target != 0, 0)) break;
        }
        double dt = now_s() - t0;
        if (dt < best_ctx) best_ctx = dt;
        sink ^= v.x + v.y;
    }
    for (int r = 0; r < 5; r++) {
        Vec2 v = {0, 0};
        double t0 = now_s();
        for (int64_t i = 0; i < N; i++) {
            Vec2Pair p = step_vec2_pair(v);
            if (__builtin_expect(p.tag != 0, 0)) break;
            v = p.v;
        }
        double dt = now_s() - t0;
        if (dt < best_pair) best_pair = dt;
        sink ^= v.x + v.y;
    }
    printf("[KILL pair-return] 16B Vec2 return (sizeof(Vec2)=%zu vs sizeof(Vec2Pair)=%zu, 100M calls): ctx*=%.4fs vs pair-return=%.4fs (%.2fx)\n",
           sizeof(Vec2), sizeof(Vec2Pair), best_ctx, best_pair, best_pair / best_ctx);
}

// === KILL 3: total-arith (tagged small-int + BigInt promote/ARC check vs i64) ===
// Models Koka/Lean/OCaml-Zarith tagged integers: LSB=1 => 63-bit immediate, LSB=0 => heap BigInt*
__attribute__((noinline, cold))
static int64_t cold_bigint_add(int64_t a, int64_t b) { return a + b; }
__attribute__((noinline, cold))
static void cold_bigint_drop(int64_t x) { (void)x; }

__attribute__((noinline))
static int64_t fib_i64_checked(int64_t n) {
    NO_OPT(n);
    if (n < 2) return n;
    int64_t a = fib_i64_checked(n - 1);
    int64_t b = fib_i64_checked(n - 2);
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) return 0;
    return out;
}

__attribute__((noinline))
static int64_t fib_tagged_bigint(int64_t tn) {
    NO_OPT(tn);
    // tagged < 2 means tn < ((2<<1)|1) = 5 when small-int
    if (__builtin_expect((tn & 1) && tn < 5, 0)) return tn;
    int64_t n1 = (__builtin_expect((tn & 1), 1)) ? (tn - 2) : cold_bigint_add(tn, -2);
    int64_t a = fib_tagged_bigint(n1);
    int64_t n2 = (__builtin_expect((tn & 1), 1)) ? (tn - 4) : cold_bigint_add(tn, -4);
    int64_t b = fib_tagged_bigint(n2);
    int64_t out;
    if (__builtin_expect((a & b & 1) == 0, 0)) {
        out = cold_bigint_add(a, b);
    } else {
        int64_t sum;
        if (__builtin_expect(__builtin_add_overflow(a - 1, b, &sum), 0)) {
            out = cold_bigint_add(a, b);
        } else {
            out = sum;
        }
    }
    // Under ARC/ownership, every potentially-boxed BigInt local must check tag before drop!
    if (__builtin_expect((a & 1) == 0, 0)) cold_bigint_drop(a);
    if (__builtin_expect((b & 1) == 0, 0)) cold_bigint_drop(b);
    return out;
}

__attribute__((noinline))
static int64_t sum_i64_arr(const int64_t *arr, int64_t m) {
    NO_OPT(arr); NO_OPT(m);
    int64_t acc = 0;
    for (int64_t i = 0; i < m; i++) acc += arr[i];
    return acc;
}

__attribute__((noinline))
static int64_t sum_i64_checked_arr(const int64_t *arr, int64_t m) {
    NO_OPT(arr); NO_OPT(m);
    int64_t acc = 0;
    for (int64_t i = 0; i < m; i++) {
        int64_t out;
        if (__builtin_expect(__builtin_add_overflow(acc, arr[i], &out), 0)) return -1;
        acc = out;
    }
    return acc;
}

__attribute__((noinline))
static int64_t sum_tagged_arr(const int64_t *tarr, int64_t m) {
    NO_OPT(tarr); NO_OPT(m);
    int64_t acc = 1; // tagged 0
    for (int64_t i = 0; i < m; i++) {
        int64_t v = tarr[i], sum;
        if (__builtin_expect((acc & v & 1) == 0, 0) || __builtin_expect(__builtin_add_overflow(acc - 1, v, &sum), 0))
            acc = cold_bigint_add(acc, v);
        else
            acc = sum;
    }
    return acc >> 1;
}

static void run_kill_total_arith(void) {
    const int64_t N = 38;
    double best_i64 = 1e9, best_big = 1e9;
    int64_t r1 = 0, r2 = 0;
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); r1 = fib_i64_checked(N); double dt = now_s() - t0;
        if (dt < best_i64) best_i64 = dt;
    }
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); r2 = fib_tagged_bigint((N << 1) | 1); double dt = now_s() - t0;
        if (dt < best_big) best_big = dt;
    }
    // Tight data-parallel array sum (100M elements): native i64 (SIMD-vectorizable) vs checked i64 vs tagged BigInt
    const int64_t M = 100000000LL;
    int64_t *arr = malloc((size_t)M * sizeof(int64_t));
    int64_t *tarr = malloc((size_t)M * sizeof(int64_t));
    for (int64_t i = 0; i < M; i++) { arr[i] = i & 7; tarr[i] = ((i & 7) << 1) | 1; }
    double best_arr_wrap = 1e9, best_arr_chk = 1e9, best_arr_big = 1e9;
    int64_t s0 = 0, s1 = 0, s2 = 0;
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); s0 = sum_i64_arr(arr, M); double dt = now_s() - t0;
        if (dt < best_arr_wrap) best_arr_wrap = dt;
    }
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); s1 = sum_i64_checked_arr(arr, M); double dt = now_s() - t0;
        if (dt < best_arr_chk) best_arr_chk = dt;
    }
    for (int r = 0; r < 5; r++) {
        double t0 = now_s(); s2 = sum_tagged_arr(tarr, M); double dt = now_s() - t0;
        if (dt < best_arr_big) best_arr_big = dt;
    }
    free(arr); free(tarr);
    printf("[KILL total-arith] fib(38) i64=%.4fs vs tagged-BigInt=%.4fs (%.2fx); 100M sum: wrap-SIMD=%.4fs, checked-i64=%.4fs (%.2fx), tagged-BigInt=%.4fs (%.2fx vs wrap, %.2fx vs checked) sums=%lld/%lld/%lld\n",
           best_i64, best_big, best_big / best_i64,
           best_arr_wrap, best_arr_chk, best_arr_chk / best_arr_wrap,
           best_arr_big, best_arr_big / best_arr_wrap, best_arr_big / best_arr_chk,
           (long long)s0, (long long)s1, (long long)s2);
}

// === KILL 4: direct-jump (_setjmp/_longjmp) non-volatile local clobber under -O2 ===
static jmp_buf g_clobber_env;
__attribute__((noinline))
static void trigger_jump(void) { _longjmp(g_clobber_env, 1); }

__attribute__((noinline))
static int test_longjmp_clobber(void) {
    int state = 0; // non-volatile local (ordinary SSA / register-allocated local in LLVM!)
    if (_setjmp(g_clobber_env) == 0) {
        state = 42; // mutated after setjmp (e.g. ARC handle or finally state!)
        trigger_jump();
    }
    return state; // ISO C11 7.13.2.1p3 UB: under -O2 register-allocated `state` is clobbered back to 0!
}

int main(void) {
    run_kill_sticky_polled();
    run_kill_pair_sret();
    run_kill_total_arith();
    int s = test_longjmp_clobber();
    printf("[KILL direct-jump] _setjmp/_longjmp non-volatile local under clang -O2: expected=42, observed=%d (%s)\n",
           s, s != 42 ? "CLOBBERED/UB!" : "survived this build, still UB per C11 7.13.2.1p3");
    return 0;
}
