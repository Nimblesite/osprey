// The native handler-arm turn monitor [EFFECTS-FIBER-PERFORM].
// Included only by effects_runtime.c.
#ifndef OSPREY_EFFECTS_TURN_H
#define OSPREY_EFFECTS_TURN_H
#ifndef __wasm__
#include "memory_parked_wait.h"

static pthread_mutex_t turn_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t turn_changed;
static bool turn_cond_ready;
static const void *turn_owner;
static size_t turn_depth;
static _Thread_local const void *logical_turn;

const void *osp_effect_turn_current(void) { return logical_turn; }

const void *osp_effect_turn_swap(const void *owner) {
    const void *previous = logical_turn;
    logical_turn = owner;
    return previous;
}

static void turn_lock(void) {
    pthread_mutex_lock(&turn_mutex);
    if (!turn_cond_ready) {
        osp_monotonic_cond_init(&turn_changed);
        turn_cond_ready = true;
    }
}

// A turn can begin before a thread is published and end afterward. Re-read
// the same monotone flag that protects captured heap cells at each boundary.
// The budget bounds only the wait for a contested turn: an uncontested arm
// (a `finally` after its deadline expired) still runs [ERR-DEADLINE].
int osp_effect_turn_enter(OspEffectTurn *turn, OspTurnBudget remaining) {
    const int shared = osp_mem_is_multithreaded();
    if (shared) turn_lock();
    while (shared && turn_owner != NULL && turn_owner != logical_turn) {
        const int64_t budget = remaining == NULL ? -1 : remaining();
        if (budget == 0) {
            pthread_mutex_unlock(&turn_mutex);
            return 0;
        }
        (void)osp_parked_wait_ms(&turn_changed, &turn_mutex, budget);
    }
    if (turn_owner == NULL) turn_owner = turn;
    turn->owner = turn_owner;
    turn->previous = osp_effect_turn_swap(turn_owner);
    turn_depth++;
    if (shared) pthread_mutex_unlock(&turn_mutex);
    return 1;
}

void osp_effect_turn_leave(OspEffectTurn *turn) {
    if (turn->owner == NULL) return;
    const int shared = osp_mem_is_multithreaded();
    if (shared) turn_lock();
    if (--turn_depth == 0) {
        turn_owner = NULL;
        if (shared) pthread_cond_broadcast(&turn_changed);
    }
    if (shared) pthread_mutex_unlock(&turn_mutex);
    (void)osp_effect_turn_swap(turn->previous);
}
#endif
#endif
