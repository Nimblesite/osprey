// REAL LIVE APPLE METAL EXECUTION HARNESS for Osprey [ERR-MODEL-SEVEN] Rule 10.
// Compiles and executes the Lean-proved GPU `try` / `?:` / `fold` / portable 32-bit
// chunked `atomic_min` lowering on Apple Metal hardware, checking selected fault-order
// lanes, three concurrent multi-lane fault schedules, and an 8.39M-lane throughput
// harness (general parity is proved in GpuTryProofs.lean; 262,144 chunk/order cases
// are tested exhaustively in bench_gpu_u32_pack.c).
//
// Build & run (into $TMPDIR, never inside git):
//   clang -O2 -fobjc-arc -framework Metal -framework Foundation \
//     bench_gpu_metal_live.m -o "$TMPDIR/bench_gpu_metal_live" && "$TMPDIR/bench_gpu_metal_live"
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <assert.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>

static NSString *const kShaderSource = @R"(
#include <metal_stdlib>
using namespace metal;

constant uint FAULT_OVERFLOW = 1u;
constant uint FAULT_DIVIDE_BY_ZERO = 2u;
constant uint FAULT_REMAINDER_BY_ZERO = 3u;
constant uint GPU_CHUNK_MAX = (1u << 30) - 1u;
constant uint GPU_SENTINEL = 0xFFFFFFFFu;

struct ResultI64 {
    uint kind; // 0 = Success, 1 = Overflow, 2 = DivideByZero, 3 = RemainderByZero
    long value;
};

// Thread-private sticky-first fault word (never overwrites first fault!).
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

static inline long osprey_sub_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    ulong x = (ulong)a, y = (ulong)b, r = x - y;
    bool ov = (((x ^ y) & (x ^ r) & (1ul << 63)) != 0ul);
    return ov ? osprey_fault_priv(f, FAULT_OVERFLOW) : (long)r;
}

static inline long osprey_mul_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    if (a != 0) {
        if (a == -1 && b == LONG_MIN) return osprey_fault_priv(f, FAULT_OVERFLOW);
        if (b == -1 && a == LONG_MIN) return osprey_fault_priv(f, FAULT_OVERFLOW);
        long hi = mulhi(a, b);
        long lo = a * b;
        if (hi != (lo >> 63)) return osprey_fault_priv(f, FAULT_OVERFLOW);
        return lo;
    }
    return 0;
}

static inline long osprey_div_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    if (b == 0) return osprey_fault_priv(f, FAULT_DIVIDE_BY_ZERO);
    if (a == LONG_MIN && b == -1) return osprey_fault_priv(f, FAULT_OVERFLOW);
    return a / b;
}

static inline long osprey_rem_priv(long a, long b, thread uint *f) {
    if (*f != 0u) return 0;
    if (b == 0) return osprey_fault_priv(f, FAULT_REMAINDER_BY_ZERO);
    if (a == LONG_MIN && b == -1) return 0; // Rule 3: MIN % -1 = 0, no fault!
    return a % b;
}

// Kernel 1: tests `try intDiv(10, x + MAX)` (first fault Overflow MUST win, never
// overwritten by DivideByZero!), `try (10 % x) ?: 42`, and `fold` short-circuiting
// so `let s = MIN - 1; fold(range(s, 50), ...)` runs 0 iterations!
kernel void k_try_and_fold(
    device const long *in0 [[buffer(0)]],
    device long *out_val [[buffer(1)]],
    device uint *out_kind [[buffer(2)]],
    device uint *out_iters [[buffer(3)]],
    device atomic_uint *global_fault [[buffer(4)]],
    constant uint &count [[buffer(5)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count || gid >= GPU_CHUNK_MAX) return;
    long x = in0[gid];
    uint lane_fault = 0u;

    if (gid == 0u) {
        // Case 0: `try intDiv(10, 1 + LONG_MAX)` -> Failure { Overflow } (1), NOT DivideByZero (2)!
        uint lf = 0u;
        long d = osprey_add_priv(x, LONG_MAX, &lf);
        long q = osprey_div_priv(10, d, &lf);
        ResultI64 r = { lf, q };
        out_kind[gid] = r.kind;
        out_val[gid] = (r.kind == 0u) ? r.value : -1;
        out_iters[gid] = 0u;
    } else if (gid == 1u) {
        // Case 1: `try (10 % 0) ?: 42` -> 42, zero global fault!
        uint lf = 0u;
        long rem = osprey_rem_priv(10, x, &lf);
        ResultI64 r = { lf, rem };
        out_kind[gid] = r.kind;
        out_val[gid] = (r.kind == 0u) ? r.value : 42;
        out_iters[gid] = 0u;
    } else if (gid == 2u) {
        // Case 2: `try { let s = MIN - 1; fold(range(s, 50), 0, fn(a, i) => a + i) }`
        // Structured short-circuit MUST skip loop (0 iterations, Overflow)!
        uint lf = 0u;
        uint iters = 0u;
        long start = osprey_sub_priv(x, 1, &lf);
        long acc = 0;
        if (lf == 0u) {
            for (long i = start; i < 50; i++) {
                iters++;
                acc = osprey_add_priv(acc, i, &lf);
                if (lf != 0u) break;
            }
        }
        ResultI64 r = { lf, acc };
        out_kind[gid] = r.kind;
        out_val[gid] = (r.kind == 0u) ? r.value : -99;
        out_iters[gid] = iters;
    } else {
        // Case 3: `try (MIN % -1)` -> Success { value: 0 }, zero fault!
        uint lf = 0u;
        long rem = osprey_rem_priv(x, -1, &lf);
        ResultI64 r = { lf, rem };
        out_kind[gid] = r.kind;
        out_val[gid] = r.value;
        out_iters[gid] = 0u;
    }

    if (lane_fault != 0u) {
        uint packed = (gid << 2) | (lane_fault & 3u);
        atomic_fetch_min_explicit(global_fault, packed, memory_order_relaxed);
    }
}

// Kernel 2: 4096-lane parallel dispatch where MULTIPLE lanes fault concurrently:
//   lane 17 -> DivideByZero (2)
//   lane  5 -> Overflow (1)
//   lane 99 -> RemainderByZero (3)
//   lane  0..4, 6..16, ... -> Success
// Portable 32-bit O(1) 4-byte atomic_min MUST deterministically report lane 5 / Overflow!
kernel void k_multilane_atomic_min(
    device const long *in0 [[buffer(0)]],
    device long *out [[buffer(1)]],
    device atomic_uint *global_fault [[buffer(2)]],
    constant uint &count [[buffer(3)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count || gid >= GPU_CHUNK_MAX) return;
    uint lane_fault = 0u;
    long x = in0[gid];
    long res = 0;
    if (gid == 5u) {
        res = osprey_add_priv(x, LONG_MAX, &lane_fault);      // Overflow (1)
    } else if (gid == 17u) {
        res = osprey_div_priv(10, 0, &lane_fault);            // DivideByZero (2)
    } else if (gid == 99u) {
        res = osprey_rem_priv(10, 0, &lane_fault);            // RemainderByZero (3)
    } else {
        res = osprey_add_priv(x, 1, &lane_fault);
    }
    if (lane_fault != 0u) {
        uint packed = (gid << 2) | (lane_fault & 3u);
        atomic_fetch_min_explicit(global_fault, packed, memory_order_relaxed);
    } else {
        out[gid] = res;
    }
}

// --- Throughput kernels (16M lanes on real Metal silicon) ---
// Compute `a * b + intDiv(c, d)` across 4x16M int64 inputs.

kernel void k_perf_raw_unchecked(
    device const long *A [[buffer(0)]],
    device const long *B [[buffer(1)]],
    device const long *C [[buffer(2)]],
    device const long *D [[buffer(3)]],
    device long *out [[buffer(4)]],
    constant uint &count [[buffer(5)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count) return;
    out[gid] = A[gid] * B[gid] + C[gid] / D[gid];
}

kernel void k_perf_rule10_try_elvis(
    device const long *A [[buffer(0)]],
    device const long *B [[buffer(1)]],
    device const long *C [[buffer(2)]],
    device const long *D [[buffer(3)]],
    device long *out [[buffer(4)]],
    device atomic_uint *global_fault [[buffer(5)]],
    constant uint &count [[buffer(6)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count || gid >= GPU_CHUNK_MAX) return;
    uint lf = 0u;
    long p = osprey_mul_priv(A[gid], B[gid], &lf);
    long q = osprey_div_priv(C[gid], D[gid], &lf);
    long s = osprey_add_priv(p, q, &lf);
    out[gid] = (lf == 0u) ? s : 0;
    (void)global_fault; // local `try ... ?: 0` never leaks a global fault
}

kernel void k_perf_rule10_unhandled(
    device const long *A [[buffer(0)]],
    device const long *B [[buffer(1)]],
    device const long *C [[buffer(2)]],
    device const long *D [[buffer(3)]],
    device long *out [[buffer(4)]],
    device atomic_uint *global_fault [[buffer(5)]],
    constant uint &count [[buffer(6)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count || gid >= GPU_CHUNK_MAX) return;
    uint lf = 0u;
    long p = osprey_mul_priv(A[gid], B[gid], &lf);
    long q = osprey_div_priv(C[gid], D[gid], &lf);
    long s = osprey_add_priv(p, q, &lf);
    if (lf != 0u) {
        uint packed = (gid << 2) | (lf & 3u);
        atomic_fetch_min_explicit(global_fault, packed, memory_order_relaxed);
    } else {
        out[gid] = s;
    }
}

kernel void k_perf_naive_per_lane(
    device const long *A [[buffer(0)]],
    device const long *B [[buffer(1)]],
    device const long *C [[buffer(2)]],
    device const long *D [[buffer(3)]],
    device long *out [[buffer(4)]],
    device uint *lane_faults [[buffer(5)]],
    constant uint &count [[buffer(6)]],
    uint gid [[thread_position_in_grid]])
{
    if (gid >= count) return;
    uint lf = 0u;
    long p = osprey_mul_priv(A[gid], B[gid], &lf);
    long q = osprey_div_priv(C[gid], D[gid], &lf);
    long s = osprey_add_priv(p, q, &lf);
    lane_faults[gid] = lf;
    out[gid] = (lf == 0u) ? s : 0;
}
)";

static double time_metal_kernel(
    id<MTLCommandQueue> q,
    id<MTLComputePipelineState> pso,
    id<MTLBuffer> bA, id<MTLBuffer> bB, id<MTLBuffer> bC, id<MTLBuffer> bD,
    id<MTLBuffer> bOut, id<MTLBuffer> bExtra,
    uint32_t count,
    bool reset_sentinel)
{
    double best_ms = 1e9;
    for (int iter = 0; iter < 9; iter++) {
        if (reset_sentinel && bExtra != nil) {
            *(uint32_t *)bExtra.contents = 0xFFFFFFFFu;
        }
        id<MTLCommandBuffer> cb = [q commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
        [enc setComputePipelineState:pso];
        [enc setBuffer:bA offset:0 atIndex:0];
        [enc setBuffer:bB offset:0 atIndex:1];
        [enc setBuffer:bC offset:0 atIndex:2];
        [enc setBuffer:bD offset:0 atIndex:3];
        [enc setBuffer:bOut offset:0 atIndex:4];
        if (bExtra != nil) {
            [enc setBuffer:bExtra offset:0 atIndex:5];
            [enc setBytes:&count length:sizeof(count) atIndex:6];
        } else {
            [enc setBytes:&count length:sizeof(count) atIndex:5];
        }
        [enc dispatchThreads:MTLSizeMake(count, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
        [enc endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        assert(cb.status == MTLCommandBufferStatusCompleted);
        if (iter >= 2) {
            double ms = (cb.GPUEndTime - cb.GPUStartTime) * 1000.0;
            if (ms > 0.0 && ms < best_ms) best_ms = ms;
        }
    }
    return best_ms;
}

int main(void) {
    @autoreleasepool {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        if (!dev) {
            printf("SKIP bench_gpu_metal_live: no Metal device available\n");
            return 0;
        }
        NSError *err = nil;
        id<MTLLibrary> lib = [dev newLibraryWithSource:kShaderSource options:nil error:&err];
        if (!lib) {
            fprintf(stderr, "Metal compile failed: %s\n", err.localizedDescription.UTF8String);
            return 1;
        }
        id<MTLCommandQueue> q = [dev newCommandQueue];

        // --- Test 1: k_try_and_fold (4 lanes on real Metal GPU) ---
        id<MTLFunction> fn1 = [lib newFunctionWithName:@"k_try_and_fold"];
        id<MTLComputePipelineState> pso1 = [dev newComputePipelineStateWithFunction:fn1 error:&err];
        assert(pso1 != nil);

        const uint32_t n1 = 4;
        int64_t in1_host[4] = { 1, 0, LLONG_MIN, LLONG_MIN };
        uint32_t sentinel = 0xFFFFFFFFu;
        id<MTLBuffer> b_in1 = [dev newBufferWithBytes:in1_host length:sizeof(in1_host) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_val = [dev newBufferWithLength:n1 * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_kind = [dev newBufferWithLength:n1 * sizeof(uint32_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_iters = [dev newBufferWithLength:n1 * sizeof(uint32_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_gf1 = [dev newBufferWithBytes:&sentinel length:sizeof(uint32_t) options:MTLResourceStorageModeShared];

        id<MTLCommandBuffer> cb1 = [q commandBuffer];
        id<MTLComputeCommandEncoder> enc1 = [cb1 computeCommandEncoder];
        [enc1 setComputePipelineState:pso1];
        [enc1 setBuffer:b_in1 offset:0 atIndex:0];
        [enc1 setBuffer:b_val offset:0 atIndex:1];
        [enc1 setBuffer:b_kind offset:0 atIndex:2];
        [enc1 setBuffer:b_iters offset:0 atIndex:3];
        [enc1 setBuffer:b_gf1 offset:0 atIndex:4];
        [enc1 setBytes:&n1 length:sizeof(n1) atIndex:5];
        [enc1 dispatchThreads:MTLSizeMake(n1, 1, 1) threadsPerThreadgroup:MTLSizeMake(n1, 1, 1)];
        [enc1 endEncoding];
        [cb1 commit];
        [cb1 waitUntilCompleted];
        assert(cb1.status == MTLCommandBufferStatusCompleted);

        int64_t *vals = (int64_t *)b_val.contents;
        uint32_t *kinds = (uint32_t *)b_kind.contents;
        uint32_t *iters = (uint32_t *)b_iters.contents;
        uint32_t gf1 = *(uint32_t *)b_gf1.contents;

        // Lane 0: `try intDiv(10, 1 + LONG_MAX)` -> Overflow (1), NOT DivideByZero (2)!
        assert(kinds[0] == 1u && vals[0] == -1);
        // Lane 1: `try (10 % 0) ?: 42` -> RemainderByZero (3) caught locally, value = 42!
        assert(kinds[1] == 3u && vals[1] == 42);
        // Lane 2: `let s = MIN - 1; fold(range(s, 50), ...)` -> Overflow (1), 0 loop iterations!
        assert(kinds[2] == 1u && vals[2] == -99 && iters[2] == 0u);
        // Lane 3: `try (MIN % -1)` -> Success (0), value = 0!
        assert(kinds[3] == 0u && vals[3] == 0);
        // All 4 lanes caught locally -> global_fault untouched (0xFFFFFFFF)!
        assert(gf1 == 0xFFFFFFFFu);

        // --- Test 2: k_multilane_atomic_min (4096 parallel GPU lanes, 20 rounds) ---
        id<MTLFunction> fn2 = [lib newFunctionWithName:@"k_multilane_atomic_min"];
        id<MTLComputePipelineState> pso2 = [dev newComputePipelineStateWithFunction:fn2 error:&err];
        assert(pso2 != nil);

        const uint32_t n2 = 4096;
        id<MTLBuffer> b_in2 = [dev newBufferWithLength:n2 * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_out2 = [dev newBufferWithLength:n2 * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> b_gf2 = [dev newBufferWithLength:sizeof(uint32_t) options:MTLResourceStorageModeShared];
        int64_t *in2 = (int64_t *)b_in2.contents;
        for (uint32_t i = 0; i < n2; i++) in2[i] = (int64_t)i;

        for (int round = 0; round < 20; round++) {
            *(uint32_t *)b_gf2.contents = 0xFFFFFFFFu;
            id<MTLCommandBuffer> cb2 = [q commandBuffer];
            id<MTLComputeCommandEncoder> enc2 = [cb2 computeCommandEncoder];
            [enc2 setComputePipelineState:pso2];
            [enc2 setBuffer:b_in2 offset:0 atIndex:0];
            [enc2 setBuffer:b_out2 offset:0 atIndex:1];
            [enc2 setBuffer:b_gf2 offset:0 atIndex:2];
            [enc2 setBytes:&n2 length:sizeof(n2) atIndex:3];
            [enc2 dispatchThreads:MTLSizeMake(n2, 1, 1) threadsPerThreadgroup:MTLSizeMake(256, 1, 1)];
            [enc2 endEncoding];
            [cb2 commit];
            [cb2 waitUntilCompleted];
            assert(cb2.status == MTLCommandBufferStatusCompleted);

            uint32_t packed = *(uint32_t *)b_gf2.contents;
            uint32_t win_lane = packed >> 2;
            uint32_t win_kind = packed & 3u;
            // Lowest failing lane MUST be lane 5 with Overflow (1) on all 20 parallel dispatches!
            assert(win_lane == 5u && win_kind == 1u);
        }

        printf("PASS bench_gpu_metal_live (%s): try/elvis/fold-shortcircuit (0 iters)/MIN%%-1=0 + 20x4096-lane atomic_min (lane=5, kind=Overflow) VERIFIED LIVE ON SILICON!\n",
               dev.name.UTF8String);

        // --- Test 3: Live 8,388,608-lane (8M) Apple Silicon GPU throughput benchmark ---
        // Measures GPU hardware execution time (GPUStartTime..GPUEndTime, best of 7 after 2 warmups)
        // for `a * b + intDiv(c, d)` (320 MB total buffer footprint across A,B,C,D,out).
        const uint32_t N = 1u << 23; // 8,388,608 lanes (~335 MB total I/O)
        id<MTLBuffer> bA = [dev newBufferWithLength:(size_t)N * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bB = [dev newBufferWithLength:(size_t)N * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bC = [dev newBufferWithLength:(size_t)N * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bD = [dev newBufferWithLength:(size_t)N * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bOut = [dev newBufferWithLength:(size_t)N * sizeof(int64_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bGF = [dev newBufferWithLength:sizeof(uint32_t) options:MTLResourceStorageModeShared];
        id<MTLBuffer> bPerLane = [dev newBufferWithLength:(size_t)N * sizeof(uint32_t) options:MTLResourceStorageModeShared];

        int64_t *hA = (int64_t *)bA.contents;
        int64_t *hB = (int64_t *)bB.contents;
        int64_t *hC = (int64_t *)bC.contents;
        int64_t *hD = (int64_t *)bD.contents;
        uint64_t expected_sum = 0;
        for (uint32_t i = 0; i < N; i++) {
            int64_t a = (int64_t)(i & 1023u) - 512;
            int64_t b = (int64_t)((i >> 10) & 1023u) + 1;
            int64_t c = (int64_t)(i & 65535u) * 7 - 100000;
            int64_t d = (int64_t)((i % 31u) + 1u);
            hA[i] = a; hB[i] = b; hC[i] = c; hD[i] = d;
            expected_sum += (uint64_t)(a * b + c / d);
        }

        id<MTLComputePipelineState> psoRaw = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k_perf_raw_unchecked"] error:&err];
        id<MTLComputePipelineState> psoTry = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k_perf_rule10_try_elvis"] error:&err];
        id<MTLComputePipelineState> psoUnh = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k_perf_rule10_unhandled"] error:&err];
        id<MTLComputePipelineState> psoNaive = [dev newComputePipelineStateWithFunction:[lib newFunctionWithName:@"k_perf_naive_per_lane"] error:&err];
        assert(psoRaw && psoTry && psoUnh && psoNaive);

        double ms_raw = time_metal_kernel(q, psoRaw, bA, bB, bC, bD, bOut, nil, N, false);
        double ms_try = time_metal_kernel(q, psoTry, bA, bB, bC, bD, bOut, bGF, N, true);
        uint64_t gpu_sum = 0;
        int64_t *hOut = (int64_t *)bOut.contents;
        for (uint32_t i = 0; i < N; i++) gpu_sum += (uint64_t)hOut[i];
        assert(gpu_sum == expected_sum);

        double ms_unh = time_metal_kernel(q, psoUnh, bA, bB, bC, bD, bOut, bGF, N, true);
        assert(*(uint32_t *)bGF.contents == 0xFFFFFFFFu);

        double ms_naive = time_metal_kernel(q, psoNaive, bA, bB, bC, bD, bOut, bPerLane, N, false);

        // Inject 32 concurrent faults across 8M lanes (lowest = lane 7777 Overflow, plus later div0)
        hA[7777] = LLONG_MAX; hB[7777] = 2;
        for (uint32_t k = 1; k < 32; k++) {
            uint32_t idx = 7777u + k * 100000u;
            if (idx < N) hD[idx] = 0;
        }
        double ms_sparse = time_metal_kernel(q, psoUnh, bA, bB, bC, bD, bOut, bGF, N, true);
        uint32_t sp_packed = *(uint32_t *)bGF.contents;
        assert((sp_packed >> 2) == 7777u && (sp_packed & 3u) == 1u);

        double g_elems_raw = ((double)N / 1e9) / (ms_raw / 1000.0);
        double g_elems_try = ((double)N / 1e9) / (ms_try / 1000.0);
        double g_elems_unh = ((double)N / 1e9) / (ms_unh / 1000.0);
        double g_elems_naive = ((double)N / 1e9) / (ms_naive / 1000.0);
        printf("GPU THROUGHPUT (%s, %u lanes, best of 7 GPU hw timers, checksum=%llu):\n",
               dev.name.UTF8String, N, (unsigned long long)gpu_sum);
        printf("  metal-raw-unchecked          : %6.3f ms  (%5.2f Gelem/s, 1.00x,     0 B fault VRAM)\n",
               ms_raw, g_elems_raw);
        printf("  metal-rule10-try-elvis       : %6.3f ms  (%5.2f Gelem/s, %.2fx,     4 B fault VRAM)\n",
               ms_try, g_elems_try, ms_try / ms_raw);
        printf("  metal-rule10-unhandled-happy : %6.3f ms  (%5.2f Gelem/s, %.2fx,     4 B fault VRAM, 0 atomics)\n",
               ms_unh, g_elems_unh, ms_unh / ms_raw);
        printf("  metal-rule10-sparse-32faults : %6.3f ms  (lane=%u kind=Overflow, 4 B fault VRAM)\n",
               ms_sparse, sp_packed >> 2);
        printf("  metal-naive-per-lane-faultbuf: %6.3f ms  (%5.2f Gelem/s, %.2fx, %5.1f MB fault VRAM)\n",
               ms_naive, g_elems_naive, ms_naive / ms_raw, ((double)N * sizeof(uint32_t)) / (1024.0 * 1024.0));
    }
    return 0;
}
