// Shared evidence-passing abort context ABI for `try` (sealed Arith),
// user `control abort -> never` handlers, and sealed fiber deadline aborts.
// Implements [ERR-MODEL-SEVEN], [MULTI-COST], and [ERR-DEADLINE].
//
// Storage:
//   - Native (GC, ARC, ownership): stack-allocated in `main`, fiber wrappers,
//     and FFI C-entry thunks; passed as leading `i8* %__ctx` to closures
//     `(ctx, env, args)` and to direct functions whose row can abort or diverge.
//     GC scans stack slots conservatively; ARC/ownership release via `drop_fn`.
//   - wasm32: one module global `@__osprey_abort_ctx` (single-threaded).
//
// Unwind contract:
//   - `target == OSP_ABORT_NONE (0)` on the normal path: one `icmp ne i64, 0`.
//   - `target == OSP_ABORT_DEADLINE (1)` is the sealed fiber deadline abort.
//     Region target IDs are aligned stack addresses (`>= 8`), so `try` and user
//     handlers never catch `OSP_ABORT_DEADLINE`; they run their `finally` (with
//     `ctx` saved/cleared/restored around cleanup), release locals via normal
//     epilogues, and propagate `target == 1` to the timed-fiber entry wrapper.
//   - `target >= 8` identifies an active `try` or user `control abort` region.
//     The matching handler clears `target = 0`, takes `payload` (clearing
//     `payload = 0, drop_fn = NULL`), and runs its arm inline in its own frame.
#ifndef OSPREY_ABORT_CTX_H
#define OSPREY_ABORT_CTX_H

#include <stdint.h>

#define OSP_ABORT_NONE UINT64_C(0)
#define OSP_ABORT_DEADLINE UINT64_C(1)

// ArithKind values stored in `op` for cross-call `try` aborts.
#define OSP_ARITH_KIND_OVERFLOW INT64_C(0)
#define OSP_ARITH_KIND_DIVIDE_BY_ZERO INT64_C(1)
#define OSP_ARITH_KIND_REMAINDER_BY_ZERO INT64_C(2)

// LLVM struct layout: { i64, i64, i64, void (i64)*, i64 } (40 bytes, align 8)
typedef struct OspAbortCtx {
  uint64_t target;          // offset 0:  0=normal, 1=deadline, >=8=region stack addr
  int64_t op;               // offset 8:  arm index or ArithKind (0/1/2)
  int64_t payload;          // offset 16: scalar/ptr payload or boxed multi-arg record
  void (*drop_fn)(int64_t); // offset 24: ARC/ownership cleanup for unconsumed payload
  uint64_t arith_target;    // offset 32: innermost active `try` region stack addr
} OspAbortCtx;

#endif
