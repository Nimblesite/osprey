// Exercises [CONCURRENCY-SPAWN-AWAIT], [CONCURRENCY-CHANNEL],
// [CONCURRENCY-YIELD], [CONCURRENCY-SLEEP], [CONCURRENCY-DETERMINISTIC], the
// env-carrying spawn forms, and the process bridge — plus the pthread
// transition in [MEM-FIBER-ISOLATION].
// Spec: docs/specs/language/0011-LightweightFibersAndConcurrency.md.
#include "test_death.h"

#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#include "effects_runtime.h"
#include "fiber_tests_shared.h"
#include "memory_hooks.h"
#include "socket_platform.h"

// The gated fiber fiber_channel_tests.c owns: a body parked on a channel the
// test releases, so "still running" is a fact about blocking.
extern void *gating_channel;
int64_t channel_gated_function(void *env);

static int64_t test_function_1(void *env) {
  (void)env;
  return 42;
}

static int64_t test_function_2(void *env) {
  (void)env;
  return 100;
}

static int64_t slow_function(void *env) {
  (void)env;
  usleep(100000); // 100ms
  return 999;
}

// No fiber at all answers -1 from every probe, never a read of NULL.
void test_invalid_fiber_await(void) {
  assert(fiber_await(NULL) == -1 && "awaiting no handle is an error");
  assert(fiber_join(NULL) == -1 && "joining no fiber is an error");
  assert(fiber_id(NULL) == -1 && "no fiber has no spawn number");
  assert(fiber_done(NULL) == -1 && "probing no handle is an error");
  fiber_release(NULL); // ending no hold is a no-op
}

// [CONCURRENCY-HANDLES] "A fiber's thread ends when the fiber does, whether or
// not it is awaited": the body runs to completion with nothing driving it.
static atomic_bool ran_unawaited;

static int64_t sets_a_flag(void *env) {
  (void)env;
  atomic_store(&ran_unawaited, true);
  return 1;
}

enum { UNAWAITED_POLLS = 10000, UNAWAITED_POLL_US = 1000 };

// The thread ran and ended with no await, and the handle still answers after.
void test_unawaited_fiber_finishes_its_thread(void) {
  assert(fiber_set_deterministic_mode(false) == 0);
  atomic_store(&ran_unawaited, false);
  void *fiber = spawn_fiber(sets_a_flag, NULL);
  assert(fiber != NULL);
  for (int i = 0; i < UNAWAITED_POLLS && !atomic_load(&ran_unawaited); i++) {
    usleep(UNAWAITED_POLL_US);
  }
  assert(atomic_load(&ran_unawaited) && "the body ran with no await");
  for (int i = 0; i < UNAWAITED_POLLS && fiber_done(fiber) != 1; i++) {
    usleep(UNAWAITED_POLL_US);
  }
  assert(fiber_done(fiber) == 1 && "the fiber finished unawaited");
  assert(fiber_await(fiber) == 1 && "and its value is still there");
}

// [MEM-FIBER-ISOLATION] "A managed result is retained as a runtime root after
// the thunk returns. Every await retains a separate reference, so repeated
// awaits are safe" [CONCURRENCY-SPAWN-AWAIT]. The block nothing names but the
// fiber's result survives a collection, and every await answers the same
// whole value.
typedef struct {
  void *value;
} ManagedEnv;

static int64_t returns_managed(void *env) { return (int64_t)(uintptr_t)((ManagedEnv *)env)->value; }

enum { COLLECT_POLLS = 10000, COLLECT_POLL_US = 1000, MANAGED_BYTES = 24 };
static const char MANAGED_TEXT[] = "managed result";

// Collects once a collection can run: a fiber thread leaving its baton is
// not parked for an instant, and the collector waits for none.
static void collect_once(void) {
  size_t collections = osp_gc_collections();
  for (int i = 0; i < COLLECT_POLLS && osp_gc_collections() == collections; i++) {
    osp_collect();
    usleep(COLLECT_POLL_US);
  }
  assert(osp_gc_collections() == collections + 1 && "the collection ran");
}

void test_managed_result_is_a_runtime_root(void) {
  static ManagedEnv env; // off the stack: no word of it is scanned conservatively
  unsigned char *value = osp_alloc_tagged(MANAGED_BYTES, OSP_MEM_RAW);
  assert(value != NULL);
  memcpy(value, MANAGED_TEXT, sizeof MANAGED_TEXT);
  env.value = value;
  value = NULL;
  void *fiber = fiber_spawn_env_owned(returns_managed, &env, 1);
  assert(fiber != NULL);
  // The body reads the env on its own thread: clear it only once the result
  // is in the fiber, so the result really is the block's one owner.
  for (int i = 0; i < COLLECT_POLLS && fiber_done(fiber) != 1; i++) {
    usleep(COLLECT_POLL_US);
  }
  assert(fiber_done(fiber) == 1);
  env.value = NULL; // the fiber's result is now the block's only owner
  collect_once();
  int64_t first = fiber_await(fiber);
  int64_t second = fiber_await(fiber);
  assert(first == second && first != 0 && "every await answers the same reference");
  assert(memcmp((void *)(uintptr_t)first, MANAGED_TEXT, sizeof MANAGED_TEXT) == 0 &&
         "the result survived the collection whole");
  fiber_cleanup_results();
  assert(fiber_await(fiber) == first && "a held fiber's result outlives cleanup");
}

void test_valid_fiber_spawn(void) {
  void *fiber = spawn_fiber(test_function_1, NULL);
  assert(fiber != NULL && "spawn should answer a handle for a valid function");
  assert(fiber_await(fiber) == 42 && "fiber should return its function's value");
  Fiber *held = fiber_spawn_env(test_function_1, NULL);
  assert(held != NULL && fiber_join(held) == 42 && fiber_join(held) == 42 &&
         "the runtime's own hold joins the same value every time");
  fiber_release(held);
}

void test_repeated_fiber_await(void) {
  void *fiber = spawn_fiber(test_function_1, NULL);
  assert(fiber != NULL && "fiber should spawn for repeated await");

  int64_t first = fiber_await(fiber);
  int64_t second = fiber_await(fiber);
  assert(first == 42 && second == 42 &&
         "a reusable fiber should return the same result on every await");
}

void test_multiple_fibers(void) {
  void *fiber1 = spawn_fiber(test_function_1, NULL);
  void *fiber2 = spawn_fiber(test_function_2, NULL);

  assert(fiber1 != NULL && fiber2 != NULL && "both fibers should have handles");
  assert(fiber1 != fiber2 && "fibers should have different handles");
  assert(fiber_id(fiber1) > 0 && fiber_id(fiber2) == fiber_id(fiber1) + 1 &&
         "spawn numbers count spawns in order");

  int64_t result1 = fiber_await(fiber1);
  int64_t result2 = fiber_await(fiber2);

  assert(result1 == 42 && "first fiber should return 42");
  assert(result2 == 100 && "second fiber should return 100");
}

static void sleep_past_microsecond_word(void) {
  (void)fiber_sleep(INT64_C(4294968)); // 32-bit microseconds would wrap to 704us.
}

enum { SLEEP_MS = 40 };

static int64_t sleeps_inside_the_fiber(void *env) {
  (void)env;
  return fiber_sleep(SLEEP_MS);
}

// [CONCURRENCY-SLEEP] "blocks the current native thread for the given number
// of milliseconds. A duration less than or equal to zero returns immediately."
// The bound is a lower one: a sleep can only run long, never short.
void test_fiber_sleep(void) {
  assert(fiber_sleep(0) == 0);
  assert(fiber_sleep(-1) == 0);
  assert(fiber_sleep(INT64_MIN) == 0 && "the smallest duration is still non-positive");
  uint64_t started = osp_monotonic_ms();
  int64_t result = fiber_sleep(SLEEP_MS);
  assert(result == 0 && "fiber_sleep should return 0 on success");
  assert(osp_monotonic_ms() - started >= SLEEP_MS && "the thread blocked for the whole duration");
  void *sleeper = spawn_fiber(sleeps_inside_the_fiber, NULL);
  assert(sleeper != NULL && fiber_await(sleeper) == 0 && "a fiber sleeps its own thread");
  assert(osp_death_signal_within(sleep_past_microsecond_word, 1) ==
             OSP_DEATH_STALLED &&
         "[CONCURRENCY-SLEEP] a long sleep must not wrap to a short delay");
}

void test_fiber_stress(void) {
#define NUM_FIBERS 50
  void *fiber_ids[NUM_FIBERS];

  for (int i = 0; i < NUM_FIBERS; i++) {
    fiber_ids[i] = spawn_fiber(test_function_1, NULL);
    assert(fiber_ids[i] != NULL && "each fiber should have a handle");
  }

  for (int i = 0; i < NUM_FIBERS; i++) {
    int64_t result = fiber_await(fiber_ids[i]);
    assert(result == 42 && "each fiber should return 42");
  }
}

void test_concurrent_execution(void) {
  void *slow_fiber = spawn_fiber(slow_function, NULL);
  void *fast_fiber = spawn_fiber(test_function_1, NULL);

  int64_t fast_result = fiber_await(fast_fiber);
  assert(fast_result == 42 && "fast fiber should return 42");

  int64_t slow_result = fiber_await(slow_fiber);
  assert(slow_result == 999 && "slow fiber should return 999");
}

void test_fiber_done(void) {
  assert(fiber_done(NULL) == -1 && "fiber_done should return -1 for no handle");

  // The fiber parks on the gating channel until this test releases it, so
  // "still running" holds for as long as the test wants, not for 100 ms.
  assert(fiber_set_deterministic_mode(false) == 0);
  gating_channel = channel_create(1);
  assert(gating_channel != NULL);
  void *slow_fiber = spawn_fiber(channel_gated_function, NULL);
  assert(fiber_done(slow_fiber) == 0 &&
         "fiber_done should report 0 while the fiber is running");

  assert(channel_send(gating_channel, 999, 0) == 1 && "the fiber is released");
  int64_t slow_result = fiber_await(slow_fiber);
  assert(slow_result == 999 && "slow fiber should return 999");
  assert(fiber_done(slow_fiber) == 1 &&
         "fiber_done should report 1 after completion");
}

// [CONCURRENCY-YIELD] yield is a value-preserving passthrough on every path.
void test_fiber_yield_passthrough(void) {
  assert(fiber_yield(42) == 42);
  assert(fiber_yield(0) == 0);
  assert(fiber_yield(-7) == -7);
  assert(fiber_yield(INT64_MAX) == INT64_MAX);
}

static int64_t env_doubler(void *env) { return *(int64_t *)env * 2; }

// env_doubler turns the 21 an env spawn hands it into 42 on every form.
static void await_env_doubled(void *fiber) {
  assert(fiber != NULL && fiber_await(fiber) == 42 &&
         "an env fiber should double the environment value");
}

// The env-carrying spawn forms deliver the environment pointer to the thunk
// and reject a NULL function before scheduling.
void test_fiber_spawn_env_forms(void) {
  int64_t twenty_one = 21;
  Fiber *held = fiber_spawn_env(env_doubler, &twenty_one);
  assert(held != NULL && fiber_join(held) == 42);
  fiber_release(held);
  void *scalar = fiber_spawn_env_owned(env_doubler, &twenty_one, 0);
  void *managed = fiber_spawn_env_owned(env_doubler, &twenty_one, 1);
  assert(scalar != NULL && managed != NULL);
  await_env_doubled(scalar);
  await_env_doubled(managed);
  assert(fiber_spawn_env(NULL, &twenty_one) == NULL);
  assert(fiber_spawn_env_owned(NULL, &twenty_one, 0) == NULL);
}

// [CONCURRENCY-SPAWN-AWAIT]: a reusable fiber answers every await.
static void await_repeatedly(void *fiber, int64_t expected, int times) {
  for (int i = 0; i < times; i++) {
    assert(fiber_await(fiber) == expected &&
           "[CONCURRENCY-SPAWN-AWAIT] every await should return the value");
  }
}

// Deterministic mode executes fibers immediately with identical observable
// results — same values, same repeated-await semantics — and toggles cleanly.
void test_deterministic_mode(void) {
  assert(fiber_set_deterministic_mode(true) == 0);
  void *a = spawn_fiber(test_function_1, NULL);
  void *b = spawn_fiber(test_function_2, NULL);
  assert(a != NULL && b != NULL && a != b);
  // A queued deterministic fiber reports READY before it has run: execution
  // happens at the await, and a `while (!fiber_done(f))` poll would otherwise
  // spin forever with nothing to drive it (fiber_runtime.c's `is_deterministic`
  // early return). The contract is "safe to await", not "already finished".
  assert(fiber_done(a) == 1);
  assert(fiber_await(b) == 100); // executes the queue IN ORDER up to b
  assert(fiber_done(a) == 1);    // ...so a completed on the way
  await_repeatedly(a, 42, 2);    // repeated await still answers
  assert(fiber_yield(9) == 9);   // yield stays a passthrough here too
  int64_t env_val = 21;
  void *c = spawn_fiber(env_doubler, &env_val);
  await_env_doubled(c);
  // [CONCURRENCY-SPAWN-AWAIT]: "for a managed T, every await produces an
  // independently owned reference". Queued fibers take that +1 on the
  // deterministic path too, so a second await is never a use-after-release.
  void *owned = fiber_spawn_env_owned(env_doubler, &env_val, 1);
  assert(owned != NULL && owned != c);
  await_repeatedly(owned, 42, 3);
  assert(fiber_done(owned) == 1);
  // [CONCURRENCY-DETERMINISTIC] "yield therefore cannot switch fibers": the
  // queued setter stays queued through a yield and runs only when awaited.
  atomic_store(&ran_unawaited, false);
  void *queued = spawn_fiber(sets_a_flag, NULL);
  assert(fiber_yield(1) == 1 && !atomic_load(&ran_unawaited) && "yield runs no queued fiber");
  assert(fiber_await(queued) == 1 && atomic_load(&ran_unawaited));
  assert(fiber_set_deterministic_mode(false) == 0);
  void *d = spawn_fiber(test_function_1, NULL); // threaded mode works again
  assert(d != NULL && fiber_await(d) == 42);
}

enum { INLINE_FIBER_OPERATION = 23 };

static int64_t installed_inline_handler(void *env) {
  (void)env;
  void *handler = __osprey_handler_lookup_in(INLINE_FIBER_OPERATION, 0);
  if (handler == (void *)test_function_1) return 1;
  if (handler == (void *)test_function_2) return 2;
  return 0;
}

// [EFFECTS-FIBER-PERFORM]: queued fibers see the evidence at spawn and leave
// the awaiter's evidence in place, even when the queue runs on its stack.
static void test_inline_fiber_handler_isolation(void) {
  assert(fiber_set_deterministic_mode(true) == 0);
  void *outside = spawn_fiber(installed_inline_handler, NULL);
  assert(__osprey_handler_push_scoped(INLINE_FIBER_OPERATION, (void *)test_function_1, NULL,
                                    __osprey_handler_depth()) == 0);
  void *inside = spawn_fiber(installed_inline_handler, NULL);
  assert(__osprey_handler_pop() == 0);
  assert(__osprey_handler_push_scoped(INLINE_FIBER_OPERATION, (void *)test_function_2, NULL,
                                    __osprey_handler_depth()) == 0);
  assert(fiber_await(inside) == 1);
  assert(fiber_await(outside) == 0);
  assert(installed_inline_handler(NULL) == 2);
  assert(__osprey_handler_pop() == 0);
  assert(fiber_set_deterministic_mode(false) == 0);
}

extern int64_t osprey_monotonic_millis(void);
static _Atomic int64_t deadline_test_tick = -1;
static _Atomic int64_t deadline_test_live_since = -1;
int64_t fiber_test_monotonic_millis(void);

int64_t fiber_test_monotonic_millis(void) {
  int64_t tick = atomic_load(&deadline_test_tick);
  if (tick < 0) return osprey_monotonic_millis();
  int64_t since = atomic_load(&deadline_test_live_since);
  return since < 0 ? tick : tick + osprey_monotonic_millis() - since;
}

static int64_t commit_timed_value(void *env) {
  (void)env;
  atomic_store(&deadline_test_tick, 29);
  assert(!fiber_deadline_reached());
  assert(fiber_commit_result() == 1);
  atomic_store(&deadline_test_tick, 30);
  assert(fiber_commit_result() == 1 && !fiber_deadline_reached());
  return -1;
}

static int64_t commit_at_deadline(void *env) {
  (void)env;
  atomic_store(&deadline_test_tick, 30);
  assert(fiber_commit_result() == 0);
  assert(fiber_deadline_reached());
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
  assert(fiber_cutoff_ms(20, INT64_MIN) == 20);
  assert(fiber_cutoff_ms(20, 15) == 35);
  assert(fiber_cutoff_ms(INT64_MAX - 1, 2) == INT64_MAX);
  assert(fiber_ms_left(INT64_MAX - 1, INT64_MAX) == 1);
  assert(fiber_ms_left(INT64_MAX, INT64_MAX) == 0);
  assert(fiber_ms_left(-1, 35) == 0);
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
    atomic_store(&deadline_test_tick, -1);
  }
  assert(fiber_set_deterministic_mode(false) == 0);
}

// fiber_cleanup_results reclaims the fibers whose handles died without
// touching a fiber a handle still holds: the runtime stays fully usable.
void test_cleanup_results(void) {
  void *f = spawn_fiber(test_function_1, NULL);
  assert(fiber_await(f) == 42);
  fiber_cleanup_results();
  assert(fiber_await(f) == 42 && "a held fiber survives cleanup");
  void *g = spawn_fiber(test_function_2, NULL);
  assert(g != NULL && fiber_await(g) == 100);
  fiber_cleanup_results();
  assert(fiber_await(g) == 100 && fiber_done(g) == 1);
}

static void fiber_proc_event_sink(int64_t process_id, int64_t event_type,
                                  char *data) {
  (void)process_id;
  (void)event_type;
  (void)data;
}

static int stdout_cb_calls = 0;
static void fiber_proc_stdout_cb(char *data) {
  (void)data;
  stdout_cb_calls++;
}

// Spawn under the event sink and check the exit code comes back.
static int64_t await_exit_code(const char *command, int64_t expected) {
  int64_t pid = spawn_process_with_handler(command, fiber_proc_event_sink);
  assert(pid > 0 && fiber_await_process(pid) == expected &&
         "the process bridge should report the process's exit code");
  fiber_cleanup_process(pid);
  return pid;
}

// The callback form answers the exit code too, with or without a callback.
static void await_with_callback(void (*callback)(char *)) {
  int64_t pid = spawn_process_with_handler("true", fiber_proc_event_sink);
  assert(pid > 0 && fiber_await_process_with_callback(pid, callback) == 0 &&
         "the callback await form should report the exit code");
  fiber_cleanup_process(pid);
}

// The fiber-side process bridge forwards to the process runtime: exact exit
// codes come back through both await forms, invalid ids are rejected, and
// cleanup makes an id unknown.
void test_fiber_process_bridge(void) {
  assert(fiber_await_process(-1) == -1);
  assert(fiber_await_process(0) == -1);
  assert(fiber_await_process(999999) == -1);
  int64_t ok = await_exit_code("true", 0);
  assert(fiber_await_process(ok) == -1); // cleaned up: id no longer resolves
  (void)await_exit_code("sh -c 'exit 5'", 5);
  await_with_callback(fiber_proc_stdout_cb);
  await_with_callback(NULL); // NULL: plain await
}

#include "fiber_runtime_spec_tests.h"

void run_all_fiber_tests(void) {
  test_invalid_fiber_await();
  test_unawaited_fiber_finishes_its_thread();
  test_valid_fiber_spawn();
  test_repeated_fiber_await();
  test_multiple_fibers();
  test_fiber_sleep();
  test_fiber_done();
  test_concurrent_execution();
  test_fiber_stress();
  test_fiber_yield_passthrough();
  test_fiber_spawn_env_forms();
  test_deterministic_mode();
  test_inline_fiber_handler_isolation();
  test_timed_fiber_commit_and_expiry();
  test_timed_channel_waits();
  test_timed_threaded_await();
  test_cleanup_results();
  test_fiber_process_bridge();
  test_channel_fifo_and_wraparound();
  test_channel_capacity_is_the_buffered_count();
  test_channel_capacity_rejections();
  test_channel_handle_guards();
  test_channel_blocks_both_directions();
  test_cleanup_defers_while_a_fiber_runs();
  test_cleanup_keeps_what_a_held_channel_buffers();
  test_rejected_managed_send_releases_its_value();
  test_fiber_spec_permutations();
  run_fiber_handle_tests();

  puts("fiber runtime tests passed");
}

int main(void) {
  // First: later cases allocate from threads the collector does not know,
  // which turns collection off for the rest of the process.
  test_fibers_blocked_for_ever_are_found();
  test_managed_result_is_a_runtime_root();
  test_channel_select();
  test_channel_spec_permutations();
  run_all_fiber_tests();
  return 0;
}
