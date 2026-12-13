// effects_context.h - A body's effect stacks, swapped on the current thread.
//
// Included once, at the end of effects_runtime.c, which owns this thread's handler,
// finalizer and owner stacks. A body that runs on its caller's thread (a fiber on its
// awaiter's thread, an abort-only region inline) gets the stacks a continuation thread
// would have: the snapshot's handlers and empty finalizer and owner stacks. The caller's
// come back however the body ends [EFFECTS-FIBER-PERFORM] [EFFECTS-INLINE-ABORT].

struct OspEffectContext {
    HandlerStack *handlers;
    FinalizerStack finalizers;
    OspOwnerFrame *owners;
};

// Moves this thread's stacks into a fresh context, leaving it with empty ones.
static OspEffectContext *context_take(void) {
    OspEffectContext *saved = malloc(sizeof *saved);
    if (saved == NULL) {
        fprintf(stderr, "FATAL: Failed to allocate an effect context\n");
        abort();
    }
    saved->handlers = g_handler_stack;
    saved->finalizers = g_finalizers;
    saved->owners = g_owner_frames;
    g_handler_stack = NULL;
    g_finalizers = (FinalizerStack){0};
    g_owner_frames = NULL;
    return saved;
}

// Installs `saved` as this thread's stacks and frees the context that carried them.
static void context_put(OspEffectContext *saved) {
    g_handler_stack = saved->handlers;
    g_finalizers = saved->finalizers;
    g_owner_frames = saved->owners;
    free(saved);
}

OspEffectContext *__osprey_context_enter(HandlerSnapshot *snap) {
    OspEffectContext *caller = context_take();
    __osprey_handler_restore(snap);
    return caller;
}

// The body returned: its stacks are spent.
void __osprey_context_leave(OspEffectContext *caller) {
    __osprey_handler_stack_cleanup();
    context_put(caller);
}

// The body is being left by a jump: its owner slots live on the stack about to be dropped,
// so they are released now; its handlers and finalizers wait in the returned context.
OspEffectContext *__osprey_context_detach(OspEffectContext *caller) {
    __osprey_owner_frames_unwind();
    OspEffectContext *body = context_take();
    context_put(caller);
    return body;
}

// A detached body's pending finalizers run, inner to outer, under its own handlers.
void __osprey_context_abandon(OspEffectContext *body) {
    OspEffectContext *caller = context_take();
    context_put(body);
    __osprey_finalizer_unwind();
    __osprey_handler_stack_cleanup();
    context_put(caller);
}

int64_t __osprey_handler_run_snapshot(HandlerSnapshot *snap, int64_t (*body)(void *), void *env) {
    OspEffectContext *caller = __osprey_context_enter(snap);
    int64_t result = body(env);
    __osprey_context_leave(caller);
    return result;
}
