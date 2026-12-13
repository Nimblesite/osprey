// Spec-driven permutations for handles and sequential mode, included by
// fiber_handle_tests.c (size budget) and run inside its deterministic-mode
// window, before the queue-driven cases: [CONCURRENCY-DETERMINISTIC] (spawn
// order through the requested fiber, impossible awaits, timeouts run without
// the clock once nothing is queued), [CONCURRENCY-HANDLES] (spawn numbers,
// dead handles), [CONCURRENCY-SELECT] and [CONCURRENCY-CHANNEL-LIFETIME] (a
// dropped channel releases every value it still buffered).
#ifndef OSPREY_FIBER_HANDLE_SPEC_TESTS_H
#define OSPREY_FIBER_HANDLE_SPEC_TESTS_H

#define UNWRITTEN INT64_C(0x3C3C3C3C3C3C3C3C)
enum { QUEUE_LOG_MAX = 64, AT_ONCE_MS = 1000 };

// --- [CONCURRENCY-DETERMINISTIC] ---------------------------------------------
// "spawn queues computations without creating pthreads. await executes queued
// computations in spawn order through the requested fiber" and "fiberDone
// returns 1 for a queued fiber": through the `through`-th of `count` queued
// fibers, exactly those queued no later have run, in spawn order.
static int64_t queue_log[QUEUE_LOG_MAX];
static size_t queue_log_len;
static void *queue_fibers[QUEUE_LOG_MAX];

static int64_t logs_its_index(void *index) {
  queue_log[queue_log_len++] = (intptr_t)index;
  return (intptr_t)index;
}

static void spawn_logged_queue(int64_t count) {
  queue_log_len = 0;
  for (int64_t i = 0; i < count; i++) {
    queue_fibers[i] = spawn_fiber(logs_its_index, as_env(i));
    assert(queue_fibers[i] != NULL && fiber_done(queue_fibers[i]) == 1 && "a queued fiber reports done");
  }
  assert(queue_log_len == 0 && "nothing has run: spawn only queued them");
}

static void check_queue_ran_in_spawn_order(int64_t through) {
  assert(queue_log_len == (size_t)through + 1 && "exactly the fibers queued no later have run");
  for (size_t i = 0; i < queue_log_len; i++) {
    assert(queue_log[i] == (int64_t)i && "queued fibers run in spawn order");
  }
}

static const struct {
  int64_t count;
  int64_t through;
} QUEUE_CASES[] = {{1, 0}, {2, 0}, {2, 1}, {3, 1}, {31, 15}, {32, 16}, {33, 16}, {33, 32}, {64, 63}};

static void check_await_drives_the_queue(int64_t count, int64_t through) {
  spawn_logged_queue(count);
  assert(fiber_await(queue_fibers[through]) == through);
  check_queue_ran_in_spawn_order(through);
  assert(fiber_await(queue_fibers[count - 1]) == count - 1 && "the last queued fiber runs the rest");
  check_queue_ran_in_spawn_order(count - 1);
  for (int64_t i = 0; i < count; i++) {
    assert(fiber_await(queue_fibers[i]) == i && "and every await still answers afterwards");
  }
}

// "An await that nothing on the stack could ever answer, such as a fiber
// awaiting itself, returns -1 in the native runtime": a fiber awaiting itself
// and a ring of two or three each awaiting the next answer -1 and hang nothing.
static void *ring_slots[3];

static int64_t awaits_its_slot(void *slot) { return fiber_await(*(void **)slot); }

static void check_awaiting_a_ring_answers(int64_t ring) {
  void *fibers[3];
  for (int64_t i = 0; i < ring; i++) {
    fibers[i] = spawn_fiber(awaits_its_slot, &ring_slots[i]);
    assert(fibers[i] != NULL);
  }
  for (int64_t i = 0; i < ring; i++) {
    ring_slots[i] = fibers[(i + 1) % ring];
  }
  for (int64_t i = 0; i < ring; i++) {
    assert(fiber_await(fibers[i]) == -1 && "a fiber nothing on the stack can answer");
  }
}

static const int64_t RING_SIZES[] = {1, 2, 3};

static void check_impossible_awaits(void) {
  for (size_t i = 0; i < sizeof RING_SIZES / sizeof RING_SIZES[0]; i++) {
    check_awaiting_a_ring_answers(RING_SIZES[i]);
  }
  void *after = spawn_fiber(doubled, as_env(21));
  assert(fiber_await(after) == 42 && "the queue still answers after an impossible await");
}

// --- [CONCURRENCY-SELECT] ----------------------------------------------------
// "Once none is left, _ or timeout runs without waiting for the clock": with
// no fiber queued and no arm ready, every timeout answers at once.
static const int64_t QUEUED_FREE_TIMEOUTS[] = {0, 1, 1000, 60000, INT64_MAX};

static void check_timeout_runs_at_once(int64_t timeout) {
  int64_t received = UNWRITTEN;
  int64_t kinds[] = {0};
  int64_t words[] = {0};
  void *empty = channel_create(1);
  void *ids[] = {empty};
  assert(empty != NULL);
  // Freeze the controlled clock: waiting for any positive timeout would hang,
  // so returning 1 at the same tick proves immediate expiry under any CI load.
  fiber_test_clock_freeze(50000);
  assert(channel_select(1, kinds, ids, words, &received, timeout) == 1 && "nothing queued, nothing ready");
  assert(received == UNWRITTEN && "a timeout arm writes no value");
  assert(fiber_test_clock_now() == 50000 && "without waiting for the clock");
  fiber_test_clock_unfreeze();
}

static void check_timeouts_run_at_once(void) {
  for (size_t i = 0; i < sizeof QUEUED_FREE_TIMEOUTS / sizeof QUEUED_FREE_TIMEOUTS[0]; i++) {
    check_timeout_runs_at_once(QUEUED_FREE_TIMEOUTS[i]);
  }
}

// --- [CONCURRENCY-HANDLES] ---------------------------------------------------
// "spawn numbers count spawns in order": over a run of spawns, each number is
// the previous plus one, whatever the run's length, and every fiber answers.
static const int64_t SPAWN_RUNS[] = {1, 2, 3, 31, 32, 33};

static void check_spawn_numbers_count(int64_t run) {
  void *first = spawn_fiber(doubled, as_env(0));
  int64_t previous = fiber_id(first);
  assert(first != NULL && previous > 0 && fiber_await(first) == 0);
  for (int64_t i = 1; i <= run; i++) {
    void *fiber = spawn_fiber(doubled, as_env(i));
    assert(fiber != NULL && fiber_id(fiber) == previous + 1 && "the next spawn number");
    assert(fiber_await(fiber) == 2 * i);
    previous = fiber_id(fiber);
  }
}

// "fiberDone ... the native runtime returns -1 for an invalid handle": a
// handle holding no fiber, as one whose spawn was refused does, and no handle
// at all, answer -1 from every probe and allocate nothing.
static void *empty_fiber_handle(void) {
  void **handle = osp_alloc_tagged(3 * sizeof(void *), OSP_MEM_FIBER_HANDLE);
  assert(handle != NULL);
  memset(handle, 0, 3 * sizeof(void *)); // the collector hands out unzeroed blocks
  return handle;
}

static void check_dead_fiber_handle(void *dead) {
  long live = test_alloc_live();
  assert(fiber_await(dead) == -1 && "await probes a handle holding no fiber");
  assert(fiber_done(dead) == -1 && "done probes a handle holding no fiber");
  assert(fiber_id(dead) == -1 && "a handle holding no fiber has no spawn number");
  assert(test_alloc_live() == live && "and none of them allocated");
}

void test_fiber_handle_allocation_permutations(void) {
  check_dead_fiber_handle(NULL);
  check_dead_fiber_handle(empty_fiber_handle());
}

// --- [CONCURRENCY-CHANNEL-LIFETIME] -----------------------------------------
// "The last holder to let go frees the channel, its buffer and its
// synchronisation, and releases every value that was sent and never received":
// over many rounds, a channel dropped with a managed value still buffered
// leaves nothing behind per channel; a value a piece would show.
enum { VALUE_BYTES = 24 };

static void make_use_and_drop_channels_holding_values(void) {
  for (int64_t i = 0; i < MANY; i++) {
    void *channel = channel_create(CHANNEL_SLOTS);
    void *taken = osp_alloc_tagged(VALUE_BYTES, OSP_MEM_RAW);
    void *kept = osp_alloc_tagged(VALUE_BYTES, OSP_MEM_RAW);
    assert(channel != NULL && taken != NULL && kept != NULL);
    assert(channel_send(channel, (int64_t)(uintptr_t)taken, 1) == 1);
    assert(channel_recv(channel) == (int64_t)(uintptr_t)taken && "recv adopts the value");
    assert(channel_send(channel, (int64_t)(uintptr_t)kept, 1) == 1 && "a value still buffered at the drop");
  }
  osp_collect();
  fiber_cleanup_results();
}

// Entry point for the reclamation case, called by run_fiber_handle_tests right
// after its plain sibling: a collection still runs there, and does not once the
// thread-limit probe has left threads that usleep (unparked) behind.
void test_dropped_channels_release_what_they_buffer(void) {
  size_t per_channel = kept_per_dropped(make_use_and_drop_channels_holding_values);
  printf("  %zu bytes kept per dropped channel holding a value\n", per_channel);
  assert(per_channel < RECLAIMED_BYTES_MAX);
}

// Entry point for the sequential-mode cases, inside fiber_handle_tests.c's
// deterministic-mode window.
void run_fiber_handle_spec_tests(void) {
  for (size_t i = 0; i < sizeof QUEUE_CASES / sizeof QUEUE_CASES[0]; i++) {
    check_await_drives_the_queue(QUEUE_CASES[i].count, QUEUE_CASES[i].through);
  }
  check_impossible_awaits();
  check_timeouts_run_at_once();
  for (size_t i = 0; i < sizeof SPAWN_RUNS / sizeof SPAWN_RUNS[0]; i++) {
    check_spawn_numbers_count(SPAWN_RUNS[i]);
  }
  printf("  ok  handle spec permutations\n");
}

#endif // OSPREY_FIBER_HANDLE_SPEC_TESTS_H
