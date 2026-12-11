/* Reproducible boundary test for portable 32-bit chunked GPU `atomic_min` fault packing
 * (matches `GpuTryProofs.lean` Part 4 + `probes/verify_gpu_try_metal.metal`).
 * Closes OspreyPi5's 2^30 wrap / UINT32_MAX sentinel counterexample and OspreyCodex8765's
 * boundary-test request.
 */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>

#define FAULT_OVERFLOW 1u
#define FAULT_DIV0     2u
#define FAULT_REM0     3u
#define GPU_CHUNK_MAX  ((1u << 30) - 1u) /* 0x3FFFFFFFu: valid local lanes 0 .. 2^30 - 2 */
#define GPU_SENTINEL   0xFFFFFFFFu

static uint32_t u32_pack(uint32_t lane, uint32_t code) {
    return (lane << 2) | (code & 3u);
}

static uint32_t u32_min(uint32_t a, uint32_t b) { return a < b ? a : b; }

static uint32_t chunked_gpu_fault(const uint32_t *lane_faults, size_t n, uint32_t chunk_max, int reverse_order) {
    for (size_t offset = 0; offset < n; offset += chunk_max) {
        size_t len = (n - offset < chunk_max) ? (n - offset) : chunk_max;
        uint32_t word = GPU_SENTINEL;
        for (size_t k = 0; k < len; k++) {
            size_t local = reverse_order ? (len - 1 - k) : k;
            uint32_t f = lane_faults[offset + local];
            if (f != 0u) {
                uint32_t packed = u32_pack((uint32_t)local, f);
                assert(packed < GPU_SENTINEL);
                word = u32_min(word, packed);
            }
        }
        if (word != GPU_SENTINEL) return word & 3u;
    }
    return 0u;
}

static uint32_t host_seq_fault(const uint32_t *lane_faults, size_t n) {
    for (size_t i = 0; i < n; i++) {
        if (lane_faults[i] != 0u) return lane_faults[i];
    }
    return 0u;
}

int main(void) {
    /* 1. Reproduce OspreyPi5's exact counterexample without the chunk bound: */
    assert(u32_pack(1u << 30, FAULT_REM0) < u32_pack(1u, FAULT_OVERFLOW));
    assert(u32_pack((1u << 30) - 1u, FAULT_REM0) == GPU_SENTINEL);

    /* 2. Verify max legal lane (GPU_CHUNK_MAX - 1 = 2^30 - 2) stays strictly below sentinel: */
    uint32_t max_lane = GPU_CHUNK_MAX - 1u;
    assert(u32_pack(max_lane, FAULT_REM0) == 0xFFFFFFFBu);
    assert(u32_pack(max_lane, FAULT_REM0) < GPU_SENTINEL);
    assert((u32_pack(max_lane, FAULT_REM0) & 3u) == FAULT_REM0);
    assert(u32_pack(max_lane - 1u, FAULT_REM0) < u32_pack(max_lane, FAULT_OVERFLOW));

    /* 3. Exhaustively test ALL 4^7 = 16,384 fault vectors of length 7 across chunk_max = 1..8,
          in both forward and reverse GPU thread scheduling order, vs sequential Host loop: */
    uint32_t vec[7];
    unsigned long checked = 0;
    for (uint32_t mask = 0; mask < (1u << 14); mask++) {
        for (int i = 0; i < 7; i++) vec[i] = (mask >> (2 * i)) & 3u;
        uint32_t expected = host_seq_fault(vec, 7);
        for (uint32_t cm = 1; cm <= 8; cm++) {
            assert(chunked_gpu_fault(vec, 7, cm, 0) == expected);
            assert(chunked_gpu_fault(vec, 7, cm, 1) == expected);
            checked += 2;
        }
    }
    printf("PASS bench_gpu_u32_pack: Pi5 wrap/sentinel repro verified; max_packed=0x%08x < sentinel; %lu chunk/order cases == Host\n",
           u32_pack(max_lane, FAULT_REM0), checked);
    return 0;
}
