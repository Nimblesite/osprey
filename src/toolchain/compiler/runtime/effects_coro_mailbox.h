// Operation mailbox and per-thread held-mailbox tracking for effects_coro.c.
// Included once by effects_coro.c. Implements [EFFECTS-OPERATION-MAILBOX].
#ifndef OSPREY_EFFECTS_CORO_MAILBOX_H
#define OSPREY_EFFECTS_CORO_MAILBOX_H

// The payload of one in-flight `perform`, allocated per suspension and sized by
// the operation's REAL arity (#182). `kinds[i]` records whether `words[i]` is a
// managed pointer this mailbox OWNS or a bare scalar: retiring the mailbox
// releases exactly the managed slots (#185).
typedef struct OpMailbox {
    int64_t op_id;
    int64_t *words;
    uint8_t *kinds;
    int64_t count;
    struct OpMailbox *held_next; // the next older mailbox this thread holds
    const void *logical_owner;
    const void *previous_owner;
    OspEffectTurn turn;
    bool borrowed;
} OpMailbox;

// The mailboxes this thread's dispatchers have taken and not yet retired,
// newest first. An arm that performs into an outer region, as a rethrow or a
// `finally` does, never returns to its dispatcher when that region abandons,
// so the thread's exit retires them instead (#470).
static __thread OpMailbox *held_mail = NULL;

static void *checked_malloc(size_t size, const char *what) {
    void *p = malloc(size);
    if (p == NULL) {
        fprintf(stderr, "FATAL: Failed to allocate %s\n", what);
        osp_memory_refusal_stop();
    }
    return p;
}

// Take over the performer's +1 on every managed slot. `args`/`kinds` are the
// performer's stack arrays, valid only for this call, so the words are copied.
static OpMailbox *mailbox_new(int64_t op_id, const int64_t *args, const uint8_t *kinds,
                              int64_t count) {
    OpMailbox *mail = (OpMailbox *)checked_malloc(sizeof(OpMailbox), "effect operation mailbox");
    mail->op_id = op_id;
    mail->count = count > 0 ? count : 0;
    mail->words = NULL;
    mail->kinds = NULL;
    mail->held_next = NULL;
    mail->logical_owner = osp_effect_turn_current();
    mail->previous_owner = NULL;
    mail->turn = (OspEffectTurn){0};
    mail->borrowed = false;
    if (mail->count == 0) {
        return mail;
    }
    // A positive arity with no argument array can only come from a codegen bug.
    if (args == NULL || kinds == NULL) {
        fprintf(stderr, "FATAL: effect operation %lld declares %lld arguments but sent none\n",
                (long long)op_id, (long long)count);
        osp_invariant_stop();
    }
    mail->words = (int64_t *)checked_malloc((size_t)mail->count * sizeof(int64_t),
                                            "effect operation arguments");
    mail->kinds = (uint8_t *)checked_malloc((size_t)mail->count, "effect operation argument kinds");
    for (int64_t i = 0; i < mail->count; i++) {
        mail->words[i] = args[i];
        mail->kinds[i] = kinds[i];
    }
    return mail;
}

// Give back the +1 the performer transferred on every managed slot.
static void release_operands(const int64_t *words, const uint8_t *kinds, int64_t count) {
    if (words == NULL || kinds == NULL) {
        return;
    }
    for (int64_t i = 0; i < count; i++) {
        if (kinds[i] == OSP_OP_ARG_MANAGED) {
            osp_release((void *)(uintptr_t)words[i]);
        }
    }
}

static void hold_mailbox(OpMailbox *mail) {
    mail->held_next = held_mail;
    held_mail = mail;
    if (mail->logical_owner != NULL) {
        mail->previous_owner = osp_effect_turn_swap(mail->logical_owner);
        mail->borrowed = true;
    }
}

static void mailbox_free(OpMailbox *mail) {
    if (mail == NULL) {
        return;
    }
    if (mail->turn.owner != NULL) osp_effect_turn_leave(&mail->turn);
    if (mail->borrowed) {
        (void)osp_effect_turn_swap(mail->previous_owner);
    }
    release_operands(mail->words, mail->kinds, mail->count);
    free(mail->words);
    free(mail->kinds);
    free(mail);
}

// Every mailbox this thread holds, retired as its dispatchers would have.
static void held_mail_retire_all(void) {
    while (held_mail != NULL) {
        OpMailbox *mail = held_mail;
        held_mail = mail->held_next;
        mailbox_free(mail);
    }
}

#endif // OSPREY_EFFECTS_CORO_MAILBOX_H
