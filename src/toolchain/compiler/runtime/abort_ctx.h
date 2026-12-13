// Evidence-passing abort context [ERR-MODEL-SEVEN] [MULTI-COST-ABORT].
// Native code allocates one OspAbortCtx on the stack of main(), each fiber
// entry wrapper, and each C-callback thunk, threading `i8* %__ctx` through
// abort-capable functions and uniform `(ctx, env, args)` closures. Wasm32 uses
// one module-internal `@__osprey_abort_ctx` of the same layout. LLVM wasm32
// stores the pending target separately in `@__osprey_abort_target`.
//
// Keep field order and types in exact lockstep with
// `src/toolchain/crates/osprey-codegen/src/effects/abort_ctx.rs`.
#ifndef OSPREY_ABORT_CTX_H
#define OSPREY_ABORT_CTX_H

#include <stdint.h>

#define OSP_ABORT_NONE         0ULL
#define OSP_ABORT_DEADLINE     1ULL
#define OSP_ABORT_ARITH_TAG    2ULL
#define OSP_ABORT_HANDLER_BASE 3ULL

#define OSP_ARITH_KIND_OVERFLOW           0LL
#define OSP_ARITH_KIND_DIVIDE_BY_ZERO     1LL
#define OSP_ARITH_KIND_REMAINDER_BY_ZERO  2LL

typedef void (*OspAbortDropFn)(void *);

// Stack-allocated linked list node for user `control abort` handlers and
// `mask` sentinels (`activation_id == 0`). Matches LLVM
// `{ i8*, i32, i32, i64, i64 }`.
typedef struct OspAbortHandler {
    struct OspAbortHandler *prev;
    int32_t op_id;
    int32_t arm_idx;
    int64_t instance;
    uint64_t activation_id;
} OspAbortHandler;

// Matches LLVM `{ i64, i64, i64, i64, i64, void (i8*)*, i8* }`.
typedef struct OspAbortCtx {
    uint64_t target;         // 0 = normal; 1 = deadline; 2 = ArithTag sentinel; >= 3 = handler id
    uint64_t next_id;        // monotonic activation counter (0 -> starts at 3)
    uint64_t arith_target;   // 0 = unhandled Arith; 2 = ArithTag bridge; >= 3 = innermost `try` id
    int64_t op;              // ArithKind tag (0..2) or user abort arm index
    int64_t payload;         // boxed scalar or owned pointer/tuple (`ptrtoint`)
    OspAbortDropFn drop_fn;  // NULL for scalar/GC/immortal; release/free for managed
    OspAbortHandler *handlers;
} OspAbortCtx;

#endif // OSPREY_ABORT_CTX_H
