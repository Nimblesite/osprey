// [ERR-FIBER-SERVER-DEADLINE] End-to-end scheduler and deadline journeys for
// `fiber_run_with_deadline` (`fiber_waits.h`), included by
// `fiber_runtime_spec_tests.h`.
#ifndef OSPREY_FIBER_DEADLINE_SPEC_TESTS_H
#define OSPREY_FIBER_DEADLINE_SPEC_TESTS_H

typedef struct {
  void *req;
  void *resp;
} DeadlineEchoPair;

static int64_t deadline_echo_worker(void *raw) {
  DeadlineEchoPair *pair = (DeadlineEchoPair *)raw;
  int64_t v = channel_recv(pair->req);
  assert(channel_send(pair->resp, v + 7, 0) == 1);
  return v + 7;
}

static int64_t deadline_committed_journey(void *raw) {
  assert(*osp_fiber_poll_armed_ptr() == 1);
  assert(!fiber_deadline_reached() && !fiber_deadline_expired());
  DeadlineEchoPair pair = {channel_create(2), channel_create(2)};
  assert(pair.req != NULL && pair.resp != NULL);
  void *child = spawn_fiber(deadline_echo_worker, &pair);
  assert(child != NULL && channel_send(pair.req, *(int64_t *)raw, 0) == 1);
  assert(fiber_sleep(1) == 0);
  int64_t reply = channel_recv(pair.resp);
  assert(reply == *(int64_t *)raw + 7 && fiber_await(child) == reply);
  char *payload = (char *)osp_alloc_tagged(16, OSP_MEM_RAW);
  assert(payload != NULL);
  memcpy(payload, "ok-42", 6);
  return (int64_t)(uintptr_t)payload;
}

static int64_t deadline_overrun_journey(void *raw) {
  assert(*osp_fiber_poll_armed_ptr() == 1 && !fiber_deadline_reached());
  atomic_store(&deadline_test_live_since, osprey_monotonic_millis());
  assert(fiber_sleep(40) == 0);
  while (!fiber_deadline_reached()) {
    assert(fiber_sleep(1) == 0);
  }
  assert(fiber_deadline_expired());
  (*(int *)raw)++;
  char *payload = (char *)osp_alloc_tagged(16, OSP_MEM_RAW);
  assert(payload != NULL);
  memcpy(payload, "late", 5);
  return (int64_t)(uintptr_t)payload;
}

static int64_t deadline_never_runs(void *raw) {
  *(int *)raw = 1;
  return 999;
}

static int64_t deadline_tick_advance_journey(void *raw) {
  atomic_store(&deadline_test_tick, *(int64_t *)raw);
  return 77;
}

static void check_pre_expired_deadlines(bool expect_armed_after) {
  int ran = 0;
  int64_t out = -1;
  assert(fiber_run_with_deadline(0, deadline_never_runs, &ran, &out) == 0);
  assert(ran == 0 && out == 0);
  assert(fiber_run_with_deadline(-5, deadline_never_runs, &ran, NULL) == 0);
  assert(ran == 0 && *osp_fiber_poll_armed_ptr() == (expect_armed_after ? 1 : 0));
}

// [CANCEL-FINALLY] A shielded stretch has no deadline, however deep; past its
// end the deadline that came meanwhile holds again.
static int64_t deadline_shielded_journey(void *raw) {
  Fiber *self = fiber_current();
  assert(self != NULL && *osp_fiber_poll_armed_ptr() == 1);
  fiber_shield_enter();
  atomic_store(&deadline_test_tick, *(int64_t *)raw + 1000);
  assert(*osp_fiber_poll_armed_ptr() == 0 && fiber_deadline_remaining_ms() == -1);
  assert(!fiber_deadline_reached() && !fiber_deadline_expired());
  fiber_shield_enter();
  fiber_shield_leave();
  assert(*osp_fiber_poll_armed_ptr() == 0 && !fiber_deadline_reached());
  fiber_shield_leave();
  assert(*osp_fiber_poll_armed_ptr() == 1 && fiber_deadline_reached() && fiber_deadline_expired());
  fiber_shield_enter(); // an expired fiber's `finally`
  assert(!fiber_deadline_reached() && !fiber_deadline_expired());
  assert(fiber_deadline_remaining_ms() == -1 && *osp_fiber_poll_armed_ptr() == 0);
  fiber_shield_leave();
  assert(fiber_deadline_remaining_ms() == 0 && fiber_current() == self);
  return 0;
}

static void check_shielded_deadline(void) {
  int64_t now = osprey_monotonic_millis();
  fiber_test_clock_freeze(now);
  assert(fiber_run_with_deadline(15, deadline_shielded_journey, &now, NULL) == 0);
  fiber_test_clock_unfreeze();
}

static void check_run_with_deadline_suite(bool expect_armed_after) {
  int64_t seed = 35, out = -1;
  assert(fiber_run_with_deadline(2000, deadline_committed_journey, &seed, &out) == 1);
  assert(out != 0 && memcmp((const void *)(uintptr_t)out, "ok-42", 6) == 0);
  assert(*osp_fiber_poll_armed_ptr() == (expect_armed_after ? 1 : 0));
  check_pre_expired_deadlines(expect_armed_after);
  int overruns = 0;
  out = 0;
  fiber_test_clock_freeze(osprey_monotonic_millis());
  assert(fiber_run_with_deadline(15, deadline_overrun_journey, &overruns, &out) == 0);
  fiber_test_clock_unfreeze();
  assert(overruns == 1 && out != 0 && memcmp((const void *)(uintptr_t)out, "late", 5) == 0);
  assert(*osp_fiber_poll_armed_ptr() == (expect_armed_after ? 1 : 0));
}

static int64_t deadline_nested_outer_worker(void *raw) {
  (void)raw;
  assert(*osp_fiber_poll_armed_ptr() == 1 && !fiber_deadline_expired());
  check_run_with_deadline_suite(true);
  assert(!fiber_deadline_expired() && fiber_commit_result() == 1);
  return 420;
}

static void test_fiber_run_with_deadline_journeys(void) {
  check_shielded_deadline();
  // Real-clock journeys on untimed main thread (caller == NULL).
  assert(*osp_fiber_poll_armed_ptr() == 0);
  check_run_with_deadline_suite(false);
  // Nested inside an outer timed fiber (caller != NULL): outer deadline survives.
  void *outer = fiber_spawn_env_timed(deadline_nested_outer_worker, NULL, 0, 10000,
                                      deadline_failure_value);
  assert(outer != NULL && fiber_await(outer) == 420);
  assert(*osp_fiber_poll_armed_ptr() == 0);
  // Controlled-clock boundary: tick 109 commits, tie at tick 110 expires while returning out_result.
  int64_t before = 109, tie = 110, out = 0;
  fiber_test_clock_freeze(100);
  assert(fiber_run_with_deadline(10, deadline_tick_advance_journey, &before, &out) == 1);
  assert(out == 77);
  fiber_test_clock_freeze(100);
  assert(fiber_run_with_deadline(10, deadline_tick_advance_journey, &tie, &out) == 0);
  assert(out == 77);
  fiber_test_clock_unfreeze();
}

#endif // OSPREY_FIBER_DEADLINE_SPEC_TESTS_H
