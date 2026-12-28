#include "http_shared.h"
#include "http_server_internal.h"

#include <assert.h>
#include <limits.h>
#include <string.h>
#ifndef _WIN32
#include <poll.h>
#endif

// Include the production translation unit with only its socket primitives
// replaced: a loopback socket cannot deterministically produce short writes or
// EINTR, so the send answers are scripted. HTTP_SHUTDOWN_BOTH lives inside
// http_server_runtime.c, so its mock comes after these includes. The reply
// head and body ([HTTP-SERVER], [HTTP-SERVER-HEADERS]) and the create, listen
// and stop refusals are asserted on the exact bytes and codes this unit answers.
#define MOCK_SERVER_SOCKET 7
#define MOCK_CLIENT_SOCKET 42
#define WIRE_ROOM (MAX_HTTP_BUFFER + 64)

// One scripted send answer: what it returns and the errno that goes with it.
typedef struct {
  ssize_t result;
  int error_number;
} SendAction;

static const SendAction *script_cursor;
static size_t script_remaining;
static char captured[WIRE_ROOM];
static size_t captured_length;
static size_t socket_calls, spawn_calls;
static uint64_t write_clock;
static uint64_t send_delay, last_send_clock;
static int poll_calls, poll_delays[16], poll_budgets[16];
static int interrupted_poll;
// What each server-socket primitive answers; zero is success.
static int socket_result = MOCK_SERVER_SOCKET, setsockopt_result, bind_result, listen_result;

static uint64_t send_deadline = UINT64_MAX; // no send may start at this time or later

static int mock_shutdown(int socket_fd, int how);

static void reset_script(const SendAction *actions, size_t count) {
  script_cursor = actions;
  script_remaining = count;
  captured_length = 0;
  write_clock = 1000;
  send_delay = 0;
  last_send_clock = 0;
  poll_calls = 0;
  interrupted_poll = -1;
  memset(poll_delays, 0, sizeof(poll_delays));
  memset(captured, 0, sizeof(captured));
}

static uint64_t mock_write_clock(void) { return write_clock; }

static int mock_write_poll(struct pollfd *socket, unsigned long count, int timeout_ms) {
  assert(count == 1 && socket->fd == MOCK_CLIENT_SOCKET && socket->events == POLLOUT);
  assert(timeout_ms > 0 && poll_calls < (int)(sizeof(poll_delays) / sizeof(poll_delays[0])));
  int call = poll_calls++;
  poll_budgets[call] = timeout_ms;
  write_clock += (uint64_t)poll_delays[call];
  if (call == interrupted_poll) {
    errno = EINTR;
    return -1;
  }
  socket->revents = POLLOUT;
  return 1;
}

static void accept_server_call(int socket_fd) { assert(socket_fd == MOCK_SERVER_SOCKET); }

static ssize_t mock_send(int socket_fd, const void *data, size_t length,
                         int flags) {
  assert(socket_fd == MOCK_CLIENT_SOCKET);
  assert(flags == HTTP_RESPONSE_SEND_FLAGS);
  assert(script_remaining > 0);
  assert(write_clock < send_deadline && "no write starts after the reply's deadline");
  SendAction action = *script_cursor;
  script_cursor++;
  script_remaining--;
  last_send_clock = write_clock;
  write_clock += send_delay;
  send_delay = 0;
  if (action.result <= 0) {
    errno = action.error_number;
    return action.result;
  }
  size_t written = (size_t)action.result < length ? (size_t)action.result
                                                  : length;
  assert(captured_length + written <= sizeof(captured));
  memcpy(captured + captured_length, data, written);
  captured_length += written;
  return (ssize_t)written;
}

static int mock_socket(int domain, int type, int protocol) {
  assert(domain == AF_INET && type == SOCK_STREAM && protocol == 0);
  socket_calls++;
  return socket_result;
}

static int mock_bind(int socket_fd, const struct sockaddr *address,
                     socklen_t length) {
  (void)address;
  (void)length;
  accept_server_call(socket_fd);
  return bind_result;
}

static int mock_listen(int socket_fd, int backlog) {
  accept_server_call(socket_fd);
  assert(backlog == SOMAXCONN);
  return listen_result;
}

static int mock_setsockopt(int socket_fd, int level, int option,
                           const char *value, socklen_t length) {
  (void)value;
  (void)length;
  accept_server_call(socket_fd);
  assert(level == SOL_SOCKET && option == SO_REUSEADDR);
  return setsockopt_result;
}

static int mock_close(int socket_fd) {
  accept_server_call(socket_fd);
  return 0;
}

#define bind mock_bind
#ifdef close
#undef close
#endif
#define close mock_close
#define listen mock_listen
#define send mock_send
#define setsockopt mock_setsockopt
#define shutdown mock_shutdown
#define socket mock_socket
#define HTTP_RESPONSE_POLL mock_write_poll
#define HTTP_RESPONSE_CLOCK mock_write_clock
#include "http_server_request.c"
#include "http_server_response.c"
#include "http_server_runtime.c"
#include "http_server_pool_stub.h"
#undef bind
#undef close
#undef listen
#undef send
#undef setsockopt
#undef shutdown
#undef socket

static int mock_shutdown(int socket_fd, int how) {
  assert(socket_fd == MOCK_SERVER_SOCKET && how == HTTP_SHUTDOWN_BOTH);
  return 0;
}

// Minimal definitions for the rest of http_server_runtime.c; these tests call
// only its static send_all helper.
HttpServer *servers[MAX_SERVERS] = {0};
pthread_mutex_t runtime_mutex = PTHREAD_MUTEX_INITIALIZER;
static char spawned_fiber; // stands in for the accept loop's Fiber
static Fiber *spawn_result;
static Fiber *awaited_fiber;
static bool expect_registry_lock;

int64_t get_next_id(void) { return 1; }

Fiber *fiber_spawn_env(int64_t (*fn)(void *), void *environment) {
  (void)fn;
  (void)environment;
  spawn_calls++;
  if (expect_registry_lock) {
    int lock_status = pthread_mutex_trylock(&runtime_mutex);
    if (lock_status == 0) {
      pthread_mutex_unlock(&runtime_mutex);
    }
    assert(lock_status == EBUSY);
  }
  return spawn_result;
}

int64_t fiber_join(Fiber *fiber) { awaited_fiber = fiber; return 0; }

void fiber_release(Fiber *fiber) { (void)fiber; }

// The two ways a write stops: the send fails, or it sends nothing at all.
static void expect_send_fails(ssize_t result, int error_number) {
  const SendAction script[] = {{result, error_number}};
  reset_script(script, sizeof(script) / sizeof(script[0]));
  if (error_number == EAGAIN) poll_delays[0] = HTTP_WRITE_TIMEOUT_MS;
  assert(http_send_all(MOCK_CLIENT_SOCKET, "abc", 3, write_clock) == -1);
  assert(script_remaining == 0);
}

// [HTTP-SERVER] "It drains response headers and the body with retry-on-interrupt
// writes": short writes and EINTR are retried until the last byte is out, in any
// number and order. An unavailable socket fails when the write budget expires.
// A fatal errno or a send of nothing ends the write immediately.
static void test_short_writes_and_eintr_are_retried(void) {
  static const SendAction script[] = {{3, 0}, {-1, EINTR}, {2, 0}, {99, 0}};
  reset_script(script, sizeof(script) / sizeof(script[0]));
  assert(http_send_all(MOCK_CLIENT_SOCKET, "abcdefgh", 8, write_clock) == 0);
  assert(script_remaining == 0);
  assert(captured_length == 8 && memcmp(captured, "abcdefgh", 8) == 0);

  static const SendAction drips[] = {{-1, EINTR}, {-1, EINTR}, {-1, EINTR}, {1, 0}, {1, 0},
                                     {-1, EINTR}, {1, 0}, {1, 0}, {1, 0}, {1, 0}, {1, 0}, {1, 0}};
  reset_script(drips, sizeof(drips) / sizeof(drips[0]));
  assert(http_send_all(MOCK_CLIENT_SOCKET, "wxyzwxyz", 8, write_clock) == 0);
  assert(script_remaining == 0 && captured_length == 8 && memcmp(captured, "wxyzwxyz", 8) == 0);

  static const SendAction not_interrupts[] = {{-1, EAGAIN}, {-1, EPIPE}, {-1, ECONNRESET}, {0, 0}};
  for (size_t i = 0; i < sizeof(not_interrupts) / sizeof(not_interrupts[0]); i++) {
    expect_send_fails(not_interrupts[i].result, not_interrupts[i].error_number);
  }
}

static void test_empty_buffer_needs_no_socket_call(void) {
  reset_script(NULL, 0);
  assert(http_send_all(MOCK_CLIENT_SOCKET, "", 0, write_clock) == 0);
  assert(script_remaining == 0 && poll_calls == 0);
}

static void test_writable_response_does_not_poll(void) {
  const SendAction script[] = {{SSIZE_MAX, 0}, {3, 0}, {SSIZE_MAX, 0}};
  reset_script(script, sizeof(script) / sizeof(script[0]));
  assert(http_send_response(MOCK_CLIENT_SOCKET, 200, "", "hello", 5, false));
  assert(script_remaining == 0 && captured_length > 5);
  assert(memcmp(captured + captured_length - 5, "hello", 5) == 0);
  assert(poll_calls == 0);
}

static void test_response_retries_a_temporarily_unwritable_socket(void) {
  const SendAction script[] = {{-1, EAGAIN}, {SSIZE_MAX, 0}, {-1, EINTR}, {SSIZE_MAX, 0}};
  reset_script(script, sizeof(script) / sizeof(script[0]));
  uint64_t started = write_clock;
  interrupted_poll = 0;
  poll_delays[0] = 7;
  poll_delays[1] = 11;
  assert(http_send_response(MOCK_CLIENT_SOCKET, 503, "", "hello", 5, false));
  assert(script_remaining == 0 && captured_length > 5);
  assert(memcmp(captured + captured_length - 5, "hello", 5) == 0);
  assert(poll_calls == 2 && poll_budgets[0] == HTTP_WRITE_TIMEOUT_MS &&
         poll_budgets[1] == HTTP_WRITE_TIMEOUT_MS - 7);
  assert(last_send_clock == started + 18);
}

static void test_response_shares_the_write_deadline_across_head_and_body(void) {
  const SendAction script[] = {{SSIZE_MAX, 0}, {-1, EAGAIN}, {SSIZE_MAX, 0}};
  reset_script(script, sizeof(script) / sizeof(script[0]));
  uint64_t started = write_clock;
  send_delay = HTTP_WRITE_TIMEOUT_MS - 1;
  poll_delays[0] = 1;
  assert(!http_send_response(MOCK_CLIENT_SOCKET, 503, "", "hello", 5, false));
  assert(poll_calls == 1 && poll_budgets[0] == 1);
  assert(last_send_clock == started + HTTP_WRITE_TIMEOUT_MS - 1);
  assert(script_remaining == 1 && captured_length > 4);
  assert(memcmp(captured + captured_length - 4, "\r\n\r\n", 4) == 0);
}

#include "http_server_deadline_tests.h"

// [HTTP-SERVER] "httpCreateServer answers a positive handle. httpListen and
// httpStopServer answer 0. A failed bind or an invalid handle is an Error, so a
// program cannot claim to be serving without looking": every socket failure has
// its own code, a refused listen leaves the server free to try again, and no
// number is ever mistaken for a server.
static void test_create_listen_stop_refusals(void) {
  static char address[] = "127.0.0.1";
  assert(http_create_server(0, address) == -1 && http_create_server(-1, address) == -1);
  assert(http_create_server(65536, address) == -1 && http_create_server(INT64_MAX, address) == -1);
  assert(http_create_server(65535, NULL) == -2 && "no address is its own refusal");
  assert(http_listen(0, NULL) == -1 && http_listen(-1, NULL) == -1);
  assert(http_listen(MAX_SERVERS, NULL) == -1 && http_listen(MAX_SERVERS + 4096, NULL) == -1);
  assert(http_listen(1, NULL) == -1 && "an empty slot is no server");
  assert(http_stop_server(-1) == -1 && http_stop_server(MAX_SERVERS) == -1);
  assert(http_stop_server(1) == 0 && "stopping an empty slot in range is not an error");

  spawn_result = (Fiber *)&spawned_fiber;
  awaited_fiber = NULL;
  int64_t server_id = http_create_server(19001, address);
  assert(server_id > 0 && "httpCreateServer answers a positive handle");
  socket_result = -1;
  assert(http_listen(server_id, NULL) == -2 && "no socket");
  socket_result = MOCK_SERVER_SOCKET;
  setsockopt_result = -1;
  assert(http_listen(server_id, NULL) == -3 && "no socket options");
  setsockopt_result = 0;
  bind_result = -1;
  assert(http_listen(server_id, NULL) == -4 && "a failed bind is an Error");
  bind_result = 0;
  listen_result = -1;
  assert(http_listen(server_id, NULL) == -5 && "no listen");
  listen_result = 0;
  spawn_result = NULL;
  spawn_calls = 0;
  assert(http_listen(server_id, NULL) == -6 && "no accept thread is an Error");
  assert(spawn_calls == 1);
  spawn_result = (Fiber *)&spawned_fiber;
  assert(http_listen(server_id, NULL) == 0 && "the server can still listen after each refusal");
  assert(http_stop_server(server_id) == 0 && awaited_fiber == (Fiber *)&spawned_fiber);
}

// What the wire got for one http_send_response, as a C string: the head in one
// send, then the body in another, or none for an empty body.
static const char *wire_of(int64_t status, const char *headers, bool keep_alive,
                           const char *body, size_t body_bytes, size_t *sends) {
  static char wire[WIRE_ROOM];
  const SendAction script[] = {{SSIZE_MAX, 0}, {SSIZE_MAX, 0}};
  reset_script(script, 2);
  assert(http_send_response(MOCK_CLIENT_SOCKET, status, headers, body, body_bytes, keep_alive));
  *sends = 2 - script_remaining;
  assert(captured_length < sizeof(wire));
  memcpy(wire, captured, captured_length);
  wire[captured_length] = '\0';
  return wire;
}

// "Sun, 06 Nov 1994 08:49:37 GMT": the width of every IMF-fixdate.
enum { IMF_FIXDATE_BYTES = 29 };

// The wire with its Date value, which changes every second, replaced by `<date>`.
static const char *with_date_elided(const char *wire) {
  static char elided[WIRE_ROOM];
  const char *date = strstr(wire, "Date: ");
  assert(date != NULL && "every reply carries a Date");
  size_t head = (size_t)(date - wire) + strlen("Date: ");
  assert(strstr(wire + head, "\r\n") == wire + head + IMF_FIXDATE_BYTES);
  int written = snprintf(elided, sizeof elided, "%.*s<date>%s", (int)head, wire,
                         wire + head + IMF_FIXDATE_BYTES);
  assert(written > 0 && (size_t)written < sizeof elided);
  return elided;
}

static void expect_wire(int64_t status, const char *headers, bool keep_alive,
                        const char *want) {
  size_t sends = 0;
  const char *wire = wire_of(status, headers, keep_alive, "hello", 5, &sends);
  assert(sends == 2 && "the head and the body are two sends");
  assert(strcmp(strstr(want, "<date>") ? with_date_elided(wire) : wire, want) == 0);
}

// The default reply's connection lines, end of headers, and body.
#define KEPT "Connection: keep-alive\r\nKeep-Alive: timeout=5\r\n\r\nhello"
#define CLOSED "Connection: close\r\n\r\nhello"

// [HTTP-SERVER] "The runtime uses status, headers, and partialBody to form the
// response and computes Content-Length from the body."
// [HTTP-SERVER-HEADERS] "A reply head is the status line, then the handler's
// headers in the order it wrote them, then the fields the runtime owns that the
// handler did not place, in Node.js's order: Content-Length, Date, then
// Connection (with Keep-Alive when the connection stays open)."
static void test_reply_head_is_framed_once_in_nodes_order(void) {
  expect_wire(200, "Content-Type: text/plain\r\n", true,
              "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nDate: <date>\r\n" KEPT);
  expect_wire(200, "", false, "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nDate: <date>\r\n" CLOSED);
  // "A Content-Length the handler writes, in any letter case, keeps its place and
  // carries the body's real length: a wrong value is replaced, and a second one is dropped."
  expect_wire(200, "X-A: 1\r\ncontent-length: 999\r\nX-B: 2\r\nCONTENT-LENGTH: 1\r\n", false,
              "HTTP/1.1 200 OK\r\nX-A: 1\r\nContent-Length: 5\r\nX-B: 2\r\nDate: <date>\r\n" CLOSED);
  // "Connection and Keep-Alive from the handler keep their place and carry the
  // outcome in the table above, because the runtime decides whether the
  // connection stays open."
  expect_wire(200, "Keep-Alive: timeout=99\r\nX: y\r\nconnection: close\r\n", true,
              "HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\nX: y\r\n"
              "Content-Length: 5\r\nDate: <date>\r\n\r\nhello");
  // "A Date the handler writes is kept instead."
  expect_wire(200, "Date: Sun, 06 Nov 1994 08:49:37 GMT\r\n", false,
              "HTTP/1.1 200 OK\r\nDate: Sun, 06 Nov 1994 08:49:37 GMT\r\nContent-Length: 5\r\n" CLOSED);
  // "Each line of the handler's headers ends with \r\n whether or not the handler
  // ended it. A line ended by \n alone is ended with \r\n, and empty lines are dropped."
  expect_wire(200, "A: 1\nB: 2\n\n\nC: 3", false,
              "HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\nContent-Length: 5\r\nDate: <date>\r\n" CLOSED);
  expect_wire(200, "\r\n\nA: 1\r\n\r\n", false,
              "HTTP/1.1 200 OK\r\nA: 1\r\nContent-Length: 5\r\nDate: <date>\r\n" CLOSED);
  // The expected reason phrase and the fallback for a status absent from the table.
  expect_wire(404, "", false, "HTTP/1.1 404 Not Found\r\nContent-Length: 5\r\nDate: <date>\r\n" CLOSED);
  expect_wire(418, "", true, "HTTP/1.1 418 Error\r\nContent-Length: 5\r\nDate: <date>\r\n" KEPT);
}

// The body goes whole in its own send, NUL bytes included; an empty body is no
// send at all; and a head that cannot fit sends nothing, never a part.
static void test_body_and_oversized_head(void) {
  size_t sends = 0;
  const char *wire = wire_of(200, "", false, "a\0b", 3, &sends);
  const char *body = strstr(wire, "\r\n\r\n") + 4;
  assert(sends == 2 && body[0] == 'a' && body[1] == '\0' && body[2] == 'b' && body[3] == '\0');
  assert(strstr(wire, "Content-Length: 3\r\n") != NULL);
  wire = wire_of(204, "", true, "", 0, &sends);
  assert(sends == 1 && strstr(wire, "Content-Length: 0\r\n") != NULL &&
         strcmp(wire + strlen(wire) - 4, "\r\n\r\n") == 0 && "an empty body sends no bytes");
  static char huge[MAX_HTTP_BUFFER + 64];
  memset(huge, 'x', sizeof huge - 1);
  huge[sizeof huge - 1] = '\0';
  reset_script(NULL, 0);
  assert(!http_send_response(MOCK_CLIENT_SOCKET, 200, huge, "hello", 5, false));
  assert(captured_length == 0 && "a head that does not fit sends nothing");
}

// [HTTP-SERVER] "The status line names each status Node.js names, with Node's
// reason phrase ... A status with no name is sent as Error."
static void test_status_reasons_as_node_spells_them(void) {
  static const struct {
    int64_t status;
    const char *reason;
  } named[] = {
      {200, "OK"}, {201, "Created"}, {202, "Accepted"}, {204, "No Content"},
      {206, "Partial Content"}, {301, "Moved Permanently"}, {302, "Found"}, {303, "See Other"},
      {304, "Not Modified"}, {307, "Temporary Redirect"}, {308, "Permanent Redirect"},
      {400, "Bad Request"}, {401, "Unauthorized"}, {403, "Forbidden"}, {404, "Not Found"},
      {405, "Method Not Allowed"}, {406, "Not Acceptable"}, {408, "Request Timeout"},
      {409, "Conflict"}, {410, "Gone"}, {411, "Length Required"}, {412, "Precondition Failed"},
      {413, "Payload Too Large"}, {415, "Unsupported Media Type"}, {422, "Unprocessable Entity"},
      {429, "Too Many Requests"}, {500, "Internal Server Error"}, {501, "Not Implemented"},
      {502, "Bad Gateway"}, {503, "Service Unavailable"}, {504, "Gateway Timeout"},
  };
  for (size_t i = 0; i < sizeof(named) / sizeof(named[0]); i++) {
    assert(strcmp(status_reason(named[i].status), named[i].reason) == 0);
  }
  static const int64_t unnamed[] = {0, -1, 199, 250, 599, 999, 1000, INT64_MAX, INT64_MIN};
  for (size_t i = 0; i < sizeof(unnamed) / sizeof(unnamed[0]); i++) {
    assert(strcmp(status_reason(unnamed[i]), "Error") == 0);
  }
}

static void test_listen_publication_and_double_listen_are_serialized(void) {
  spawn_result = (Fiber *)&spawned_fiber;
  awaited_fiber = NULL;
  socket_calls = 0;
  spawn_calls = 0;
  expect_registry_lock = true;
  int64_t server_id = http_create_server(19002, "127.0.0.1");
  assert(server_id == 1);
  assert(http_listen_timed(server_id, NULL, 73) == 0);
  assert(socket_calls == 1 && spawn_calls == 1);
  assert(http_listen(server_id, NULL) == -7);
  assert(http_listen_timed(server_id, NULL, 101) == -7);
  assert(servers[server_id]->has_deadline && servers[server_id]->request_deadline_ms == 73);
  assert(socket_calls == 1 && spawn_calls == 1);
  assert(http_stop_server(server_id) == 0);
  assert(awaited_fiber == (Fiber *)&spawned_fiber);
}

int main(void) {
  test_writable_response_does_not_poll();
  test_response_retries_a_temporarily_unwritable_socket();
  test_response_shares_the_write_deadline_across_head_and_body();
  test_no_write_starts_after_the_deadline();
  test_short_writes_and_eintr_are_retried();
  test_empty_buffer_needs_no_socket_call();
  test_create_listen_stop_refusals();
  test_reply_head_is_framed_once_in_nodes_order();
  test_body_and_oversized_head();
  test_status_reasons_as_node_spells_them();
  test_listen_publication_and_double_listen_are_serialized();
  return 0;
}
