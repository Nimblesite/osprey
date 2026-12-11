/* Shared scalar paths for the native and freestanding Wasm benchmarks.
   Each caller supplies its own slot type and storage, plus any barrier on n.
   The macro emits a direct recursive function, keeping call ABI in the measurement. */
#ifndef OSPREY_BENCH_FIBER_RECURSION_H
#define OSPREY_BENCH_FIBER_RECURSION_H

typedef struct { int64_t val; uint8_t fault; } TagVal;

#define FIB_DIRECT(name, n) name(n)
#define FIB_CONTEXT(name, n) name(ctx, n)

#define DEFINE_SLOT_FIB(name, params, recurse, target, mark_fault)               \
    __attribute__((noinline)) static int64_t name params {                     \
        FIB_INPUT(n);                                                           \
        BenchSlot s0 = (BenchSlot)g_null_slot;                                  \
        if (n < 2) return n;                                                    \
        int64_t a = recurse(name, n - 1);                                      \
        if (__builtin_expect((target) != 0, 0)) goto abort_exit;                \
        int64_t b = recurse(name, n - 2);                                      \
        if (__builtin_expect((target) != 0, 0)) goto abort_exit;                \
        int64_t out;                                                           \
        if (__builtin_expect(__builtin_add_overflow(a, b, &out), 0)) {          \
            mark_fault;                                                        \
            goto abort_exit;                                                   \
        }                                                                      \
        if (__builtin_expect(s0 != (BenchSlot)0, 0)) cold_release(s0);           \
        return out;                                                            \
    abort_exit:                                                                \
        if (__builtin_expect(s0 != (BenchSlot)0, 0)) cold_release(s0);           \
        return 0;                                                              \
    }

#endif
