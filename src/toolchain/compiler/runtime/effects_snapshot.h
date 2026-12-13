// Fiber handler-stack snapshots for copying inherited handlers across fiber
// boundaries and running snapshot-isolated workers ([EFFECTS-FIBER-PERFORM]).
// Included at the end of effects_runtime.c after HandlerStack and helpers.
#ifndef OSPREY_EFFECTS_SNAPSHOT_H
#define OSPREY_EFFECTS_SNAPSHOT_H

struct HandlerSnapshot {
    int count;
    HandlerEntry entries[];
};

void __osprey_handler_snapshot_free(HandlerSnapshot *snap) {
    if (!snap) return;
    for (int i = 0; i < snap->count; i++) {
        osp_mem_snapshot_drop(snap->entries[i].env);
    }
    free(snap);
}

// Copy the current thread's handler stack into *out (called in the parent before
// a spawn). An empty stack needs no copy: *out is NULL and restoring NULL keeps a
// fresh thread's empty stack. Returns non-zero bytes, with *out NULL, when the
// copy cannot be allocated, so a spawn is refused instead of starting without
// its handlers.
size_t __osprey_handler_try_snapshot(HandlerSnapshot **out) {
    ensure_handler_stack_initialized();
    int depth = g_handler_stack->top + 1;
    *out = NULL;
    if (depth == 0) return 0;
    size_t bytes = sizeof(HandlerSnapshot) + (size_t)depth * sizeof(HandlerEntry);
    HandlerSnapshot *snap = (HandlerSnapshot *)malloc(bytes);
    if (snap == NULL) return bytes;
    snap->count = depth;
    memcpy(snap->entries, g_handler_stack->stack, (size_t)depth * sizeof(HandlerEntry));
    for (int i = 0; i < depth; i++) {
        osp_mem_snapshot_hold(snap->entries[i].env);
    }
    *out = snap;
    return 0;
}

// The snapshot a compiled continuation owns. Quarantine: generated code has no
// refusal path here, so a failed copy stops the process like the coroutine start.
HandlerSnapshot *__osprey_handler_snapshot(void) {
    HandlerSnapshot *snap = NULL;
    if (__osprey_handler_try_snapshot(&snap) != 0) {
        fprintf(stderr, "FATAL: Failed to allocate handler snapshot\n");
        osp_memory_refusal_stop();
    }
    return snap;
}

// Restore a snapshot into the current thread's handler stack (called at fiber
// thread start). The installed stack owns the incoming snapshot and its
// environments. Evidence is rebuilt here so origin-thread slots never leak.
void __osprey_handler_restore(HandlerSnapshot *snap) {
    if (snap == NULL) return;
    ensure_handler_stack_initialized();
    int count = snap->count;
    if (reserve_entries(g_handler_stack, count)) {
        fprintf(stderr, "FATAL: Failed to grow the handler stack for a fiber snapshot\n");
        osp_memory_refusal_stop();
    }
    memcpy(g_handler_stack->stack, snap->entries, (size_t)count * sizeof(HandlerEntry));
    g_handler_stack->top = count - 1;
    clear_evidence(g_handler_stack);
    link_range(g_handler_stack, 0, count);
    HandlerSnapshot *previous = g_handler_stack->inherited;
    g_handler_stack->inherited = snap;
    __osprey_handler_snapshot_free(previous);
}

// [EFFECTS-FIBER-PERFORM] A worker can run on its awaiter's thread. In that
// case the saved activation, cleanup and owner stacks belong to the awaiter.
int64_t __osprey_handler_run_snapshot(HandlerSnapshot *snap, int64_t (*body)(void *), void *env) {
    HandlerStack *caller_handlers = g_handler_stack;
    FinalizerStack caller_finalizers = g_finalizers;
    OspOwnerFrame *caller_owners = g_owner_frames;
    g_handler_stack = NULL;
    g_finalizers = (FinalizerStack){0};
    g_owner_frames = NULL;
    __osprey_handler_restore(snap);
    int64_t result = body(env);
    __osprey_handler_stack_cleanup();
    g_handler_stack = caller_handlers;
    g_finalizers = caller_finalizers;
    g_owner_frames = caller_owners;
    return result;
}

#endif // OSPREY_EFFECTS_SNAPSHOT_H
