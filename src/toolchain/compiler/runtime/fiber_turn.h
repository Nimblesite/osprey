// A turn a thread gives up while it waits [HTTP-SERVER-CONNECTIONS]. A listener
// runs one handler at a time. While a handler waits on a channel, a fiber, a sleep
// or a process, another may run; it takes its turn back before it runs again. It
// keeps its turn where the next handler must not follow: inside a stateful effect
// arm, whose process-wide turn it still holds (effects_turn.h), and in a program
// whose Osprey functions C can call, where the wait may be inside a C library.
// Included once, by fiber_runtime.c.
#ifndef OSPREY_FIBER_TURN_H
#define OSPREY_FIBER_TURN_H

#include "effects_runtime.h"
#include "fiber_api.h"
#include <stdatomic.h>
#include <stdbool.h>

static _Thread_local FiberTurn thread_turn;
static _Thread_local bool turn_given;
static atomic_bool turns_pinned;

void fiber_turn_hold(FiberTurn turn) { thread_turn = turn; }

void fiber_turn_pin(void) { atomic_store(&turns_pinned, true); }

static inline bool turn_is_kept(void) {
#ifdef __wasm__
  return true; // one thread, no listener
#else
  return osp_effect_turn_current() != NULL || atomic_load(&turns_pinned);
#endif
}

// Called right before a real wait, any channel lock held: `give` takes only its
// owner's lock, under which nothing takes a channel's.
static inline void turn_give(void) {
  if (thread_turn.give && !turn_given && !turn_is_kept()) {
    turn_given = true;
    thread_turn.give(thread_turn.owner);
  }
}

// Called once the waiting operation holds no lock: the turn may be a while coming.
static inline void turn_take(void) {
  if (turn_given) {
    thread_turn.take(thread_turn.owner);
    turn_given = false;
  }
}

#endif
