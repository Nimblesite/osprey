// Device support for the kernels the compiler emits [GPU-BACKEND-DEVICE] and
// the builtin product [GPU-MATMUL]. A kernel cannot reach a runtime `Arith`
// policy, so a fallible integer operation or a division by zero records a
// fault word instead; the runtime reports a typed failure naming the kernel
// when a dispatch completes with a fault ([GPU-DEVICE-FAULT]). Follows gpu_f64.metal
// and gpu_math64.metal in the embedded shader source.

constant ulong FAULT_OVERFLOW = 1;
constant ulong FAULT_DIVIDE_BY_ZERO = 2;
constant ulong FAULT_REMAINDER_BY_ZERO = 3;

long osprey_fault(GPU_PRIVATE ulong *fault, ulong code) {
    if (*fault == 0) *fault = code;
    return 0;
}

// The 30-bit lane number sorts ahead of the two-bit kind [GPU-DEVICE-FAULT].
void osprey_publish_fault(GPU_GLOBAL GPU_FAULT_WORD *word, ulong lane, ulong kind) {
    uint packed = (uint)osp_gpu_fault_fault_word((int64_t)lane, (int64_t)kind);
#if defined(__METAL_VERSION__)
    atomic_fetch_min_explicit(word, packed, memory_order_relaxed);
#elif defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
    atomic_min(word, packed);
#else
    uint found = atomic_load_explicit(word, memory_order_relaxed);
    while (packed < found && !atomic_compare_exchange_weak_explicit(
           word, &found, packed, memory_order_relaxed, memory_order_relaxed)) {}
#endif
}

// Magnitudes as unsigned words: the device backends have no signed 64-bit
// division, so every checked product, quotient and remainder works on these.
ulong magnitude(long a) { return a < 0 ? 0ul - (ulong)a : (ulong)a; }
// Functions, not comparisons in the template: at an unsigned row these are
// always false, which a compiler rejects when written at the `long` cast.
bool is_negative(long a) { return a < 0; }
bool is_minus_one(long a) { return a == -1; }
long signed_word(ulong magnitude_word, bool negative) {
    return negative ? (long)(0ul - magnitude_word) : (long)magnitude_word;
}

// [GPU-DEVICE-NATIVE] One checked-arithmetic template for every integer row.
// Work in unsigned words, mask to the storage width, and fault before any
// invalid signed result is exposed. The default `int` keeps its public names.
#define CHECKED_INTEGER(SUFFIX, T, U, BITS, SIGNED) \
constant ulong INTEGER_SIGN##SUFFIX = ((ulong)1) << (BITS - 1); \
constant ulong INTEGER_MASK##SUFFIX = (ulong)(U)~(U)0; \
T osprey_convert##SUFFIX(long value, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    long low = SIGNED ? (long)(0ul - INTEGER_SIGN##SUFFIX) : 0; \
    ulong high = SIGNED ? INTEGER_SIGN##SUFFIX - 1 : INTEGER_MASK##SUFFIX; \
    bool overflow = value < low || (value >= 0 && (ulong)value > high); \
    return overflow ? (T)osprey_fault(fault, FAULT_OVERFLOW) : (T)value; \
} \
T osprey_add##SUFFIX(T a, T b, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    ulong x = (ulong)(U)a, y = (ulong)(U)b; \
    ulong r = (x + y) & INTEGER_MASK##SUFFIX; \
    bool overflow = SIGNED ? ((~(x ^ y) & (x ^ r) & INTEGER_SIGN##SUFFIX) != 0) : r < x; \
    return overflow ? (T)osprey_fault(fault, FAULT_OVERFLOW) : (T)(U)r; \
} \
T osprey_sub##SUFFIX(T a, T b, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    ulong x = (ulong)(U)a, y = (ulong)(U)b; \
    ulong r = (x - y) & INTEGER_MASK##SUFFIX; \
    bool overflow = SIGNED ? (((x ^ y) & (x ^ r) & INTEGER_SIGN##SUFFIX) != 0) : x < y; \
    return overflow ? (T)osprey_fault(fault, FAULT_OVERFLOW) : (T)(U)r; \
} \
T osprey_mul##SUFFIX(T a, T b, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    bool negative = SIGNED && ((is_negative((long)a)) != (is_negative((long)b))); \
    Wide p = wide_product(SIGNED ? magnitude((long)a) : (ulong)(U)a, SIGNED ? magnitude((long)b) : (ulong)(U)b); \
    ulong limit = SIGNED ? (negative ? INTEGER_SIGN##SUFFIX : INTEGER_SIGN##SUFFIX - 1) : INTEGER_MASK##SUFFIX; \
    if (p.high != 0 || p.low > limit) return (T)osprey_fault(fault, FAULT_OVERFLOW); \
    return (T)signed_word(p.low, negative); \
} \
T osprey_div##SUFFIX(T a, T b, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    if (b == 0) return (T)osprey_fault(fault, FAULT_DIVIDE_BY_ZERO); \
    if (SIGNED && (ulong)(U)a == INTEGER_SIGN##SUFFIX && is_minus_one((long)b)) return (T)osprey_fault(fault, FAULT_OVERFLOW); \
    ulong x = SIGNED ? magnitude((long)a) : (ulong)(U)a, y = SIGNED ? magnitude((long)b) : (ulong)(U)b; \
    return (T)signed_word(x / y, SIGNED && ((is_negative((long)a)) != (is_negative((long)b)))); \
} \
T osprey_rem##SUFFIX(T a, T b, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    if (b == 0) return (T)osprey_fault(fault, FAULT_REMAINDER_BY_ZERO); \
    ulong x = SIGNED ? magnitude((long)a) : (ulong)(U)a, y = SIGNED ? magnitude((long)b) : (ulong)(U)b; \
    return (T)signed_word(x % y, SIGNED && is_negative((long)a)); \
} \
T osprey_neg##SUFFIX(T a, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    ulong x = (ulong)(U)a; \
    bool overflow = SIGNED ? x == INTEGER_SIGN##SUFFIX : x != 0; \
    return overflow ? (T)osprey_fault(fault, FAULT_OVERFLOW) : (T)(U)(0ul - x); \
} \
T osprey_abs##SUFFIX(T a, GPU_PRIVATE ulong *fault) { \
    if (*fault) return (T)0; \
    return SIGNED && is_negative((long)a) ? osprey_neg##SUFFIX(a, fault) : a; \
}
CHECKED_INTEGER(_i8, signed char, unsigned char, 8, 1)
CHECKED_INTEGER(_i16, short, unsigned short, 16, 1)
CHECKED_INTEGER(_i32, int, uint, 32, 1)
CHECKED_INTEGER(, long, ulong, 64, 1)
CHECKED_INTEGER(_u8, unsigned char, unsigned char, 8, 0)
CHECKED_INTEGER(_u16, unsigned short, unsigned short, 16, 0)
CHECKED_INTEGER(_u32, uint, uint, 32, 0)
#undef CHECKED_INTEGER

ulong osprey_fdiv(ulong a, ulong b, GPU_PRIVATE ulong *fault) {
    if (*fault) return 0ul;
    if (!is_zero(b)) return divide64(a, b);
    long zero = osprey_fault(fault, FAULT_DIVIDE_BY_ZERO);
    return (ulong)zero;
}

// [GPU-DEVICE-NATIVE] [%] shares the exact software binary64 remainder.
ulong osprey_frem(ulong a, ulong b, GPU_PRIVATE ulong *fault) {
    if (*fault) return 0ul;
    if (!is_zero(b)) return fmod64(a, b);
    long zero = osprey_fault(fault, FAULT_REMAINDER_BY_ZERO);
    return (ulong)zero;
}

// [GPU-DEVICE-NATIVE]: explicit word boundaries; arithmetic stays binary32.
float gpu_float32_from_bits(uint bits) {
#if defined(__METAL_VERSION__)
    return as_type<float>(bits);
#elif defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
    return as_float(bits);
#else
    union { uint bits; float value; } word = {bits};
    return word.value;
#endif
}

uint gpu_float32_bits(float value) {
#if defined(__METAL_VERSION__)
    return as_type<uint>(value);
#elif defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
    return as_uint(value);
#else
    union { float value; uint bits; } word = {value};
    return word.bits;
#endif
}

// [GPU-DEVICE-NATIVE] binary16 <-> binary32 on integer bits, so `float16`
// computes in binary32 and narrows once: the exact widening of a half into a
// float, and the correctly rounded (ties to even) narrowing back, the same
// rounding the host's `osp_float_to_f16` applies from binary64.
#define GPU_F16_SUBNORMAL_UNIT 5.9604644775390625e-08f
float gpu_f16_to_f32(ushort bits) {
    uint sign = (uint)(bits & 0x8000u) << 16;
    uint exponent = (bits >> 10) & 0x1fu;
    uint fraction = bits & 0x03ffu;
    uint word;
    if (exponent == 0x1fu) {
        word = sign | 0x7f800000u | (fraction << 13);
    } else if (exponent) {
        word = sign | ((exponent + 112u) << 23) | (fraction << 13);
    } else {
        // A subnormal half is fraction * 2^-24 exactly, and the product is a
        // normal float, so one multiply widens it: no normalising loop, which
        // the real GGUF tensors hit on nine blocks in ten and which tripled a
        // quantized matmul's time.
        float small = (float)fraction * GPU_F16_SUBNORMAL_UNIT;
        return sign ? -small : small;
    }
    return gpu_float32_from_bits(word);
}

ushort gpu_f32_to_f16(float value) {
    uint bits = gpu_float32_bits(value);
    ushort sign = (ushort)((bits >> 16) & 0x8000u);
    uint exponent = (bits >> 23) & 0xffu;
    uint fraction = bits & 0x7fffffu;
    if (exponent == 0xffu) {
        if (!fraction) return (ushort)(sign | 0x7c00u);
        return (ushort)(sign | 0x7c00u | 0x0200u | (fraction >> 13));
    }
    if (!(bits & 0x7fffffffu)) return sign;
    uint significand = fraction | (exponent ? 0x800000u : 0u);
    int e2 = (int)exponent - 127;
    if (exponent && e2 >= -14) {
        if (e2 > 15) return (ushort)(sign | 0x7c00u);
        uint rounded = (significand >> 13) + (uint)((significand & 0x1fffu) > 0x1000u
            || ((significand & 0x1fffu) == 0x1000u && ((significand >> 13) & 1u)));
        return (ushort)(sign + (((uint)(exponent - 113)) << 10) + rounded);
    }
    int shift = exponent ? (-e2 - 1) : 125;
    if (shift >= 32) return sign;
    uint low = significand & (((uint)1 << (uint)shift) - 1u);
    uint narrowed = significand >> (uint)shift;
    uint halfway = (uint)1 << ((uint)shift - 1);
    if (low > halfway || (low == halfway && (narrowed & 1u))) narrowed++;
    return (ushort)(sign + narrowed);
}

float gpu_f32_narrow16(float value) { return gpu_f16_to_f32(gpu_f32_to_f16(value)); }

// binary64 -> binary16 in ONE rounding, never through binary32
// [GPU-DEVICE-NATIVE]: the same narrowing the host's `osp_float_to_f16`
// applies, computed on the binary64 word so a `float` kernel never double
// rounds. `gpu_round_shift` rounds `m >> shift` to nearest, ties to even.
static ulong gpu_round_shift(ulong m, int shift) {
    ulong kept = m >> (uint)shift;
    ulong rest = m & (((ulong)1 << (uint)shift) - 1ul);
    ulong tie = (ulong)1 << ((uint)shift - 1);
    return kept + (ulong)(rest > tie || (rest == tie && (kept & 1ul)));
}

ushort gpu_f64_to_f16(ulong x) {
    ushort sign = (ushort)((x >> 48) & 0x8000u);
    uint exponent = (uint)((x >> 52) & 0x7ffu);
    ulong fraction = x & 0x000ffffffffffffful;
    if (exponent == 0x7ffu) {
        if (!fraction) return (ushort)(sign | 0x7c00u);
        return (ushort)(sign | 0x7c00u | 0x0200u | (ushort)(fraction >> 42));
    }
    if (!(x & 0x7ffffffffffffffful)) return sign;
    ulong significand = fraction | (exponent ? (((ulong)1) << 52) : 0ul);
    int e2 = (int)exponent - 1023;
    if (exponent && e2 >= -14) {
        if (e2 > 15) return (ushort)(sign | 0x7c00u);
        ulong rounded = gpu_round_shift(significand, 42);
        return (ushort)(sign + (((uint)(exponent - 1009)) << 10) + (ushort)rounded);
    }
    int shift = 1051 - (int)exponent;
    if (shift >= 64) return sign;
    return (ushort)(sign + (ushort)gpu_round_shift(significand, shift));
}

float osprey_fdiv32(float a, float b, GPU_PRIVATE ulong *fault) {
    if (*fault) return 0.0f;
    if (b != 0.0f) return a / b;
    long zero = osprey_fault(fault, FAULT_DIVIDE_BY_ZERO);
    return (float)zero;
}

// [GPU-DEVICE-NATIVE] Binary16 computes here and rounds once on storage.
float osprey_frem32(float a, float b, GPU_PRIVATE ulong *fault) {
    if (*fault) return 0.0f;
    if (b == 0.0f) {
        long zero = osprey_fault(fault, FAULT_REMAINDER_BY_ZERO);
        return (float)zero;
    }
#if defined(__METAL_VERSION__) || defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
    return fmod(a, b);
#else
    return fmodf(a, b);
#endif
}

#if defined(__METAL_VERSION__) || defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
#define NATIVE_UNARY(NAME, DEVICE, HOST) float gpu32_##NAME(float x) { return DEVICE(x); }
#else
#define NATIVE_UNARY(NAME, DEVICE, HOST) float gpu32_##NAME(float x) { return HOST(x); }
#endif
NATIVE_UNARY(sqrt, sqrt, sqrtf)
NATIVE_UNARY(ln, log, logf)
NATIVE_UNARY(abs, fabs, fabsf)
#undef NATIVE_UNARY

// The host quantization oracle does not call these shader operations.
#ifndef GPU_HOST_QUANT_ORACLE
// [GPU-DEVICE-NATIVE] Shared binary32 exp and tanh use Cody-Waite reduction,
// a degree-9 Taylor polynomial, and exact power-of-two scaling. Keep a
// binary32 residual through the polynomial and quotient to avoid rounding
// away the low bits before the final result. Explicit FMA recovers product
// errors while implicit contraction stays off.
#define GPU_LOG2E 1.44269504088896341f
#define GPU_LN2_HI 0.693145751953125f
#define GPU_LN2_LO 1.428606765330187e-06f

float gpu32_scale_pow2(float value, int k) {
    if (k > 127) return value * gpu_float32_from_bits(0x7f000000u) * gpu_float32_from_bits((uint)(k - 127 + 127) << 23);
    if (k < -126) {
        int head = k < -252 ? -126 : k + 126;
        float partial = value * gpu_float32_from_bits((uint)(head + 127) << 23);
        return partial * gpu_float32_from_bits((uint)(k - head + 127) << 23);
    }
    return value * gpu_float32_from_bits((uint)(k + 127) << 23);
}

#if defined(__METAL_VERSION__) || defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
#define GPU32_FMA fma
#else
#define GPU32_FMA fmaf
#endif

typedef struct { float value, error; } Gpu32Pair;
Gpu32Pair gpu32_add_pair(Gpu32Pair a, float b) {
    float sum = a.value + b;
    float tail = sum - a.value;
    float error = (a.value - (sum - tail)) + (b - tail) + a.error;
    float value = sum + error;
    return (Gpu32Pair){value, error - (value - sum)};
}

Gpu32Pair gpu32_mul_pair(Gpu32Pair a, float b) {
    float value = a.value * b;
    return (Gpu32Pair){value, GPU32_FMA(a.value, b, -value) + a.error * b};
}

Gpu32Pair gpu32_expm1_poly(float r) {
    Gpu32Pair p = {1.0f / 362880.0f, 0.0f};
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 40320.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 5040.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 720.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 120.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 24.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 1.0f / 6.0f);
    p = gpu32_add_pair(gpu32_mul_pair(p, r), 0.5f);
    return gpu32_add_pair(gpu32_mul_pair(gpu32_mul_pair(p, r), r), r);
}

typedef struct { Gpu32Pair mantissa; int exponent; } Gpu32Exp;

Gpu32Exp gpu32_exp_parts(float x) {
    float y = GPU32_FMA(x, GPU_LOG2E, 0.5f);
    int k = (int)y - (int)((float)(int)y > y);
    float kf = (float)k;
    float high = GPU32_FMA(-kf, GPU_LN2_HI, x);
    float r = GPU32_FMA(-kf, GPU_LN2_LO, high);
    float dr = GPU32_FMA(-kf, GPU_LN2_LO, high - r);
    Gpu32Pair p = gpu32_add_pair(gpu32_expm1_poly(r), 1.0f);
    return (Gpu32Exp){gpu32_add_pair(p, p.value * dr), k};
}

float gpu32_exp(float x) {
    if (x != x) return x;
    if (x > 88.7228394f) return gpu_float32_from_bits(0x7f800000u);
    if (x < -103.972084f) return 0.0f;
    Gpu32Exp parts = gpu32_exp_parts(x);
    return gpu32_scale_pow2(parts.mantissa.value, parts.exponent);
}

float gpu32_tanh(float x) {
    if (x != x) return x;
    uint sign = gpu_float32_bits(x) & 0x80000000u;
    float a = gpu_float32_from_bits(gpu_float32_bits(x) ^ sign);
    if (a > 9.0f) return gpu_float32_from_bits(0x3f800000u | sign);
    // At this magnitude the cubic correction rounds away.
    if (a < 0x1p-13f) return x;
    Gpu32Pair n;
    // Evaluate expm1 directly while 2a fits in the reduced interval.
    if (a < 0.17f) n = gpu32_expm1_poly(2.0f * a);
    else {
        Gpu32Exp parts = gpu32_exp_parts(2.0f * a);
        float scale = gpu32_scale_pow2(1.0f, parts.exponent);
        n = gpu32_add_pair(gpu32_mul_pair(parts.mantissa, scale), -1.0f);
    }
    Gpu32Pair d = gpu32_add_pair(n, 2.0f);
    float q = n.value / d.value;
    float r = GPU32_FMA(-q, d.value, n.value) + n.error - q * d.error;
    return gpu_float32_from_bits(gpu_float32_bits(q + r / d.value) | sign);
}

#undef GPU32_FMA
#endif

// [GPU-MATMUL]: one ordered kernel template at each supported float width.
float multiply32(float a, float b) { return a * b; }
float add32(float a, float b) { return a + b; }

#define MATRIX_KERNEL(NAME, WORD, MULTIPLY, ADD) \
kernel void NAME(GPU_GLOBAL const WORD *left GPU_BUFFER(0), \
                 GPU_GLOBAL const WORD *right GPU_BUFFER(1), \
                 GPU_GLOBAL WORD *out GPU_BUFFER(2), \
                 GPU_PARAM rows GPU_BUFFER(3), GPU_PARAM inner GPU_BUFFER(4), \
                 GPU_PARAM cols GPU_BUFFER(5) GPU_THREAD) { \
    ulong i = GPU_INDEX; \
    if (i >= rows * cols) return; \
    ulong row = i / cols, col = i % cols; \
    WORD total = 0; \
    for (ulong k = 0; k < inner; k++) { \
        WORD product = MULTIPLY(left[row * inner + k], right[k * cols + col]); \
        total = ADD(total, product); \
    } \
    out[i] = total; \
}
MATRIX_KERNEL(osprey_matmul64, ulong, multiply64, add64)
MATRIX_KERNEL(osprey_matmul32, float, multiply32, add32)
#undef MATRIX_KERNEL

// [LLM-DELTA-RULE] Qwen's head width: a thread holds its whole state column in
// registers across the steps and writes it once at the end, instead of reading
// it twice and writing it once from device memory every token. The arithmetic
// is the general loop's below, in the same order, so the bytes are the same.
#define DELTA_DIM 128
static float delta_recall(GPU_PRIVATE const float *col, GPU_GLOBAL const float *k, float fade) {
    float recalled = 0.0f;
    for (uint i = 0; i < DELTA_DIM; i++) {
        float kept = col[i] * fade;
        float product = kept * k[i];
        recalled = recalled + product;
    }
    return recalled;
}

static float delta_write(GPU_PRIVATE float *col, GPU_GLOBAL const float *k, GPU_GLOBAL const float *q, float fade,
                         float delta) {
    float read = 0.0f;
    for (uint i = 0; i < DELTA_DIM; i++) {
        float kept = col[i] * fade;
        float update = k[i] * delta;
        float next = kept + update;
        col[i] = next;
        float product = next * q[i];
        read = read + product;
    }
    return read;
}

static void delta_held(GPU_GLOBAL const float *state, GPU_GLOBAL const float *queries, GPU_GLOBAL const float *keys,
                       GPU_GLOBAL const float *values, GPU_GLOBAL const float *beta, GPU_GLOBAL const float *decay,
                       GPU_GLOBAL float *out, uint heads, uint steps, uint t) {
    uint h = t / DELTA_DIM, v = t % DELTA_DIM, plane = h * DELTA_DIM * DELTA_DIM, cells = heads * DELTA_DIM;
    float col[DELTA_DIM];
    for (uint i = 0; i < DELTA_DIM; i++) col[i] = state[plane + i * DELTA_DIM + v];
    for (uint s = 0; s < steps; s++) {
        GPU_GLOBAL const float *k = keys + s * cells + h * DELTA_DIM, *q = queries + s * cells + h * DELTA_DIM;
        float fade = decay[s * heads + h];
        float delta = (values[s * cells + t] - delta_recall(col, k, fade)) * beta[s * heads + h];
        out[heads * DELTA_DIM * DELTA_DIM + s * cells + t] = delta_write(col, k, q, fade, delta);
    }
    for (uint i = 0; i < DELTA_DIM; i++) out[plane + i * DELTA_DIM + v] = col[i];
}

// [LLM-DELTA-RULE] `steps` tokens of the recurrent gated delta rule, fused into
// one kernel ([LLM-PREFILL]): thread t is value element v = t % dim of head
// h = t / dim and owns column v of the [heads, dim, dim] state outright, so it
// steps through the tokens with no other thread to wait for. Each step it decays
// its column, recalls through that token's keys, writes the updated column and
// reads it out through that token's queries. `out` holds the final state then
// the steps * heads * dim outputs in token order, and every product is rounded
// before its add, as the host oracle in gpu_host.c does.
kernel void osprey_delta_rule(GPU_GLOBAL const float *state GPU_BUFFER(0), GPU_GLOBAL const float *queries GPU_BUFFER(1),
                              GPU_GLOBAL const float *keys GPU_BUFFER(2), GPU_GLOBAL const float *values GPU_BUFFER(3),
                              GPU_GLOBAL const float *beta GPU_BUFFER(4), GPU_GLOBAL const float *decay GPU_BUFFER(5),
                              GPU_GLOBAL float *out GPU_BUFFER(6), GPU_PARAM heads GPU_BUFFER(7),
                              GPU_PARAM dim GPU_BUFFER(8), GPU_PARAM steps GPU_BUFFER(9) GPU_THREAD) {
    uint t = (uint)GPU_INDEX, d = (uint)dim, cells = (uint)(heads * dim);
    if ((ulong)t >= heads * dim) return;
    uint h = t / d, v = t % d, plane = h * d * d;
    if (d == DELTA_DIM) {
        delta_held(state, queries, keys, values, beta, decay, out, (uint)heads, (uint)steps, t);
        return;
    }
    GPU_GLOBAL const float *column = state;
    for (uint s = 0; s < (uint)steps; s++) {
        GPU_GLOBAL const float *q = queries + s * cells, *k = keys + s * cells;
        float fade = decay[s * (uint)heads + h], recalled = 0.0f;
        for (uint i = 0; i < d; i++) {
            float kept = column[plane + i * d + v] * fade;
            float product = kept * k[h * d + i];
            recalled = recalled + product;
        }
        float delta = (values[s * cells + t] - recalled) * beta[s * (uint)heads + h], read = 0.0f;
        for (uint i = 0; i < d; i++) {
            float kept = column[plane + i * d + v] * fade;
            float update = k[h * d + i] * delta;
            float next = kept + update;
            out[plane + i * d + v] = next;
            float product = next * q[h * d + i];
            read = read + product;
        }
        out[(uint)(heads * dim * dim) + s * cells + t] = read;
        column = out;
    }
}

// [LLM-SIGMOID] The logistic function of every element, on the target's native
// binary32 exp and division: an activation runs thousands of them per token, far
// too many for the shared wider exp that `gpu32_exp` rounds from. The host runs
// the same formula on its own exp, so results agree within exp's ulps, not bit
// for bit.
kernel void osprey_sigmoid(GPU_GLOBAL const float *x GPU_BUFFER(0), GPU_GLOBAL float *out GPU_BUFFER(1),
                           GPU_PARAM count GPU_BUFFER(2) GPU_THREAD) {
    ulong i = GPU_INDEX;
    if (i >= count) return;
#if defined(__METAL_VERSION__) || defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
    out[i] = 1.0f / (1.0f + exp(-x[i]));
#else
    out[i] = 1.0f / (1.0f + expf(-x[i]));
#endif
}
