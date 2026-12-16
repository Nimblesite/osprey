#include "fiber_api.h"
#include "http_runtime_tests.h"
#include "http_server_internal.h"
#include "socket_platform.h"
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

// Connections of the native listener [HTTP-SERVER-CONNECTIONS]: one client
// never holds up another, an HTTP/1.1 connection stays open for its next
// request as Node.js keeps it, and every way a connection ends is answered with
// the `Connection` header Node.js sends for it.

#define CONNECTION_TEST_PORT test_port(12)
// A client gives up on a read after CLIENT_WAIT_S. That is sooner than the
// server ends a stalled request or an idle connection by its own timers, so a
// reply or close that arrives at all came from the behaviour under test, never
// from a timer expiring, however slowly a loaded runner schedules the server.
#define CLIENT_WAIT_S 3
_Static_assert(CLIENT_WAIT_S * 1000U < HTTP_REQUEST_TIMEOUT_MS && CLIENT_WAIT_S * 1000U < POOL_KEEP_ALIVE_MS,
               "the client must give up before either server timer could answer for it");
#define LOAD_CLIENTS 16
#define LOAD_REQUESTS 50
#define HANDLER_WORK_US 100

static const char KEPT[] = "\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\n\r\n";
static const char CLOSED[] = "\r\nConnection: close\r\n\r\n";

static atomic_int g_served;
// Handlers inside at once, and whether two ever were: a handler's externs (a
// shared SQLite handle, a C library's globals) are not known to be thread-safe.
static atomic_int g_inside;
static atomic_bool g_overlapped;

// Read-only after start: every worker may return it at once.
static HttpResponse g_reply = {.status = 200,
                               .headers = (char *)(uintptr_t) "Content-Type: text/plain\r\n",
                               .contentType = (char *)(uintptr_t) "text/plain",
                               .streamFd = -1,
                               .isComplete = true,
                               .partialBody = (char *)(uintptr_t) "served"};

static HttpResponse *counting_handler(char *method, char *path, char *headers, char *body) {
  (void)method, (void)path, (void)headers, (void)body;
  if (atomic_fetch_add(&g_inside, 1) > 0) {
    atomic_store(&g_overlapped, true);
  }
  usleep(HANDLER_WORK_US);
  atomic_fetch_add(&g_served, 1);
  atomic_fetch_sub(&g_inside, 1);
  return &g_reply;
}

static int64_t start_connection_server(void) {
  atomic_store(&g_served, 0);
  atomic_store(&g_overlapped, false);
  int64_t server = http_create_server(CONNECTION_TEST_PORT, (char *)(uintptr_t) "127.0.0.1");
  assert(server > 0 && http_listen(server, counting_handler) == 0);
  return server;
}

static int open_client(void) {
  int fd = server_test_connect(CONNECTION_TEST_PORT);
  struct timeval timeout = {CLIENT_WAIT_S, 0};
  assert(setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)) == 0);
  return fd;
}

static void send_text(int fd, const char *text) {
  size_t total = strlen(text);
  for (size_t sent = 0; sent < total;) {
    ssize_t n = send(fd, text + sent, total - sent, 0);
    assert(n > 0);
    sent += (size_t)n;
  }
}

// One whole reply, framed by its Content-Length: the connection may stay open.
static void read_reply(int fd, char *reply, size_t capacity) {
  size_t length = 0;
  char *end = NULL;
  while (!end) {
    assert(length + 1 < capacity);
    ssize_t n = recv(fd, reply + length, 1, 0);
    assert(n == 1 && "the reply's headers must arrive");
    length += 1;
    reply[length] = '\0';
    end = strstr(reply, "\r\n\r\n");
  }
  const char *declared = strstr(reply, "Content-Length: ");
  assert(declared);
  size_t body = strtoul(declared + strlen("Content-Length: "), NULL, 10);
  assert(length + body + 1 < capacity);
  for (size_t got = 0; got < body;) {
    ssize_t n = recv(fd, reply + length + got, body - got, 0);
    assert(n > 0 && "the reply's body must arrive");
    got += (size_t)n;
  }
  reply[length + body] = '\0';
}

// Nothing has come back on `fd` yet, not even a close: its request is still pending.
static bool unanswered(int fd) {
  char byte;
  return recv(fd, &byte, 1, MSG_PEEK | MSG_DONTWAIT) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK);
}

static bool closed_by_server(int fd) {
  char byte;
  return recv(fd, &byte, 1, 0) == 0;
}


static void assert_served(const char *reply, const char *connection) {
  assert(strstr(reply, "HTTP/1.1 200 OK\r\n") == reply);
  assert(strstr(reply, "Content-Length: 6") != NULL);
  assert(strstr(reply, connection) != NULL);
  assert(strstr(reply, "\r\n\r\nserved") != NULL);
}

static void expect_reply(int fd, const char *request, const char *connection) {
  char reply[1024];
  send_text(fd, request);
  read_reply(fd, reply, sizeof(reply));
  assert_served(reply, connection);
}

static void expect_closed_and_finish(int fd) {
  assert(closed_by_server(fd));
  close(fd);
}

// A client that sends half a request holds one connection, never the server.
void test_server_serves_a_client_while_another_is_silent(void) {
  int64_t server = start_connection_server();
  int silent = open_client();
  send_text(silent, "GET /slow HTTP/1.1\r\nHost: x\r\n");
  http_test_await_claimed_client(server);
  int prompt = open_client();
  send_text(prompt, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
  char reply[1024];
  read_reply(prompt, reply, sizeof(reply));
  assert_served(reply, CLOSED);
  assert(unanswered(silent) && "a silent client must not stall the next one");
  assert(closed_by_server(prompt));
  close(prompt);
  close(silent);
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == 1);
}

// HTTP/1.1 keeps the connection for the next request until the client asks to
// close; HTTP/1.0 closes unless the client asks to keep it.
void test_server_keeps_alive_as_node_does(void) {
  int64_t server = start_connection_server();
  int fd = open_client();
  for (int round = 0; round < 3; round++) {
    expect_reply(fd, "GET / HTTP/1.1\r\nHost: x\r\n\r\n", KEPT);
  }
  expect_reply(fd, "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", CLOSED);
  expect_closed_and_finish(fd);

  fd = open_client();
  expect_reply(fd, "GET / HTTP/1.0\r\n\r\n", CLOSED);
  expect_closed_and_finish(fd);

  fd = open_client();
  expect_reply(fd, "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n", KEPT);
  expect_reply(fd, "GET / HTTP/1.1\r\nHost: x\r\nconnection: Close\r\n\r\n", CLOSED);
  expect_closed_and_finish(fd);
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == 7);
}

// A client that half-closes after its request still gets the whole reply, and
// the connection ends at once; a second request sent ahead of the first reply
// is not answered, and the first reply says the connection closes.
void test_server_ends_half_closed_and_pipelined_connections(void) {
  int64_t server = start_connection_server();
  char reply[1024];
  int fd = open_client();
  send_text(fd, "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
  assert(shutdown(fd, SHUT_WR) == 0);
  read_reply(fd, reply, sizeof(reply));
  assert(strstr(reply, "\r\n\r\nserved") != NULL);
  assert(closed_by_server(fd));
  close(fd);

  fd = open_client();
  expect_reply(fd, "GET /a HTTP/1.1\r\nHost: x\r\n\r\nGET /b HTTP/1.1\r\nHost: x\r\n\r\n", CLOSED);
  expect_closed_and_finish(fd);
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == 2);
}

// Stopping the server ends a connection that is waiting for its next request.
void test_server_stop_ends_idle_connections(void) {
  int64_t server = start_connection_server();
  char reply[1024];
  int fd = open_client();
  send_text(fd, "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
  read_reply(fd, reply, sizeof(reply));
  assert_served(reply, KEPT);
  assert(http_stop_server(server) == 0);
  assert(closed_by_server(fd));
  close(fd);
}

static _Thread_local HttpResponse t_status_reply;

// Answers `/<status>` with that status and no body.
static HttpResponse *status_handler(char *method, char *path, char *headers, char *body) {
  (void)method, (void)headers, (void)body;
  t_status_reply = g_reply;
  t_status_reply.status = strtol(path + 1, NULL, 10);
  t_status_reply.partialBody = (char *)(uintptr_t) "";
  return &t_status_reply;
}

// The reason phrase of every status Node.js names, as Node.js spells it: a
// reply's first line is part of what a client and a byte-for-byte comparison see.
void test_server_names_statuses_as_node_does(void) {
  static const struct {
    int status;
    const char *line;
  } named[] = {
      {200, "HTTP/1.1 200 OK\r\n"},
      {201, "HTTP/1.1 201 Created\r\n"},
      {202, "HTTP/1.1 202 Accepted\r\n"},
      {204, "HTTP/1.1 204 No Content\r\n"},
      {301, "HTTP/1.1 301 Moved Permanently\r\n"},
      {302, "HTTP/1.1 302 Found\r\n"},
      {304, "HTTP/1.1 304 Not Modified\r\n"},
      {400, "HTTP/1.1 400 Bad Request\r\n"},
      {401, "HTTP/1.1 401 Unauthorized\r\n"},
      {403, "HTTP/1.1 403 Forbidden\r\n"},
      {404, "HTTP/1.1 404 Not Found\r\n"},
      {409, "HTTP/1.1 409 Conflict\r\n"},
      {410, "HTTP/1.1 410 Gone\r\n"},
      {413, "HTTP/1.1 413 Payload Too Large\r\n"},
      {422, "HTTP/1.1 422 Unprocessable Entity\r\n"},
      {415, "HTTP/1.1 415 Unsupported Media Type\r\n"},
      {429, "HTTP/1.1 429 Too Many Requests\r\n"},
      {500, "HTTP/1.1 500 Internal Server Error\r\n"},
      {501, "HTTP/1.1 501 Not Implemented\r\n"},
      {502, "HTTP/1.1 502 Bad Gateway\r\n"},
      {503, "HTTP/1.1 503 Service Unavailable\r\n"},
      {504, "HTTP/1.1 504 Gateway Timeout\r\n"},
  };
  int64_t server = http_create_server(CONNECTION_TEST_PORT, (char *)(uintptr_t) "127.0.0.1");
  assert(server > 0 && http_listen(server, status_handler) == 0);
  int fd = open_client();
  for (size_t each = 0; each < sizeof(named) / sizeof(named[0]); each++) {
    char request[64];
    char reply[1024];
    (void)snprintf(request, sizeof(request), "GET /%d HTTP/1.1\r\nHost: x\r\n\r\n", named[each].status);
    send_text(fd, request);
    read_reply(fd, reply, sizeof(reply));
    assert(strstr(reply, named[each].line) == reply && "the status line must carry Node's reason phrase");
  }
  close(fd);
  assert(http_stop_server(server) == 0);
}

static void *keep_alive_client(void *unused) {
  (void)unused;
  char reply[1024];
  int fd = open_client();
  for (int request = 0; request < LOAD_REQUESTS; request++) {
    send_text(fd, "GET /load HTTP/1.1\r\nHost: x\r\n\r\n");
    read_reply(fd, reply, sizeof(reply));
    assert_served(reply, KEPT);
  }
  close(fd);
  return NULL;
}

// Many clients at once, each reusing its connection: every request is served
// exactly once, and one handler runs at a time.
void test_server_serves_concurrent_keep_alive_clients(void) {
  int64_t server = start_connection_server();
  pthread_t loaders[LOAD_CLIENTS];
  for (int each = 0; each < LOAD_CLIENTS; each++) {
    assert(pthread_create(&loaders[each], NULL, keep_alive_client, NULL) == 0);
  }
  for (int each = 0; each < LOAD_CLIENTS; each++) {
    assert(pthread_join(loaders[each], NULL) == 0);
  }
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == LOAD_CLIENTS * LOAD_REQUESTS);
  assert(!atomic_load(&g_overlapped) && "handlers must never run at once");
}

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

// A handler that waits lets the next one run [HTTP-SERVER-CONNECTIONS]: here only
// the second request can end the first one's wait, so neither is served otherwise.
void test_server_serves_others_while_a_handler_waits(void) {
  atomic_store(&g_served, 0);
  atomic_store(&g_overlapped, false);
  int64_t server = http_create_server(CONNECTION_TEST_PORT, (char *)(uintptr_t) "127.0.0.1");
  assert(server > 0 && http_listen(server, handing_handler) == 0);
  for (int kind = 0; kind < WAIT_KINDS; kind++) serves_while_a_handler_waits((WaitKind)kind);
  assert(http_stop_server(server) == 0);
  assert(atomic_load(&g_served) == 2 * WAIT_KINDS);
  assert(!atomic_load(&g_overlapped) && "a handler that woke must wait for its turn");
}

// The head `http_send_response` writes for `headers` and a five-byte body, read
// back through a socket pair. Its Date value, which changes every second, is
// checked for IMF-fixdate's shape and then written as `<date>`.
static void expect_head(const char *headers, bool keep_alive, const char *want) {
  int pair[2];
  assert(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
  assert(http_send_response(pair[0], 200, headers, "hello", 5, keep_alive));
  close(pair[0]);
  char wire[1024];
  ssize_t n = recv(pair[1], wire, sizeof(wire) - 1, MSG_WAITALL);
  close(pair[1]);
  assert(n > 0);
  wire[n] = '\0';
  char *date = strstr(wire, "Date: ");
  assert(date != NULL && "every reply carries a Date");
  date += strlen("Date: ");
  static const char SHAPE[] = "Aaa, 00 Aaa 0000 00:00:00 GMT"; // A, a: a letter; 0: a digit
  for (size_t i = 0; i < sizeof(SHAPE) - 1; i++) {
    char c = date[i];
    bool letter = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
    assert(SHAPE[i] == '0' ? (c >= '0' && c <= '9') : (SHAPE[i] == 'A' || SHAPE[i] == 'a') ? letter : c == SHAPE[i]);
  }
  assert(strncmp(date + sizeof(SHAPE) - 1, "\r\n", 2) == 0);
  char seen[1024];
  (void)snprintf(seen, sizeof(seen), "%.*s<date>%s", (int)(date - wire), wire, date + sizeof(SHAPE) - 1);
  assert(strcmp(seen, want) == 0);
}

// [HTTP-SERVER-HEADERS] #398: every handler header ends its own line, the body's
// Content-Length appears exactly once (in the handler's place when it wrote one,
// replacing a wrong value), and Date and Connection follow, Node's order.
void test_server_head_is_framed_once_in_the_handlers_order(void) {
  expect_head("Content-Type: text/plain", true,
              "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nDate: <date>\r\n"
              "Connection: keep-alive\r\nKeep-Alive: timeout=5\r\n\r\nhello");
  expect_head("", false, "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nDate: <date>\r\nConnection: close\r\n\r\nhello");
  expect_head("X-Powered-By: Osprey\r\nContent-Length: 5\r\nETag: W/\"5\"\r\n", false,
              "HTTP/1.1 200 OK\r\nX-Powered-By: Osprey\r\nContent-Length: 5\r\nETag: W/\"5\"\r\nDate: <date>\r\n"
              "Connection: close\r\n\r\nhello");
  expect_head("content-length: 99\nX-A: 1\n", false,
              "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-A: 1\r\nDate: <date>\r\nConnection: close\r\n\r\nhello");
  expect_head("Date: Sun, 06 Nov 1994 08:49:37 GMT\r\nConnection: keep-alive\r\nX-B: 2", false,
              "HTTP/1.1 200 OK\r\nDate: <date>\r\nConnection: close\r\nX-B: 2\r\nContent-Length: 5\r\n\r\nhello");
}

// [ERR-FIBER-SERVER-DEADLINE] A server listened with a per-request deadline
// serves a handler that finishes in time on a kept-alive connection, answers
// one that overruns with 503 and closes that connection, and stays healthy for
// the next client. The fast handler returns immediately and the slow handler
// sleeps past the request budget.
#define TIMED_BUDGET_MS 1000
#define SLOW_HANDLER_US 1500000

static HttpResponse *timed_handler(char *method, char *path, char *headers, char *body) {
  (void)method, (void)headers, (void)body;
  if (strcmp(path, "/slow") == 0) {
    usleep(SLOW_HANDLER_US);
  }
  atomic_fetch_add(&g_served, 1);
  return &g_reply;
}

static void expect_unavailable_and_closed(int fd, const char *request) {
  char reply[1024];
  send_text(fd, request);
  read_reply(fd, reply, sizeof(reply));
  assert(strstr(reply, "HTTP/1.1 503 Service Unavailable\r\n") == reply);
  assert(strstr(reply, "Content-Type: text/plain\r\n") != NULL);
  assert(strstr(reply, "Content-Length: 19\r\n") != NULL);
  assert(strstr(reply, CLOSED) != NULL);
  assert(strstr(reply, "\r\n\r\nService Unavailable") != NULL);
  assert(strstr(reply, "served") == NULL);
  expect_closed_and_finish(fd);
}

void test_server_answers_503_when_a_timed_handler_overruns(void) {
  atomic_store(&g_served, 0);
  int64_t server = http_create_server(CONNECTION_TEST_PORT, (char *)(uintptr_t) "127.0.0.1");
  assert(server > 0 && http_listen_timed(server, timed_handler, TIMED_BUDGET_MS) == 0);
  int fd = open_client();
  expect_reply(fd, "GET /fast HTTP/1.1\r\nHost: t\r\n\r\n", KEPT);
  expect_reply(fd, "GET /again HTTP/1.1\r\nHost: t\r\n\r\n", KEPT);
  expect_unavailable_and_closed(fd, "GET /slow HTTP/1.1\r\nHost: t\r\n\r\n");
  int next = open_client();
  expect_reply(next, "GET /fast HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n", CLOSED);
  expect_closed_and_finish(next);
  assert(atomic_load(&g_served) == 4 && "the overrun handler still ran to its end");
  assert(http_stop_server(server) == 0);
}

// A stalled reader receives one valid response prefix, then the writer
// abandons the incomplete body after its shared write deadline.
void test_server_write_deadline_closes_a_stalled_response(void) {
  enum { BODY_BYTES = 65536 };
  static char body[BODY_BYTES];
  static char reply[BODY_BYTES + 512];
  int sockets[2];
  int send_buffer = 4096;
  assert(socketpair(AF_UNIX, SOCK_STREAM, 0, sockets) == 0);
  assert(setsockopt(sockets[0], SOL_SOCKET, SO_SNDBUF, &send_buffer, sizeof(send_buffer)) == 0);
  memset(body, 'x', sizeof(body));
  uint64_t started = osp_monotonic_ms();
  assert(!http_send_response(sockets[0], 200, "Content-Type: text/plain\r\n",
                             body, sizeof(body), false));
  assert(osp_monotonic_ms() - started >= HTTP_WRITE_TIMEOUT_MS);
  assert(close(sockets[0]) == 0);
  server_test_read_to_eof(sockets[1], reply, sizeof(reply));
  assert(close(sockets[1]) == 0);
  assert(strstr(reply, "HTTP/1.1 200 OK\r\n") == reply);
  assert(strstr(reply, "Content-Length: 65536\r\n") != NULL);
  assert(strstr(reply, CLOSED) != NULL);
  const char *payload = strstr(reply, "\r\n\r\n");
  assert(payload != NULL);
  payload += 4;
  size_t received = strlen(payload);
  assert(received > 0 && received < sizeof(body));
  assert(memcmp(payload, body, received) == 0);
}
