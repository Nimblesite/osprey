// The words the generated fault rules are written in, where the shader language
// has no <stdint.h> of its own [MATH-CODE-C]. Embedded just before them.
#if defined(__METAL_VERSION__) || defined(__OPENCL_VERSION__) || defined(__OPENCL_C_VERSION__)
#define int64_t long
#define uint64_t ulong
#define INT64_C(value) value##L
#define UINT64_C(value) value##UL
#ifndef INT64_MIN
#define INT64_MIN (-INT64_C(9223372036854775807) - 1)
#endif
#endif
#define OSP_GPU_FAULT_RULE static inline
