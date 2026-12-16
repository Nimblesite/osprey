// A turn a thread gives up while it waits [HTTP-SERVER-CONNECTIONS]. A listener
// runs one handler at a time. A handler waiting on a channel, a fiber, a sleep or
// a process is inside no extern, so another may run until it wakes; it takes its
// turn back before it runs again. Included once, by fiber_runtime.c.
#ifndef OSPREY_FIBER_TURN_H
#define OSPREY_FIBER_TURN_H

#include "fiber_api.h"
#include <stdbool.h>

static _Thread_local FiberTurn thread_turn;
static _Thread_local bool turn_given;

void fiber_turn_hold(FiberTurn turn) { thread_turn = turn; }

// Called right before a real wait, any channel lock held: `give` takes only its
// owner's lock, under which nothing takes a channel's.
static inline void turn_give(void) {
  if (thread_turn.give && !turn_given) {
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
