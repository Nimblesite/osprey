// effects_coro.c - Thread-as-continuation for resumable algebraic effects.
//
// A handler arm's `resume` needs the handled computation to be suspendable, so
// that computation runs on its own pthread and control ping-pongs across a
// condvar: the body thread blocks inside a `perform`, the host thread runs the
// matching arm, and `resume` hands a value back and unblocks the body.
//
// wasm32-wasip1 has no usable pthreads, so this whole unit is excluded from the
// wasm archive. The target capability check rejects dynamic resumption before
// code generation rather than letting a program fail at link time.
// [WASM-TARGET-EFFECTS]

#include <stdio.h>
#include <stdlib.h>
#include <stdbool.h>
#include <stdint.h>
#include <pthread.h>

#include "abort_ctx.h"
#include "collection_runtime.h"
#include "effects_runtime.h"
#include "memory_hooks.h"
#include "memory_refused.h"
#include "osprey_thread.h"
#include "profiler_runtime.h"
#include "effects_scanned.h"
#include "memory_parked_wait.h"
#include "effects_coro_mailbox.h"

#include <setjmp.h>

// Hand the baton over and sleep [MEM-EFFECT-BATON].
static void baton_wait(pthread_cond_t *cond, pthread_mutex_t *lock) {
    (void)osp_parked_wait(cond, lock, NULL);
}

typedef struct OspreyCoro {
    pthread_mutex_t lock;
    pthread_cond_t cond;
    pthread_t thread;
    bool started;
    bool joined;
    bool suspended;
    bool done;
    bool abandoned;
    bool abort;
    // One perform occupies the mailbox/resume_value channel at a time
    // [EFFECTS-FIBER-PERFORM]. Concurrent performers (fibers spawned inside
    // the handled body) queue on this flag instead of overwriting each
    // other's arguments and stealing each other's resume value.
    bool in_flight;
    // The current suspension's payload, owned until a dispatcher takes it.
    OpMailbox *mail;
    const void *resume_owner;
    int64_t resume_value;
    bool tail_resume;
    int64_t result;
    void *region_env;
    // Host thread's evidence-passing abort context, so `abandon_body` preserves
    // an in-flight outer abort across cleanup and forwards any new abort back
    // to the host thread instead of swallowing it on `pthread_exit`
    // [EFFECTS-FINALLY-TOTAL].
    OspAbortCtx *abort_ctx;
} OspreyCoro;

typedef struct CoroStartArgs {
    OspreyCoro *coro;
    int64_t (*body)(void *);
    void *body_env;
    HandlerSnapshot *snapshot;
    const void *logical_owner;
} CoroStartArgs;

typedef struct {
    OspAbortCtx *ctx;
    uint64_t target;
    int64_t op;
    int64_t payload;
    OspAbortDropFn drop_fn;
} SavedAbort;

static __thread OspAbortCtx *g_coro_abort_ctx = NULL;
static __thread SavedAbort g_abandon_saved = {NULL, 0, 0, 0, NULL};

static void abandon_body(void);

// Hide a pending outer abort while finalizers run during abandonment, so
// local `try` or helpers inside `finally` see a clean context (`target == 0`).
static void abandon_save_pending(void) {
    OspAbortCtx *ctx = g_coro_abort_ctx;
    if (ctx != NULL && ctx->target != OSP_ABORT_NONE &&
        g_abandon_saved.target == OSP_ABORT_NONE) {
        g_abandon_saved.ctx = ctx;
        g_abandon_saved.target = ctx->target;
        g_abandon_saved.op = ctx->op;
        g_abandon_saved.payload = ctx->payload;
        g_abandon_saved.drop_fn = ctx->drop_fn;
        ctx->target = OSP_ABORT_NONE;
        ctx->drop_fn = NULL;
    }
}

// Restore the saved outer abort if cleanup completed normally; if cleanup
// raised a new abort, release the superseded outer payload and keep the new
// abort in `ctx` so the host thread observes it after join.
static void abandon_restore_saved(void) {
    SavedAbort saved = g_abandon_saved;
    g_abandon_saved = (SavedAbort){NULL, 0, 0, 0, NULL};
    if (saved.ctx == NULL || saved.target == OSP_ABORT_NONE) {
        return;
    }
    if (saved.ctx->target == OSP_ABORT_NONE) {
        saved.ctx->target = saved.target;
        saved.ctx->op = saved.op;
        saved.ctx->payload = saved.payload;
        saved.ctx->drop_fn = saved.drop_fn;
    } else if (saved.drop_fn != NULL) {
        saved.drop_fn((void *)(uintptr_t)saved.payload);
    }
}

// A body that ended abandoned takes this thread down with it. The region's
// guard finalizer, registered before the body started, frees `coro` during the
// unwind; freeing it here as well was a double free whenever an outer handler
// dropped a continuation an inner arm had resumed. [MULTI-COST-ABORT]
static void finish_wait(OspreyCoro *coro) {
    bool abandoned = coro->abandoned && coro->done;
    pthread_mutex_unlock(&coro->lock);
    if (abandoned) {
        abandon_body();
    }
}

void *__osprey_coro_new(void *env) {
    OspreyCoro *coro = (OspreyCoro *)checked_malloc(sizeof(OspreyCoro), "effect continuation");
    *coro = (OspreyCoro){0};
    pthread_mutex_init(&coro->lock, NULL);
    pthread_cond_init(&coro->cond, NULL);
    coro->abandoned = true;
    coro->region_env = env;
    return coro;
}

void __osprey_coro_set_abort_ctx(void *raw, void *ctx) {
    if (raw != NULL) ((OspreyCoro *)raw)->abort_ctx = (OspAbortCtx *)ctx;
}

static void coro_thread_cleanup(void *raw) {
    CoroStartArgs *args = raw;
    abandon_restore_saved();
    g_coro_abort_ctx = NULL;
    __osprey_handler_stack_cleanup();
    __osprey_handler_snapshot_free(args->snapshot);
    // Before `done` wakes the host: an exiting stack must never block a collection.
    osp_mem_baton_thread_exit();
    osp_prof_thread_unregister();
    // Implements [EFFECTS-FINALIZATION]: abandonment must wake a nested
    // continuation's waiter so the same unwind reaches every ancestor.
    pthread_mutex_lock(&args->coro->lock);
    args->coro->done = true;
    args->coro->suspended = false;
    pthread_cond_broadcast(&args->coro->cond);
    pthread_mutex_unlock(&args->coro->lock);
    free(raw);
}

static void *__osprey_coro_thread(void *raw) {
    CoroStartArgs *args = (CoroStartArgs *)raw;
    OspreyCoro *coro = args->coro;
    int64_t result;
    g_coro_abort_ctx = coro->abort_ctx;
    (void)osp_effect_turn_swap(args->logical_owner);
    // Abandonment exits from inside suspend, bypassing the normal body return.
    // Release its saved handler tails and startup state on both exit paths.
    pthread_cleanup_push(coro_thread_cleanup, args);
    // Effect continuations run on their own pthread; register so profiler
    // samples attribute to them distinctly [PROF-COLLECT-REGISTRY].
    osp_prof_thread_register(-1, "effect");
    osp_mem_baton_thread_enter();
    if (args->snapshot != NULL) {
        __osprey_handler_restore(args->snapshot);
        args->snapshot = NULL;
    }
    result = args->body(args->body_env);
    pthread_mutex_lock(&coro->lock);
    coro->result = result;
    coro->abandoned = false;
    pthread_mutex_unlock(&coro->lock);
    pthread_cleanup_pop(1);
    return NULL;
}

void __osprey_coro_start(void *raw, int64_t (*body)(void *), void *body_env,
                         HandlerSnapshot *snapshot) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL || body == NULL) {
        fprintf(stderr, "FATAL: Invalid effect continuation start\n");
        osp_invariant_stop();
    }
    CoroStartArgs *args =
        (CoroStartArgs *)checked_malloc(sizeof(CoroStartArgs), "effect continuation start args");
    args->coro = coro;
    args->body = body;
    args->body_env = body_env;
    args->snapshot = snapshot;
    args->logical_owner = osp_effect_turn_current();

    // The body thread allocates and releases on the shared value heap while the
    // host thread runs handler arms on it, so the memory backend must leave its
    // single-threaded lock-free fast path BEFORE the second thread can exist —
    // pthread_create is the happens-before barrier. Without this every
    // resumable effect raced ARC's refcounts. [MEM-BACKENDS]
    osp_mem_notify_multithreaded();
    osp_mem_baton_prepare();

    if (osp_thread_start(&coro->thread, __osprey_coro_thread, args, false) != 0) {
        __osprey_handler_snapshot_free(args->snapshot);
        free(args);
        fprintf(stderr, "FATAL: Failed to start effect continuation thread\n");
        osp_memory_refusal_stop();
    }
    pthread_mutex_lock(&coro->lock);
    coro->started = true;
    while (!coro->suspended && !coro->done) {
        baton_wait(&coro->cond, &coro->lock);
    }
    finish_wait(coro);
}

// The dropped continuation still owns its activations: finalize them inner to
// outer on this body thread, then end it. Any outer abort in flight is hidden
// during cleanup and restored afterwards, and any new abort raised during
// cleanup stays live in `ctx` for the host thread after join.
// Implements [MULTI-COST-ABORT], [EFFECTS-FINALIZATION], [EFFECTS-FINALLY-TOTAL].
static void abandon_body(void) {
    abandon_save_pending();
    __osprey_finalizer_unwind();
    __osprey_owner_frames_unwind();
    held_mail_retire_all();
    abandon_restore_saved();
    __osprey_handler_stack_cleanup();
    pthread_exit(NULL);
}

int64_t __osprey_coro_suspend(void *raw, int64_t op_id, const int64_t *args, const uint8_t *kinds,
                              int64_t arg_count) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) {
        // Same rule as the aborted path below: the operands arrived at +1 for a
        // mailbox, and without a continuation there is nothing to build one.
        release_operands(args, kinds, arg_count);
        return 0;
    }
    pthread_mutex_lock(&coro->lock);
    // Claim the channel [EFFECTS-FIBER-PERFORM]: a second concurrent perform
    // (e.g. from a sibling fiber) must wait its turn, or it would overwrite
    // this perform's arguments and both would consume the same resume value —
    // nondeterministic wrong answers with exit 0. The drive loop re-enters on
    // re-suspension, so a queued perform is dispatched as soon as the current
    // one's resume value is consumed.
    while (coro->in_flight && !coro->abort) {
        baton_wait(&coro->cond, &coro->lock);
    }
    if (coro->abort) {
        pthread_mutex_unlock(&coro->lock);
        // Killed while queued behind another perform: no mailbox was built, so
        // nothing downstream will ever release these operands. Done outside the
        // lock — the memory backend must not be entered holding it.
        release_operands(args, kinds, arg_count);
        abandon_body();
    }
    coro->in_flight = true;
    coro->mail = mailbox_new(op_id, args, kinds, arg_count);
    coro->suspended = true;
    pthread_cond_broadcast(&coro->cond);
    while (coro->suspended && !coro->abort) {
        baton_wait(&coro->cond, &coro->lock);
    }
    if (coro->abort) {
        pthread_mutex_unlock(&coro->lock);
        // The handoff already happened here, so the operands are NOT this
        // thread's to release: either the dispatcher took the mailbox and
        // retires it with __osprey_coro_mail_free, or it is still in
        // `coro->mail` and __osprey_coro_free retires it. Releasing again would
        // be a double free, not a leak fix.
        abandon_body();
    }
    int64_t resume_value = coro->resume_value;
    coro->resume_value = 0;
    if (coro->resume_owner != NULL) (void)osp_effect_turn_swap(coro->resume_owner);
    coro->resume_owner = NULL;
    coro->in_flight = false;
    pthread_cond_broadcast(&coro->cond);
    pthread_mutex_unlock(&coro->lock);
    return resume_value;
}

// Hand the current suspension's mailbox to the dispatcher, which owns it from
// here and must retire it with __osprey_coro_mail_free. Clearing the slot is
// what lets an arm resume and have the body perform again: the nested
// suspension installs a fresh mailbox instead of overwriting one still in use.
void *__osprey_coro_take_args(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) {
        return NULL;
    }
    pthread_mutex_lock(&coro->lock);
    OpMailbox *mail = coro->mail;
    coro->mail = NULL;
    pthread_mutex_unlock(&coro->lock);
    if (mail != NULL) {
        hold_mailbox(mail);
    }
    return mail;
}

int64_t __osprey_coro_mail_op(void *raw) {
    // Dispatching with no mailbox would select an arm from an invented
    // operation id and silently run the wrong handler. There is no correct
    // value to return. [EFFECTS-OPERATION-MAILBOX]
    if (raw == NULL) {
        fprintf(stderr, "FATAL: effect dispatch with no operation mailbox\n");
        osp_invariant_stop();
    }
    return ((OpMailbox *)raw)->op_id;
}

int64_t __osprey_coro_mail_arg(void *raw, int64_t index) {
    OpMailbox *mail = (OpMailbox *)raw;
    // Answering an out-of-range slot with 0 is precisely the corruption this
    // mailbox replaced. A dispatcher only ever reads indices below the arity
    // its own signature declared, so reaching here is a compiler bug and the
    // only honest response is to stop. [EFFECTS-OPERATION-MAILBOX]
    if (mail == NULL || index < 0 || index >= mail->count) {
        fprintf(stderr, "FATAL: effect operation argument %lld is outside the %lld sent\n",
                (long long)index, (long long)(mail == NULL ? 0 : mail->count));
        osp_invariant_stop();
    }
    return mail->words[index];
}

int __osprey_coro_mail_turn_enter(void *raw, OspTurnBudget remaining) {
    OpMailbox *mail = raw;
    return osp_effect_turn_enter(&mail->turn, remaining);
}

// Retire a mailbox a dispatcher took, dropping it from this thread's holdings.
void __osprey_coro_mail_free(void *raw) {
    OpMailbox *mail = (OpMailbox *)raw;
    OpMailbox **link = &held_mail;
    while (*link != NULL && *link != mail) {
        link = &(*link)->held_next;
    }
    if (*link == mail && mail != NULL) {
        *link = mail->held_next;
    }
    mailbox_free(mail);
}

int64_t __osprey_coro_resume(void *raw, int64_t value) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) {
        return 0;
    }
    pthread_mutex_lock(&coro->lock);
    // Multi-shot rejection [EFFECTS-RESUME]: the thread-as-continuation model is
    // single-shot — a consumed (completed) pthread stack cannot be re-run. A
    // second `resume` on an already-finished continuation would silently return
    // the stale first result (a wrong answer with exit 0), so reject it loudly
    // instead. Legitimate re-entry (the body performed again) leaves the coro
    // suspended, not done, and never reaches this guard.
    if (coro->done) {
        pthread_mutex_unlock(&coro->lock);
        fprintf(stderr,
                "fatal: continuation already resumed "
                "(multi-shot resume is not supported)\n");
        osp_invariant_stop();
    }
    // The driver waits here while the body runs under the same logical turn.
    coro->resume_owner = osp_effect_turn_current();
    coro->resume_value = value;
    coro->suspended = false;
    pthread_cond_broadcast(&coro->cond);
    while (!coro->suspended && !coro->done) {
        baton_wait(&coro->cond, &coro->lock);
    }
    int64_t result = coro->done ? coro->result : 0;
    finish_wait(coro);
    return result;
}

// Defer tail `resume` for O(1) `musttail` drive (#812) only when `mail_free` is
// a no-op on `[SERIAL-TURN]` state (no mailbox turn or foreign borrowed owner).
int64_t __osprey_coro_mark_tail_resume(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) return 0;
    if (held_mail != NULL &&
        (held_mail->turn.owner != NULL ||
         (held_mail->borrowed && held_mail->previous_owner != held_mail->logical_owner))) return 0;
    coro->tail_resume = true;
    return 1;
}

int64_t __osprey_coro_take_tail_resume(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL || !coro->tail_resume) return 0;
    coro->tail_resume = false;
    return 1;
}

int64_t __osprey_coro_done(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) return 1;
    pthread_mutex_lock(&coro->lock);
    int64_t done = coro->done ? 1 : 0;
    pthread_mutex_unlock(&coro->lock);
    return done;
}

int64_t __osprey_coro_result(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) return 0;
    pthread_mutex_lock(&coro->lock);
    int64_t result = coro->result;
    pthread_mutex_unlock(&coro->lock);
    return result;
}

void __osprey_coro_abort(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) {
        return;
    }
    pthread_mutex_lock(&coro->lock);
    if (!coro->done) {
        coro->abort = true;
        coro->suspended = false;
        pthread_cond_broadcast(&coro->cond);
    }
    pthread_mutex_unlock(&coro->lock);
    if (coro->started && !coro->joined) {
        pthread_join(coro->thread, NULL);
        coro->joined = true;
    }
    pthread_mutex_lock(&coro->lock);
    coro->done = true;
    pthread_mutex_unlock(&coro->lock);
}

void __osprey_coro_free(void *raw) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL) {
        return;
    }
    if (coro->started && !coro->joined) {
        if (!coro->done) {
            __osprey_coro_abort(coro);
        } else {
            pthread_join(coro->thread, NULL);
            coro->joined = true;
        }
    }
    // A suspension nobody dispatched — an aborted region, or an operation whose
    // id matched no arm — still holds its managed operands. Retire it here or
    // they outlive the program. [EFFECTS-OPERATION-MAILBOX]
    mailbox_free(coro->mail);
    coro->mail = NULL;
    coro->resume_value = 0;
    coro->tail_resume = false;
    pthread_cond_destroy(&coro->cond);
    pthread_mutex_destroy(&coro->lock);
    free(coro);
}

// A resuming region's own end: its continuation and the env its arms share.
typedef struct {
    void *coro;
    void *env;
} RegionEnd;

static void region_end(void *raw) {
    RegionEnd end = *(RegionEnd *)raw;
    free(raw);
    __osprey_coro_free(end.coro);
    osp_release(end.env);
}

// Registers the region's end as a finalizer, so it runs once whichever way the
// region ends: after its dispatcher answers, or while unwinding a thread an
// outer region abandons, as when an arm performs into that region and its
// handler drops the continuation (#470) [EFFECTS-FINALIZATION] [MULTI-COST-ABORT].
void __osprey_coro_region_guard(void *coro, void *env) {
    RegionEnd *end = (RegionEnd *)checked_malloc(sizeof(RegionEnd), "effect region end");
    end->coro = coro;
    end->env = env;
    __osprey_finalizer_push(region_end, end);
}
