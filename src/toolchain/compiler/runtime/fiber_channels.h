// Buffered channels and `select` [CONCURRENCY-CHANNEL] [CONCURRENCY-SELECT],
// included once by fiber_runtime.c after the fiber scheduler, whose
// deterministic queue it shares: a deterministic `select` runs queued fibers
// until an arm is ready. A channel lives while its handle or an operation on it
// holds it (handle_lifetime.h) [CONCURRENCY-CHANNEL-LIFETIME].
#ifndef OSPREY_FIBER_CHANNELS_H
#define OSPREY_FIBER_CHANNELS_H

#include "channel_rules.h"

// `select` waits on every channel at once, so it cannot sleep on one channel's
// condition. A channel operation that changes a channel's state advances this
// generation; a waiter records it BEFORE trying its arms, so a change made while
// it tried wakes it at once. [CONCURRENCY-SELECT]
static pthread_mutex_t select_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t select_changed;
static uint64_t select_generation = 0;
static atomic_int select_waiters = 0;

// Called under select_mutex before the first waiter becomes visible.
static void select_register(void) {
  static bool initialized;
  pthread_mutex_lock(&select_mutex);
  if (!initialized) {
    osp_monotonic_cond_init(&select_changed);
    initialized = true;
  }
  atomic_fetch_add(&select_waiters, 1);
  pthread_mutex_unlock(&select_mutex);
}

static void select_notify(void) {
  if (atomic_load(&select_waiters) == 0) {
    return;
  }
  pthread_mutex_lock(&select_mutex);
  select_generation++;
  pthread_cond_broadcast(&select_changed);
  pthread_mutex_unlock(&select_mutex);
}

// The two steps of a channel's buffer, each under the channel's lock. Every
// decision comes from `channel_rules.lean` [MATH-CODE-C]: these lines only load
// the buffer's numbers, call the rules and store every answer.
// `ChannelRulesProofs.lean` proves that every sequence of the two answers as a
// first-in, first-out queue of `capacity` values does, and that no cell outside
// the buffer is touched.

// Puts `value` at the back, answering whether there was room for it.
static bool channel_put(Channel *channel, int64_t value) {
  int64_t count = channel->count, capacity = channel->capacity, tail = channel->tail;
  bool room = osp_channel_has_room(count, capacity);
  if (room) channel->buffer[tail] = value;
  channel->tail = (int)osp_channel_tail_after_put(tail, count, capacity);
  channel->count = (int)osp_channel_count_after_put(count, capacity);
  return room;
}

// Takes the front value into `value`, answering whether there was one.
static bool channel_take(Channel *channel, int64_t *value) {
  int64_t count = channel->count, capacity = channel->capacity, head = channel->head;
  bool has = osp_channel_has_value(count);
  if (has) *value = channel->buffer[head];
  channel->head = (int)osp_channel_head_after_take(head, count, capacity);
  channel->count = (int)osp_channel_count_after_take(count);
  return has;
}

// Frees a channel nothing holds, with every managed value still buffered: a
// value sent and never received holds the +1 `send` transferred to the channel,
// and nothing else can hand it back. [GC-ARC-PERCEUS]
static void channel_free(Held *held) {
  Channel *channel = (Channel *)held;
  int64_t value = 0;
  while (channel->elem_managed && channel_take(channel, &value)) {
    osp_release((void *)(uintptr_t)value);
  }
  pthread_mutex_destroy(&channel->mutex);
  pthread_cond_destroy(&channel->not_empty);
  pthread_cond_destroy(&channel->not_full);
  osp_mem_scanned_free(channel->buffer);
  free(channel);
}

// A fresh channel holding its handle's hold, or NULL when memory is refused.
static Channel *channel_new(int64_t capacity) {
  Channel *channel = malloc(sizeof(Channel));
  // Scanned: a buffered value may be named by nothing else.
  int64_t *buffer = channel ? osp_mem_scanned_alloc((size_t)osp_channel_buffer_bytes(capacity)) : NULL;
  if (!buffer) {
    free(channel);
    return NULL;
  }
  *channel = (Channel){.capacity = (int)capacity, .buffer = buffer};
  held_init(&channel->held, 1, channel_free);
  pthread_mutex_init(&channel->mutex, NULL);
  osp_monotonic_cond_init(&channel->not_empty);
  osp_monotonic_cond_init(&channel->not_full);
  return channel;
}

// Create a positive-capacity buffered channel, answering the managed handle
// that holds it, or NULL for a capacity or an allocation it cannot honour.
// Capacity zero is not a rendezvous channel in this runtime; accepting it would
// leave both send and recv waiting forever on an empty buffer. Handles that died
// since the last one are reclaimed first, so a program making channels in a
// loop keeps only those it can still name. The channel comes before its handle:
// a refused one asks the collector for nothing, so it leaves no dead handle and
// maps no page to hold one. [CONCURRENCY-CHANNEL]
// [CONCURRENCY-CHANNEL-LIFETIME]
void *channel_create(int64_t capacity) {
  if (!osp_channel_capacity_ok(capacity) || (uint64_t)capacity > SIZE_MAX / sizeof(int64_t)) {
    return NULL;
  }
  held_reclaim();
  report_stuck_fibers();
  Channel *channel = channel_new(capacity);
  if (!channel) {
    return NULL;
  }
  HeldHandle *handle = held_handle_new(OSP_MEM_CHANNEL_HANDLE, "Channel");
  handle->held = &channel->held;
  return handle;
}

// A send that does not enqueue must not keep the +1 the caller transferred:
// ownership moved at the call, so a rejected value has no receiver and would
// leak for the life of the process. [GC-ARC-PERCEUS]
static int64_t channel_send_rejected(int64_t value, int64_t managed) {
  if (managed) {
    osp_release((void *)(uintptr_t)value);
  }
  return 0;
}

// Waits for a blocked channel to change: for another thread, or in sequential mode
// by running what is queued, as nothing else will. The channel's lock is held.
// Only an operation through `handle` can end the wait, which the collector is
// told, so it can find a fiber nothing can ever wake [CONCURRENCY-DEADLOCK].
static void channel_wait(Channel *channel, pthread_cond_t *changed, const void *handle,
                         int64_t remaining) {
  if (deterministic_mode) {
    pthread_mutex_unlock(&channel->mutex);
    bool ran = run_queued(INT64_MAX);
    pthread_mutex_lock(&channel->mutex);
    if (ran) {
      return;
    }
  }
  turn_give();
  OspChannelWait wait = {.handle = handle, .record = thread_fiber};
  if (remaining < 0) osp_mem_wait_enter(&wait);
  // Counted only once the wait is registered: the count then reads as the
  // fibers parked on a channel right now, which tests wait on.
  atomic_fetch_add_explicit(&channel_waits, 1, memory_order_relaxed);
  (void)osp_parked_wait_ms(changed, &channel->mutex, remaining);
  if (remaining < 0) osp_mem_wait_exit(&wait);
  atomic_fetch_sub_explicit(&channel_waits, 1, memory_order_relaxed);
}

// Send value to channel. `managed` says the value is a heap object whose
// reference the channel now owns until a `recv` adopts it, or until the
// channel is freed with it still buffered [CONCURRENCY-CHANNEL].
static int64_t send_to(void *handle, int64_t value, int64_t managed) {
  Fiber *fiber = thread_fiber;
  if (fiber_is_expired(fiber)) {
    return channel_send_rejected(value, managed);
  }
  Channel *channel = (Channel *)held_of_handle(handle);
  if (!channel)
    return channel_send_rejected(value, managed);

  bool waited = false;
  if (pthread_mutex_trylock(&channel->mutex) != 0) {
    pthread_mutex_lock(&channel->mutex);
    waited = true;
  }
  while (!osp_channel_has_room(channel->count, channel->capacity)) {
    int64_t remaining = deadline_remaining();
    if (remaining == 0) {
      pthread_mutex_unlock(&channel->mutex);
      held_release(&channel->held);
      return channel_send_rejected(value, managed);
    }
    waited = true;
    channel->not_full_waiters++;
    channel_wait(channel, &channel->not_full, handle, remaining);
    channel->not_full_waiters--;
  }
  if (waited && fiber_is_expired(fiber)) {
    pthread_mutex_unlock(&channel->mutex);
    held_release(&channel->held);
    return channel_send_rejected(value, managed);
  }

  // The loop above left room, so the put stores the value.
  channel->elem_managed = channel->elem_managed || managed;
  (void)channel_put(channel, value);

  // Wake a blocked receiver only when one is waiting under this lock.
  if (channel->not_empty_waiters > 0) {
    pthread_cond_signal(&channel->not_empty);
  }

  pthread_mutex_unlock(&channel->mutex);
  held_release(&channel->held);
  select_notify();

  return 1; // Success
}

int64_t channel_send(void *handle, int64_t value, int64_t managed) {
  int64_t sent = send_to(handle, value, managed);
  turn_take();
  return sent;
}

// Receive from channel
static int64_t receive_from(void *handle) {
  Channel *channel = (Channel *)held_of_handle(handle);
  if (!channel)
    return -1;
  Fiber *fiber = thread_fiber;
  if (fiber_is_expired(fiber)) {
    held_release(&channel->held);
    return 0;
  }

  bool waited = false;
  if (pthread_mutex_trylock(&channel->mutex) != 0) {
    pthread_mutex_lock(&channel->mutex);
    waited = true;
  }

  // Wait while channel is empty
  while (!osp_channel_has_value(channel->count)) {
    int64_t remaining = deadline_remaining();
    if (remaining == 0) {
      pthread_mutex_unlock(&channel->mutex);
      held_release(&channel->held);
      return 0;
    }
    waited = true;
    channel->not_empty_waiters++;
    channel_wait(channel, &channel->not_empty, handle, remaining);
    channel->not_empty_waiters--;
  }
  if (waited && fiber_is_expired(fiber)) {
    pthread_mutex_unlock(&channel->mutex);
    held_release(&channel->held);
    return 0;
  }

  // The loop above left a value, so the take fills it in.
  int64_t value = 0;
  (void)channel_take(channel, &value);

  // Wake a blocked sender only when one is waiting under this lock.
  if (channel->not_full_waiters > 0) {
    pthread_cond_signal(&channel->not_full);
  }

  pthread_mutex_unlock(&channel->mutex);
  held_release(&channel->held);
  select_notify();

  return value;
}

int64_t channel_recv(void *handle) {
  int64_t value = receive_from(handle);
  turn_take();
  return value;
}

#define SELECT_RECV 0
#define SELECT_SEND 1
#define SELECT_SEND_MANAGED 2

enum { SELECT_NOT_READY = 0, SELECT_COMMITTED = 1, SELECT_EXPIRED = -1 };

// Single-clock cutoff check prioritizing worker deadline expiry over a local
// `timeout(ms)` arm when both expire at the same tick [ERR-DEADLINE].
static inline bool select_cutoff_expired(Fiber *fiber, const SelectCutoff *cutoff) {
  bool may_expire = fiber_can_expire(fiber);
  bool has_local = cutoff && cutoff->has_local;
  if (!may_expire && !has_local) return false;
  if (fiber_expired_fast(fiber)) return true;
  FiberDeadline now = fiber_now();
  if (may_expire && osp_deadline_is_over(may_expire, fiber->expired, fiber_deadline_at(now, fiber->cutoff))) {
    fiber->expired = true;
    return true;
  }
  return has_local && fiber_deadline_at(now, cutoff->local);
}

static void select_commit_arm(Channel *channel, int64_t kind, int64_t word, int64_t *received) {
  if (kind == SELECT_RECV) {
    (void)channel_take(channel, received);
    if (channel->not_full_waiters > 0) pthread_cond_signal(&channel->not_full);
  } else {
    channel->elem_managed = channel->elem_managed || kind == SELECT_SEND_MANAGED;
    (void)channel_put(channel, word);
    if (channel->not_empty_waiters > 0) pthread_cond_signal(&channel->not_empty);
  }
}

// Perform one arm's operation if its channel is ready right now.
// [ERR-DEADLINE] Uses `trylock` first so uncontended ready arms avoid
// materializing a positive local `timeout(ms)`; when contended, materializes
// the local cutoff before blocking and rechecks under channel->mutex so a
// deadline passing while waiting never mutates the channel.
static int select_try(int64_t kind, void *handle, int64_t word, int64_t *received, Fiber *fiber,
                      SelectCutoff *cutoff, int64_t timeout_ms) {
  Channel *channel = (Channel *)held_of_handle(handle);
  if (!channel) return SELECT_NOT_READY;
  if (pthread_mutex_trylock(&channel->mutex) != 0) {
    if (cutoff && !cutoff->has_local && timeout_ms > 0) *cutoff = select_cutoff_make(timeout_ms);
    pthread_mutex_lock(&channel->mutex);
  }
  bool ready = kind == SELECT_RECV ? osp_channel_has_value(channel->count)
                                   : osp_channel_has_room(channel->count, channel->capacity);
  int status = SELECT_NOT_READY;
  if (ready) {
    if (select_cutoff_expired(fiber, cutoff)) {
      status = SELECT_EXPIRED;
    } else {
      select_commit_arm(channel, kind, word, received);
      status = SELECT_COMMITTED;
    }
  }
  pthread_mutex_unlock(&channel->mutex);
  held_release(&channel->held);
  if (status == SELECT_COMMITTED) select_notify();
  return status;
}

#ifdef OSPREY_FIBER_TEST_CLOCK
void fiber_test_hold_channel_mutex(void *handle, void (*while_locked)(void *), void *ctx) {
  Channel *channel = (Channel *)held_of_handle(handle);
  if (!channel) return;
  pthread_mutex_lock(&channel->mutex);
  while_locked(ctx);
  pthread_mutex_unlock(&channel->mutex);
  held_release(&channel->held);
}
#endif

// The first ready arm in source order, or `count` when none is.
static int64_t select_scan(int64_t count, const int64_t *kinds, void *const *channels,
                           const int64_t *words, int64_t *received, SelectCutoff *cutoff,
                           int64_t timeout_ms, bool *expired) {
  Fiber *fiber = thread_fiber;
  if (fiber_expired_fast(fiber)) {
    *expired = true;
    return count;
  }
  for (int64_t arm = 0; arm < count; arm++) {
    int status = select_try(kinds[arm], channels[arm], words[arm], received, fiber, cutoff,
                            timeout_ms);
    if (status == SELECT_COMMITTED) return arm;
    if (status == SELECT_EXPIRED) {
      *expired = true;
      return count;
    }
  }
  return count;
}

static int64_t select_remaining(const SelectCutoff *cutoff) {
  int64_t worker = deadline_remaining();
  if (!cutoff || !cutoff->has_local) return worker;
  int64_t local = fiber_cutoff_remaining_ms(cutoff->local);
  return worker < 0 || local < worker ? local : worker;
}

// Sleep until a channel changes or either deadline passes.
static bool select_wait(uint64_t seen, const SelectCutoff *cutoff) {
  pthread_mutex_lock(&select_mutex);
  int64_t remaining = select_remaining(cutoff);
  while (select_generation == seen && remaining != 0) {
    turn_give();
    (void)osp_parked_wait_ms(&select_changed, &select_mutex, remaining);
    remaining = select_remaining(cutoff);
  }
  pthread_mutex_unlock(&select_mutex);
  return remaining != 0;
}

// [CONCURRENCY-SELECT] Deterministic mode: with nothing ready, queued fibers run
// one at a time in spawn order until an arm is ready, `_` and timeout(0) included;
// only once none is left does the caller take `_`, the timeout or block.
static int64_t select_deterministic(int64_t count, const int64_t *kinds, void *const *channels,
                                    const int64_t *words, int64_t *received) {
  bool expired = false;
  int64_t chosen = select_scan(count, kinds, channels, words, received, NULL, 0, &expired);
  while (chosen == count && !expired && !fiber_deadline_reached() && run_queued(INT64_MAX)) {
    chosen = select_scan(count, kinds, channels, words, received, NULL, 0, &expired);
  }
  return chosen;
}

static int64_t select_until_ready(int64_t count, const int64_t *kinds, void *const *channels,
                                  const int64_t *words, int64_t *received,
                                  int64_t timeout_ms) {
  SelectCutoff cutoff = {.has_local = false, .local = 0};
  bool expired = false;
  int64_t chosen = select_scan(count, kinds, channels, words, received, &cutoff, timeout_ms,
                               &expired);
  if (chosen != count || expired || timeout_ms == 0) {
    return chosen;
  }
  if (!cutoff.has_local && timeout_ms > 0) {
    cutoff = select_cutoff_make(timeout_ms);
  }
  select_register();
  for (bool waiting = true; waiting;) {
    pthread_mutex_lock(&select_mutex);
    uint64_t seen = select_generation;
    pthread_mutex_unlock(&select_mutex);
    chosen = select_scan(count, kinds, channels, words, received, &cutoff, timeout_ms, &expired);
    waiting = chosen == count && !expired && select_wait(seen, &cutoff);
  }
  atomic_fetch_sub(&select_waiters, 1);
  return chosen;
}

// Run the channel arms of a `select`: `kinds[i]` is SELECT_RECV, SELECT_SEND or
// SELECT_SEND_MANAGED on channel `channels[i]`, sending `words[i]`. Answers the index of
// the first ready arm in source order, which has been performed, or `count` when
// none became ready within `timeout_ms` (0 never waits, negative waits for ever). A
// send that was not chosen releases the reference it would have handed over.
// [CONCURRENCY-SELECT]
int64_t channel_select(int64_t count, const int64_t *kinds, void *const *channels,
                       const int64_t *words, int64_t *received, int64_t timeout_ms) {
  int64_t chosen = deterministic_mode
                       ? select_deterministic(count, kinds, channels, words, received)
                       : count;
  if (!deterministic_mode || (chosen == count && timeout_ms < 0)) {
    chosen = select_until_ready(count, kinds, channels, words, received, timeout_ms);
  }
  turn_take();
  for (int64_t arm = 0; arm < count; arm++) {
    if (arm != chosen && kinds[arm] == SELECT_SEND_MANAGED) {
      osp_release((void *)(uintptr_t)words[arm]);
    }
  }
  return chosen;
}

#endif
