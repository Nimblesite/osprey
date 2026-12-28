// Spec-driven permutations for fibers, included by fiber_runtime_tests.c
// [ERR-DEADLINE] Keep the clock fixed until the body enters, so starting a
// thread late cannot make a test pass without reaching the blocking operation.
static int64_t commit_timed_value(void *env) {
  (void)env;
  atomic_store(&deadline_test_tick, 29);
  assert(!fiber_deadline_reached() && !fiber_deadline_expired());
  assert(*osp_fiber_poll_armed_ptr() == 1);
  assert(fiber_commit_result() == 1);
  assert(*osp_fiber_poll_armed_ptr() == 0);
  // 2 ms of terminal cleanup past the 10 ms cutoff (tick 29 -> 31) survives.
  atomic_store(&deadline_test_tick, 31);
  assert(fiber_commit_result() == 1 && !fiber_deadline_reached() && !fiber_deadline_expired());
  return -1;
}

static int64_t commit_at_deadline(void *env) {
  (void)env;
  atomic_store(&deadline_test_tick, 30);
  assert(fiber_commit_result() == 0);
  assert(fiber_deadline_reached() && fiber_deadline_expired());
  assert(*osp_fiber_poll_armed_ptr() == 1);
  return -1;
}

static int64_t deadline_failure_value(void) { return INT64_MIN; }

static void assert_expired_before_entry(int64_t budget) {
  atomic_store(&ran_unawaited, false);
  void *handle = fiber_spawn_env_timed(sets_a_flag, NULL, 0, budget, deadline_failure_value);
  assert(handle != NULL);
  assert(fiber_await(handle) == INT64_MIN);
  assert(fiber_await(handle) == INT64_MIN && !atomic_load(&ran_unawaited));
}

static void test_timed_fiber_commit_and_expiry(void) {
  assert(osp_wait_cutoff_ms(20, INT64_MIN) == 20);
  assert(osp_wait_cutoff_ms(20, 15) == 35);
  assert(osp_wait_cutoff_ms(INT64_MAX - 1, 2) == INT64_MAX);
  assert(osp_wait_ms_left(INT64_MAX - 1, INT64_MAX) == 1);
  assert(osp_wait_ms_left(INT64_MAX, INT64_MAX) == 0);
  assert(osp_wait_ms_left(-1, 35) == 0);
  for (unsigned deterministic = 0; deterministic < 2; deterministic++) {
    assert(fiber_set_deterministic_mode(deterministic != 0) == 0);
    assert_expired_before_entry(INT64_MIN);
    assert_expired_before_entry(-1);
    assert_expired_before_entry(0);
    atomic_store(&deadline_test_tick, 20);
    void *handle = fiber_spawn_env_timed(commit_timed_value, NULL, 0, 10, deadline_failure_value);
    assert(handle != NULL);
    assert(fiber_await(handle) == -1);
    assert(fiber_await(handle) == -1);
    atomic_store(&deadline_test_tick, 20);
    void *tied = fiber_spawn_env_timed(commit_at_deadline, NULL, 0, 10, deadline_failure_value);
    assert(tied != NULL && fiber_await(tied) == INT64_MIN);
    assert(fiber_await(tied) == INT64_MIN);
    // Running a timed fiber here (sequential mode) restores the untimed flag.
    assert(*osp_fiber_poll_armed_ptr() == 0);
    atomic_store(&deadline_test_tick, -1);
  }
  assert(fiber_set_deterministic_mode(false) == 0);
}

enum { DEADLINE_RECV, DEADLINE_SEND, DEADLINE_SELECT, DEADLINE_SELECT_BOUNDED };

typedef struct {
  void *channel;
  int operation;
  bool wait_expires;
} TimedChannel;

static int64_t block_on_channel(void *raw) {
  TimedChannel *test = raw;
  if (test->wait_expires) atomic_store(&deadline_test_live_since, osprey_monotonic_millis());
  if (test->operation == DEADLINE_SEND) {
    assert(channel_send(test->channel, 82, 0) == 0);
  } else if (test->operation == DEADLINE_RECV) {
    (void)channel_recv(test->channel);
  } else {
    int64_t kind = 0, word = 0, received = 42;
    int64_t timeout_ms = test->operation == DEADLINE_SELECT ? -1 : 1000;
    assert(channel_select(1, &kind, &test->channel, &word, &received, timeout_ms) == 1);
    assert(received == 42);
  }
  assert(fiber_deadline_reached() == test->wait_expires);
  assert(fiber_deadline_expired() == test->wait_expires);
  return 17;
}

typedef struct {
  void *channel;
  int mode; // 0..3 = select passes, 4 = contended channel_send, 5 = contended channel_recv
  int64_t kind;
  int64_t word;
  int64_t timeout_ms;
  int64_t chosen;
  int64_t received;
  _Atomic bool holder_locked;
  _Atomic bool victim_entered;
} SelectCutoffRace;

extern void fiber_test_hold_channel_mutex(void *handle, void (*while_locked)(void *), void *ctx);

static void select_race_while_locked(void *raw) {
  SelectCutoffRace *race = raw;
  atomic_store(&race->holder_locked, true);
  while (!atomic_load(&race->victim_entered)) {
    sched_yield();
  }
  struct timespec pause = {0, 5000000}; // 5 ms so victim blocks on channel->mutex
  nanosleep(&pause, NULL);
  atomic_store(&deadline_test_tick, 30);
}

static int64_t select_race_holder(void *raw) {
  SelectCutoffRace *race = raw;
  fiber_test_hold_channel_mutex(race->channel, select_race_while_locked, race);
  return 0;
}

static int64_t select_race_victim(void *raw) {
  SelectCutoffRace *race = raw;
  race->received = 42;
  atomic_store(&race->victim_entered, true);
  if (race->mode == 4) {
    race->chosen = channel_send(race->channel, race->word, 0);
  } else if (race->mode == 5) {
    race->received = channel_recv(race->channel);
    race->chosen = 1;
  } else {
    race->chosen =
        channel_select(1, &race->kind, &race->channel, &race->word, &race->received, race->timeout_ms);
  }
  return 17;
}

// [ERR-DEADLINE] Ready select arms and contended channel send/recv must recheck
// the cutoff under the channel lock before mutating the channel when the cutoff
// passes while waiting on the lock.
static void test_select_rechecks_cutoff_under_channel_lock(void) {
  for (int pass = 0; pass < 6; pass++) {
    void *ch = channel_create(3);
    assert(ch != NULL && channel_send(ch, 77, 0) == 1);
    void *managed_box = pass == 3 ? osp_alloc_tagged(sizeof(int64_t), 0) : NULL;
    SelectCutoffRace race = {
        .channel = ch,
        .mode = pass,
        .kind = pass == 1 ? 1 : (pass == 3 ? 2 : 0), // 0=RECV, 1=SEND, 2=SEND_MANAGED
        .word = pass == 3 ? (int64_t)(uintptr_t)managed_box : 99,
        .timeout_ms = pass == 2 ? 10 : -1,
    };
    atomic_store(&deadline_test_tick, 20);
    void *holder = spawn_fiber(select_race_holder, &race);
    assert(holder != NULL);
    while (!atomic_load(&race.holder_locked)) {
      sched_yield();
    }
    void *victim = pass == 2
        ? spawn_fiber(select_race_victim, &race)
        : fiber_spawn_env_timed(select_race_victim, &race, 0, 10, deadline_failure_value);
    assert(victim != NULL);
    int64_t awaited = fiber_await(victim);
    assert(fiber_await(holder) == 0);
    atomic_store(&deadline_test_tick, -1);
    assert(race.chosen == (pass == 4 ? 0 : 1) && "expired op must not mutate channel");
    assert(race.received == (pass == 5 ? 0 : 42));
    assert(awaited == (pass == 2 ? 17 : INT64_MIN));
    assert(channel_recv(ch) == 77);
    const int64_t recv_kind = 0, zero = 0;
    int64_t extra = 0;
    assert(channel_select(1, &recv_kind, &ch, &zero, &extra, 0) == 1 && "no extra send buffered");
  }
}

static _Atomic int select_clock_reads;
static void count_select_clock_read(void) { atomic_fetch_add(&select_clock_reads, 1); }

typedef struct {
  void *channels[4];
  int64_t tick_on_entry;
  int64_t expected_chosen;
  int64_t expected_received;
  int expected_reads;
  bool expect_expired;
} SelectClockCase;

static int64_t run_timed_select_clock_case(void *raw) {
  SelectClockCase *c = raw;
  atomic_store(&deadline_test_tick, c->tick_on_entry);
  atomic_store(&select_clock_reads, 0);
  atomic_store(&deadline_test_hook, (void *)(uintptr_t)count_select_clock_read);
  const int64_t kinds[4] = {0, 0, 0, 0};
  const int64_t words[4] = {0, 0, 0, 0};
  int64_t received = 42;
  int64_t chosen = channel_select(4, kinds, c->channels, words, &received, 60000);
  int reads = atomic_load(&select_clock_reads);
  atomic_store(&deadline_test_hook, NULL);
  assert(chosen == c->expected_chosen);
  assert(received == c->expected_received);
  assert(reads == c->expected_reads);
  assert((fiber_deadline_expired() != 0) == c->expect_expired);
  return 17;
}

static void test_qpc_ticks_fast_path(void) {
  assert(fiber_qpc_ms_to_ticks(60000, 24000000ULL) == 1440000000ULL);
  assert(fiber_qpc_ms_to_ticks(60000, 10000000ULL) == 600000000ULL);
  assert(fiber_qpc_ms_to_ticks(1000, 3579545ULL) == 3579545ULL);
  assert(fiber_qpc_ms_to_ticks(INT64_MAX, 24000000ULL) == UINT64_MAX);
  assert(fiber_qpc_ms_to_ticks(INT64_MAX, 10000000ULL) == UINT64_MAX);
}

static void test_select_uncontended_clock_reads(void *ch[4]) {
  assert(channel_send(ch[3], 88, 0) == 1);
  atomic_store(&deadline_test_tick, 20);
  atomic_store(&select_clock_reads, 0);
  atomic_store(&deadline_test_hook, (void *)(uintptr_t)count_select_clock_read);
  const int64_t kinds[4] = {0, 0, 0, 0}, words[4] = {0, 0, 0, 0};
  int64_t received = 0;
  assert(channel_select(4, kinds, ch, words, &received, 60000) == 3 && received == 88);
  assert(atomic_load(&select_clock_reads) == 0);
  atomic_store(&deadline_test_hook, NULL);
  assert(channel_send(ch[3], 91, 0) == 1);
  SelectClockCase live = {{ch[0], ch[1], ch[2], ch[3]}, 25, 3, 91, 1, false};
  void *f_live = fiber_spawn_env_timed(run_timed_select_clock_case, &live, 0, 10,
                                       deadline_failure_value);
  assert(f_live != NULL && fiber_await(f_live) == 17);
  assert(channel_send(ch[3], 92, 0) == 1);
  SelectClockCase expired = {{ch[0], ch[1], ch[2], ch[3]}, 30, 4, 42, 1, true};
  atomic_store(&deadline_test_tick, 20);
  void *f_exp = fiber_spawn_env_timed(run_timed_select_clock_case, &expired, 0, 10,
                                      deadline_failure_value);
  assert(f_exp != NULL && fiber_await(f_exp) == INT64_MIN);
  assert(channel_recv(ch[3]) == 92 && "expired uncontended select must not pop");
}

static void test_select_worker_over_local_priority(void *channel) {
  assert(channel_send(channel, 93, 0) == 1);
  SelectCutoffRace both = {.channel = channel, .mode = 0, .kind = 0, .word = 0, .timeout_ms = 10};
  atomic_store(&deadline_test_tick, 20);
  void *holder = spawn_fiber(select_race_holder, &both);
  while (!atomic_load(&both.holder_locked)) sched_yield();
  void *victim = fiber_spawn_env_timed(select_race_victim, &both, 0, 10, deadline_failure_value);
  assert(victim != NULL && fiber_await(victim) == INT64_MIN && fiber_await(holder) == 0);
  atomic_store(&deadline_test_tick, -1);
  assert(both.chosen == 1 && both.received == 42 && channel_recv(channel) == 93);
}

// [ERR-DEADLINE] Verify uncontended ready `select` skips local-cutoff clock
// reads on untimed fibers, reads the clock once (not 3x) on timed fibers,
// refuses already-expired worker deadlines without mutating the channel, and
// prioritizes worker expiry when both cutoffs expire under lock contention.
static void test_select_clock_reads_and_cutoff_priority(void) {
  test_qpc_ticks_fast_path();
  void *ch[4] = {channel_create(2), channel_create(2), channel_create(2), channel_create(2)};
  for (int i = 0; i < 4; i++) assert(ch[i] != NULL);
  test_select_uncontended_clock_reads(ch);
  test_select_worker_over_local_priority(ch[3]);
}

static void test_timed_channel_waits(void) {
  test_select_rechecks_cutoff_under_channel_lock();
  test_select_clock_reads_and_cutoff_priority();
  for (unsigned sequential = 0; sequential < 2; sequential++) {
    assert(fiber_set_deterministic_mode(sequential != 0) == 0);
    for (int operation = DEADLINE_RECV; operation <= DEADLINE_SELECT_BOUNDED; operation++) {
      bool wait_expires = !sequential || operation != DEADLINE_SELECT_BOUNDED;
      TimedChannel test = {
          .channel = channel_create(1), .operation = operation, .wait_expires = wait_expires};
      assert(test.channel != NULL);
      if (operation == DEADLINE_SEND) assert(channel_send(test.channel, 52, 0) == 1);
      atomic_store(&deadline_test_tick, 20);
      void *worker = fiber_spawn_env_timed(block_on_channel, &test, 0, 15, deadline_failure_value);
      assert(worker != NULL && fiber_await(worker) == (wait_expires ? INT64_MIN : 17));
      assert((atomic_exchange(&deadline_test_live_since, -1) >= 0) == wait_expires);
      atomic_store(&deadline_test_tick, -1);
      if (operation != DEADLINE_SEND) assert(channel_send(test.channel, 52, 0) == 1);
      assert(channel_recv(test.channel) == 52);
      const int64_t kind = 0, word = 0;
      int64_t received = 0;
      assert(channel_select(1, &kind, &test.channel, &word, &received, 0) == 1);
    }
  }
  assert(fiber_set_deterministic_mode(false) == 0);
}

static int64_t join_blocked_fiber(void *handle) {
  atomic_store(&deadline_test_live_since, osprey_monotonic_millis());
  assert(fiber_await(handle) == 0 && fiber_deadline_reached());
  return 17;
}

static int64_t receive_before_return(void *channel) { return channel_recv(channel); }

static void test_timed_threaded_await(void) {
  void *channel = channel_create(1);
  assert(channel != NULL);
  void *child = spawn_fiber(receive_before_return, channel);
  assert(child != NULL);
  osp_retain(child);
  atomic_store(&deadline_test_tick, 20);
  void *worker = fiber_spawn_env_timed(join_blocked_fiber, child, 0, 15, deadline_failure_value);
  assert(worker != NULL && fiber_await(worker) == INT64_MIN);
  assert(atomic_exchange(&deadline_test_live_since, -1) >= 0);
  atomic_store(&deadline_test_tick, -1);
  assert(!fiber_done(child));
  assert(channel_send(channel, 52, 0) == 1);
  assert(fiber_await(child) == 52);
  osp_release(child);
}

// (size budget): [CONCURRENCY-SPAWN-AWAIT] (every word, a pointer and a float
// come back from every await), [CONCURRENCY-YIELD] (every word, in both
// modes), [CONCURRENCY-SLEEP] (every sign and magnitude), [MEM-FIBER-ISOLATION]
// (every await retains its own reference) and [CONCURRENCY-FIBER-LIFETIME]
// (cleanup never releases a result a handle still names).
#ifndef OSPREY_FIBER_RUNTIME_SPEC_TESTS_H
#define OSPREY_FIBER_RUNTIME_SPEC_TESTS_H

enum { SLEEP_SLACK_MS = 1000, YIELD_TIMES = 3 };

// --- [CONCURRENCY-SPAWN-AWAIT] -----------------------------------------------
// "awaiting the same completed fiber more than once MUST return the same T
// value on every call": every word through a program's handle (three awaits)
// and through the runtime's own hold (two joins).
static const int64_t RESULT_WORDS[] = {
    0, 1, -1, 2, 31, 32, 33, INT32_MAX, INT32_MIN,
    INT64_C(1) << 32, -(INT64_C(1) << 32), INT64_MAX, INT64_MIN,
    INT64_C(0x5555555555555555), -INT64_C(0x5555555555555555), INT64_C(1) << 62,
};

static int64_t answers_env(void *env) { return *(int64_t *)env; }

static void check_a_result_is_answered_whole(int64_t word) {
  void *fiber = fiber_spawn_env_owned(answers_env, &word, 0);
  Fiber *held = fiber_spawn_env(answers_env, &word);
  assert(fiber != NULL && held != NULL);
  for (int i = 0; i < YIELD_TIMES; i++) {
    assert(fiber_await(fiber) == word && "every await answers the word whole");
  }
  assert(fiber_join(held) == word && fiber_join(held) == word && "and every join");
  fiber_release(held);
}

// "Pointer and floating-point values likewise return with their source type":
// a pointer to a static and a double's bits cross like any word.
static double floating = 3.141592653589793;

static void check_pointer_and_float_results(void) {
  int64_t bits = 0;
  memcpy(&bits, &floating, sizeof bits);
  assert(bits != 0 && "the double's bits are a word of their own");
  check_a_result_is_answered_whole(bits);
  check_a_result_is_answered_whole((int64_t)(uintptr_t)&floating);
}

// --- [CONCURRENCY-YIELD] -----------------------------------------------------
// "yield value ... returns the same value with the same type. ... In
// deterministic mode the scheduler hand-off is skipped, but the value is still
// returned": every word, in both modes, on the main thread and inside a fiber.
static int64_t yields_inside(void *env) { return fiber_yield(*(int64_t *)env); }

static void check_yield_forwards_every_word(bool deterministic) {
  assert(fiber_set_deterministic_mode(deterministic) == 0);
  for (size_t i = 0; i < sizeof RESULT_WORDS / sizeof RESULT_WORDS[0]; i++) {
    assert(fiber_yield(RESULT_WORDS[i]) == RESULT_WORDS[i] && "yield forwards the word");
  }
  if (!deterministic) {
    return;
  }
  for (size_t i = 0; i < sizeof RESULT_WORDS / sizeof RESULT_WORDS[0]; i++) {
    int64_t word = RESULT_WORDS[i];
    void *fiber = spawn_fiber(yields_inside, &word);
    assert(fiber != NULL && fiber_await(fiber) == word && "and inside a fiber");
  }
}

// --- [CONCURRENCY-SLEEP] -----------------------------------------------------
// "blocks the current native thread for the given number of milliseconds. A
// duration less than or equal to zero returns immediately": every sign and
// magnitude, the smallest included. A sleep can only run long, never short.
static const struct {
  int64_t ms;
  bool blocks;
} SLEEP_CASES[] = {{0, false}, {-1, false}, {-1000, false}, {INT64_MIN + 1, false}, {INT64_MIN, false},
                   {1, true}, {2, true}, {5, true}, {10, true}};

static void check_sleep(int64_t ms, bool blocks) {
  uint64_t started_ns = fiber_test_monotonic_ns();
  assert(fiber_sleep(ms) == 0 && "the runtime's status is 0");
  uint64_t elapsed_ns = fiber_test_monotonic_ns() - started_ns;
  assert(blocks ? elapsed_ns >= (uint64_t)ms * UINT64_C(1000000)
                : elapsed_ns < (uint64_t)SLEEP_SLACK_MS * UINT64_C(1000000));
}

// Verify portable 64-bit QPC tick conversion (no __int128) across frequencies and saturation.
static void check_qpc_portable_scaling(void) {
  const uint64_t freqs[] = {1000ULL, 3579545ULL, 10000000ULL, 1000000000ULL};
  const int64_t budgets[] = {1, 5, 20, 500, 1000, 60000, INT64_MAX};
  for (size_t i = 0; i < sizeof freqs / sizeof freqs[0]; i++) {
    uint64_t f = freqs[i];
    assert(fiber_qpc_ms_to_ticks(0, f) == 0 && fiber_qpc_ms_to_ticks(-5, f) == 0);
    assert(fiber_qpc_ticks_to_ms_ceil(0, f) == 0 && fiber_qpc_ticks_to_ms_ceil(1, f) == 1);
    assert(fiber_qpc_ticks_to_ms_ceil(fiber_qpc_ms_to_ticks(1000, f), f) == 1000);
    for (size_t j = 0; j < sizeof budgets / sizeof budgets[0]; j++) {
      uint64_t ticks = fiber_qpc_ms_to_ticks(budgets[j], f);
#ifdef __SIZEOF_INT128__
      __uint128_t ref = ((__uint128_t)(uint64_t)budgets[j] * f + 999ULL) / 1000ULL;
      assert(ticks == (ref > UINT64_MAX ? UINT64_MAX : (uint64_t)ref));
      __uint128_t ref_ms = ((__uint128_t)ticks * 1000ULL + f - 1ULL) / f;
      assert(fiber_qpc_ticks_to_ms_ceil(ticks, f) ==
             (ref_ms > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)ref_ms));
#endif
    }
    assert(fiber_qpc_ticks_to_ms_ceil(UINT64_MAX, f) >= (int64_t)(UINT64_MAX / f));
  }
}

// --- [MEM-FIBER-ISOLATION] ---------------------------------------------------
// "Every await retains a separate reference, so repeated awaits are safe": a
// managed result is answered whole by any number of awaits.
static const int64_t AWAIT_COUNTS[] = {1, 2, 3, 7, 33};

static void check_every_await_retains(int64_t awaits) {
  static ManagedEnv env;
  unsigned char *value = osp_alloc_tagged(MANAGED_BYTES, OSP_MEM_RAW);
  assert(value != NULL);
  memcpy(value, MANAGED_TEXT, sizeof MANAGED_TEXT);
  env.value = value;
  value = NULL;
  void *fiber = fiber_spawn_env_owned(returns_managed, &env, 1);
  assert(fiber != NULL);
  wait_fiber_done(fiber);
  env.value = NULL; // the fiber's result is now the block's only owner
  for (int64_t i = 0; i < awaits; i++) {
    int64_t got = fiber_await(fiber);
    assert(got != 0 && memcmp((void *)(uintptr_t)got, MANAGED_TEXT, sizeof MANAGED_TEXT) == 0);
  }
}

// --- [CONCURRENCY-FIBER-LIFETIME] -------------------------------------------
// "A fiber's result is released with the fiber, when nothing can await it
// again; it MUST NOT be released while any handle to the fiber is still held":
// any number of cleanups between the awaits leave a held fiber's answer whole.
static const int64_t CLEANUP_COUNTS[] = {1, 2, 5, 33};

static void check_cleanup_keeps_a_held_result(int64_t cleanups) {
  int64_t word = INT64_C(1) << 40;
  void *fiber = fiber_spawn_env_owned(answers_env, &word, 0);
  assert(fiber != NULL && fiber_await(fiber) == word);
  for (int64_t i = 0; i < cleanups; i++) {
    fiber_cleanup_results();
    assert(fiber_done(fiber) == 1 && "a held fiber is finished, not freed");
  }
  assert(fiber_await(fiber) == word && "and its answer outlives every cleanup");
}

#include "fiber_deadline_spec_tests.h"

// Entry point, from run_all_fiber_tests in threaded mode.
void test_fiber_spec_permutations(void) {
  test_fiber_run_with_deadline_journeys();
  for (size_t i = 0; i < sizeof RESULT_WORDS / sizeof RESULT_WORDS[0]; i++) {
    check_a_result_is_answered_whole(RESULT_WORDS[i]);
  }
  check_pointer_and_float_results();
  check_yield_forwards_every_word(false);
  check_yield_forwards_every_word(true);
  assert(fiber_set_deterministic_mode(false) == 0);
  check_qpc_portable_scaling();
  for (size_t i = 0; i < sizeof SLEEP_CASES / sizeof SLEEP_CASES[0]; i++) {
    check_sleep(SLEEP_CASES[i].ms, SLEEP_CASES[i].blocks);
  }
  for (size_t i = 0; i < sizeof AWAIT_COUNTS / sizeof AWAIT_COUNTS[0]; i++) {
    check_every_await_retains(AWAIT_COUNTS[i]);
  }
  for (size_t i = 0; i < sizeof CLEANUP_COUNTS / sizeof CLEANUP_COUNTS[0]; i++) {
    check_cleanup_keeps_a_held_result(CLEANUP_COUNTS[i]);
  }
  printf("  ok  fiber spec permutations\n");
}

#endif // OSPREY_FIBER_RUNTIME_SPEC_TESTS_H
