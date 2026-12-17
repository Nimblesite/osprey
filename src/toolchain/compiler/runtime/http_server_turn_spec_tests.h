// The turn a listener's handlers take [HTTP-SERVER-CONNECTIONS]: when a waiting
// handler gives it up, and when it must not. Included once, by
// http_server_connection_tests.c, whose clients it shares.
#ifndef OSPREY_HTTP_SERVER_TURN_SPEC_TESTS_H
#define OSPREY_HTTP_SERVER_TURN_SPEC_TESTS_H

#include "effects_runtime.h"
#include "fiber_api.h"

#define ARM_SLEEP_MS 100

// What one handler waits for and the next handler supplies, in each way a program can wait.
typedef enum { WAIT_RECV, WAIT_SEND, WAIT_SELECT, WAIT_AWAIT, WAIT_SLEEP, WAIT_KINDS } WaitKind;
static WaitKind g_wait;
static void *g_channel;
static atomic_bool g_waiting, g_woken;

static int64_t until_woken(void *unused) {
  (void)unused;
  while (!atomic_load(&g_woken)) usleep(HANDLER_WORK_US);
  return 1;
}

static void wait_for_the_next_handler(void) {
  static const int64_t receive = 0, no_word = 0;
  int64_t received = 0;
  atomic_store(&g_waiting, true);
  if (g_wait == WAIT_RECV) assert(channel_recv(g_channel) == 7);
  if (g_wait == WAIT_SEND) assert(channel_send(g_channel, 8, 0) == 1);
  if (g_wait == WAIT_SELECT) {
    assert(channel_select(1, &receive, &g_channel, &no_word, &received, -1) == 0 && received == 7);
  }
  if (g_wait == WAIT_AWAIT) {
    void *fiber = fiber_spawn_env_owned(until_woken, NULL, 0);
    assert(fiber_await(fiber) == 1);
    osp_release(fiber);
  }
  while (g_wait == WAIT_SLEEP && !atomic_load(&g_woken)) (void)fiber_sleep(1);
}

static HttpResponse *handing_handler(char *method, char *path, char *headers, char *body) {
  if (strcmp(path, "/wait") == 0) {
    wait_for_the_next_handler();
  } else if (g_wait == WAIT_SEND) {
    assert(channel_recv(g_channel) == 1);
  } else if (g_wait == WAIT_RECV || g_wait == WAIT_SELECT) {
    assert(channel_send(g_channel, 7, 0) == 1);
  }
  atomic_store(&g_woken, strcmp(path, "/wait") != 0 || atomic_load(&g_woken));
  return counting_handler(method, path, headers, body);
}

static void serves_while_a_handler_waits(WaitKind kind) {
  g_wait = kind;
  g_channel = channel_create(1);
  atomic_store(&g_waiting, false);
  atomic_store(&g_woken, false);
  if (kind == WAIT_SEND) assert(channel_send(g_channel, 1, 0) == 1);
  char reply[1024];
  int waiting = open_client();
  send_text(waiting, "GET /wait HTTP/1.1\r\nHost: x\r\n\r\n");
  while (!atomic_load(&g_waiting)) usleep(HANDLER_WORK_US);
  int next = open_client();
  expect_reply(next, "GET /wake HTTP/1.1\r\nHost: x\r\n\r\n", KEPT);
  read_reply(waiting, reply, sizeof(reply));
  assert_served(reply, KEPT);
  close(next);
  close(waiting);
  osp_release(g_channel);
}

// Two handlers that each sleep while they hold something no second handler may
// enter: the process-wide turn of a stateful effect arm, or a C library that
// called back into Osprey. Giving the HTTP turn up there would let both stop for ever,
// or both into that library.
static atomic_bool g_in_arm;

static void sleeps_in_arm(void) {
  assert(!atomic_exchange(&g_in_arm, true) && "one handler at a time is inside");
  atomic_store(&g_waiting, true);
  (void)fiber_sleep(ARM_SLEEP_MS);
  atomic_store(&g_in_arm, false);
}

static HttpResponse *arm_handler(char *method, char *path, char *headers, char *body) {
  OspEffectTurn turn = {0};
  assert(osp_effect_turn_enter(&turn, NULL) == 1);
  sleeps_in_arm();
  osp_effect_turn_leave(&turn);
  return counting_handler(method, path, headers, body);
}

static HttpResponse *keeping_handler(char *method, char *path, char *headers, char *body) {
  bool called_back = strncmp(path, "/c", 2) == 0;
  if (!called_back && strncmp(path, "/arm", 4) != 0) return handing_handler(method, path, headers, body);
  if (!called_back) return arm_handler(method, path, headers, body);
  sleeps_in_arm();
  return counting_handler(method, path, headers, body);
}

// `path` overlaps itself, then a third request shows the server still answers.
static void serves_overlapping_requests(const char *path) {
  char reply[1024], request[128];
  (void)snprintf(request, sizeof(request), "GET %s HTTP/1.1\r\nHost: x\r\n\r\n", path);
  atomic_store(&g_waiting, false);
  int first = open_client(), second = open_client();
  send_text(first, request);
  while (!atomic_load(&g_waiting)) usleep(HANDLER_WORK_US);
  expect_reply(second, request, KEPT);
  read_reply(first, reply, sizeof(reply));
  assert_served(reply, KEPT);
  expect_reply(second, request, KEPT);
  close(first);
  close(second);
}

// A handler that waits lets the next one run [HTTP-SERVER-CONNECTIONS]: here only
// the second request can end the first one's wait, so neither is served otherwise.
// One that waits in an effect arm or under C keeps its turn.
void test_server_serves_others_while_a_handler_waits(void) {
  atomic_store(&g_served, 0);
  atomic_store(&g_overlapped, false);
  int64_t server = http_create_server(CONNECTION_TEST_PORT, (char *)(uintptr_t) "127.0.0.1");
  assert(server > 0 && http_listen(server, keeping_handler) == 0);
  for (int kind = 0; kind < WAIT_KINDS; kind++) serves_while_a_handler_waits((WaitKind)kind);
  serves_overlapping_requests("/arm");
  fiber_turn_pin(); // from here C may call back into this program
  serves_overlapping_requests("/callback");
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == 2 * WAIT_KINDS + 6);
  assert(!atomic_load(&g_overlapped) && "a handler that woke must wait for its turn");
}

#endif
