// Real Apple Metal Shader Language verification for the Lean-proved GPU `try` lowering:
// 1. Thread-private (`thread uint *`) sticky-first fault word (no `device ulong *`
//    address-space violation!).
// 2. Kernel-internal tagged `Result` struct (`{ uint kind; long value; }`).
// 3. Structured short-circuit guard (`if (*f != 0u) return 0;` / `if (f != 0u) break;`).
// 4. O(1) 4-byte `atomic_fetch_min_explicit` committing `(gid << 2) | lane_fault`
//    ONCE at lane exit for exact lowest-failing-index parity with Host.
#include <metal_stdlib>
using namespace metal;

constant uint FAULT_OVERFLOW = 1u;
constant uint FAULT_DIVIDE_BY_ZERO = 2u;

struct ResultI64 {
    uint kind; // 0 = Success, 1 = Overflow, 2 = DivideByZero, 3 = RemainderByZero
    long value;
};

static inline long osprey_fault_priv(thread uint *f, uint code) {
    if (*f == 0u) *f = code;
    return 0;
}

static inline long osprey_add_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    ulong x = (ulong)a, y = (ulong)b, r = x + y;
    bool ov = ((~(x ^ y) & (x ^ r) & (1ul << 63)) != 0ul);
    return ov ? osprey_fault_priv(f, FAULT_OVERFLOW) : (long)r;
}

static inline long osprey_div_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    if (b == 0) return osprey_fault_priv(f, FAULT_DIVIDE_BY_ZERO);
    if (a == LONG_MIN && b == -1) return osprey_fault_priv(f, FAULT_OVERFLOW);
    return a / b;
}

kernel void verify_gpu_try_and_atomic_min(
    device const long *in0 [[buffer(0)]],
    device long *out [[buffer(1)]],
    device atomic_uint *global_fault [[buffer(2)]],
    constant ulong &count [[buffer(3)]],
    uint gid [[thread_position_in_grid]])
{
    if ((ulong)gid >= count) return;
    uint lane_fault = 0u;
    long x = in0[gid];

    // Inner `try intDiv(10, x + LONG_MAX)` — strictly thread-private, zero heap, zero global writes:
    uint local_fault = 0u;
    long denom = osprey_add_priv(x, LONG_MAX, &local_fault);
    long quot = osprey_div_priv(10, denom, &local_fault);
    ResultI64 r = { local_fault, quot };

    // Lazy `?:` on kernel-internal ResultI64 (fallback runs only when r.kind != 0):
    long chosen = (r.kind == 0u) ? r.value : (long)r.kind;

    // Unhandled op outside `try` commits to O(1) 4-byte atomic_min ONCE at lane exit:
    long final_val = osprey_add_priv(chosen, 1, &lane_fault);
    if (lane_fault != 0u) {
        uint packed = (gid << 2) | (lane_fault & 3u);
        atomic_fetch_min_explicit(global_fault, packed, memory_order_relaxed);
    } else {
        out[gid] = final_val;
    }
}
