// The handler-arm turn under many threads [EFFECTS-FIBER-PERFORM]: random arms
// that nest, that give up when their budget is spent and that hold the turn
// while others ask for it. Included only by effects_runtime_tests.c.
#ifndef OSPREY_EFFECTS_TURN_TESTS_H
#define OSPREY_EFFECTS_TURN_TESTS_H

#define TURN_THREADS 8
#define TURN_ARMS 4000
#define TURN_NESTING 5

static _Atomic int turn_holders;     // threads inside an arm now
static _Atomic long turns_taken, turns_refused;
static long turn_plain_count;        // written by whoever holds the turn, with no lock of its own

static int64_t spent_budget(void) { return 0; }
static int64_t short_budget(void) { return 1; }

// An arm that performs again `depth` times inside itself. It keeps its turn all
// the way down and up, so an expired budget never stops a nested arm.
static void nested_arms(int depth) {
  const void *mine = osp_effect_turn_current();
  assert(mine != NULL && atomic_load(&turn_holders) == 1);
  if (depth == 0) return;
  OspEffectTurn inner = {0};
  assert(osp_effect_turn_enter(&inner, spent_budget) == 1);
  assert(osp_effect_turn_current() == mine);
  nested_arms(depth - 1);
  osp_effect_turn_leave(&inner);
  assert(osp_effect_turn_current() == mine && atomic_load(&turn_holders) == 1);
}

static void one_arm(unsigned *seed) {
  static const OspTurnBudget budgets[] = {NULL, NULL, short_budget, spent_budget};
  OspEffectTurn turn = {0};
  OspTurnBudget budget = budgets[rand_r(seed) % 4];
  if (osp_effect_turn_enter(&turn, budget) == 0) {
    assert(budget != NULL && osp_effect_turn_current() == NULL);
    osp_effect_turn_leave(&turn); // a turn that was refused has nothing to give back
    atomic_fetch_add(&turns_refused, 1);
    return;
  }
  assert(atomic_fetch_add(&turn_holders, 1) == 0);
  long before = turn_plain_count;
  nested_arms(rand_r(seed) % TURN_NESTING);
  if (rand_r(seed) % 16 == 0) sched_yield();
  turn_plain_count = before + 1;
  assert(atomic_fetch_sub(&turn_holders, 1) == 1);
  atomic_fetch_add(&turns_taken, 1);
  osp_effect_turn_leave(&turn);
  assert(osp_effect_turn_current() == NULL);
}

static void *turn_thread(void *raw) {
  unsigned seed = (unsigned)(uintptr_t)raw;
  for (int i = 0; i < TURN_ARMS; i++) one_arm(&seed);
  return NULL;
}

static void t_one_arm_runs_at_a_time(void) {
  osp_mem_notify_multithreaded();
  // Held here first, so that every thread starts by asking for a taken turn.
  OspEffectTurn held = {0};
  CHECK(osp_effect_turn_enter(&held, NULL) == 1);
  pthread_t threads[TURN_THREADS];
  for (uintptr_t i = 0; i < TURN_THREADS; i++) {
    CHECK(pthread_create(&threads[i], NULL, turn_thread, (void *)(i + 1)) == 0);
  }
  while (atomic_load(&turns_refused) == 0) sched_yield();
  CHECK(atomic_load(&turns_taken) == 0);
  osp_effect_turn_leave(&held);
  for (int i = 0; i < TURN_THREADS; i++) CHECK(pthread_join(threads[i], NULL) == 0);
  CHECK(turns_taken + turns_refused == (long)TURN_THREADS * TURN_ARMS);
  CHECK(turn_plain_count == turns_taken && turns_taken > TURN_ARMS);
  // Every turn came back: one more is free at once, with no budget to wait on.
  CHECK(osp_effect_turn_enter(&held, spent_budget) == 1);
  osp_effect_turn_leave(&held);
  CHECK(osp_effect_turn_current() == NULL);
}

#endif
