// Spec-driven permutations for the channel surface, included at the end of
// fiber_channel_tests.c (so that TU and this one stay under the size budget):
// [CONCURRENCY-CHANNEL] (every word crosses whole, the buffer blocks at every
// capacity, a managed value is returned as the reference send owned),
// [CONCURRENCY-CHANNEL-LIFETIME] (every operation on a dead handle fails
// without touching memory; a refused creation owns nothing) and
// [CONCURRENCY-SELECT] (the first ready arm in source order is the only
// operation performed; timeouts). Run from fiber_runtime_tests.c's main while
// the collector is still on.
#ifndef OSPREY_FIBER_CHANNEL_SPEC_TESTS_H
#define OSPREY_FIBER_CHANNEL_SPEC_TESTS_H

// A word no case sends or loads: "no value" in the tables below.
#define NO_WORD INT64_C(0x7BAD0BAD0BAD0BAD)
// What `received` holds before a select: a chosen send arm must leave it there.
#define UNTOUCHED INT64_C(0x5A5A5A5A5A5A5A5A)

// --- [CONCURRENCY-CHANNEL] ---------------------------------------------------
// "recv returns T with its FULL representation ... A backend MUST preserve ...
// It must never unwrap or reinterpret the channel element": every word crosses
// the ring unchanged through send/recv and through a select receive arm, on a
// one-word channel, a two-word one and one past a word.
static const int64_t CROSSING_WORDS[] = {
    0, 1, -1, 2, 31, 32, 33, INT32_MAX, INT32_MIN,
    INT64_C(1) << 32, -(INT64_C(1) << 32), INT64_MAX, INT64_MIN,
    INT64_C(0x5555555555555555), -INT64_C(0x5555555555555555), INT64_C(1) << 62,
};
static const int64_t CROSSING_CAPACITIES[] = {1, 2, 33};

static void check_word_crosses_whole(int64_t capacity, int64_t word) {
  int64_t received = UNTOUCHED;
  int64_t kinds[] = {0};
  int64_t words[] = {0};
  void *channel = channel_create(capacity);
  void *ids[] = {channel};
  assert(channel != NULL);
  assert(channel_send(channel, word, 0) == 1);
  assert(channel_recv(channel) == word && "send and recv deliver the word whole");
  assert(channel_send(channel, word, 0) == 1);
  assert(channel_select(1, kinds, ids, words, &received, 0) == 0);
  assert(received == word && "a select receive arm delivers the word whole");
  assert(channel_select(1, kinds, ids, words, &received, 0) == 1 && "and took it");
}

static void check_every_word_crosses_whole(void) {
  for (size_t c = 0; c < sizeof CROSSING_CAPACITIES / sizeof CROSSING_CAPACITIES[0]; c++) {
    for (size_t w = 0; w < sizeof CROSSING_WORDS / sizeof CROSSING_WORDS[0]; w++) {
      check_word_crosses_whole(CROSSING_CAPACITIES[c], CROSSING_WORDS[w]);
    }
  }
}

// "send ... Block while the buffer is full, then append value": at every
// capacity, on either side of a word, the buffer holds exactly that many words,
// the next send parks its fiber on `not_full`, and the drain resumes it in
// FIFO order with nothing lost.
static const int64_t BLOCKING_CAPACITIES[] = {1, 2, 31, 32, 33, 64};

static void *overfilled_channel;
static int64_t overfilled_value;

static int64_t sends_one_more(void *env) {
  (void)env;
  return channel_send(overfilled_channel, overfilled_value, 0);
}

static void check_send_blocks_at(int64_t capacity) {
  int parked = fiber_channel_waits();
  overfilled_channel = channel_create(capacity);
  assert(overfilled_channel != NULL);
  for (int64_t i = 0; i < capacity; i++) {
    assert(channel_send(overfilled_channel, i, 0) == 1 && "the buffer holds `capacity` words");
  }
  overfilled_value = capacity;
  void *sender = spawn_fiber(sends_one_more, NULL);
  assert(sender != NULL);
  wait_for_channel_waits(parked + 1);
  assert(fiber_done(sender) == 0 && "the next send is parked while the buffer is full");
  for (int64_t i = 0; i <= capacity; i++) {
    assert(channel_recv(overfilled_channel) == i && "the drain resumes the sender in FIFO order");
  }
  assert(fiber_await(sender) == 1 && "the parked send reported success");
  assert(fiber_done(sender) == 1);
}

// "A managed T handed to send is OWNED by the channel until a recv takes it":
// recv hands back the very reference send owned, in send order, and the block
// behind it is whole.
enum { MANAGED_VALUES = 5, MANAGED_BLOCK = 24 };

static void check_managed_values_come_back_whole(void) {
  unsigned char *values[MANAGED_VALUES];
  void *channel = channel_create(MANAGED_VALUES);
  assert(channel != NULL);
  for (size_t i = 0; i < MANAGED_VALUES; i++) {
    values[i] = osp_alloc_tagged(MANAGED_BLOCK, OSP_MEM_RAW);
    assert(values[i] != NULL);
    memset(values[i], (int)i + 1, MANAGED_BLOCK);
    assert(channel_send(channel, (int64_t)(uintptr_t)values[i], 1) == 1);
  }
  for (size_t i = 0; i < MANAGED_VALUES; i++) {
    unsigned char *got = (unsigned char *)(uintptr_t)channel_recv(channel);
    assert(got == values[i] && "recv hands back the reference send owned, in order");
    for (size_t b = 0; b < MANAGED_BLOCK; b++) {
      assert(got[b] == (unsigned char)(i + 1) && "and the block behind it is whole");
    }
  }
}

// --- [CONCURRENCY-CHANNEL-LIFETIME] -----------------------------------------
// "every runtime operation on no handle, or on a handle that holds no channel,
// fails without touching memory": a plain send, a receive and a select over
// receive and send arms, for every shape of word, leave the out-parameter
// alone and allocate nothing.
static const int64_t DEAD_HANDLE_WORDS[] = {0, 1, -1, INT32_MAX, INT32_MIN, INT64_MAX, INT64_MIN};

static void check_dead_handle_operation(void *dead, int64_t word) {
  int64_t received = UNTOUCHED;
  int64_t kinds[] = {0, 1};
  void *ids[] = {dead, dead};
  int64_t words[] = {word, word};
  long live = test_alloc_live();
  assert(channel_send(dead, word, 0) == 0 && "a plain send fails");
  assert(channel_recv(dead) == -1 && "a receive fails");
  assert(channel_select(2, kinds, ids, words, &received, 0) == 2 && "no arm on a dead handle is ready");
  assert(received == UNTOUCHED && "a failed select writes no value");
  assert(test_alloc_live() == live && "and none of them allocated");
}

static void check_dead_handle_words(void *dead) {
  for (size_t w = 0; w < sizeof DEAD_HANDLE_WORDS / sizeof DEAD_HANDLE_WORDS[0]; w++) {
    check_dead_handle_operation(dead, DEAD_HANDLE_WORDS[w]);
  }
}

// "Channel(capacity) answers ... Error when the C entry point channel_create
// answers no handle for a capacity it cannot honour. Nothing aborts": a
// refused block inside the creation (its record or its buffer) answers NULL,
// the refusal owns nothing, and the next channel is answered as usual. The
// collector's own allocations (a page, a sweep) are not the runtime's, so a
// collection runs first and the refusal point is probed: the mallocs after
// the handle are the record, then the buffer.
enum { REFUSAL_PROBES = 4 };

static bool probe_a_refused_channel(long allocations_before_refusal) {
  osp_collect(); // pressure back under the threshold: nothing collects mid-creation
  long live = test_alloc_live();
  test_alloc_fail_after(allocations_before_refusal);
  void *refused = channel_create(1);
  test_alloc_fail_off();
  if (refused != NULL) { // the probe landed outside the creation: a working channel
    assert(channel_send(refused, 1, 0) == 1 && channel_recv(refused) == 1);
    return false;
  }
  assert(test_alloc_live() <= live && "the refusal owns nothing");
  void *after = channel_create(1);
  assert(after != NULL && "the runtime keeps answering channels after a refusal");
  assert(channel_send(after, 1, 0) == 1 && channel_recv(after) == 1);
  return true;
}

static void check_refused_channels_own_nothing(void) {
  bool refused = false;
  for (long n = 0; n < REFUSAL_PROBES && !refused; n++) {
    refused = probe_a_refused_channel(n);
  }
  assert(refused && "a channel the allocator cannot back is refused, never aborted");
}

// --- [CONCURRENCY-SELECT] ----------------------------------------------------
// "The first ready arm in source order runs ... and is the only operation
// performed": each row names up to three arms, each on a channel of its own
// that is empty or holds a word, the arm that must run, what a chosen receive
// arm answers, and what every channel must hold afterwards.
// With no arm ready, select answers the arm count.
enum { R = 0, S = 1 };

typedef struct {
  const char *name;
  int arms;
  int64_t kinds[3];
  int64_t loaded[3];
  int64_t words[3];
  int64_t expected;
  int64_t received;
  int64_t after[3];
} SelectCase;

static const SelectCase SELECT_CASES[] = {
    // name, arms, kinds, loaded, words, expected arm, received, after
    {"one receive, empty", 1, {R, R, R}, {NO_WORD, NO_WORD, NO_WORD}, {0, 0, 0}, 1, UNTOUCHED, {NO_WORD, NO_WORD, NO_WORD}},
    {"one receive, loaded", 1, {R, R, R}, {7, NO_WORD, NO_WORD}, {0, 0, 0}, 0, 7, {NO_WORD, NO_WORD, NO_WORD}},
    {"one send, empty", 1, {S, S, S}, {NO_WORD, NO_WORD, NO_WORD}, {5, 0, 0}, 0, UNTOUCHED, {5, NO_WORD, NO_WORD}},
    {"one send, full", 1, {S, S, S}, {9, NO_WORD, NO_WORD}, {5, 0, 0}, 1, UNTOUCHED, {9, NO_WORD, NO_WORD}},
    {"receive empty, receive loaded", 2, {R, R, R}, {NO_WORD, 2, NO_WORD}, {0, 0, 0}, 1, 2, {NO_WORD, NO_WORD, NO_WORD}},
    {"receive one, receive two", 2, {R, R, R}, {1, 2, NO_WORD}, {0, 0, 0}, 0, 1, {NO_WORD, 2, NO_WORD}},
    {"receive empty, send empty", 2, {R, S, R}, {NO_WORD, NO_WORD, NO_WORD}, {0, 3, 0}, 1, UNTOUCHED, {NO_WORD, 3, NO_WORD}},
    {"send full, receive empty", 2, {S, R, R}, {8, NO_WORD, NO_WORD}, {3, 0, 0}, 2, UNTOUCHED, {8, NO_WORD, NO_WORD}},
    {"send full, receive loaded", 2, {S, R, R}, {8, 9, NO_WORD}, {3, 0, 0}, 1, 9, {8, NO_WORD, NO_WORD}},
    {"receive empty, send full, receive loaded", 3, {R, S, R}, {NO_WORD, 8, 3}, {0, 3, 0}, 2, 3, {NO_WORD, 8, NO_WORD}},
    {"send, send, receive: all empty", 3, {S, S, R}, {NO_WORD, NO_WORD, NO_WORD}, {1, 2, 0}, 0, UNTOUCHED, {1, NO_WORD, NO_WORD}},
    {"receive INT64_MIN, send, send", 3, {R, S, S}, {INT64_MIN, NO_WORD, NO_WORD}, {0, 1, 2}, 0, INT64_MIN, {NO_WORD, NO_WORD, NO_WORD}},
    {"receive empty, receive empty, send empty", 3, {R, R, S}, {NO_WORD, NO_WORD, NO_WORD}, {0, 0, 6}, 2, UNTOUCHED, {NO_WORD, NO_WORD, 6}},
    {"send full, send full, receive INT64_MAX", 3, {S, S, R}, {4, 5, INT64_MAX}, {1, 2, 0}, 2, INT64_MAX, {4, 5, NO_WORD}},
    {"receive zero, send full", 2, {R, S, R}, {0, 5, NO_WORD}, {0, 1, 0}, 0, 0, {NO_WORD, 5, NO_WORD}},
    {"receive -1, receive -2, receive -3", 3, {R, R, R}, {-1, -2, -3}, {0, 0, 0}, 0, -1, {NO_WORD, -2, -3}},
    {"send, send: only the first", 2, {S, S, R}, {NO_WORD, NO_WORD, NO_WORD}, {11, 12, 0}, 0, UNTOUCHED, {11, NO_WORD, NO_WORD}},
    {"three receives, all empty", 3, {R, R, R}, {NO_WORD, NO_WORD, NO_WORD}, {0, 0, 0}, 3, UNTOUCHED, {NO_WORD, NO_WORD, NO_WORD}},
};

// What channel `channel` holds right now: its one word, or NO_WORD when empty.
static int64_t held_word(void *channel) {
  int64_t kinds[] = {0};
  int64_t words[] = {0};
  void *only[] = {channel};
  int64_t held = UNTOUCHED;
  if (channel_select(1, kinds, only, words, &held, 0) != 0) {
    return NO_WORD;
  }
  return held;
}

static void check_select_case(const SelectCase *c) {
  void *channels[3] = {NULL, NULL, NULL};
  int64_t received = UNTOUCHED;
  for (int i = 0; i < c->arms; i++) {
    channels[i] = channel_create(1);
    assert(channels[i] != NULL);
    if (c->loaded[i] != NO_WORD) {
      assert(channel_send(channels[i], c->loaded[i], 0) == 1);
    }
  }
  assert(channel_select(c->arms, c->kinds, channels, c->words, &received, 0) == c->expected &&
         c->name); // the first ready arm in source order runs, or none
  assert(received == c->received && "a chosen receive answers its word; nothing else writes it");
  for (int i = 0; i < c->arms; i++) {
    assert(held_word(channels[i]) == c->after[i] &&
           "only the chosen arm changed its channel, and exactly as the case says");
  }
}

static void check_select_cases(void) {
  for (size_t i = 0; i < sizeof SELECT_CASES / sizeof SELECT_CASES[0]; i++) {
    check_select_case(&SELECT_CASES[i]);
  }
}

// "otherwise the select blocks until an arm is ready": every negative timeout,
// the smallest included, waits for an arm that another thread makes ready.
static const int64_t NEGATIVE_TIMEOUTS[] = {-1, -2, -1000, INT64_MIN};

static void check_negative_timeout_waits(int64_t timeout) {
  int64_t received = UNTOUCHED;
  int64_t kinds[] = {0};
  int64_t words[] = {0};
  void *late = channel_create(1);
  void *ids[] = {late};
  pthread_t sender;
  assert(late != NULL && pthread_create(&sender, NULL, select_late_sender, &late) == 0);
  assert(channel_select(1, kinds, ids, words, &received, timeout) == 0);
  assert(received == 77 && "any negative timeout waits for the arm");
  assert(pthread_join(sender, NULL) == 0);
}

static void check_negative_timeouts_wait_for_an_arm(void) {
  for (size_t i = 0; i < sizeof NEGATIVE_TIMEOUTS / sizeof NEGATIVE_TIMEOUTS[0]; i++) {
    check_negative_timeout_waits(NEGATIVE_TIMEOUTS[i]);
  }
}

// "timeout runs when the time has passed (timeout(0) is _)": with nothing
// ready, zero answers at once and a positive timeout lasts at least its time.
enum { TIMEOUT_SLACK_MS = 1000 };

static const struct {
  int64_t timeout;
  bool waits;
} TIMEOUT_CASES[] = {{0, false}, {1, true}, {5, true}, {20, true}};

static void check_nothing_ready_times_out(int64_t timeout, bool waits) {
  int64_t received = UNTOUCHED;
  int64_t kinds[] = {0};
  int64_t words[] = {0};
  void *empty = channel_create(1);
  void *ids[] = {empty};
  assert(empty != NULL);
  if (!waits) {
    // Freeze the controlled clock: if timeout(0) ever slept on the clock it
    // would block forever; returning 1 proves zero waiting regardless of load.
    fiber_test_clock_freeze(10000);
    assert(channel_select(1, kinds, ids, words, &received, timeout) == 1 && "nothing is ready");
    assert(received == UNTOUCHED && fiber_test_clock_now() == 10000);
    fiber_test_clock_unfreeze();
    return;
  }
  // Measure with the same monotonic clock select uses, so elapsed >= timeout
  // holds deterministically without cross-clock or GetTickCount64 truncation.
  int64_t started = fiber_test_clock_now();
  assert(channel_select(1, kinds, ids, words, &received, timeout) == 1 && "nothing is ready");
  assert(received == UNTOUCHED);
  assert(fiber_test_clock_now() - started >= timeout && "a positive timeout lasts at least its time");
}

static void check_timeout_cases(void) {
  for (size_t i = 0; i < sizeof TIMEOUT_CASES / sizeof TIMEOUT_CASES[0]; i++) {
    check_nothing_ready_times_out(TIMEOUT_CASES[i].timeout, TIMEOUT_CASES[i].waits);
  }
}

// The allocator injector counts live blocks across all threads. Run these
// checks before any worker can allocate or free a block.
void test_channel_allocation_permutations(void) {
  check_dead_handle_words(NULL);
  check_dead_handle_words(empty_handle());
  check_refused_channels_own_nothing();
}

// Entry point, run from main while the collector is on (fiber_runtime_tests.c).
void test_channel_spec_permutations(void) {
  assert(fiber_set_deterministic_mode(false) == 0);
  check_every_word_crosses_whole();
  for (size_t i = 0; i < sizeof BLOCKING_CAPACITIES / sizeof BLOCKING_CAPACITIES[0]; i++) {
    check_send_blocks_at(BLOCKING_CAPACITIES[i]);
  }
  check_managed_values_come_back_whole();
  check_select_cases();
  check_negative_timeouts_wait_for_an_arm();
  check_timeout_cases();
  printf("  ok  channel spec permutations\n");
}

#endif // OSPREY_FIBER_CHANNEL_SPEC_TESTS_H
