// Freestanding wasm32 benchmark (zero libc, runs directly under wasmtime --invoke).
// Measures propagation cost on REAL WebAssembly (Cranelift JIT):
//   1. today (checked add + cold call)
//   2. global slot (single-threaded wasm linear memory)
//   3. explicit ctx* param (linear-memory pointer passed in local 0)
//   4. pair-return {int64_t, uint8_t} (wasm32 C ABI spills aggregate returns to shadow stack!)
//   5. pure baseline (no ctx*, no check)
#include <stdint.h>

typedef struct { int64_t val; uint8_t fault; } TagVal;
typedef struct { uint64_t target; int32_t op; int64_t payload; } AbortSlot;

static AbortSlot g_slot = {0, 0, 0};
static volatile int64_t g_null_slot = 0;

__attribute__((noinline, cold))
static int64_t cold_arith(int64_t a, int64_t b) { return a + b; }

__attribute__((noinline, cold))
static void cold_release(int64_t p) { (void)p; }

__attribute__((noinline))
static int64_t fib_today(int64_t n) {
    int64_t s0 = g_null_slot;
    if (n < 2) return n;
    int64_t a = fib_today(n - 1);
    int64_t b = fib_today(n - 2);
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) out = cold_arith(a, b);
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return out;
}

__attribute__((noinline))
static int64_t fib_global_slot(int64_t n) {
    int64_t s0 = g_null_slot;
    if (n < 2) return n;
    int64_t a = fib_global_slot(n - 1);
    if (__builtin_expect(g_slot.target != 0, 0)) goto abort_exit;
    int64_t b = fib_global_slot(n - 2);
    if (__builtin_expect(g_slot.target != 0, 0)) goto abort_exit;
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) { g_slot.target = 1; goto abort_exit; }
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return out;
abort_exit:
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return 0;
}

__attribute__((noinline))
static int64_t fib_ctxptr(AbortSlot *ctx, int64_t n) {
    int64_t s0 = g_null_slot;
    if (n < 2) return n;
    int64_t a = fib_ctxptr(ctx, n - 1);
    if (__builtin_expect(ctx->target != 0, 0)) goto abort_exit;
    int64_t b = fib_ctxptr(ctx, n - 2);
    if (__builtin_expect(ctx->target != 0, 0)) goto abort_exit;
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) { ctx->target = 1; goto abort_exit; }
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return out;
abort_exit:
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return 0;
}

__attribute__((noinline))
static TagVal fib_pair_return(int64_t n) {
    int64_t s0 = g_null_slot;
    if (n < 2) return (TagVal){n, 0};
    TagVal a = fib_pair_return(n - 1);
    if (__builtin_expect(a.fault != 0, 0)) goto abort_exit;
    TagVal b = fib_pair_return(n - 2);
    if (__builtin_expect(b.fault != 0, 0)) goto abort_exit;
    int64_t out;
    if (__builtin_expect(__builtin_add_overflow(a.val, b.val, &out), 0)) goto abort_exit;
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return (TagVal){out, 0};
abort_exit:
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return (TagVal){0, 1};
}

__attribute__((noinline))
static int64_t fib_pure(int64_t n) {
    int64_t s0 = g_null_slot;
    if (n < 2) return n;
    int64_t a = fib_pure(n - 1);
    int64_t b = fib_pure(n - 2);
    int64_t out = (int64_t)((uint64_t)a + (uint64_t)b);
    if (__builtin_expect(s0 != 0, 0)) cold_release(s0);
    return out;
}

int64_t run_today(int64_t n)       { return fib_today(n); }
int64_t run_global_slot(int64_t n) { g_slot.target = 0; return fib_global_slot(n); }
int64_t run_ctxptr(int64_t n)      { AbortSlot c = {0, 0, 0}; return fib_ctxptr(&c, n); }
int64_t run_pair_return(int64_t n) { return fib_pair_return(n).val; }
int64_t run_pure(int64_t n)        { return fib_pure(n); }
