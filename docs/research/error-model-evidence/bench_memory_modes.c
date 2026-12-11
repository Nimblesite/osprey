// Empirical benchmark: propagation cost across memory modes (gc, arc, ownership)
// Compares call-dense recursion WITHOUT owned slots (fib) AND WITH 1 owned slot per frame
// (the real --memory=arc / --memory=ownership workload omitted from scalar-only fib benchmarks).
// Compile: clang -O2 bench_memory_modes.c -o /tmp/bench_memory_modes
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "bench_time.h"

typedef struct OspOwnerFrame {
    struct OspOwnerFrame *previous;
    void ***slots;
    int64_t count;
} OspOwnerFrame;

typedef void *BenchSlot;
typedef struct { uint64_t target; int32_t op; void *payload; } AbortSlot;

static __thread OspOwnerFrame *g_owner_frames = NULL;
static __thread AbortSlot g_abort_slot = {0, 0, NULL};
static __thread jmp_buf *g_jmp_top = NULL;

// Mirrors effects_runtime.c:425-439 (non-inline, matching external runtime linkage)
__attribute__((noinline))
static void owner_frame_push(OspOwnerFrame *frame, void ***slots, int64_t count) {
    frame->previous = g_owner_frames;
    frame->slots = slots;
    frame->count = count;
    g_owner_frames = frame;
}

__attribute__((noinline))
static void owner_frame_pop(OspOwnerFrame *frame) {
    if (__builtin_expect(g_owner_frames != frame, 0)) abort();
    g_owner_frames = frame->previous;
}

__attribute__((noinline, cold))
static int64_t cold_arith(int64_t a, int64_t b) { return a + b; }

__attribute__((noinline, cold))
static void cold_longjmp(void) { _longjmp(*g_jmp_top, 1); }

__attribute__((noinline, cold))
static void cold_set_slot(void) { g_abort_slot.target = 1; }

__attribute__((noinline, cold))
static void cold_release(void *p) { (void)p; }

static volatile void *g_null_slot = NULL;
static volatile int64_t g_n = 38;

#define NO_OPT(x) __asm__ volatile("" : "+r"(x))
#define FIB_INPUT(n) NO_OPT(n)
#include "bench_fiber_recursion.h"

// --- 1. Baseline (today): checked add + cold call, 1 null-checked owned slot ---
__attribute__((noinline))
static int64_t fib_today_owned(int64_t n) {
    NO_OPT(n);
    void *s0 = (void *)g_null_slot;
    if (n < 2) return n;
    int64_t a = fib_today_owned(n - 1);
    int64_t b = fib_today_owned(n - 2);
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) out = cold_arith(a, b);
    if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);
    return out;
}

// --- 2. --memory=gc + _setjmp/_longjmp: ZERO owner-frame push/pop! ---
__attribute__((noinline))
static int64_t fib_gc_longjmp(int64_t n) {
    NO_OPT(n);
    if (n < 2) return n;
    int64_t a = fib_gc_longjmp(n - 1);
    int64_t b = fib_gc_longjmp(n - 2);
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) cold_longjmp();
    return out;
}

static inline void owner_frame_push_inline(OspOwnerFrame *frame, void ***slots, int64_t count) {
    *frame = (OspOwnerFrame){ g_owner_frames, slots, count };
    g_owner_frames = frame;
}

#define DEFINE_ARC_LONGJMP_FIB(name, PUSH_FRAME, POP_FRAME)                   \
    __attribute__((noinline)) static int64_t name(int64_t n) {                \
        NO_OPT(n);                                                            \
        void *s0 = (void *)g_null_slot;                                       \
        void **slot_ptrs[1] = { &s0 };                                        \
        OspOwnerFrame frame;                                                  \
        PUSH_FRAME;                                                           \
        if (n < 2) { POP_FRAME; return n; }                                   \
        int64_t a = name(n - 1);                                              \
        int64_t b = name(n - 2);                                              \
        int64_t out;                                                          \
        if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) cold_longjmp(); \
        if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);                \
        POP_FRAME;                                                            \
        return out;                                                           \
    }

// --- 3. --memory=arc + _setjmp/_longjmp + REAL arc/unwind.rs owner_frame_push/pop ---
DEFINE_ARC_LONGJMP_FIB(fib_arc_longjmp_unwind,
    owner_frame_push(&frame, slot_ptrs, 1),
    owner_frame_pop(&frame))

// --- 4. --memory=arc + _setjmp/_longjmp with INLINED owner_frame push/pop (best-case) ---
DEFINE_ARC_LONGJMP_FIB(fib_arc_longjmp_inline_frame,
    owner_frame_push_inline(&frame, slot_ptrs, 1),
    g_owner_frames = frame.previous)

// --- 5. --memory=arc / ownership + TLS abort-slot bubbling (NO owner_frame push/pop!) ---
DEFINE_SLOT_FIB(fib_slot_bubble_owned, (int64_t n), FIB_DIRECT,
                g_abort_slot.target, cold_set_slot())

// --- 6. --memory=ownership + {tag, val} 2-reg return (ZERO TLS, ZERO owner_frame!) ---
__attribute__((noinline))
static TagVal fib_ownership_tagval(int64_t n) {
    NO_OPT(n);
    void *s0 = (void *)g_null_slot;
    if (n < 2) return (TagVal){n, 0};
    TagVal a = fib_ownership_tagval(n - 1);
    if (__builtin_expect(a.fault != 0, 0)) goto exit_abort;
    TagVal b = fib_ownership_tagval(n - 2);
    if (__builtin_expect(b.fault != 0, 0)) goto exit_abort;
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a.val, b.val, &out), 0)) goto exit_fault;
    if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);
    return (TagVal){out, 0};
exit_fault:
    if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);
    return (TagVal){0, 1};
exit_abort:
    if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);
    return (TagVal){0, 1};
}

// --- 7. --memory=arc / ownership + explicit ctx* param (Xie&Leijen ICFP21, ZERO __tlv_bootstrap!) ---
DEFINE_SLOT_FIB(fib_ctxptr_owned, (AbortSlot *ctx, int64_t n), FIB_CONTEXT,
                ctx->target, ctx->target = 1)

#define DEFINE_PURE_FIB(name, params, ignore_ctx, recurse)                    \
    __attribute__((noinline)) static int64_t name params {                    \
        NO_OPT(n);                                                            \
        ignore_ctx;                                                           \
        void *s0 = (void *)g_null_slot;                                       \
        if (n < 2) return n;                                                  \
        int64_t a = recurse(name, n - 1);                                     \
        int64_t b = recurse(name, n - 2);                                     \
        int64_t out = (int64_t)((uint64_t)a + (uint64_t)b);                   \
        if (__builtin_expect(s0 != NULL, 0)) cold_release(s0);                \
        return out;                                                           \
    }

// --- 8. Pure function WITH unused ctx* param (measures uniform-ABI tax on pure code!) ---
DEFINE_PURE_FIB(fib_pure_with_ctxptr, (AbortSlot *ctx, int64_t n), (void)ctx, FIB_CONTEXT)

// --- 9. Pure function WITHOUT ctx* param (true zero-overhead pure baseline) ---
DEFINE_PURE_FIB(fib_pure_no_ctxptr, (int64_t n), (void)0, FIB_DIRECT)

// --- 10. Region entry/fault microbench for ctx* vs _setjmp/_longjmp ---
static void bench_region_entry(AbortSlot *ctx) {
    const int64_t M = 50000000LL;
    volatile int64_t sink = 0;
    double t0 = now_s();
    for (int64_t i = 0; i < M; i++) {
        jmp_buf env;
        if (_setjmp(env) == 0) {
            jmp_buf *prev = g_jmp_top;
            g_jmp_top = &env;
            int64_t x = i; NO_OPT(x);
            sink ^= x + 1;
            g_jmp_top = prev;
        }
    }
    double dt_jmp = (now_s() - t0) * 1e9 / M;

    t0 = now_s();
    for (int64_t i = 0; i < M; i++) {
        uint64_t prev_target = ctx->target;
        int64_t x = i; NO_OPT(x);
        sink ^= x + 1;
        if (__builtin_expect(ctx->target == 1, 0)) ctx->target = prev_target;
    }
    double dt_ctx = (now_s() - t0) * 1e9 / M;
    printf("\n=== Region entry (50M, no fault): _setjmp=%.2f ns vs ctx*=%.2f ns (%.2fx faster) ===\n",
           dt_jmp, dt_ctx, dt_jmp / dt_ctx);
}

#define BENCH(label, expr) do { \
    double best; int64_t res = 0; \
    TIME_BEST_OF_5(best, res, (expr)); \
    if (base < 0) base = best; \
    printf("%-38s %.4f s  (%.2fx)  res=%lld\n", label, best, best / base, (long long)res); \
} while (0)

int main(void) {
    const int64_t N = g_n;
    jmp_buf env;
    if (_setjmp(env) == 0) { g_jmp_top = &env; }
    AbortSlot ctx = {0, 0, NULL};
    double base = -1.0;

    printf("=== fib(%lld) with 1 owned slot across memory modes (best of 5) ===\n", (long long)N);
    BENCH("1. today (cold call, 1 slot)",          fib_today_owned(N));
    BENCH("2. gc + _setjmp/_longjmp (0 frames)",   fib_gc_longjmp(N));
    BENCH("3. arc + longjmp + unwind.rs push/pop", fib_arc_longjmp_unwind(N));
    BENCH("4. arc + longjmp + inlined frame",      fib_arc_longjmp_inline_frame(N));
    BENCH("5. arc/own + TLS slot bubbling",        fib_slot_bubble_owned(N));
    BENCH("6. ownership + {tag, val} 2-reg ret",   fib_ownership_tagval(N).val);
    BENCH("7. all modes + explicit ctx* bubbling", fib_ctxptr_owned(&ctx, N));
    BENCH("8. pure fn WITH ctx* uniform ABI",      fib_pure_with_ctxptr(&ctx, N));
    BENCH("9. pure fn WITHOUT ctx* (baseline)",    fib_pure_no_ctxptr(N));
    bench_region_entry(&ctx);
    return 0;
}
