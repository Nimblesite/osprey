// effects_coro_inline.h - Abort-only regions run on their caller's thread.
//
// Included once, by effects_coro.c. A region none of whose arms resumes (every `try`) never
// needs its body suspended: an operation into it ends the body. So the body runs here, on
// the thread that entered the region, inside a jump target. A perform posts its mailbox
// and jumps back, and the host dispatches it as it would a suspended thread's. The body
// keeps its caller's thread identity, which thread-affine C libraries require, and costs
// no thread [EFFECTS-INLINE-ABORT].
//
// Every inline body this thread has entered and not left forms a chain, innermost first.
// A jump leaves every body from the innermost to its target: each releases its owner slots
// on the stack being dropped and keeps its finalizers until its region ends, so they run
// after the arm, in the order an abandoned continuation thread runs them.
//
// A control operation never crosses `spawn` [ERR-FIBER], but a resuming region nested in
// an inline body runs its body on its own thread, and an operation there can reach this
// region. That thread posts its mailbox as pending and ends; the owner thread, woken by
// the abandonment, jumps from there.

#if defined(_WIN32)
// Windows' longjmp unwinds through SEH tables that compiled Osprey frames need not carry.
typedef void *JumpTarget[5];
#define JUMP_SET(target) __builtin_setjmp(target)
#define JUMP_TO(target) __builtin_longjmp(target, 1)
#else
typedef jmp_buf JumpTarget;
#define JUMP_SET(target) _setjmp(target)
#define JUMP_TO(target) _longjmp(target, 1)
#endif

typedef struct InlineRegion {
    JumpTarget jump;
    pthread_t owner;
    OspEffectContext *caller; // the stacks the body's thread had on entry
    OspEffectContext *body;   // a jumped-out body's stacks, finalized when the region ends
    void *builders;           // the newest list builder older than the body
    OpMailbox *mail;          // the newest mailbox this thread held before the body
    OpMailbox *pending;       // an operation another thread performed into the region
    OspreyCoro *parent;       // the next older inline body on this thread
} InlineRegion;

static __thread OspreyCoro *inline_top = NULL;

// Retires the mailboxes this thread's dispatchers took since `mark` was the newest.
static void held_mail_retire_to(OpMailbox *mark) {
    while (held_mail != NULL && held_mail != mark) {
        OpMailbox *mail = held_mail;
        held_mail = mail->held_next;
        mailbox_free(mail);
    }
}

void __osprey_coro_start_inline(void *raw, int64_t (*body)(void *), void *body_env,
                                HandlerSnapshot *snapshot) {
    OspreyCoro *coro = (OspreyCoro *)raw;
    if (coro == NULL || body == NULL) {
        fprintf(stderr, "FATAL: Invalid effect continuation start\n");
        abort();
    }
    InlineRegion *region = (InlineRegion *)checked_malloc(sizeof(InlineRegion), "inline region");
    region->owner = pthread_self();
    region->body = NULL;
    region->builders = osprey_list_builders_mark();
    region->mail = held_mail;
    region->pending = NULL;
    region->parent = inline_top;
    coro->inline_region = region;
    coro->started = true;
    coro->joined = true;
    region->caller = __osprey_context_enter(snapshot);
    inline_top = coro;
    if (JUMP_SET(region->jump) != 0) {
        return; // a perform left the body: `coro` holds its mailbox, suspended
    }
    int64_t result = body(body_env);
    inline_top = region->parent;
    __osprey_context_leave(region->caller);
    region->caller = NULL;
    coro->result = result;
    coro->abandoned = false;
    coro->done = true;
}

// Is `coro` an inline body this thread is inside?
static bool inline_entered(const OspreyCoro *coro) {
    for (const OspreyCoro *at = inline_top; at != NULL; at = at->inline_region->parent) {
        if (at == coro) {
            return true;
        }
    }
    return false;
}

// Leaves every inline body from the innermost to `target`, posts `mail` on `target`, and
// jumps to its region's start.
static void inline_jump(OspreyCoro *target, OpMailbox *mail) {
    for (;;) {
        OspreyCoro *coro = inline_top;
        InlineRegion *region = coro->inline_region;
        region->body = __osprey_context_detach(region->caller);
        region->caller = NULL;
        inline_top = region->parent;
        if (coro == target) {
            break;
        }
    }
    InlineRegion *region = target->inline_region;
    osprey_list_builders_discard_to(region->builders);
    held_mail_retire_to(region->mail);
    target->mail = mail;
    target->suspended = true;
    JUMP_TO(region->jump);
}

// An operation performed into an inline region: from its body's own thread it jumps;
// from a nested resuming region's body thread it is posted and that thread ends.
static void inline_suspend(OspreyCoro *coro, OpMailbox *mail) {
    InlineRegion *region = coro->inline_region;
    if (pthread_equal(region->owner, pthread_self())) {
        // Quarantine: only an entered body can reach the region's handlers.
        if (!inline_entered(coro)) {
            fprintf(stderr, "FATAL: an operation reached a region whose body already ended\n");
            abort();
        }
        inline_jump(coro, mail);
    }
    pthread_mutex_lock(&coro->lock);
    OpMailbox *posted = region->pending == NULL ? mail : NULL;
    if (posted != NULL) {
        region->pending = mail;
    }
    pthread_mutex_unlock(&coro->lock);
    mailbox_free(posted == NULL ? mail : NULL); // a later operation loses to the first
    abandon_body();
}

// The inline region on this thread that another thread posted an operation into.
static OspreyCoro *inline_posted(void) {
    for (OspreyCoro *at = inline_top; at != NULL; at = at->inline_region->parent) {
        pthread_mutex_lock(&at->lock);
        bool posted = at->inline_region->pending != NULL;
        pthread_mutex_unlock(&at->lock);
        if (posted) {
            return at;
        }
    }
    return NULL;
}

// This thread is being abandoned. A pending operation jumps to its region; otherwise every
// inline body on this thread is left, its finalizers run, before the thread ends.
static void inline_abandon(void) {
    OspreyCoro *posted = inline_posted();
    if (posted != NULL) {
        OpMailbox *mail = posted->inline_region->pending;
        posted->inline_region->pending = NULL;
        inline_jump(posted, mail);
    }
    while (inline_top != NULL) {
        InlineRegion *region = inline_top->inline_region;
        region->body = __osprey_context_detach(region->caller);
        region->caller = NULL;
        inline_top = region->parent;
        __osprey_context_abandon(region->body);
        region->body = NULL;
    }
}

// The region ends without the body returning: its detached finalizers run now.
static void inline_end(OspreyCoro *coro) {
    InlineRegion *region = coro->inline_region;
    if (region->body != NULL) {
        OspEffectContext *body = region->body;
        region->body = NULL;
        __osprey_context_abandon(body);
    }
    coro->done = true;
}

static void inline_free(OspreyCoro *coro) {
    if (!coro->done) {
        inline_end(coro);
    }
    mailbox_free(coro->inline_region->pending);
    free(coro->inline_region);
    coro->inline_region = NULL;
}
